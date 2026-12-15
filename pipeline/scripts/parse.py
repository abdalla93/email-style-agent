"""Stage 2 parsing, sanitizing, cleaning, and language classification.

Reads imported ``.eml`` files from ``data/private/eml/<source_id>/`` (optionally
a seeded random subset for the pilot), writes sanitized structured records to
``data/private/parsed_raw.jsonl`` (Private Zone only), and writes the identity
harvest (display names, local parts, signatures, domains, own names) to
``data/private/maps/identity_sources.json`` for redaction.

Every script entry point is wrapped with :func:`safe_print.run_safely` and
prints only counts, ids, paths, and aggregate numbers — never raw mail.

Usage:
    python scripts/parse.py --workspace <dir> [--limit N] [--seed N]
"""

from __future__ import annotations

import base64
import email
import email.parser
import email.policy
import email.utils
import hashlib
import json
import random
import re
import sys
import unicodedata
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any, Iterable

SCRIPTS_DIR = Path(__file__).resolve().parent
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

from safe_print import run_safely, safe_print  # noqa: E402
import injection_scan  # noqa: E402

PARSED_RAW_REL = "data/private/parsed_raw.jsonl"
PARSE_STATS_REL = "data/private/parse_stats.json"
IDENTITY_SOURCES_REL = "data/private/maps/identity_sources.json"
EML_ROOT_REL = "data/private/eml"
SETUP_STATE_REL = "profile/setup_state.json"

MAX_INCOMING_CHARS = 600
MIN_CONTENT_WORDS = 10
DROP_REASONS = (
    "auto_reply",
    "bounce",
    "calendar",
    "duplicate",
    "injection_flagged",
    "no_content",
    "out_of_office",
    "too_short",
    "unreadable",
)

try:
    import mailparser_reply
except Exception:  # pragma: no cover - bundle check guarantees availability
    mailparser_reply = None

from bs4 import BeautifulSoup, Comment, Tag  # noqa: E402
from dateutil import parser as dateutil_parser  # noqa: E402


# ---------------------------------------------------------------------------
# Character sanitization / decoding
# ---------------------------------------------------------------------------

_INVISIBLE_EXTRA = {"\u034f", "\u00ad", "\u180e", "\ufeff", "\u2060"}
_RTL_RANGES = (
    (0x0600, 0x06FF),
    (0x0750, 0x077F),
    (0x08A0, 0x08FF),
    (0xFB50, 0xFDFF),
    (0xFE70, 0xFEFF),
)


def _is_arabic_letter(char: str) -> bool:
    code = ord(char)
    return any(start <= code <= end for start, end in _RTL_RANGES) and char.isalpha()


def _is_latin_letter(char: str) -> bool:
    if not char.isalpha():
        return False
    try:
        name = unicodedata.name(char)
    except ValueError:
        return False
    return "LATIN" in name


def strip_invisible(text: str) -> str:
    """Remove zero-width, tag, bidi-control, and other invisible smuggling chars.

    Normal Arabic/Hebrew RTL letters are preserved; only invisible formatting
    controls (Unicode category Cf), the U+E0000 tag block, variation/joiner
    controls, C0/C1 controls (except newline/tab), and BOM/soft-hyphen are
    removed. Line endings are normalized to LF.
    """
    if not text:
        return ""
    text = text.replace("\r\n", "\n").replace("\r", "\n")
    pieces: list[str] = []
    for char in text:
        code = ord(char)
        if char in "\n\t":
            pieces.append(char)
            continue
        if code < 32 or 127 <= code <= 159:
            continue
        if 0xE0000 <= code <= 0xE007F:
            continue
        if 0xFE00 <= code <= 0xFE0F or 0xE0100 <= code <= 0xE01EF:
            continue
        if char in _INVISIBLE_EXTRA:
            continue
        category = unicodedata.category(char)
        if category == "Cf" or category == "Cs":
            continue
        if category == "Cc":
            continue
        pieces.append(char)
    cleaned = unicodedata.normalize("NFC", "".join(pieces))
    return cleaned


def _looks_mojibake(text: str) -> bool:
    markers = ("Ø", "Ù", "Ã", "Â", "â€", "ï»¿")
    return any(marker in text for marker in markers)


def fix_mojibake(text: str) -> str:
    """Best-effort repair of UTF-8 text decoded with a legacy 8-bit codec."""
    if not text or not _looks_mojibake(text):
        return text
    for codec in ("latin-1", "cp1252"):
        try:
            repaired = text.encode(codec).decode("utf-8")
        except (UnicodeEncodeError, UnicodeDecodeError):
            continue
        if repaired and (not _looks_mojibake(repaired) or len(repaired) < len(text)):
            return repaired
    return text


_DECLARED_FALLBACKS = {
    "",
    "none",
    "default",
    "unknown-8bit",
    "x-unknown",
    "x-user-defined",
    "us-ascii",
    "ascii",
    "8bit",
    "utf8",
}


def decode_text_bytes(data: bytes, charset: str | None) -> str:
    """Decode text bytes using UTF-8/Arabic encodings without mojibake."""
    if data is None:
        return ""
    if isinstance(data, str):
        return fix_mojibake(data)
    if data.startswith(b"\xef\xbb\xbf"):
        data = data[3:]
    if data.startswith(b"\xff\xfe") or data.startswith(b"\xfe\xff"):
        try:
            return fix_mojibake(data.decode("utf-16"))
        except UnicodeDecodeError:
            pass
    declared = (charset or "").strip().strip('"').lower()
    if declared in ("utf-8", "utf8"):
        declared = "utf-8"
    candidates: list[str] = []
    legacy_mislabel = declared in ("iso-8859-1", "latin-1", "latin1", "cp1252", "windows-1252")
    if legacy_mislabel:
        # UTF-8 bytes mislabeled as a legacy single-byte codec are common.
        candidates.append("utf-8")
    if declared and declared not in _DECLARED_FALLBACKS:
        alias = "cp1256" if declared in ("windows-1256", "win-1256") else declared
        candidates.append(alias)
    candidates.extend(["utf-8", "cp1256", "iso-8859-6", "cp1252", "latin-1"])
    seen: set[str] = set()
    for encoding in candidates:
        if encoding in seen:
            continue
        seen.add(encoding)
        try:
            decoded = data.decode(encoding)
        except (LookupError, UnicodeDecodeError):
            continue
        if encoding == "latin-1" and len(candidates) > 1:
            # latin-1 never fails; use its replacement behavior only as last resort.
            pass
        return fix_mojibake(strip_invisible(decoded))
    return strip_invisible(data.decode("utf-8", errors="replace"))


# ---------------------------------------------------------------------------
# HTML visible-text rendering
# ---------------------------------------------------------------------------

_HIDDEN_TAGS = {
    "script",
    "style",
    "head",
    "title",
    "meta",
    "link",
    "noscript",
    "template",
    "svg",
}

_BLOCK_TAGS = {
    "address",
    "article",
    "aside",
    "blockquote",
    "dd",
    "div",
    "dl",
    "dt",
    "fieldset",
    "figcaption",
    "figure",
    "footer",
    "form",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "header",
    "hr",
    "li",
    "main",
    "nav",
    "ol",
    "p",
    "pre",
    "section",
    "table",
    "tr",
    "ul",
}

_NAMED_COLORS = {
    "white": "#ffffff",
    "black": "#000000",
    "red": "#ff0000",
    "green": "#008000",
    "blue": "#0000ff",
    "yellow": "#ffff00",
    "gray": "#808080",
    "grey": "#808080",
    "silver": "#c0c0c0",
    "transparent": "transparent",
}

_COLOR_RE = re.compile(
    r"#[0-9a-fA-F]{3,8}\b|rgba?\([^)]*\)|\b(?:white|black|red|green|blue|yellow|gray|grey|silver|transparent)\b",
    re.IGNORECASE,
)


def _parse_style(style_value: str) -> dict[str, str]:
    declarations: dict[str, str] = {}
    for part in (style_value or "").split(";"):
        if ":" not in part:
            continue
        key, value = part.split(":", 1)
        key = key.strip().lower()
        value = value.strip().lower().replace("!important", "").strip()
        if key:
            declarations[key] = value
    return declarations


def _normalize_color(token: str | None) -> str | None:
    if not token:
        return None
    value = token.strip().lower()
    if value in _NAMED_COLORS:
        value = _NAMED_COLORS[value]
    hex_match = re.fullmatch(r"#([0-9a-f]{3,8})", value)
    if hex_match:
        digits = hex_match.group(1)
        if len(digits) == 3:
            digits = "".join(ch * 2 for ch in digits)
        if len(digits) == 4:
            digits = "".join(ch * 2 for ch in digits[:3])
        if len(digits) >= 6:
            return "#" + digits[:6]
    rgb_match = re.fullmatch(
        r"rgba?\(\s*(\d+)\s*,\s*(\d+)\s*,\s*(\d+)(?:\s*,\s*[0-9.]+)?\s*\)", value
    )
    if rgb_match:
        r, g, b = (int(rgb_match.group(i)) for i in range(1, 4))
        return f"#{r:02x}{g:02x}{b:02x}"
    return value if value in _NAMED_COLORS.values() else None


def _extract_color(value: str | None) -> str | None:
    if not value:
        return None
    match = _COLOR_RE.search(value)
    if not match:
        return None
    return _normalize_color(match.group(0))


def _zero_size(value: str | None) -> bool:
    if not value:
        return False
    cleaned = value.strip().lower().replace("!important", "").strip()
    return bool(re.fullmatch(r"0+(?:\.0+)?(?:px|pt|em|rem|%|in|cm|mm|vw|vh)?", cleaned))


def _negative_offscreen(value: str | None) -> bool:
    if not value:
        return False
    match = re.search(r"-(\d+(?:\.\d+)?)", value)
    if not match:
        return False
    number = float(match.group(1))
    unit = value[match.end() : match.end() + 2].lower()
    threshold = 50 if unit in ("em", "rem") else 500
    return number >= threshold


def _hidden_by_style(style: dict[str, str], inherited_bg: str) -> bool:
    if style.get("display") == "none":
        return True
    if style.get("visibility") in ("hidden", "collapse"):
        return True
    opacity = style.get("opacity")
    if opacity is not None:
        try:
            if float(opacity.rstrip("%")) == 0:
                return True
        except ValueError:
            pass
    if _zero_size(style.get("font-size")):
        return True
    if _zero_size(style.get("width")) or _zero_size(style.get("height")):
        return True
    if _zero_size(style.get("max-width")) or _zero_size(style.get("max-height")):
        return True
    if "overflow" in style and style.get("max-height") == "0":
        return True
    if style.get("mso-hide") == "all":
        return True
    for key in ("position", "left", "top", "right", "bottom", "text-indent", "margin-left"):
        pass
    if style.get("position") in ("absolute", "fixed"):
        for key in ("left", "top", "right", "bottom", "margin-left", "text-indent"):
            if _negative_offscreen(style.get(key)):
                return True
    if _negative_offscreen(style.get("text-indent")) or _negative_offscreen(style.get("margin-left")):
        return True
    clip = style.get("clip", "")
    if clip and re.search(r"rect\(\s*0(?:px)?[\s,]+0(?:px)?[\s,]+0(?:px)?[\s,]+0(?:px)?\s*\)", clip):
        return True
    clip_path = style.get("clip-path", "")
    if "inset(100%" in clip_path or "circle(0" in clip_path or "polygon(0 0, 0 0" in clip_path:
        return True
    if re.search(r"scale\(\s*0(?:\.0+)?\s*\)", style.get("transform", "")):
        return True
    color = style.get("color")
    if color:
        own_bg = _extract_color(style.get("background-color")) or _extract_color(
            style.get("background")
        )
        bg = own_bg or inherited_bg or "#ffffff"
        normalized_color = _normalize_color(color) or _extract_color(color)
        normalized_bg = _normalize_color(bg)
        if normalized_color and normalized_color == normalized_bg:
            return True
        if normalized_color == "transparent":
            return True
    return False


def _tag_background(tag: Tag, inherited_bg: str) -> str:
    style = _parse_style(tag.get("style", ""))
    own = _extract_color(style.get("background-color")) or _extract_color(
        style.get("background")
    )
    bgcolor = tag.get("bgcolor")
    attr_color = _extract_color(str(bgcolor)) if bgcolor else None
    return own or attr_color or inherited_bg


def _tag_is_hidden(tag: Tag, inherited_bg: str) -> bool:
    if tag.name in _HIDDEN_TAGS:
        return True
    if tag.has_attr("hidden"):
        return True
    if str(tag.get("aria-hidden", "")).lower() == "true":
        return True
    style = _parse_style(tag.get("style", ""))
    if _hidden_by_style(style, inherited_bg):
        return True
    color_attr = tag.get("color")
    if color_attr:
        normalized_color = _extract_color(str(color_attr))
        bg = _extract_color(str(tag.get("bgcolor"))) if tag.get("bgcolor") else inherited_bg
        if normalized_color and normalized_color == bg:
            return True
    return False


def _prune_tree(node: Tag, inherited_bg: str) -> None:
    for child in list(node.children):
        if isinstance(child, Comment):
            child.extract()
            continue
        if not isinstance(child, Tag):
            continue
        if _tag_is_hidden(child, inherited_bg):
            child.decompose()
            continue
        child_bg = _tag_background(child, inherited_bg)
        _prune_tree(child, child_bg)


def _normalize_rendered_lines(text: str) -> str:
    text = text.replace("\xa0", " ").replace("\u200b", "").replace("\r\n", "\n").replace("\r", "\n")
    lines: list[str] = []
    for line in text.split("\n"):
        collapsed = re.sub(r"[ \t\f\v]+", " ", line).strip()
        lines.append(collapsed)
    # Collapse runs of blank lines.
    result: list[str] = []
    blank = False
    for line in lines:
        if not line:
            if result and not blank:
                result.append("")
            blank = True
        else:
            result.append(line)
            blank = False
    while result and not result[-1]:
        result.pop()
    while result and not result[0]:
        result.pop(0)
    return "\n".join(result)


def render_visible_html(html: str) -> str:
    """Render HTML like a mail client keeping only visible text."""
    if not html:
        return ""
    try:
        soup = BeautifulSoup(html, "html.parser")
    except Exception:
        return strip_invisible(re.sub(r"<[^>]+>", " ", html))
    for comment in soup.find_all(string=lambda value: isinstance(value, Comment)):
        comment.extract()
    root_bg = "#ffffff"
    body = soup.body or soup
    if isinstance(body, Tag):
        bgcolor = body.get("bgcolor")
        if bgcolor:
            root_bg = _extract_color(str(bgcolor)) or root_bg
        root_bg = _tag_background(body, root_bg)
    _prune_tree(soup, root_bg)
    for tag in soup.find_all("br"):
        tag.replace_with("\n")
    for tag in soup.find_all(lambda t: isinstance(t, Tag) and t.name in _BLOCK_TAGS):
        tag.insert_before("\n")
        tag.insert_after("\n")
    for tag in soup.find_all(["td", "th"]):
        tag.insert_after(" ")
    text = soup.get_text()
    return _normalize_rendered_lines(strip_invisible(text))


# ---------------------------------------------------------------------------
# Text cleaning and structure extraction
# ---------------------------------------------------------------------------

_GREETING_EN_RE = re.compile(
    r"^(?:dear|hi|hello|hey|good\s+(?:morning|afternoon|evening|day)|greetings|"
    r"salam|assalamu\s+alaikum|hi\s+all|hello\s+all|dear\s+all|dear\s+team)\b",
    re.IGNORECASE,
)
_GREETING_AR_RE = re.compile(
    r"^(?:مرحب(?:اً|ًا|ا)?|أهلاً|أهلا|اهلا|عزيزي|عزيزتي|تحية\s+طيبة|تحياتي|"
    r"السلام\s+عليكم|صباح\s+الخير|مساء\s+الخير|السيد|السيدة|حضرة)"
)

_SIGNOFF_EN_RE = re.compile(
    r"^(?:best|best\s+regards|best\s+wishes|kind\s+regards|warm\s+regards|"
    r"warmest\s+regards|regards|sincerely|sincerely\s+yours|thanks|thank\s+you|"
    r"thanks\s+again|many\s+thanks|cheers|talk\s+soon|all\s+the\s+best|"
    r"respectfully|yours\s+faithfully|yours\s+truly|thanks\s+and\s+regards|"
    r"thanks\s+&?\s*regards)\b[,.!]?(?:\s.*)?$",
    re.IGNORECASE,
)
_SIGNOFF_AR_RE = re.compile(
    r"^(?:مع\s+التحية|مع\s+خالص\s+التحية|أطيب\s+التحيات|تحياتي|تحياتي\s+الحارة|"
    r"شكراً|شكرا|شكراً\s+جزيلاً|شكرا\s+جزيلا|مع\s+أطيب\s+التمنيات|"
    r"والسلام\s+عليكم|سلام|كل\s+التقدير|مع\s+الشكر\s+والتقدير|مخلصك|"
    r"وتقبلوا\s+تحياتي)(?:[\s،,!.].*)?$"
)

_MOBILE_FOOTER_RE = re.compile(
    r"^(?:sent\s+from\s+my\s+.*|sent\s+from\s+outlook.*|sent\s+from\s+mail\s+for\s+windows.*|"
    r"sent\s+from\s+yahoo\s+mail.*|get\s+outlook\s+for\s+(?:ios|android).*|"
    r"تم\s+الإرسال\s+من\s+.*|مرسل\s+من\s+.*|أُرسلت\s+من\s+.*)$",
    re.IGNORECASE,
)

_DISCLAIMER_START_RE = re.compile(
    r"^(?:this\s+(?:email|message|communication)\s+and\s+any\s+attachments|"
    r"confidentiality\s+notice|disclaimer\s*:|important\s+notice\s*:|"
    r"the\s+information\s+(?:in|contained)\s+this\s+(?:email|message)|"
    r"هذا\s+البريد\s+.*(?:سري|خاص|سرية)|إخلاء\s+مسؤولية|تنبيه\s*:.*(?:سري|خاص))",
    re.IGNORECASE,
)

_ON_WROTE_RE = re.compile(r"^On\s+.+wrote\s*:\s*$", re.IGNORECASE)
_AR_WROTE_RE = re.compile(r"^في\s+.+كتب\s*.+:\s*$")
_ORIGINAL_RE = re.compile(r"^-{2,}\s*Original\s+Message\s*-{2,}\s*$", re.IGNORECASE)
_UNDERSCORE_RE = re.compile(r"^_{5,}\s*$")
_OUTLOOK_HEADER_RE = re.compile(
    r"^(?:From|Sent|Date|To|Subject|Cc|Bcc|Reply-To)\s*:\s*.*$", re.IGNORECASE
)
_ARABIC_HEADER_RE = re.compile(
    r"^(?:من|تاريخ\s+الإرسال|التاريخ|إلى|الموضوع|نسخة|نسخة\s+إلى)\s*:\s*.*$"
)
_HEADER_LINE_RE = re.compile(
    r"^(?:From|Sent|Date|To|Subject|Cc|Bcc|Reply-To|"
    r"من|تاريخ\s+الإرسال|التاريخ|إلى|الموضوع|نسخة|نسخة\s+إلى)\s*:",
    re.IGNORECASE,
)
_QUOTE_PREFIX_RE = re.compile(r"^\s*(?:>\s?)+")
_REPLY_SUBJECT_RE = re.compile(
    r"^\s*(?:re|aw|رد|الرد)\s*(?:\[\d+\])?\s*[:：]", re.IGNORECASE
)
_FORWARD_SUBJECT_RE = re.compile(
    r"^\s*(?:fw|fwd|wg|sv|vs|إعادة|اعاده|تحويل)\s*(?:\[\d+\])?\s*[:：]",
    re.IGNORECASE,
)


def _normalize_layout(text: str) -> str:
    return _normalize_rendered_lines(strip_invisible(text))


def _find_outlook_block(lines: list[str]) -> int | None:
    for index, line in enumerate(lines):
        if not re.match(r"^(?:From|من)\s*:", line, re.IGNORECASE):
            continue
        if not (index > 0 and any(prev.strip() for prev in lines[:index])):
            continue
        window = lines[index : index + 9]
        header_count = 0
        for candidate in window:
            if _HEADER_LINE_RE.match(candidate.strip()):
                header_count += 1
        if header_count >= 3:
            return index
    return None


def _find_custom_quote_cut(lines: list[str]) -> int | None:
    outlook_block = _find_outlook_block(lines)
    for index, raw_line in enumerate(lines):
        if index == 0:
            continue
        line = raw_line.strip()
        if not line:
            continue
        marker = False
        if _ORIGINAL_RE.match(line) or _UNDERSCORE_RE.match(line):
            marker = True
        elif _ON_WROTE_RE.match(line) or _AR_WROTE_RE.match(line):
            marker = True
        elif line.startswith(">"):
            # A bare quoted block with no header still marks quoted history.
            marker = True
        if marker:
            if outlook_block is not None:
                return min(outlook_block, index)
            return index
    return outlook_block


def _extract_quote_parts(text: str) -> tuple[str, str]:
    lines = text.splitlines()
    custom_cut = _find_custom_quote_cut(lines)
    library_cut: int | None = None
    if mailparser_reply is not None:
        try:
            parser = mailparser_reply.EmailReplyParser(languages=["en"])
            message = parser.read(text)
            if len(message.replies) > 1:
                headers = message.replies[1].headers or ""
                first_line = ""
                for candidate in headers.splitlines():
                    if candidate.strip():
                        first_line = candidate.strip()
                        break
                if first_line:
                    for index, line in enumerate(lines):
                        if line.strip() == first_line and index > 0:
                            library_cut = index
                            break
                if library_cut is None:
                    latest = (message.latest_reply or "").strip()
                    if latest:
                        latest_count = len(latest.splitlines())
                        if 0 < latest_count < len(lines):
                            library_cut = latest_count
        except Exception:
            library_cut = None
    candidates = [cut for cut in (custom_cut, library_cut) if cut is not None]
    cut = min(candidates) if candidates else None
    if cut is None:
        return text, ""
    latest = "\n".join(lines[:cut]).rstrip()
    quoted = "\n".join(lines[cut:]).lstrip("\n")
    if not latest.strip():
        return "", quoted
    return latest, quoted


def strip_quoted_history(text: str) -> tuple[str, str]:
    """Return (latest_reply_text, quoted_history_text)."""
    normalized = _normalize_layout(text)
    if not normalized:
        return "", ""
    return _extract_quote_parts(normalized)


def trim_incoming_text(quoted: str) -> str:
    """Clean quoted history into a single incoming_text string (<= ~600 chars)."""
    if not quoted:
        return ""
    parts: list[str] = []
    for raw_line in quoted.splitlines():
        line = raw_line.strip()
        if not line:
            continue
        line = _QUOTE_PREFIX_RE.sub("", line).strip()
        if not line:
            continue
        if _HEADER_LINE_RE.match(line):
            continue
        if _ORIGINAL_RE.match(line) or _UNDERSCORE_RE.match(line):
            continue
        if _ON_WROTE_RE.match(line) or _AR_WROTE_RE.match(line):
            continue
        if _MOBILE_FOOTER_RE.match(line):
            continue
        if _SIGNOFF_EN_RE.match(line) or _SIGNOFF_AR_RE.match(line):
            # Keep quoted closing lines out of the incoming summary.
            continue
        parts.append(line)
    text = " ".join(parts)
    text = re.sub(r"[ \t]+", " ", text).strip()
    if len(text) > MAX_INCOMING_CHARS:
        cut = text[:MAX_INCOMING_CHARS]
        space = cut.rfind(" ")
        if space >= MAX_INCOMING_CHARS - 80:
            cut = cut[:space]
        text = cut.rstrip()
    return text


def _is_greeting_line(line: str) -> bool:
    stripped = line.strip()
    if not stripped or len(stripped) > 90:
        return False
    words = stripped.split()
    if len(words) > 9:
        return False
    if _GREETING_EN_RE.match(stripped):
        return True
    if _GREETING_AR_RE.match(stripped):
        return True
    return False


def _is_signoff_line(line: str) -> bool:
    stripped = line.strip()
    if not stripped or len(stripped) > 70:
        return False
    if _SIGNOFF_EN_RE.match(stripped):
        # Reject body sentences that merely start with "Thanks ..." and continue.
        if len(stripped.split()) > 7:
            return False
        return True
    if _SIGNOFF_AR_RE.match(stripped):
        if len(stripped.split()) > 7:
            return False
        return True
    return False


def _last_nonempty_index(lines: list[str], start: int = 0) -> int | None:
    for index in range(len(lines) - 1, start - 1, -1):
        if lines[index].strip():
            return index
    return None


def _prepare_latest(text: str) -> tuple[str, list[str]]:
    """Remove footers/disclaimers and signature delimiter; return (text, sig lines)."""
    lines = text.splitlines()
    signature_lines: list[str] = []
    cleaned: list[str] = []
    for index, raw_line in enumerate(lines):
        line = raw_line.strip()
        if _MOBILE_FOOTER_RE.match(line):
            continue
        if _DISCLAIMER_START_RE.match(line):
            break
        if re.fullmatch(r"--\s*", line):
            for rest in lines[index + 1 :]:
                if rest.strip():
                    signature_lines.append(rest.strip())
            break
        cleaned.append(line)
    return "\n".join(cleaned).strip(), signature_lines


def _trailing_signature_candidates(text: str) -> list[str]:
    lines = text.splitlines()
    # Find the last signoff line in the trailing part of the message.
    last_candidates = [i for i in range(len(lines) - 1, -1, -1) if lines[i].strip()][:8]
    signoff_index: int | None = None
    for index in reversed(last_candidates):
        if _is_signoff_line(lines[index]):
            signoff_index = index
            break
    if signoff_index is None:
        # Fall back to short trailing signature-like lines (no sentence ending).
        signature: list[str] = []
        for index in reversed(last_candidates[:4]):
            line = lines[index].strip()
            if not line or len(line.split()) > 6 or line[-1] in ".?!؟":
                break
            if _is_greeting_line(line):
                break
            signature.append(line)
        return list(reversed(signature))
    trailing = [lines[i].strip() for i in range(signoff_index + 1, len(lines)) if lines[i].strip()]
    return trailing


def learn_recurring_trailing_lines(texts: Iterable[str]) -> set[str]:
    """Learn signature/footer lines recurring across multiple emails."""
    normalized_texts = [text for text in texts if text]
    if len(normalized_texts) < 2:
        return set()
    counts: dict[str, int] = {}
    for text in normalized_texts:
        seen_in_mail: set[str] = set()
        for line in _trailing_signature_candidates(text):
            key = " ".join(line.split()).casefold()
            if not key or key in seen_in_mail:
                continue
            seen_in_mail.add(key)
            counts[key] = counts.get(key, 0) + 1
    threshold = max(2, int(0.2 * len(normalized_texts) + 0.999))
    return {key for key, count in counts.items() if count >= threshold}


def _strip_recurring_from_end(lines: list[str], recurring: set[str]) -> tuple[list[str], list[str]]:
    signature: list[str] = []
    end = len(lines) - 1
    while end >= 0:
        line = lines[end].strip()
        if not line:
            end -= 1
            continue
        key = " ".join(line.split()).casefold()
        if key in recurring and not _is_signoff_line(line):
            signature.append(line)
            end -= 1
            continue
        break
    return lines[: end + 1], list(reversed(signature))


def split_greeting_signoff(
    text: str, recurring: set[str] | None = None
) -> tuple[str, str, str, list[str]]:
    """Split cleaned reply text into (greeting, body, signoff, signature_lines)."""
    recurring = recurring or set()
    prepared, delimiter_signature = _prepare_latest(text)
    lines = prepared.splitlines()
    # Drop trailing blank lines.
    while lines and not lines[-1].strip():
        lines.pop()
    signature_lines: list[str] = list(delimiter_signature)
    signoff = ""
    body_lines = lines

    last_nonempty = _last_nonempty_index(lines)
    if last_nonempty is not None:
        recent_indices = [
            index
            for index in range(last_nonempty, -1, -1)
            if lines[index].strip()
        ][:7]
        signoff_index = None
        for index in reversed(recent_indices):
            if index == 0:
                continue
            if _is_signoff_line(lines[index]):
                signoff_index = index
                break
        if signoff_index is not None:
            signoff = lines[signoff_index].strip()
            signature_lines.extend(
                line.strip() for line in lines[signoff_index + 1 :] if line.strip()
            )
            body_lines = lines[:signoff_index]
    if not signoff:
        body_lines, stripped_sig = _strip_recurring_from_end(body_lines, recurring)
        signature_lines.extend(stripped_sig)
    else:
        # Remove any recurring signature lines immediately above a missing signoff?
        pass

    # Greeting is the first non-empty line.
    greeting = ""
    first = next((i for i, line in enumerate(body_lines) if line.strip()), None)
    if first is not None and _is_greeting_line(body_lines[first]):
        greeting = body_lines[first].strip()
        body_lines = body_lines[first + 1 :]
    body = _normalize_layout("\n".join(body_lines))
    return greeting, body, signoff, signature_lines


def detect_language(text: str) -> str:
    """Script-ratio language classification: ar >60%, en <10%, else mixed."""
    arabic = 0
    latin = 0
    for char in text or "":
        if _is_arabic_letter(char):
            arabic += 1
        elif _is_latin_letter(char):
            latin += 1
    total = arabic + latin
    if total == 0:
        return "en"
    ratio = arabic / total
    if ratio > 0.60:
        return "ar"
    if ratio < 0.10:
        return "en"
    return "mixed"


def count_words(text: str) -> int:
    return len(re.findall(r"[^\W_]+", text or "", flags=re.UNICODE))


# ---------------------------------------------------------------------------
# Email parsing
# ---------------------------------------------------------------------------

_BOUNCE_SUBJECT_RE = re.compile(
    r"^(?:undeliverable|undelivered\s+mail|mail\s+delivery\s+(?:failed|failure|subsystem)|"
    r"delivery\s+status\s+notification|returned\s+mail|failure\s+notice)\b|"
    r"لم\s+يتم\s+التسليم|فشل\s+التسليم|إشعار\s+التسليم|البريد\s+غير\s+قابل\s+للتسليم",
    re.IGNORECASE,
)
_CALENDAR_SUBJECT_RE = re.compile(
    r"^(?:accepted|declined|tentative|canceled|cancelled|invitation|"
    r"updated\s+invitation|meeting\s+invitation|new\s+time\s+proposed|"
    r"updated\s+event|canceled\s+event|declined\s+event|accepted\s+event)\s*[:]",
    re.IGNORECASE,
)
_OOO_SUBJECT_RE = re.compile(
    r"(?:out\s+of\s+(?:the\s+)?office|out-of-office|\bOOO\b|annual\s+leave|"
    r"maternity\s+leave|paternity\s+leave|away\s+from\s+(?:the\s+)?office|"
    r"خارج\s+المكتب|في\s+إجازة|إجازة\s+سنوية)",
    re.IGNORECASE,
)
_OOO_BODY_RE = re.compile(
    r"(?:i\s+am\s+(?:currently\s+)?out\s+of\s+(?:the\s+)?office|"
    r"i\s+will\s+be\s+out\s+of\s+(?:the\s+)?office|"
    r"currently\s+out\s+of\s+(?:the\s+)?office|"
    r"أنا\s+(?:حالياً\s+)?خارج\s+المكتب|سأكون\s+خارج\s+المكتب|خارج\s+المكتب\s+حالياً)",
    re.IGNORECASE,
)
_AUTO_SUBJECT_RE = re.compile(
    r"^(?:auto(?:matic)?\s*(?:reply|response)?|automatic\s+reply|auto-reply|"
    r"رد\s+تلقائي|إجابة\s+تلقائية|رد\s+آلي)\s*[:：]?",
    re.IGNORECASE,
)
_AUTO_BODY_RE = re.compile(
    r"(?:this\s+is\s+an\s+automatic\s+(?:reply|response)|auto-?reply|"
    r"this\s+is\s+an\s+auto-?response|هذا\s+رد\s+تلقائي|رد\s+تلقائي)",
    re.IGNORECASE,
)
_BOUNCE_FROM_LOCAL_RE = re.compile(
    r"^(?:mailer-daemon|postmaster|mail-daemon|noreply|no-reply|do-not-reply|"
    r"donotreply|auto-reply|autoreply)(?:\+.*)?$",
    re.IGNORECASE,
)


@dataclass
class _Candidate:
    path: Path
    rel_eml: str
    source_id: str
    message_id: str
    from_addr: str
    from_display: str
    to_addrs: list[tuple[str, str]]
    cc_addrs: list[tuple[str, str]]
    subject: str
    date: str | None
    language: str
    greeting: str
    body: str
    signoff: str
    is_reply: bool
    incoming_text: str
    length_words: int
    recipient_alias: str
    thread_id: str
    record_id: str
    signature_lines: list[str] = field(default_factory=list)
    all_addresses: list[str] = field(default_factory=list)


def _base32_hash(value: str, length: int = 10) -> str:
    digest = hashlib.sha256(value.encode("utf-8")).digest()
    encoded = base64.b32encode(digest).decode("ascii").rstrip("=").lower()
    return encoded[:length]


def _safe_recipient_alias(address: str) -> str:
    normalized = (address or "").strip().lower()
    return "rcpt_" + _base32_hash(normalized, 10)


def _normalize_subject_for_thread(subject: str) -> str:
    normalized = subject or ""
    previous = None
    while previous != normalized:
        previous = normalized
        normalized = _REPLY_SUBJECT_RE.sub("", normalized, count=1).strip()
        normalized = _FORWARD_SUBJECT_RE.sub("", normalized, count=1).strip()
    return " ".join(normalized.split()).casefold()


def _make_thread_id(subject: str, recipient_alias: str) -> str:
    key = _normalize_subject_for_thread(subject) + "|" + recipient_alias
    return "thr_" + _base32_hash(key, 10)


def _header_values(msg, name: str) -> list[str]:
    values = msg.get_all(name) or []
    result: list[str] = []
    for value in values:
        text = fix_mojibake(strip_invisible(str(value))).strip()
        if text:
            result.append(text)
    return result


def _parse_addresses(msg, header_name: str) -> list[tuple[str, str]]:
    addresses: list[tuple[str, str]] = []
    raw_values: list[str] = []
    for value in msg.get_all(header_name) or []:
        raw_values.append(str(value))
        header_addresses = getattr(value, "addresses", None)
        if header_addresses:
            for address in header_addresses:
                addr_spec = (address.addr_spec or "").strip().lower()
                display = fix_mojibake(strip_invisible(address.display_name or "")).strip()
                if addr_spec and "@" in addr_spec:
                    addresses.append((display, addr_spec))
    if not addresses and raw_values:
        for display, addr in email.utils.getaddresses(raw_values):
            addr_spec = addr.strip().lower()
            display_name = fix_mojibake(strip_invisible(display)).strip()
            if addr_spec and "@" in addr_spec:
                addresses.append((display_name, addr_spec))
    # Deduplicate while keeping order.
    seen: set[str] = set()
    unique: list[tuple[str, str]] = []
    for display, addr in addresses:
        if addr in seen:
            continue
        seen.add(addr)
        unique.append((display, addr))
    return unique


def _parse_date(msg) -> str | None:
    raw = _header_values(msg, "Date")
    if not raw:
        return None
    value = raw[0]
    try:
        parsed = email.utils.parsedate_to_datetime(value)
        if parsed is not None:
            return parsed.isoformat()
    except Exception:
        pass
    try:
        parsed = dateutil_parser.parse(value, fuzzy=True)
        return parsed.isoformat()
    except Exception:
        return None


def _part_bytes(part) -> bytes | None:
    try:
        payload = part.get_payload(decode=True)
    except Exception:
        payload = None
    if isinstance(payload, (bytes, bytearray)):
        return bytes(payload)
    try:
        raw = part.get_payload()
    except Exception:
        return None
    if isinstance(raw, bytes):
        return raw
    if isinstance(raw, str):
        charset = part.get_content_charset()
        try:
            return raw.encode(charset or "utf-8", errors="surrogateescape")
        except Exception:
            return raw.encode("utf-8", errors="replace")
    return None


def _extract_body(msg) -> tuple[str, bool, bool]:
    """Return (visible_text, saw_calendar_part, saw_bounce_part)."""
    plain_parts: list[str] = []
    html_parts: list[str] = []
    saw_calendar = False
    saw_bounce = False
    content_type = (msg.get_content_type() or "").lower()
    if content_type == "multipart/report":
        saw_bounce = True
    if content_type == "text/calendar":
        saw_calendar = True

    parts = list(msg.walk()) if msg.is_multipart() else [msg]
    for part in parts:
        if part.is_multipart():
            if (part.get_content_type() or "").lower() == "multipart/report":
                saw_bounce = True
            continue
        part_type = (part.get_content_type() or "").lower()
        disposition = (part.get_content_disposition() or "").lower()
        if part_type == "message/delivery-status":
            saw_bounce = True
            continue
        if part_type == "text/calendar":
            saw_calendar = True
        if disposition == "attachment":
            continue
        if part_type not in ("text/plain", "text/html"):
            continue
        data = _part_bytes(part)
        if data is None:
            continue
        text = decode_text_bytes(data, part.get_content_charset())
        text = strip_invisible(text)
        if not text.strip():
            continue
        if part_type == "text/plain":
            plain_parts.append(_normalize_layout(text))
        else:
            rendered = render_visible_html(text)
            if rendered.strip():
                html_parts.append(rendered)
    plain = next((p for p in plain_parts if p.strip()), "")
    html = next((h for h in html_parts if h.strip()), "")
    if plain.strip():
        return plain, saw_calendar, saw_bounce
    if html.strip():
        return html, saw_calendar, saw_bounce
    return "", saw_calendar, saw_bounce


def _classify_automatic_drop(
    msg,
    from_addr: str,
    subject: str,
    body: str,
    saw_calendar: bool,
    saw_bounce: bool,
) -> str | None:
    lower_subject = (subject or "").strip()
    auto_submitted = " ".join(_header_values(msg, "Auto-Submitted")).strip().lower()
    x_autoreply = " ".join(_header_values(msg, "X-Autoreply")).strip().lower()
    x_autorespond = " ".join(_header_values(msg, "X-Autorespond")).strip().lower()
    precedence = " ".join(_header_values(msg, "Precedence")).strip().lower()
    content_class = " ".join(_header_values(msg, "Content-Class")).strip().lower()
    from_local = from_addr.split("@", 1)[0] if "@" in from_addr else from_addr
    body_head = (body or "").strip()[:400]

    if saw_bounce or _header_values(msg, "X-Failed-Recipients") or _BOUNCE_SUBJECT_RE.match(lower_subject):
        return "bounce"
    if (
        "mailer-daemon" in from_local.lower()
        or ("postmaster" in from_local.lower() and _BOUNCE_SUBJECT_RE.match(lower_subject))
    ) and _BOUNCE_SUBJECT_RE.match(lower_subject):
        return "bounce"
    if saw_calendar or "calendar" in content_class or _CALENDAR_SUBJECT_RE.match(lower_subject):
        return "calendar"
    if "BEGIN:VCALENDAR" in (body or "") and "BEGIN:VEVENT" in (body or ""):
        return "calendar"
    if _OOO_SUBJECT_RE.search(lower_subject) or _OOO_BODY_RE.search(body_head):
        return "out_of_office"
    if (
        (auto_submitted and auto_submitted != "no")
        or x_autoreply in ("yes", "true", "1")
        or x_autorespond in ("yes", "true", "1")
        or precedence == "auto_reply"
        or _AUTO_SUBJECT_RE.match(lower_subject)
        or _AUTO_BODY_RE.search(body_head)
        or (_BOUNCE_FROM_LOCAL_RE.match(from_local) and _AUTO_BODY_RE.search(body_head))
    ):
        return "auto_reply"
    return None


def _read_setup(workspace: Path) -> tuple[dict[str, str], list[str]]:
    setup_path = workspace / SETUP_STATE_REL
    if not setup_path.is_file():
        raise _DomainError("setup_missing")
    try:
        state = json.loads(setup_path.read_text(encoding="utf-8-sig"))
    except Exception:
        raise _DomainError("setup_invalid")
    if not isinstance(state, dict):
        raise _DomainError("setup_invalid")
    display_names = state.get("displayNames") or {}
    if not isinstance(display_names, dict):
        raise _DomainError("setup_invalid")
    raw_addresses = state.get("addresses") or []
    if not isinstance(raw_addresses, list):
        raise _DomainError("setup_invalid")
    addresses: list[str] = []
    for item in raw_addresses:
        if not isinstance(item, str):
            continue
        text = item.strip()
        if not text:
            continue
        _, parsed = email.utils.parseaddr(text)
        address = (parsed or text).strip().lower()
        if address and address not in addresses:
            addresses.append(address)
    names = {
        "latin": strip_invisible(str(display_names.get("latin") or "")).strip(),
        "arabic": strip_invisible(str(display_names.get("arabic") or "")).strip(),
    }
    return names, addresses


class _DomainError(Exception):
    def __init__(self, code: str) -> None:
        super().__init__(code)
        self.code = code


def select_eml_files(
    workspace: Path, limit: int | None = None, seed: int | None = None
) -> tuple[list[Path], int]:
    eml_root = workspace / EML_ROOT_REL
    if eml_root.is_dir():
        paths = sorted(
            (path for path in eml_root.rglob("*.eml") if path.is_file()),
            key=lambda path: path.relative_to(workspace).as_posix().lower(),
        )
    else:
        paths = []
    if seed is None:
        seed = random.SystemRandom().randrange(1, 2**31)
    if limit is not None and 0 < limit < len(paths):
        rng = random.Random(seed)
        selected = rng.sample(paths, limit)
        selected.sort(key=lambda path: path.relative_to(workspace).as_posix().lower())
        return selected, seed
    return paths, seed


def _source_id_for(workspace: Path, path: Path) -> tuple[str, str]:
    eml_root = workspace / EML_ROOT_REL
    try:
        relative_root = path.relative_to(eml_root)
        parts = relative_root.parts
        source_id = parts[0] if len(parts) > 1 else "unknown"
    except ValueError:
        source_id = "unknown"
        relative_root = Path(path.name)
    try:
        rel_eml = path.relative_to(workspace).as_posix()
    except ValueError:
        rel_eml = path.as_posix()
    return source_id, rel_eml


@dataclass
class _Prepared:
    source_id: str
    rel_eml: str
    message_id: str
    from_addr: str
    from_display: str
    to_addrs: list[tuple[str, str]]
    cc_addrs: list[tuple[str, str]]
    subject: str
    date: str | None
    latest_text: str
    quoted_text: str
    is_reply: bool
    language: str


def parse_workspace(
    workspace: Path,
    *,
    limit: int | None = None,
    seed: int | None = None,
    write: bool = True,
) -> dict[str, Any]:
    """Parse imported .eml files into parsed_raw.jsonl and identity_sources.json."""
    if not workspace.is_dir():
        raise _DomainError("workspace_missing")
    display_names, own_addresses = _read_setup(workspace)
    files, seed_used = select_eml_files(workspace, limit=limit, seed=seed)
    if not files:
        raise _DomainError("no_emails")

    drop_reasons: dict[str, int] = {reason: 0 for reason in DROP_REASONS}
    prepared_list: list[_Prepared] = []

    for path in files:
        source_id, rel_eml = _source_id_for(workspace, path)
        try:
            raw_bytes = path.read_bytes()
        except OSError:
            drop_reasons["unreadable"] += 1
            continue
        try:
            msg = email.parser.BytesParser(policy=email.policy.default).parsebytes(raw_bytes)
        except Exception:
            drop_reasons["unreadable"] += 1
            continue
        try:
            from_pairs = _parse_addresses(msg, "From")
            from_display, from_addr = from_pairs[0] if from_pairs else ("", "")
            to_addrs = _parse_addresses(msg, "To")
            cc_addrs = _parse_addresses(msg, "Cc")
            subject = fix_mojibake(_header_values(msg, "Subject")[0]) if _header_values(msg, "Subject") else ""
            subject = strip_invisible(subject).strip()
            message_ids = _header_values(msg, "Message-ID")
            message_id = message_ids[0] if message_ids else ""
            date = _parse_date(msg)
            body_text, saw_calendar, saw_bounce = _extract_body(msg)
            if not body_text.strip():
                if saw_bounce:
                    drop_reasons["bounce"] += 1
                elif saw_calendar:
                    drop_reasons["calendar"] += 1
                else:
                    drop_reasons["no_content"] += 1
                continue
            drop = _classify_automatic_drop(
                msg, from_addr, subject, body_text, saw_calendar, saw_bounce
            )
            if drop:
                drop_reasons[drop] += 1
                continue
            latest_text, quoted_text = strip_quoted_history(body_text)
            if not latest_text.strip():
                drop_reasons["no_content"] += 1
                continue
            incoming_text = trim_incoming_text(quoted_text)
            language = detect_language(latest_text)
            is_reply = bool(quoted_text.strip()) or bool(_REPLY_SUBJECT_RE.match(subject))
            prepared_list.append(
                _Prepared(
                    source_id=source_id,
                    rel_eml=rel_eml,
                    message_id=message_id,
                    from_addr=from_addr,
                    from_display=from_display,
                    to_addrs=to_addrs,
                    cc_addrs=cc_addrs,
                    subject=subject,
                    date=date,
                    latest_text=latest_text,
                    quoted_text=quoted_text,
                    is_reply=is_reply,
                    language=language,
                )
            )
        except Exception:
            drop_reasons["unreadable"] += 1
            continue

    recurring = learn_recurring_trailing_lines(p.latest_text for p in prepared_list)

    kept: list[dict[str, Any]] = []
    kept_meta: list[_Candidate] = []
    seen_message_ids: set[str] = set()
    seen_content_keys: set[str] = set()

    for prepared in prepared_list:
        greeting, body, signoff, signature_lines = split_greeting_signoff(
            prepared.latest_text, recurring
        )
        length_words = count_words(body)
        if length_words < MIN_CONTENT_WORDS:
            drop_reasons["too_short"] += 1
            continue
        # Recompute language on cleaned body content.
        language = detect_language(body or prepared.subject)
        if _is_injection_fields(
            prepared.subject, greeting, body, signoff, trim_incoming_text(prepared.quoted_text)
        ):
            drop_reasons["injection_flagged"] += 1
            continue
        message_key = prepared.message_id.strip().strip("<>").lower()
        content_key = hashlib.sha256(
            "|".join(
                [
                    prepared.from_addr.lower(),
                    _normalize_subject_for_thread(prepared.subject),
                    body,
                ]
            ).encode("utf-8")
        ).hexdigest()
        if (message_key and message_key in seen_message_ids) or content_key in seen_content_keys:
            drop_reasons["duplicate"] += 1
            continue
        if message_key:
            seen_message_ids.add(message_key)
        seen_content_keys.add(content_key)

        recipient_source = (
            prepared.to_addrs[0][1]
            if prepared.to_addrs
            else prepared.cc_addrs[0][1]
            if prepared.cc_addrs
            else prepared.from_addr
        )
        recipient_alias = _safe_recipient_alias(recipient_source)
        thread_id = _make_thread_id(prepared.subject, recipient_alias)
        record_id = "em_" + _base32_hash(
            f"{prepared.source_id}|{prepared.rel_eml}|{message_key or content_key}", 10
        )
        incoming_text = trim_incoming_text(prepared.quoted_text)
        candidate = _Candidate(
            path=workspace / prepared.rel_eml,
            rel_eml=prepared.rel_eml,
            source_id=prepared.source_id,
            message_id=message_key,
            from_addr=prepared.from_addr,
            from_display=prepared.from_display,
            to_addrs=prepared.to_addrs,
            cc_addrs=prepared.cc_addrs,
            subject=prepared.subject,
            date=prepared.date,
            language=language,
            greeting=greeting,
            body=body,
            signoff=signoff,
            is_reply=prepared.is_reply,
            incoming_text=incoming_text,
            length_words=length_words,
            recipient_alias=recipient_alias,
            thread_id=thread_id,
            record_id=record_id,
            signature_lines=[line for line in signature_lines if line.strip()],
            all_addresses=list(
                dict.fromkeys(
                    [prepared.from_addr]
                    + [addr for _, addr in prepared.to_addrs]
                    + [addr for _, addr in prepared.cc_addrs]
                )
            ),
        )
        kept_meta.append(candidate)
        kept.append(
            {
                "id": record_id,
                "thread_id": thread_id,
                "date": prepared.date,
                "language": language,
                "to_count": len(prepared.to_addrs),
                "cc_count": len(prepared.cc_addrs),
                "subject": prepared.subject,
                "greeting": greeting,
                "body": body,
                "signoff": signoff,
                "is_reply": prepared.is_reply,
                "incoming_text": incoming_text,
                "length_words": length_words,
                "recipient_alias": recipient_alias,
                "source_id": prepared.source_id,
            }
        )

    drop_reasons = {key: value for key, value in drop_reasons.items() if value}
    injection_flagged = drop_reasons.get("injection_flagged", 0)
    language_counts = {"en": 0, "ar": 0, "mixed": 0}
    for record in kept:
        language_counts[record["language"]] = language_counts.get(record["language"], 0) + 1
    date_values = sorted(
        record["date"][:10]
        for record in kept
        if isinstance(record.get("date"), str)
        and re.match(r"^\d{4}-\d{2}-\d{2}", record["date"])
    )
    date_range = {
        "from": date_values[0] if date_values else None,
        "to": date_values[-1] if date_values else None,
    }
    stats = {
        "schema": 1,
        "selected": len(files),
        "parsed": len(prepared_list),
        "kept": len(kept),
        "seed": seed_used,
        "limit": limit,
        "dropReasons": dict(sorted(drop_reasons.items())),
        "injectionFlagged": injection_flagged,
        "languageCounts": language_counts,
        "dateRange": date_range,
        "paths": {
            "parsedRaw": PARSED_RAW_REL,
            "identitySources": IDENTITY_SOURCES_REL,
            "parseStats": PARSE_STATS_REL,
        },
    }

    identity = _build_identity(
        display_names=display_names,
        own_addresses=own_addresses,
        candidates=kept_meta,
    )
    if write:
        parsed_path = workspace / PARSED_RAW_REL
        parsed_path.parent.mkdir(parents=True, exist_ok=True)
        with parsed_path.open("w", encoding="utf-8", newline="\n") as handle:
            for record in kept:
                handle.write(json.dumps(record, ensure_ascii=False) + "\n")
        stats_path = workspace / PARSE_STATS_REL
        stats_path.parent.mkdir(parents=True, exist_ok=True)
        stats_path.write_text(
            json.dumps(stats, ensure_ascii=False, indent=2, sort_keys=True) + "\n",
            encoding="utf-8",
        )
        identity_path = workspace / IDENTITY_SOURCES_REL
        identity_path.parent.mkdir(parents=True, exist_ok=True)
        identity_path.write_text(
            json.dumps(identity, ensure_ascii=False, indent=2, sort_keys=True) + "\n",
            encoding="utf-8",
        )
    return {
        "status": "ok",
        "records": kept,
        "stats": stats,
        "identity": identity,
        "candidates": kept_meta,
        "files": files,
    }


def _is_injection_fields(*fields: str) -> bool:
    for field in fields:
        if field and injection_scan.is_injection_text(field):
            return True
    return False


def _name_tokens(name: str) -> list[str]:
    tokens = []
    for token in re.split(r"[\s._\-]+", name.strip()):
        token = token.strip(".,;:()[]")
        if len(token) >= 2:
            tokens.append(token)
    return tokens


def _local_part(address: str) -> str:
    if "@" not in address:
        return ""
    return address.split("@", 1)[0].strip().lower()


def _domain_part(address: str) -> str:
    if "@" not in address:
        return ""
    return address.rsplit("@", 1)[1].strip().lower()


def _build_identity(
    *,
    display_names: dict[str, str],
    own_addresses: list[str],
    candidates: list[_Candidate],
) -> dict[str, Any]:
    own_set = {addr.lower() for addr in own_addresses}
    my_names: list[str] = []
    contact_names: list[str] = []
    local_parts: list[str] = []
    signature_lines: list[str] = []
    domains: list[str] = []
    addresses: list[str] = []

    def add_unique(target: list[str], value: str) -> None:
        cleaned = " ".join(str(value or "").split()).strip()
        if cleaned and cleaned not in target:
            target.append(cleaned)

    for value in (display_names.get("latin"), display_names.get("arabic")):
        if value:
            add_unique(my_names, value)
            for token in _name_tokens(value):
                add_unique(my_names, token)
    for address in own_addresses:
        add_unique(addresses, address.lower())
        local = _local_part(address)
        if local:
            add_unique(my_names, local)
            for token in re.split(r"[._\-]+", local):
                if len(token) >= 3:
                    add_unique(my_names, token)
        domain = _domain_part(address)
        if domain:
            add_unique(domains, domain)

    for candidate in candidates:
        for address in candidate.all_addresses:
            add_unique(addresses, address.lower())
            domain = _domain_part(address)
            if domain:
                add_unique(domains, domain)
        if candidate.from_addr:
            if candidate.from_addr in own_set:
                if candidate.from_display:
                    add_unique(my_names, candidate.from_display)
                    for token in _name_tokens(candidate.from_display):
                        add_unique(my_names, token)
            else:
                if candidate.from_display:
                    add_unique(contact_names, candidate.from_display)
                local = _local_part(candidate.from_addr)
                if local:
                    add_unique(local_parts, local)
                    for token in re.split(r"[._\-]+", local):
                        if len(token) >= 3:
                            add_unique(local_parts, token)
        for display, addr in candidate.to_addrs + candidate.cc_addrs:
            if addr in own_set:
                if display:
                    add_unique(my_names, display)
                    for token in _name_tokens(display):
                        add_unique(my_names, token)
            else:
                if display:
                    add_unique(contact_names, display)
                local = _local_part(addr)
                if local:
                    add_unique(local_parts, local)
                    for token in re.split(r"[._\-]+", local):
                        if len(token) >= 3:
                            add_unique(local_parts, token)
        for line in candidate.signature_lines:
            add_unique(signature_lines, line)

    return {
        "schema": 1,
        "my_names": sorted(my_names, key=lambda value: value.casefold()),
        "display_names": sorted(contact_names, key=lambda value: value.casefold()),
        "local_parts": sorted(local_parts, key=lambda value: value.casefold()),
        "signature_lines": sorted(set(signature_lines), key=lambda value: value.casefold()),
        "domains": sorted(domains),
        "addresses": sorted(addresses),
        "own_addresses": sorted(own_set),
    }


def parse_args(argv: list[str] | None) -> dict[str, Any]:
    args = list(sys.argv[1:] if argv is None else argv)
    options: dict[str, Any] = {"workspace": None, "limit": None, "seed": None}
    index = 0
    while index < len(args):
        token = args[index]
        if token in ("--workspace", "--limit", "--seed") and index + 1 < len(args):
            value = args[index + 1]
            if token == "--workspace":
                options["workspace"] = value
            elif token == "--limit":
                options["limit"] = int(value)
            else:
                options["seed"] = int(value)
            index += 2
            continue
        if token.startswith("--workspace="):
            options["workspace"] = token.split("=", 1)[1]
            index += 1
            continue
        if token.startswith("--limit="):
            options["limit"] = int(token.split("=", 1)[1])
            index += 1
            continue
        if token.startswith("--seed="):
            options["seed"] = int(token.split("=", 1)[1])
            index += 1
            continue
        raise ValueError("unknown argument")
    if not options["workspace"]:
        raise ValueError("workspace required")
    return options


def _print_error(code: str) -> int:
    safe_print(json.dumps({"status": "error", "code": code}, sort_keys=True))
    return 1


def main(argv: list[str] | None) -> int:
    options = parse_args(argv)
    workspace = Path(options["workspace"])
    try:
        outcome = parse_workspace(
            workspace, limit=options["limit"], seed=options["seed"]
        )
    except _DomainError as error:
        return _print_error(error.code)
    stats = outcome["stats"]
    safe_print(
        json.dumps(
            {
                "status": "ok",
                "selected": stats["selected"],
                "kept": stats["kept"],
                "dropReasons": stats["dropReasons"],
                "injectionFlagged": stats["injectionFlagged"],
                "languageCounts": stats["languageCounts"],
                "dateRange": stats["dateRange"],
                "seed": stats["seed"],
                "paths": stats["paths"],
            },
            ensure_ascii=False,
            sort_keys=True,
        )
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(run_safely(main))

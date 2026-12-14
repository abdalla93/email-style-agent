"""Shared safe output and error-wrapper helper for pipeline scripts.

Ground Rule 3: every script prints only counts, ids, file paths, aggregate
numbers, or already-redacted text. Never print raw email content, names,
addresses, amounts, or dates from private data.

Entry points must be wrapped with :func:`run_safely`::

    from safe_print import run_safely

    def main(argv):
        ...
        return 0

    if __name__ == "__main__":
        raise SystemExit(run_safely(main))

When a wrapped entry point fails, the helper prints only the error class, the
source file, and the line number (for example ``ValueError at parse.py:42``)
to stderr. It never prints the exception message, exception arguments, or
chained-exception text, so private data cannot leak through an error.
"""

from __future__ import annotations

import os
import sys
from typing import Callable, Sequence, TextIO

SAFE_FAILURE_PATTERN = r"^[A-Za-z_][A-Za-z0-9_]* at [^:\r\n]+:\d+$"


def _escape_control_characters(text: str) -> str:
    """Escape terminal control characters while keeping newlines and tabs."""
    pieces: list[str] = []
    for char in text:
        code = ord(char)
        if char in "\n\t" or (code >= 32 and code != 127):
            pieces.append(char)
        elif code < 0x100:
            pieces.append(f"\\x{code:02x}")
        else:
            pieces.append(f"\\u{code:04x}")
    return "".join(pieces)


def safe_print(
    *parts: object,
    sep: str = " ",
    end: str = "\n",
    file: TextIO | None = None,
    flush: bool = False,
) -> None:
    """Print one line of already-safe output.

    Callers are responsible for passing only safe content (counts, ids, file
    paths, or redacted text). Control characters are escaped and encoding
    failures are replaced so printing never raises or corrupts the record.
    """
    stream = sys.stdout if file is None else file
    text = sep.join(str(part) for part in parts)
    data = _escape_control_characters(text) + end
    try:
        stream.write(data)
    except UnicodeEncodeError:
        encoding = getattr(stream, "encoding", None) or "utf-8"
        safe = data.encode(encoding, errors="replace").decode(encoding, errors="replace")
        stream.write(safe)
    if flush:
        stream.flush()


def format_failure(error: BaseException) -> str:
    """Return only ``<ErrorClass> at <file>:<line>`` for a failure.

    The message text is deliberately never read. The file is the basename of
    the deepest traceback frame that came from a real source file.
    """
    file_name = "<unknown>"
    line_number = 0
    traceback = error.__traceback__
    while traceback is not None:
        code = traceback.tb_frame.f_code
        filename = code.co_filename or ""
        if filename and not filename.startswith("<"):
            file_name = os.path.basename(filename)
            line_number = traceback.tb_lineno
        traceback = traceback.tb_next
    return f"{type(error).__name__} at {file_name}:{line_number}"


def run_safely(
    main: Callable[[Sequence[str] | None], int | None],
    argv: Sequence[str] | None = None,
) -> int:
    """Run a script entry point; failures print only class, file and line.

    ``main`` receives ``argv`` (or ``None``) and returns an exit code or
    ``None`` for success. All failures -- including non-integer ``SystemExit``
    values that could carry a message -- are converted to a safe one-line
    report on stderr and a non-zero exit code.
    """
    try:
        result = main(argv)
        if result is None:
            return 0
        if isinstance(result, bool):
            return int(result)
        if isinstance(result, int):
            return result
        raise TypeError("entry point returned a non-integer exit code")
    except SystemExit as error:
        code = error.code
        if code is None:
            return 0
        if isinstance(code, int) and not isinstance(code, bool):
            return code
        safe_print(format_failure(error), file=sys.stderr)
        return 1
    except BaseException as error:  # noqa: BLE001 - every failure must be wrapped
        safe_print(format_failure(error), file=sys.stderr)
        return 1

#!/usr/bin/env node
// Narrow mechanical checks for repo guardrails:
// - Main-screen UI copy uses GLOSSARY `_UI label_` wording: no retired Stage/zone
//   headline jargon, old Review-step/Checkpoint labels, or old learning labels.
//   Advanced screens (PromptEditor, Diagnostics) may keep canonical/zone terms.
// - Mail-route "provider" misuse in user-facing .tsx copy, Rust string literals,
//   and product/developer docs (Provider remains the model service).
// - Raw `<input type="password">` components outside MaskedSecretInput.tsx
//   (use MaskedSecretInput so secrets never serialize into DOM attributes).
// Tests are excluded from the .tsx scans; legacy wire/storage identifiers are allowed.
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const srcDir = path.join(repoRoot, "app", "src");
const rustSrcDir = path.join(repoRoot, "app", "src-tauri", "src");

// Advanced screens may keep canonical/zone terminology; main screens use UI labels.
const advancedCopyFiles = new Set(["PromptEditor.tsx", "Diagnostics.tsx"]);

const mainScreenCopyPatterns = [
  {
    name: "main-screen copy must not use Stage labels (use plain section names)",
    re: /\bStage\s+\d+\b/,
  },
  {
    name: "main-screen copy must use plain privacy sentences, not zone headlines",
    re: /\b(?:Safe Zone|Private Zone)\b/,
  },
  {
    name: "main-screen copy must say Review step, not Checkpoint",
    re: /\bCheckpoint\s*[12]?\b/,
  },
  {
    name: "main-screen copy must use the approved UI labels",
    re: /\b(?:Answer Bank|Answer bank|Style Profile|Voice Check|Fact Check|Draft Request|Sensitivity Class|Pilot redaction|Hybrid index|Mail sources)\b/,
  },
  {
    name: "main-screen copy must say What I've learned / learned preference, not Lesson(s)",
    re: /\bLessons?\b/,
  },
  {
    name: "main-screen copy must use learned-preference wording, not lesson rules",
    re: /\blesson rules?\b|\b(?:active|lesson)\s+rules?\b/i,
  },
  {
    name: "main-screen copy must use Chosen option, not Pick/Edit/Final headings",
    re: /\bPick, Edit, and Final\b/,
  },
];

const mailRoutePatterns = [
  {
    name: "use Source Type / mail service, not 'mail provider'",
    re: /\bmail[- ]provider\b/i,
  },
  {
    name: "use Source Type / mail service, not 'email provider'",
    re: /\bemail[- ]provider\b/i,
  },
  {
    name: "use Source Type, not 'provider type'",
    re: /\bprovider[- ]type\b/i,
  },
  {
    name: "use Source Type details, not provider preset/settings/server/mailbox",
    re: /\bprovider(?:['’]s|s)?\s+(?:preset|presets|settings|server|servers|mailbox|mailboxes)\b/i,
  },
  {
    name: "use Source Type, not 'per-provider'",
    re: /\bper[- ]provider\b/i,
  },
  {
    name: "use Source Type, not 'source provider'",
    re: /\bsource[- ]provider\b/i,
  },
];

const docFiles = [
  "README.md",
  "PLAN.md",
  "app/portable/README.md",
  "app/README.md",
  "pipeline/README.md",
  "docs/DEVELOPMENT.md",
];

function walk(dir, extension, out = []) {
  if (!fs.existsSync(dir)) return out;
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      if (entry.name === "node_modules" || entry.name === "test" || entry.name === "target") continue;
      walk(full, extension, out);
    } else if (entry.name.endsWith(extension) && !/\.test\.[^.]+$/.test(entry.name)) {
      out.push(full);
    }
  }
  return out;
}

function lineAt(text, index) {
  let line = 1;
  for (let i = 0; i < index && i < text.length; i += 1) {
    if (text[i] === "\n") line += 1;
  }
  return line;
}

/** Find `<input>` JSX tags whose type is a literal/expression "password". */
function findPasswordInputs(source) {
  const hits = [];
  const lower = source.toLowerCase();
  let i = 0;
  while ((i = lower.indexOf("<input", i)) !== -1) {
    const next = source[i + 6];
    if (next && /[A-Za-z0-9_-]/.test(next)) {
      i += 6;
      continue;
    }
    let depth = 0;
    let quote = null;
    let j = i + 6;
    for (; j < source.length; j += 1) {
      const ch = source[j];
      if (quote) {
        if (ch === "\\") {
          j += 1;
        } else if (ch === quote) {
          quote = null;
        }
        continue;
      }
      if (ch === '"' || ch === "'" || ch === "`") {
        quote = ch;
        continue;
      }
      if (ch === "{") {
        depth += 1;
        continue;
      }
      if (ch === "}") {
        if (depth > 0) depth -= 1;
        continue;
      }
      if (ch === ">" && depth === 0) break;
    }
    const tag = source.slice(i, j + 1);
    if (
      /(?:^|\s)type\s*=\s*(?:"password"|'password'|\{\s*["']password["']\s*\})/i.test(tag)
    ) {
      hits.push({ index: i, tag });
    }
    i = j + 1;
  }
  return hits;
}

/** Extract string literals (normal and raw) from Rust source, skipping comments. */
function rustStringLiterals(source) {
  const literals = [];
  let i = 0;
  let line = 1;
  while (i < source.length) {
    const ch = source[i];
    if (ch === "/" && source[i + 1] === "/") {
      while (i < source.length && source[i] !== "\n") i += 1;
      continue;
    }
    if (ch === "/" && source[i + 1] === "*") {
      let depth = 1;
      i += 2;
      while (i < source.length && depth > 0) {
        if (source[i] === "/" && source[i + 1] === "*") {
          depth += 1;
          i += 2;
        } else if (source[i] === "*" && source[i + 1] === "/") {
          depth -= 1;
          i += 2;
        } else {
          if (source[i] === "\n") line += 1;
          i += 1;
        }
      }
      continue;
    }
    if (ch === "'") {
      let j = i + 1;
      if (source[j] === "\\") j += 2;
      else j += 1;
      if (source[j] === "'") {
        i = j + 1;
        continue;
      }
    }
    const rawStarts =
      ch === "r" ||
      ((ch === "b" || ch === "c") && source[i + 1] === "r" && !/[A-Za-z0-9_]/.test(source[i - 1] ?? ""));
    if (rawStarts && !/[A-Za-z0-9_]/.test(source[i - 1] ?? "")) {
      let rIndex = ch === "r" ? i : i + 1;
      let k = rIndex + 1;
      let hashes = "";
      while (source[k] === "#") {
        hashes += "#";
        k += 1;
      }
      if (source[k] === '"') {
        const startLine = line;
        const contentStart = k + 1;
        const closing = `"${hashes}`;
        const end = source.indexOf(closing, contentStart);
        if (end === -1) break;
        const value = source.slice(contentStart, end);
        for (const c of value) if (c === "\n") line += 1;
        literals.push({ value, line: startLine });
        i = end + closing.length;
        continue;
      }
    }
    if (ch === '"') {
      const startLine = line;
      let value = "";
      let j = i + 1;
      while (j < source.length) {
        const c = source[j];
        if (c === "\\" && j + 1 < source.length) {
          const escaped = source[j + 1];
          if (escaped === "\n") line += 1;
          value += escaped;
          j += 2;
          continue;
        }
        if (c === '"') break;
        if (c === "\n") line += 1;
        value += c;
        j += 1;
      }
      literals.push({ value, line: startLine });
      i = j + 1;
      continue;
    }
    if (ch === "\n") line += 1;
    i += 1;
  }
  return literals;
}

let violations = 0;
function report(file, line, message) {
  violations += 1;
  const rel = path.relative(repoRoot, file).replace(/\\/g, "/");
  console.log(`ERROR ${rel}:${line}: ${message}`);
}

if (!fs.existsSync(srcDir)) {
  console.log("lint-vocabulary: app/src not found; nothing to scan");
  process.exit(0);
}

let componentFiles = 0;
for (const file of walk(srcDir, ".tsx")) {
  componentFiles += 1;
  const text = fs.readFileSync(file, "utf8");
  const lines = text.split(/\r?\n/);
  const mainScreenPatterns = advancedCopyFiles.has(path.basename(file))
    ? []
    : mainScreenCopyPatterns;
  lines.forEach((line, idx) => {
    const trimmed = line.trim();
    const isComment =
      trimmed.startsWith("//") ||
      trimmed.startsWith("*") ||
      trimmed.startsWith("/*") ||
      trimmed.startsWith("{/*");
    if (!isComment) {
      for (const p of mainScreenPatterns) {
        if (p.re.test(line)) report(file, idx + 1, `${p.name} -> ${trimmed.slice(0, 120)}`);
      }
    }
    for (const p of mailRoutePatterns) {
      if (p.re.test(line)) report(file, idx + 1, `${p.name} -> ${trimmed.slice(0, 120)}`);
    }
  });
  if (path.basename(file) !== "MaskedSecretInput.tsx") {
    for (const hit of findPasswordInputs(text)) {
      report(
        file,
        lineAt(text, hit.index),
        `raw <input type="password"> must render through MaskedSecretInput -> ${hit.tag.replace(/\s+/g, " ").slice(0, 120)}`,
      );
    }
  }
}

let rustFiles = 0;
for (const file of walk(rustSrcDir, ".rs")) {
  rustFiles += 1;
  const text = fs.readFileSync(file, "utf8");
  for (const literal of rustStringLiterals(text)) {
    for (const p of mailRoutePatterns) {
      if (p.re.test(literal.value)) {
        report(file, literal.line, `${p.name} -> ${literal.value.replace(/\s+/g, " ").slice(0, 120)}`);
      }
    }
  }
}

let docsScanned = 0;
for (const rel of docFiles) {
  const file = path.join(repoRoot, ...rel.split("/"));
  if (!fs.existsSync(file)) continue;
  docsScanned += 1;
  const lines = fs.readFileSync(file, "utf8").split(/\r?\n/);
  lines.forEach((line, idx) => {
    for (const p of mailRoutePatterns) {
      if (p.re.test(line)) report(file, idx + 1, `${p.name} -> ${line.trim().slice(0, 120)}`);
    }
  });
}

if (violations > 0) {
  console.log(`lint-vocabulary: FAILED (${violations} violation(s))`);
  process.exit(1);
}
console.log(
  `lint-vocabulary: OK (${componentFiles} component file(s), ${rustFiles} Rust source file(s), ${docsScanned} doc(s) scanned)`,
);

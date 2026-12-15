#!/usr/bin/env node
// Narrow mechanical check for the GLOSSARY _Avoid_ drift caught in code review:
// - Checkpoint copy must not call the checkpoint an "approval"/"gate".
// - Lesson copy must not call a lesson a "rule" in visible UI text.
// Only user-facing .tsx components are scanned (tests excluded); legacy wire/storage names are allowed.
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const srcDir = path.join(repoRoot, "app", "src");

const bannedPatterns = [
  { name: "Checkpoint copy must say Checkpoint, not approval", re: /\bready for approval\b/i },
  { name: "Checkpoint copy must say Checkpoint, not approval", re: /\bcheckpoint 1 approval\b/i },
  { name: "Checkpoint copy must say Checkpoint, not approval", re: /\bapprove and run full pipeline\b/i },
  { name: "Checkpoint copy must say Checkpoint, not gate", re: /\bapproval gate\b/i },
  { name: "Lesson copy must say Lesson, not rule", re: /\blesson rules?\b/i },
  { name: "Lesson copy must say Lesson, not rule", re: /\brules?\s+(view|tab|panel|list)\b/i },
  { name: "Lesson copy must say Lesson, not rule", re: />\s*[^<>{}]*\b(?:active|lesson)\s+rules?\b[^<>{}]*</i },
];

function walk(dir, out = []) {
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      if (entry.name === "node_modules" || entry.name === "test") continue;
      walk(full, out);
    } else if (entry.name.endsWith(".tsx") && !entry.name.endsWith(".test.tsx")) {
      out.push(full);
    }
  }
  return out;
}

if (!fs.existsSync(srcDir)) {
  console.log("lint-vocabulary: app/src not found; nothing to scan");
  process.exit(0);
}

let violations = 0;
const files = walk(srcDir);
for (const file of files) {
  const lines = fs.readFileSync(file, "utf8").split(/\r?\n/);
  lines.forEach((line, idx) => {
    for (const p of bannedPatterns) {
      if (p.re.test(line)) {
        violations += 1;
        console.log(`ERROR ${path.relative(repoRoot, file)}:${idx + 1}: ${p.name} -> ${line.trim().slice(0, 120)}`);
      }
    }
  });
}

if (violations > 0) {
  console.log(`lint-vocabulary: FAILED (${violations} violation(s))`);
  process.exit(1);
}
console.log(`lint-vocabulary: OK (${files.length} component file(s) scanned)`);

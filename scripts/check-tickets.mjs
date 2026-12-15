#!/usr/bin/env node
// Validates local-markdown tickets under .scratch/<feature>/issues/.
// Checks: sequential NN-slug.md numbering from 01, valid **Status:**, **Blocked by:** references,
// and **Decision refs:** citing design-review Q-numbers or ADR numbers.
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const scratchDir = path.join(repoRoot, ".scratch");
const args = process.argv.slice(2);
const fi = args.indexOf("--feature");
const featureFilter = fi !== -1 ? args[fi + 1] : null;

const allowedStatuses = new Set([
  "needs-triage",
  "needs-info",
  "ready-for-agent",
  "ready-for-human",
  "wontfix",
  "done",
]);

let errors = 0;
const fail = (msg) => {
  errors += 1;
  console.log(`ERROR ${msg}`);
};

const features = fs.existsSync(scratchDir)
  ? fs
      .readdirSync(scratchDir, { withFileTypes: true })
      .filter((d) => d.isDirectory())
      .map((d) => d.name)
      .filter((name) => !featureFilter || name === featureFilter)
      .sort()
  : [];

let checked = 0;
for (const feature of features) {
  const issuesDir = path.join(scratchDir, feature, "issues");
  if (!fs.existsSync(issuesDir)) continue;
  checked += 1;

  const files = fs.readdirSync(issuesDir).filter((f) => f.endsWith(".md")).sort();
  const seen = new Map();
  for (const file of files) {
    const m = /^(\d{2})-[a-z0-9-]+\.md$/.exec(file);
    if (!m) {
      fail(`${feature}/${file}: filename must be NN-slug.md`);
      continue;
    }
    const n = Number(m[1]);
    if (seen.has(n)) fail(`${feature}: duplicate ticket number ${m[1]}`);
    seen.set(n, file);
  }

  const numbers = [...seen.keys()].sort((a, b) => a - b);
  for (let i = 0; i < numbers.length; i += 1) {
    const expected = i + 1;
    if (numbers[i] !== expected) {
      fail(`${feature}: numbering must be contiguous from 01 (expected ${String(expected).padStart(2, "0")}, got ${String(numbers[i]).padStart(2, "0")})`);
      break;
    }
  }

  const statuses = {};
  for (const n of numbers) {
    const file = seen.get(n);
    const label = `${feature}/${file}`;
    const text = fs.readFileSync(path.join(issuesDir, file), "utf8");

    const status = /\*\*Status:\*\*\s*(\S+)/.exec(text)?.[1];
    if (!status) fail(`${label}: missing **Status:** line`);
    else {
      statuses[status] = (statuses[status] || 0) + 1;
      if (!allowedStatuses.has(status)) fail(`${label}: unknown status "${status}"`);
    }

    const blocked = /\*\*Blocked by:\*\*\s*(.+)/.exec(text)?.[1];
    if (!blocked) fail(`${label}: missing **Blocked by:** line`);
    else if (!/^\s*none\b/i.test(blocked.trim())) {
      const refs = blocked.match(/\b\d{2}\b/g) || [];
      if (refs.length === 0) fail(`${label}: Blocked by must name ticket numbers or "None"`);
      for (const ref of refs) {
        const r = Number(ref);
        if (r === n) fail(`${label}: ticket is blocked by itself`);
        else if (!seen.has(r)) fail(`${label}: Blocked by references missing ticket ${ref}`);
      }
    }

    const decisionRefs = /\*\*Decision refs:\*\*\s*(.+)/.exec(text)?.[1];
    if (!decisionRefs) fail(`${label}: missing **Decision refs:** line`);
    else if (!/\bQ\d+\b|ADR\s*\d{4}|Stack\b/i.test(decisionRefs)) {
      fail(`${label}: Decision refs must cite Q-numbers or ADR numbers`);
    }
  }

  const summary = Object.entries(statuses)
    .map(([k, v]) => `${k}=${v}`)
    .join(", ");
  console.log(`check-tickets: ${feature}: ${numbers.length} ticket(s)${summary ? ` [${summary}]` : ""}`);
}

if (featureFilter && checked === 0) fail(`no feature "${featureFilter}" with an issues/ directory under .scratch`);
if (checked === 0) console.log("check-tickets: no features with issues/ under .scratch");

if (errors > 0) {
  console.log(`check-tickets: FAILED (${errors} error(s))`);
  process.exit(1);
}
console.log("check-tickets: OK");

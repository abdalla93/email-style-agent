#!/usr/bin/env node
// Print a compact summary of a scripts/check.ps1 log without the pipeline
// per-test lines or the large PIPELINE_RESULT JSON payload.
import fs from "node:fs";

const logPath = process.argv[2];
if (!logPath) {
  console.error("usage: node scripts/summarize-check-log.mjs <check-log-path>");
  process.exit(2);
}

let text;
try {
  text = fs.readFileSync(logPath, "utf8");
} catch (error) {
  console.error(`summarize-check-log: cannot read ${logPath}: ${error.message}`);
  process.exit(1);
}

const steps = [];
const notes = [];
const failures = [];
let pipeline = null;
let rustRuns = 0;
let rustPassed = 0;
let rustFailed = 0;
let rustIgnored = 0;
let vitestFiles = null;
let vitestTests = null;

for (const rawLine of text.split(/\r?\n/)) {
  const line = rawLine.trim();
  if (!line) continue;

  if (
    /^==> (?:\[(?:PASS|FAIL)\]|Bootstrapping)/.test(line) ||
    /^CHECK_(?:OK|FAILED)/.test(line)
  ) {
    steps.push(line);
  }
  if (line.startsWith("PIPELINE_RESULT ")) {
    try {
      const result = JSON.parse(line.slice("PIPELINE_RESULT ".length));
      pipeline = {
        passed: result.passed,
        failed: result.failed,
        skipped: result.skipped,
      };
    } catch {
      failures.push(line.slice(0, 160));
    }
  }
  const rust = /^test result: (ok|FAILED)\. (\d+) passed; (\d+) failed; (\d+) ignored;/.exec(line);
  if (rust) {
    rustRuns += 1;
    rustPassed += Number(rust[2]);
    rustFailed += Number(rust[3]);
    rustIgnored += Number(rust[4]);
  }
  if (/^Test Files\s+/.test(line)) vitestFiles = line.replace(/\s+/g, " ");
  if (/^Tests\s+/.test(line)) vitestTests = line.replace(/\s+/g, " ");
  if (/^(?:release-contract|lint-vocabulary|check-tickets):/.test(line)) notes.push(line);
  if (/^(?:FAIL\b|ERROR\b|PORTABLE_VERIFY_FAILED|FATAL\b)/.test(line) && failures.length < 40) {
    failures.push(line.slice(0, 200));
  }
}

if (steps.length === 0 && !pipeline && rustRuns === 0 && !vitestTests) {
  console.error(`summarize-check-log: no recognized check output in ${logPath}`);
  process.exit(1);
}

const lines = [];
lines.push(...steps);
if (pipeline) {
  lines.push(
    `pipeline tests: ${pipeline.passed} passed, ${pipeline.failed} failed, ${pipeline.skipped} skipped`,
  );
}
if (rustRuns > 0) {
  lines.push(
    `rust tests: ${rustRuns} test run(s), ${rustPassed} passed, ${rustFailed} failed, ${rustIgnored} ignored`,
  );
}
if (vitestFiles) lines.push(`frontend files: ${vitestFiles}`);
if (vitestTests) lines.push(`frontend tests: ${vitestTests}`);
lines.push(...notes);
if (failures.length > 0) {
  lines.push("failures:");
  lines.push(...failures.map((failure) => `  ${failure}`));
}
console.log(lines.join("\n"));

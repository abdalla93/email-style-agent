#!/usr/bin/env node
// Offline repository contract check for the portable release, product docs,
// licensing/notices, and repository hygiene. Uses Node built-ins only: no
// network calls, no GitHub API, and no third-party dependencies.
import fs from "node:fs";
import path from "node:path";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");

const WORKFLOW_PATH = ".github/workflows/release.yml";
const README_PATH = "README.md";
const DEV_GUIDE_PATH = "docs/DEVELOPMENT.md";
const PORTABLE_GUIDE_PATH = "app/portable/README.md";
const LICENSE_PATH = "LICENSE";
const NOTICES_PATH = "THIRD_PARTY_NOTICES.md";
const LGPL_PATH = "LICENSES/LGPL-3.0-or-later.txt";
const GITIGNORE_PATH = ".gitignore";

const EXPECTED_ASSET = "email-style-agent-portable-win-x64.zip";
const STABLE_DOWNLOAD_URL = `https://github.com/abdalla93/email-style-agent/releases/latest/download/${EXPECTED_ASSET}`;
const EXPECTED_RELEASE_TITLE = "Email Style Agent — Windows portable (latest)";
const EXPECTED_COPYRIGHT = "Copyright (c) 2026 Abdallah Hesham";
const LIBPFF_SOURCE_URL = "https://github.com/libyal/libpff";

const REQUIRED_GITIGNORE_PATTERNS = [
  { pattern: "/portable/", sample: "portable/file.txt" },
  { pattern: "pipeline/vendor/", sample: "pipeline/vendor/README.txt" },
  { pattern: "model-cache/", sample: "model-cache/model.bin" },
  { pattern: "node_modules/", sample: "node_modules/pkg/index.js" },
  { pattern: "dist/", sample: "dist/bundle.js" },
  { pattern: "target/", sample: "target/debug/app" },
  { pattern: "*.exe", sample: "some-dir/app.exe" },
  { pattern: "*.zip", sample: "some-dir/release.zip" },
  { pattern: "*.onnx", sample: "some-dir/model.onnx" },
  { pattern: "*.safetensors", sample: "some-dir/model.safetensors" },
];

const cache = new Map();
let passed = 0;
let failed = 0;

function assert(condition, message) {
  if (!condition) throw new Error(message);
}

function normalizeText(text) {
  return text.replace(/^\uFEFF/, "").replace(/\r\n?/g, "\n");
}

function fullPath(relPath) {
  return path.join(repoRoot, ...relPath.split("/"));
}

function readRequired(relPath) {
  if (cache.has(relPath)) return cache.get(relPath);
  const full = fullPath(relPath);
  let stat;
  try {
    stat = fs.statSync(full);
  } catch {
    throw new Error(`${relPath} does not exist`);
  }
  if (!stat.isFile()) throw new Error(`${relPath} is not a regular file`);
  const text = normalizeText(fs.readFileSync(full, "utf8"));
  cache.set(relPath, text);
  return text;
}

function escapeRegExp(value) {
  return value.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

function indentOf(line) {
  return /^[ \t]*/.exec(line)[0].length;
}

function stripInlineComment(value) {
  return value.replace(/\s+#.*$/, "").trim();
}

function topLevelBlock(text, key) {
  const lines = text.split("\n");
  const keyRe = new RegExp(`^${escapeRegExp(key)}:\\s*(.*)$`);
  const start = lines.findIndex((line) => keyRe.test(line));
  if (start === -1) return null;
  const inline = stripInlineComment(keyRe.exec(lines[start])[1]);
  const body = [];
  for (let i = start + 1; i < lines.length; i += 1) {
    const line = lines[i];
    if (line.trim() === "" || line.trimStart().startsWith("#")) {
      body.push(line);
      continue;
    }
    if (!/^\s/.test(line)) break;
    body.push(line);
  }
  return { inline, lines: body };
}

function parseIndentedEntries(lines) {
  const meaningful = lines.filter((line) => line.trim() !== "" && !line.trimStart().startsWith("#"));
  const entries = new Map();
  if (meaningful.length === 0) return entries;
  const minIndent = Math.min(...meaningful.map(indentOf));
  for (const line of meaningful) {
    if (indentOf(line) !== minIndent) continue;
    const match = /^\s*([A-Za-z0-9_-]+):(?:\s*(.*))?$/.exec(line);
    if (!match) continue;
    const value = stripInlineComment(match[2] ?? "").replace(/^["']|["']$/g, "");
    entries.set(match[1], value);
  }
  return entries;
}

function collectChildLines(parentLines, key) {
  const keyRe = new RegExp(`^(\\s*)${escapeRegExp(key)}:\\s*(.*)$`);
  for (let i = 0; i < parentLines.length; i += 1) {
    const match = keyRe.exec(parentLines[i]);
    if (!match) continue;
    const baseIndent = match[1].length;
    const inline = stripInlineComment(match[2]);
    const children = [];
    for (let j = i + 1; j < parentLines.length; j += 1) {
      const line = parentLines[j];
      if (line.trim() === "" || line.trimStart().startsWith("#")) {
        children.push(line);
        continue;
      }
      if (indentOf(line) <= baseIndent) break;
      children.push(line);
    }
    return { inline, lines: children };
  }
  return null;
}

function workflowTriggers(workflow) {
  const block = topLevelBlock(workflow, "on");
  assert(block, `${WORKFLOW_PATH}: missing top-level "on:" trigger block`);
  const events = new Set();
  if (block.inline && !block.inline.startsWith("#")) {
    const bracket = /^\[([^\]]*)\]$/.exec(block.inline);
    if (bracket) {
      for (const item of bracket[1].split(",")) {
        const event = item.trim().replace(/^["']|["']$/g, "");
        if (event) events.add(event);
      }
    } else if (!block.inline.startsWith("{")) {
      const event = block.inline.replace(/^["']|["']$/g, "");
      if (event) events.add(event);
    }
  }
  for (const key of parseIndentedEntries(block.lines).keys()) events.add(key);
  return { block, events };
}

function parsePushBranches(triggerBlock) {
  const push = collectChildLines(triggerBlock.lines, "push");
  if (!push) return [];
  const branches = collectChildLines(push.lines, "branches");
  if (!branches) return [];
  if (branches.inline) {
    const cleaned = branches.inline.replace(/^\[|\]$/g, "");
    return cleaned
      .split(",")
      .map((item) => item.trim().replace(/^["']|["']$/g, ""))
      .filter(Boolean);
  }
  return branches.lines
    .map((line) => /^\s*-\s*["']?([^"'\s#]+)["']?\s*(?:#.*)?$/.exec(line)?.[1])
    .filter(Boolean);
}

function parseMarkdownLinks(markdown) {
  const links = [];
  const re = /(!?)\[([^\]]*)\]\(([^)\n]+)\)/g;
  let match;
  while ((match = re.exec(markdown)) !== null) {
    let rawTarget = match[3].trim();
    if (rawTarget.startsWith("<")) {
      const end = rawTarget.indexOf(">");
      if (end !== -1) rawTarget = rawTarget.slice(1, end);
    } else {
      rawTarget = rawTarget.split(/\s+/)[0];
    }
    let decodedTarget = rawTarget;
    try {
      decodedTarget = decodeURIComponent(rawTarget);
    } catch {
      // Keep the literal target if percent-decoding fails.
    }
    const external = /^[a-z][a-z0-9+.-]*:/i.test(decodedTarget) || decodedTarget.startsWith("//");
    let localTarget = decodedTarget;
    const cut = localTarget.search(/[?#]/);
    if (cut !== -1) localTarget = localTarget.slice(0, cut);
    links.push({
      isImage: match[1] === "!",
      target: decodedTarget,
      localTarget,
      isLocal: !external && !decodedTarget.startsWith("#") && localTarget !== "",
    });
  }
  return links;
}

function isInside(parent, child) {
  const rel = path.relative(parent, child);
  return rel === "" || (!rel.startsWith("..") && !path.isAbsolute(rel));
}

function samePath(a, b) {
  const left = path.resolve(a);
  const right = path.resolve(b);
  return process.platform === "win32" ? left.toLowerCase() === right.toLowerCase() : left === right;
}

function gitOutput(args) {
  const result = spawnSync("git", args, { cwd: repoRoot, encoding: "utf8" });
  if (result.error) throw new Error(`git ${args.join(" ")} failed: ${result.error.message}`);
  if (result.status !== 0) {
    throw new Error(`git ${args.join(" ")} failed (exit ${result.status}): ${(result.stderr || "").trim()}`);
  }
  return result.stdout;
}

function isGitIgnored(samplePath) {
  const result = spawnSync("git", ["check-ignore", "--no-index", "-q", "--", samplePath], {
    cwd: repoRoot,
    encoding: "utf8",
  });
  if (result.error) throw new Error(`git check-ignore failed: ${result.error.message}`);
  if (result.status === 0) return true;
  if (result.status === 1) return false;
  throw new Error(`git check-ignore failed (exit ${result.status}): ${(result.stderr || "").trim()}`);
}

const checks = [];
function check(name, fn) {
  checks.push({ name, fn });
}

// --- Workflow contract -------------------------------------------------------
check("workflow: declares push and workflow_dispatch triggers", () => {
  const workflow = readRequired(WORKFLOW_PATH);
  const { events } = workflowTriggers(workflow);
  assert(events.has("push"), `${WORKFLOW_PATH}: missing push trigger`);
  assert(events.has("workflow_dispatch"), `${WORKFLOW_PATH}: missing workflow_dispatch trigger`);
});

check("workflow: no pull_request trigger and no extra triggers", () => {
  const workflow = readRequired(WORKFLOW_PATH);
  const { block, events } = workflowTriggers(workflow);
  const extras = [...events].filter((event) => event !== "push" && event !== "workflow_dispatch");
  assert(
    extras.length === 0,
    `${WORKFLOW_PATH}: unexpected workflow trigger(s): ${extras.join(", ") || "(none parsed)"}`,
  );
  assert(
    !/\bpull_request(?:_target)?\b/.test(block.lines.join("\n")) && !/\bpull_request(?:_target)?\b/.test(block.inline),
    `${WORKFLOW_PATH}: pull_request triggers are not allowed`,
  );
});

check("workflow: push trigger targets main only", () => {
  const workflow = readRequired(WORKFLOW_PATH);
  const { block } = workflowTriggers(workflow);
  const branches = parsePushBranches(block);
  assert(branches.includes("main"), `${WORKFLOW_PATH}: push trigger must include branch main`);
  const extras = branches.filter((branch) => branch !== "main");
  assert(extras.length === 0, `${WORKFLOW_PATH}: push trigger must target main only (found: ${extras.join(", ")})`);
});

check("workflow: permissions are contents: write only", () => {
  const workflow = readRequired(WORKFLOW_PATH);
  const block = topLevelBlock(workflow, "permissions");
  assert(block, `${WORKFLOW_PATH}: missing top-level permissions block`);
  assert(
    block.inline === "",
    `${WORKFLOW_PATH}: permissions must be a mapping with contents: write (found inline "${block.inline}")`,
  );
  const entries = parseIndentedEntries(block.lines);
  const rendered = [...entries.entries()].map(([key, value]) => `${key}: ${value}`);
  assert(
    entries.size === 1 && entries.get("contents") === "write",
    `${WORKFLOW_PATH}: permissions must be exactly contents: write (found: ${rendered.join(", ") || "none"})`,
  );
});

check("workflow: concurrency serializes runs with cancel-in-progress: false", () => {
  const workflow = readRequired(WORKFLOW_PATH);
  const block = topLevelBlock(workflow, "concurrency");
  assert(block, `${WORKFLOW_PATH}: missing top-level concurrency block`);
  const entries = parseIndentedEntries(block.lines);
  assert(
    entries.has("group") && entries.get("group").trim() !== "",
    `${WORKFLOW_PATH}: concurrency must define a non-empty group`,
  );
  const cancel = entries.get("cancel-in-progress");
  assert(
    typeof cancel === "string" && cancel.toLowerCase() === "false",
    `${WORKFLOW_PATH}: concurrency cancel-in-progress must be false (found: ${cancel ?? "missing"})`,
  );
});

check("workflow: rolls non-prerelease release tag latest", () => {
  const workflow = readRequired(WORKFLOW_PATH);
  assert(/\$tag\s*=\s*["']latest["']/.test(workflow), `${WORKFLOW_PATH}: expected $tag = "latest"`);
  assert(/\bgit\s+tag\s+-f\s+latest\b/.test(workflow), `${WORKFLOW_PATH}: expected git tag -f latest`);
  assert(
    /\bgit\s+push\s+--force\s+origin\s+refs\/tags\/latest\b/.test(workflow),
    `${WORKFLOW_PATH}: expected force-push of refs/tags/latest`,
  );
});

check("workflow: release title matches exact product title", () => {
  const workflow = readRequired(WORKFLOW_PATH);
  const titleRe = new RegExp(`\\$title\\s*=\\s*["']${escapeRegExp(EXPECTED_RELEASE_TITLE)}["']`);
  assert(titleRe.test(workflow), `${WORKFLOW_PATH}: expected $title = "${EXPECTED_RELEASE_TITLE}"`);
});

check(`workflow: release asset is ${EXPECTED_ASSET}`, () => {
  const workflow = readRequired(WORKFLOW_PATH);
  const assetRe = new RegExp(`\\$assetName\\s*=\\s*["']${escapeRegExp(EXPECTED_ASSET)}["']`);
  assert(assetRe.test(workflow), `${WORKFLOW_PATH}: expected $assetName = "${EXPECTED_ASSET}"`);
  const zipLiterals = [...workflow.matchAll(/["']([^"'\n]+\.zip)["']/g)].map((match) => match[1]);
  const wrong = [...new Set(zipLiterals.filter((name) => name !== EXPECTED_ASSET))];
  assert(
    wrong.length === 0,
    `${WORKFLOW_PATH}: unexpected zip asset name(s): ${wrong.join(", ")} (expected ${EXPECTED_ASSET})`,
  );
});

check("workflow: publish commands mark release non-prerelease and latest", () => {
  const workflow = readRequired(WORKFLOW_PATH);
  const lines = workflow.split("\n");
  for (const operation of ["create", "edit"]) {
    const commandLines = lines.filter((line) => new RegExp(`"release",\\s*"${operation}"`).test(line));
    assert(commandLines.length > 0, `${WORKFLOW_PATH}: missing gh release ${operation} command`);
    for (const line of commandLines) {
      assert(
        /--prerelease=false\b/.test(line),
        `${WORKFLOW_PATH}: gh release ${operation} must pass --prerelease=false`,
      );
      assert(
        /--latest(?!\s*=\s*false\b)\b/.test(line),
        `${WORKFLOW_PATH}: gh release ${operation} must pass --latest`,
      );
    }
  }
  assert(
    !/--prerelease(?!\s*=\s*false\b)/i.test(workflow),
    `${WORKFLOW_PATH}: release must not be marked as a prerelease`,
  );
});

check("workflow: uses only the built-in github.token", () => {
  const workflow = readRequired(WORKFLOW_PATH);
  assert(
    /GH_TOKEN:\s*\$\{\{\s*github\.token\s*\}\}/.test(workflow),
    WORKFLOW_PATH + ": GH_TOKEN must use ${{ github.token }}",
  );
  assert(
    !/\bsecrets\b/i.test(workflow),
    `${WORKFLOW_PATH}: workflow must not reference repository secrets`,
  );
});

check("workflow: publish runs after check.ps1 -NoBootstrap, build-portable, and smoke steps", () => {
  const workflow = readRequired(WORKFLOW_PATH);
  const indexOf = (pattern, label) => {
    const match = pattern.exec(workflow);
    assert(match, `${WORKFLOW_PATH}: missing ${label}`);
    return match.index;
  };
  const checkIndex = indexOf(
    /powershell[^\n]*scripts[\\/]+check\.ps1\s+-NoBootstrap\b/i,
    "check.ps1 -NoBootstrap verification gate step",
  );
  const buildIndex = indexOf(/build-portable\.ps1\b/i, "build-portable.ps1 packaging step");
  const smokeIndex = indexOf(/(?:id:\s*smoke\b|name:\s*Smoke-test[^\n]*extracted zip)/i, "zip smoke-test step");
  const publishIndex = indexOf(
    /"release",\s*"(?:create|upload|edit)"|\bgh\s+release\s+(?:create|upload|edit)\b/i,
    "release publish command",
  );
  assert(
    checkIndex < buildIndex && buildIndex < smokeIndex && smokeIndex < publishIndex,
    `${WORKFLOW_PATH}: release publish must occur after check, build, and smoke steps (check=${checkIndex}, build=${buildIndex}, smoke=${smokeIndex}, publish=${publishIndex})`,
  );
});

// --- Product README contract ------------------------------------------------
check("README: contains the stable download URL", () => {
  const readme = readRequired(README_PATH);
  assert(
    readme.includes(STABLE_DOWNLOAD_URL),
    `${README_PATH}: missing stable download URL ${STABLE_DOWNLOAD_URL}`,
  );
});

check("README: contains no local machine paths", () => {
  const readme = readRequired(README_PATH);
  const pathRe = /(?<![A-Za-z0-9_])[A-Za-z]:[\\/](?![\\/])/g;
  const matches = [...readme.matchAll(pathRe)];
  if (matches.length === 0) return;
  const lines = readme.split("\n");
  const samples = matches.slice(0, 5).map((match) => {
    const lineNo = readme.slice(0, match.index).split("\n").length;
    return `line ${lineNo} (${match[0]}): ${lines[lineNo - 1].trim().slice(0, 120)}`;
  });
  throw new Error(`${README_PATH}: local machine path(s) found: ${samples.join("; ")}`);
});

const readmeLinks = [];
check("README: referenced local links and images resolve", () => {
  const readme = readRequired(README_PATH);
  const links = parseMarkdownLinks(readme);
  readmeLinks.splice(0, readmeLinks.length, ...links);
  const localLinks = links.filter((link) => link.isLocal);
  assert(localLinks.length > 0, `${README_PATH}: no local documentation links found`);
  const missing = [];
  for (const link of localLinks) {
    const resolved = path.resolve(repoRoot, link.localTarget);
    if (!isInside(repoRoot, resolved)) {
      missing.push(`${link.target} (escapes repository root)`);
    } else if (!fs.existsSync(resolved)) {
      missing.push(`${link.target} (missing)`);
    }
  }
  assert(missing.length === 0, `${README_PATH}: referenced local path(s) do not exist: ${missing.join("; ")}`);
});

check("docs/DEVELOPMENT.md exists and is linked from README", () => {
  const guide = readRequired(DEV_GUIDE_PATH);
  assert(guide.trim().length > 0, `${DEV_GUIDE_PATH}: development guide is empty`);
  if (readmeLinks.length === 0) {
    readmeLinks.push(...parseMarkdownLinks(readRequired(README_PATH)));
  }
  const guideAbs = fullPath(DEV_GUIDE_PATH);
  const linked = readmeLinks.some(
    (link) => link.isLocal && samePath(path.resolve(repoRoot, link.localTarget), guideAbs),
  );
  assert(linked, `${README_PATH}: must link to ${DEV_GUIDE_PATH}`);
});

check("README: references at least three existing screenshots under docs/images", () => {
  const readme = readRequired(README_PATH);
  const links = readmeLinks.length > 0 ? readmeLinks : parseMarkdownLinks(readme);
  const imagesDir = fullPath("docs/images");
  const problems = [];
  const distinct = new Set();
  for (const link of links) {
    if (!link.isImage || !link.isLocal) continue;
    const resolved = path.resolve(repoRoot, link.localTarget);
    if (!isInside(repoRoot, resolved) || !isInside(imagesDir, resolved) || samePath(resolved, imagesDir)) {
      problems.push(`${link.target} (not under docs/images)`);
      continue;
    }
    let stat;
    try {
      stat = fs.statSync(resolved);
    } catch {
      problems.push(`${link.target} (missing)`);
      continue;
    }
    if (!stat.isFile() || stat.size === 0) {
      problems.push(`${link.target} (not a non-empty file)`);
      continue;
    }
    distinct.add(process.platform === "win32" ? resolved.toLowerCase() : resolved);
  }
  assert(problems.length === 0, `${README_PATH}: invalid screenshot reference(s): ${problems.join("; ")}`);
  assert(
    distinct.size >= 3,
    `${README_PATH}: expected at least 3 distinct screenshots under docs/images (found ${distinct.size})`,
  );
});

check("README: mentions license and third-party notices", () => {
  const readme = readRequired(README_PATH);
  assert(/\bMIT\b/.test(readme), `${README_PATH}: must mention the MIT license`);
  assert(readme.includes("LICENSE"), `${README_PATH}: must reference LICENSE`);
  assert(readme.includes("THIRD_PARTY_NOTICES.md"), `${README_PATH}: must reference THIRD_PARTY_NOTICES.md`);
  assert(/\bnotices\b/i.test(readme), `${README_PATH}: must mention third-party notices`);
});

// --- License, notices, and portable guide -----------------------------------
check("LICENSE: contains exact MIT copyright line", () => {
  const license = readRequired(LICENSE_PATH);
  const lines = license.split("\n");
  assert(
    lines.some((line) => line === EXPECTED_COPYRIGHT),
    `${LICENSE_PATH}: must contain the exact line "${EXPECTED_COPYRIGHT}"`,
  );
});

check("THIRD_PARTY_NOTICES.md: covers libpff-python LGPL and source link", () => {
  const notices = readRequired(NOTICES_PATH);
  assert(notices.includes("libpff-python"), `${NOTICES_PATH}: must mention libpff-python`);
  assert(notices.includes("LGPL-3.0-or-later"), `${NOTICES_PATH}: must mention LGPL-3.0-or-later`);
  assert(notices.includes(LIBPFF_SOURCE_URL), `${NOTICES_PATH}: must include ${LIBPFF_SOURCE_URL}`);
});

check("LICENSES/LGPL-3.0-or-later.txt contains GNU LESSER GENERAL PUBLIC LICENSE", () => {
  const lgpl = readRequired(LGPL_PATH);
  assert(
    lgpl.includes("GNU LESSER GENERAL PUBLIC LICENSE"),
    `${LGPL_PATH}: must contain "GNU LESSER GENERAL PUBLIC LICENSE"`,
  );
});

check("portable guide: mentions manual re-download updates", () => {
  const guide = readRequired(PORTABLE_GUIDE_PATH);
  assert(/manual re-download/i.test(guide), `${PORTABLE_GUIDE_PATH}: must mention manual re-download updates`);
});

check("portable guide: says there is no auto-updater", () => {
  const guide = readRequired(PORTABLE_GUIDE_PATH);
  assert(/no auto-updater/i.test(guide), `${PORTABLE_GUIDE_PATH}: must state there is no auto-updater`);
});

check("portable guide: mentions license and third-party notices", () => {
  const guide = readRequired(PORTABLE_GUIDE_PATH);
  assert(guide.includes("LICENSE"), `${PORTABLE_GUIDE_PATH}: must reference LICENSE`);
  assert(
    guide.includes("THIRD_PARTY_NOTICES.md"),
    `${PORTABLE_GUIDE_PATH}: must reference THIRD_PARTY_NOTICES.md`,
  );
});

// --- Repository hygiene ------------------------------------------------------
check("repository: no executable, archive, model weights, or build outputs tracked", () => {
  const output = gitOutput(["ls-files", "-z"]);
  const tracked = output.split("\0").filter(Boolean);
  const violations = tracked.filter((rel) => {
    const lower = rel.toLowerCase();
    if (/\.(exe|zip|onnx|safetensors)$/.test(lower)) return true;
    if (/(^|\/)(pipeline\/vendor|portable|email-portable|node_modules|model-cache|dist|target)(\/|$)/.test(lower)) {
      return lower !== "app/portable/readme.md";
    }
    return false;
  });
  assert(
    violations.length === 0,
    `git ls-files reports tracked binary/build artifact(s): ${violations.slice(0, 10).join(", ")}${violations.length > 10 ? ` (+${violations.length - 10} more)` : ""}`,
  );
});

for (const { pattern, sample } of REQUIRED_GITIGNORE_PATTERNS) {
  check(`.gitignore ignores ${pattern}`, () => {
    const gitignore = readRequired(GITIGNORE_PATH);
    const lines = gitignore
      .split("\n")
      .map((line) => line.trim())
      .filter((line) => line !== "" && !line.startsWith("#"));
    assert(lines.includes(pattern), `${GITIGNORE_PATH}: missing required ignore pattern "${pattern}"`);
    assert(isGitIgnored(sample), `${GITIGNORE_PATH}: sample path "${sample}" is not ignored by git`);
  });
}

for (const { name, fn } of checks) {
  try {
    fn();
    passed += 1;
    console.log(`PASS ${name}`);
  } catch (error) {
    failed += 1;
    console.log(`FAIL ${name}: ${error.message}`);
  }
}

if (failed > 0) {
  console.log(`release-contract: FAILED (${failed} failed, ${passed} passed)`);
  process.exit(1);
}
console.log(`release-contract: OK (${passed} checks passed)`);

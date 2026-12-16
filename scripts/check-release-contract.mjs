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
const PLAN_PATH = "PLAN.md";
const APP_README_PATH = "app/README.md";
const PIPELINE_README_PATH = "pipeline/README.md";
const DEV_GUIDE_PATH = "docs/DEVELOPMENT.md";
const PORTABLE_GUIDE_PATH = "app/portable/README.md";
const MAIL_EXPANSION_SPEC_PATH = ".scratch/mail-source-expansion/spec.md";
const DESIGN_REVIEW_2026_12_16_PATH = "docs/design-review-2026-12-16.md";
const ADR_0005_PATH = "docs/adr/0005-readonly-network-sources.md";
const REQUIREMENTS_PATH = "pipeline/requirements.txt";
const LICENSE_PATH = "LICENSE";
const NOTICES_PATH = "THIRD_PARTY_NOTICES.md";
const LGPL_PATH = "LICENSES/LGPL-3.0-or-later.txt";
const GITIGNORE_PATH = ".gitignore";

const EXPECTED_ASSET = "email-style-agent-portable-win-x64.zip";
const STABLE_DOWNLOAD_URL = `https://github.com/abdalla93/email-style-agent/releases/latest/download/${EXPECTED_ASSET}`;
const EXPECTED_RELEASE_TAG = "latest";
const EXPECTED_RELEASE_TITLE = "Email Style Agent — Windows portable (latest)";
const EXPECTED_COPYRIGHT = "Copyright (c) 2026 Abdallah Hesham";
const LIBPFF_SOURCE_URL = "https://github.com/libyal/libpff";
const EXPECTED_SCREENSHOTS = [
  "first-run-workspace-wizard.png",
  "redaction-review.png",
  "answer-bank.png",
];
const PRIVACY_STATEMENT =
  "Local exports stay offline; Network Sources connect read-only only when you add one.";
const EXPECTED_SOURCE_TYPES = [
  { id: "outlook_pst", label: "Outlook (classic desktop)" },
  { id: "outlook_new_pst", label: "Outlook (new for Windows)" },
  { id: "gmail_takeout", label: "Gmail / Google Workspace" },
  { id: "mbox_file", label: "MBOX file" },
  { id: "eml_files", label: "EML files" },
  { id: "thunderbird", label: "Thunderbird" },
  { id: "imap", label: "IMAP (read-only)" },
  { id: "microsoft_graph", label: "Microsoft 365 / Outlook.com (read-only)" },
];
const EXPECTED_PIPELINE_WHEELS = [
  "beautifulsoup4",
  "fastembed",
  "libpff-python",
  "mail-parser-reply",
  "numpy",
  "onnxruntime",
  "python-dateutil",
];
const EXPECTED_PIPELINE_IMPORTS = [
  "bs4",
  "dateutil",
  "fastembed",
  "mailparser_reply",
  "numpy",
  "onnxruntime",
  "pypff",
];
const STALE_MAIL_WORDING = [
  /coming later/i,
  /never connects to your mailbox/i,
  /outlook classic only/i,
  /outlook pst source only/i,
];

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

function collapseWhitespace(text) {
  return text.replace(/\s+/g, " ").trim();
}

function assertIncludesAll(text, phrases, label, { caseInsensitive = true } = {}) {
  const collapsed = collapseWhitespace(text);
  const haystack = caseInsensitive ? collapsed.toLowerCase() : collapsed;
  const missing = phrases.filter((phrase) => {
    const needle = collapseWhitespace(phrase);
    return !haystack.includes(caseInsensitive ? needle.toLowerCase() : needle);
  });
  assert(
    missing.length === 0,
    `${label}: missing required contract text: ${missing.map((phrase) => `"${phrase}"`).join("; ")}`,
  );
}

function localMachinePathSamples(text) {
  const pathRe = /(?<![A-Za-z0-9_])[A-Za-z]:[\\/](?![\\/])/g;
  const lines = text.split("\n");
  return [...text.matchAll(pathRe)].map((match) => {
    const lineNo = text.slice(0, match.index).split("\n").length;
    return `line ${lineNo} (${match[0]}): ${lines[lineNo - 1].trim().slice(0, 120)}`;
  });
}

function assertLocalLinksResolve(relPath) {
  const markdown = readRequired(relPath);
  const baseDir = path.dirname(fullPath(relPath));
  const missing = [];
  for (const link of parseMarkdownLinks(markdown)) {
    if (!link.isLocal) continue;
    const resolved = path.resolve(baseDir, link.localTarget);
    if (!isInside(repoRoot, resolved) || !fs.existsSync(resolved)) {
      missing.push(link.target);
    }
  }
  assert(
    missing.length === 0,
    `${relPath}: referenced local link(s) do not resolve: ${missing.join("; ")}`,
  );
}

function assertSourceTypeLabels(text, label) {
  const missing = EXPECTED_SOURCE_TYPES.filter(
    ({ label: sourceLabel }) =>
      !collapseWhitespace(text).toLowerCase().includes(sourceLabel.toLowerCase()),
  );
  assert(
    missing.length === 0,
    `${label}: missing Source Type label(s): ${missing
      .map(({ id, label: sourceLabel }) => `${sourceLabel} (${id})`)
      .join("; ")}`,
  );
}

function indentOf(line) {
  return /^[ \t]*/.exec(line)[0].length;
}

function stripInlineComment(value) {
  return value.replace(/\s+#.*$/, "").trim();
}

function findKeyBlock(lines, key, { topLevel = false } = {}) {
  const keyRe = topLevel
    ? new RegExp(`^${escapeRegExp(key)}:\\s*(.*)$`)
    : new RegExp(`^(\\s*)${escapeRegExp(key)}:\\s*(.*)$`);
  for (let i = 0; i < lines.length; i += 1) {
    const match = keyRe.exec(lines[i]);
    if (!match) continue;
    const baseIndent = topLevel ? 0 : match[1].length;
    const inline = stripInlineComment(topLevel ? match[1] : match[2]);
    const body = [];
    for (let j = i + 1; j < lines.length; j += 1) {
      const line = lines[j];
      if (line.trim() === "" || line.trimStart().startsWith("#")) {
        body.push(line);
        continue;
      }
      if (indentOf(line) <= baseIndent) break;
      body.push(line);
    }
    return { inline, lines: body };
  }
  return null;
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

function workflowTriggers(workflow) {
  const block = findKeyBlock(workflow.split("\n"), "on", { topLevel: true });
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
  const push = findKeyBlock(triggerBlock.lines, "push");
  if (!push) return [];
  const branches = findKeyBlock(push.lines, "branches");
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
  const block = findKeyBlock(workflow.split("\n"), "permissions", { topLevel: true });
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
  const block = findKeyBlock(workflow.split("\n"), "concurrency", { topLevel: true });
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

function topLevelEnv(workflow) {
  const block = findKeyBlock(workflow.split("\n"), "env", { topLevel: true });
  assert(block, `${WORKFLOW_PATH}: missing top-level env block`);
  assert(
    block.inline === "",
    `${WORKFLOW_PATH}: top-level env must be a mapping (found inline "${block.inline}")`,
  );
  return parseIndentedEntries(block.lines);
}

check("workflow: declares release tag, title, and asset as top-level env constants", () => {
  const workflow = readRequired(WORKFLOW_PATH);
  const env = topLevelEnv(workflow);
  const tag = env.get("RELEASE_TAG");
  assert(
    tag === EXPECTED_RELEASE_TAG,
    `${WORKFLOW_PATH}: env RELEASE_TAG must be "${EXPECTED_RELEASE_TAG}" (found: ${tag ?? "missing"})`,
  );
  const title = env.get("RELEASE_TITLE");
  assert(
    title === EXPECTED_RELEASE_TITLE,
    `${WORKFLOW_PATH}: env RELEASE_TITLE must be "${EXPECTED_RELEASE_TITLE}" (found: ${title ?? "missing"})`,
  );
  const asset = env.get("RELEASE_ASSET_NAME");
  assert(
    asset === EXPECTED_ASSET,
    `${WORKFLOW_PATH}: env RELEASE_ASSET_NAME must be "${EXPECTED_ASSET}" (found: ${asset ?? "missing"})`,
  );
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

check("README: references the required screenshots under docs/images", () => {
  const readme = readRequired(README_PATH);
  const links = readmeLinks.length > 0 ? readmeLinks : parseMarkdownLinks(readme);
  const imagesDir = fullPath("docs/images");
  const problems = [];
  const referenced = new Set();
  for (const link of links) {
    if (!link.isImage) continue;
    if (!link.isLocal) {
      problems.push(`${link.target} (not under docs/images)`);
      continue;
    }
    const resolved = path.resolve(repoRoot, link.localTarget);
    if (!isInside(repoRoot, resolved) || !isInside(imagesDir, resolved) || samePath(resolved, imagesDir)) {
      problems.push(`${link.target} (not under docs/images)`);
      continue;
    }
    const relativeToImages = path.relative(imagesDir, resolved).split(path.sep).join("/");
    referenced.add(relativeToImages);
    let stat;
    try {
      stat = fs.statSync(resolved);
    } catch {
      problems.push(`${link.target} (missing)`);
      continue;
    }
    if (!stat.isFile() || stat.size === 0) {
      problems.push(`${link.target} (not a non-empty file)`);
    }
  }
  for (const name of EXPECTED_SCREENSHOTS) {
    if (!referenced.has(name)) {
      problems.push(`docs/images/${name} (must be referenced as a Markdown image)`);
    }
  }
  assert(problems.length === 0, `${README_PATH}: screenshot contract failed: ${problems.join("; ")}`);
});

check("README: mentions license and third-party notices", () => {
  const readme = readRequired(README_PATH);
  assert(/\bMIT\b/.test(readme), `${README_PATH}: must mention the MIT license`);
  assert(readme.includes("LICENSE"), `${README_PATH}: must reference LICENSE`);
  assert(readme.includes("THIRD_PARTY_NOTICES.md"), `${README_PATH}: must reference THIRD_PARTY_NOTICES.md`);
  assert(/\bnotices\b/i.test(readme), `${README_PATH}: must mention third-party notices`);
});

check("README: lists all eight Source Types with ids and revises privacy/credential wording", () => {
  const readme = readRequired(README_PATH);
  const missingTypes = EXPECTED_SOURCE_TYPES.filter(
    ({ id, label }) => !readme.includes(id) || !collapseWhitespace(readme).toLowerCase().includes(label.toLowerCase()),
  );
  assert(
    missingTypes.length === 0,
    `${README_PATH}: missing Source Type coverage: ${missingTypes
      .map(({ id, label }) => `${label} (${id})`)
      .join("; ")}`,
  );
  assertIncludesAll(
    readme,
    [
      PRIVACY_STATEMENT,
      "Windows Credential Manager",
      "Forget credentials",
      "Private Zone",
      "read-only",
      "Import again",
      "native Windows file/folder picker",
      "atomically replaces",
      "no background sync",
    ],
    README_PATH,
  );
});

check("README: states limitations, manual follow-ups, and deferred items honestly", () => {
  assertIncludesAll(
    readRequired(README_PATH),
    [
      "Gmail OAuth",
      "Outlook for Mac `.olm`",
      "/refresh",
      "/unlearn",
      "KPI",
      "Entra",
      "admin consent",
      "Manual validation follow-ups",
      "new-Outlook",
      "live IMAP",
      "Microsoft Graph",
      "no live account",
      "no installer",
      "unsigned",
      "no auto-updater",
      "Free tier",
      "No new Python wheels or notices",
    ],
    README_PATH,
  );
});

check("README: links to the portable guide, app/pipeline docs, and mail-expansion decisions", () => {
  const readme = readRequired(README_PATH);
  const links = parseMarkdownLinks(readme);
  const required = [
    PORTABLE_GUIDE_PATH,
    DEV_GUIDE_PATH,
    PLAN_PATH,
    APP_README_PATH,
    PIPELINE_README_PATH,
    DESIGN_REVIEW_2026_12_16_PATH,
    ADR_0005_PATH,
  ];
  const missing = required.filter((relPath) => {
    const abs = fullPath(relPath);
    return !links.some((link) => link.isLocal && samePath(path.resolve(repoRoot, link.localTarget), abs));
  });
  assert(missing.length === 0, `${README_PATH}: missing required link(s): ${missing.join("; ")}`);
  assertLocalLinksResolve(README_PATH);
});

check("docs: no stale mail-source wording across updated guides", () => {
  for (const relPath of [README_PATH, PORTABLE_GUIDE_PATH, PLAN_PATH, APP_README_PATH, PIPELINE_README_PATH]) {
    const text = readRequired(relPath);
    const collapsed = collapseWhitespace(text);
    for (const pattern of STALE_MAIL_WORDING) {
      assert(!pattern.test(collapsed), `${relPath}: contains stale wording matching ${pattern}`);
    }
    assertSourceTypeLabels(text, relPath);
  }
  for (const relPath of [README_PATH, PORTABLE_GUIDE_PATH, PLAN_PATH]) {
    const pathSamples = localMachinePathSamples(readRequired(relPath));
    assert(
      pathSamples.length === 0,
      `${relPath}: local machine path(s) found: ${pathSamples.slice(0, 5).join("; ")}`,
    );
  }
});

check("PLAN: records the expanded Source catalog, network posture, picker, Import again, and deferrals", () => {
  const plan = readRequired(PLAN_PATH);
  assertSourceTypeLabels(plan, PLAN_PATH);
  assertIncludesAll(
    plan,
    [
      PRIVACY_STATEMENT,
      "Windows Credential Manager",
      "Source Credentials",
      "Private Zone",
      "Forget credentials",
      "Import again",
      "native Windows file/folder picker",
      "ADR 0005",
      "Gmail OAuth",
      "Outlook for Mac `.olm`",
      "/refresh",
      "/unlearn",
      "KPI",
      "Entra",
      "admin consent",
      "Live network Sources",
      "manual follow-up",
    ],
    PLAN_PATH,
  );
  for (const target of [
    MAIL_EXPANSION_SPEC_PATH,
    DESIGN_REVIEW_2026_12_16_PATH,
    ADR_0005_PATH,
  ]) {
    assert(plan.includes(`](${target})`), `${PLAN_PATH}: missing pointer link to ${target}`);
  }
  assertLocalLinksResolve(PLAN_PATH);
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

check("portable guide: lists all eight Source Types with setup/export and network coverage", () => {
  const guide = readRequired(PORTABLE_GUIDE_PATH);
  assertSourceTypeLabels(guide, PORTABLE_GUIDE_PATH);
  assertIncludesAll(
    guide,
    [
      "Export to a file",
      "Settings → Files → Export",
      "Google Takeout",
      "X-Gmail-Labels",
      "Message-ID",
      "special-use flag",
      "EXAMINE",
      "BODY.PEEK[]",
      "sentitems",
      "Mail.Read",
      "Allow public client flows",
      "admin consent",
      "app password",
    ],
    PORTABLE_GUIDE_PATH,
  );
});

check("portable guide: covers privacy wording, credentials, picker, Import again, and limitations", () => {
  const guide = readRequired(PORTABLE_GUIDE_PATH);
  assertIncludesAll(
    guide,
    [
      PRIVACY_STATEMENT,
      "Windows Credential Manager",
      "Source Credentials",
      "Forget credentials",
      "Private Zone",
      "Import again",
      "atomically replaces",
      "native Windows file/folder picker",
      "editable or pasteable path field",
      "no background sync",
      "masked",
      "email-style-agent/source/<source_id>",
      "data/private/sources/<source_id>.json",
      "Gmail OAuth",
      "Outlook for Mac `.olm`",
      "/refresh",
      "/unlearn",
      "KPI",
      "Entra",
      "admin consent",
      "new-Outlook",
      "live IMAP",
      "no live account",
      "No new wheels or notices",
      "manual follow-up",
      "unsigned",
      "SmartScreen",
      "no auto-updater",
      "manual re-download",
    ],
    PORTABLE_GUIDE_PATH,
  );
});

check("app README: documents generalized Source workflow, adapters, credentials, picker, Import again, and counts", () => {
  const appReadme = readRequired(APP_README_PATH);
  assertSourceTypeLabels(appReadme, APP_README_PATH);
  assertIncludesAll(
    appReadme,
    [
      "SourceAdapterRegistry",
      "SourceAdapter",
      "pst_adapter.py",
      "eml_adapter.py",
      "gmail_takeout_adapter.py",
      "mbox_common.py",
      "mbox_file_adapter.py",
      "thunderbird_adapter.py",
      "imap_adapter.py",
      "graph_adapter.py",
      "ImaplibTransport",
      "ScriptedImapTransport",
      "UrllibGraphTransport",
      "ScriptedGraphTransport",
      "ThunderbirdProfileDiscovery",
      "Windows Credential Manager",
      "email-style-agent/source/<source_id>",
      "data/private/sources/<source_id>.json",
      "Forget credentials",
      "Import again",
      "sourcePicker.ts",
      "native Windows file/folder picker",
      "no new Python wheels or third-party notices",
      "280",
      "250",
      "185",
      "test_graph_adapter.py",
      "test_imap_adapter.py",
      "graph_contract.rs",
      "imap_contract.rs",
      "GraphSource.test.tsx",
      "ImapSource.test.tsx",
      "synthetic_sent.pst",
      "gmail_takeout/",
      "mbox_file/",
      "eml_source/",
    ],
    APP_README_PATH,
  );
  for (const target of [
    "../.scratch/mail-source-expansion/spec.md",
    "../docs/design-review-2026-12-16.md",
    "../docs/adr/0005-readonly-network-sources.md",
  ]) {
    assert(appReadme.includes(`](${target})`), `${APP_README_PATH}: missing pointer link ${target}`);
  }
  assertLocalLinksResolve(APP_README_PATH);
});

check("pipeline README: documents stdlib adapters, transport seams, credentials, fixtures, and test totals", () => {
  const pipelineReadme = readRequired(PIPELINE_README_PATH);
  assertSourceTypeLabels(pipelineReadme, PIPELINE_README_PATH);
  assertIncludesAll(
    pipelineReadme,
    [
      "pst_adapter.py",
      "eml_adapter.py",
      "gmail_takeout_adapter.py",
      "mbox_common.py",
      "mbox_file_adapter.py",
      "thunderbird_adapter.py",
      "imap_adapter.py",
      "graph_adapter.py",
      "ImaplibTransport",
      "ScriptedImapTransport",
      "UrllibGraphTransport",
      "ScriptedGraphTransport",
      "Windows Credential Manager",
      "email-style-agent/source/<source_id>",
      "data/private/sources/<source_id>.json",
      "Forget credentials",
      "Import again",
      "staging",
      "atomic",
      "no new wheels",
      "280 tests",
      "test_graph_adapter.py",
      "test_imap_adapter.py",
      "gmail_takeout/",
      "mbox_file/",
      "eml_source/",
      "synthetic_sent.pst",
    ],
    PIPELINE_README_PATH,
  );
  for (const target of [
    "../.scratch/mail-source-expansion/spec.md",
    "../docs/design-review-2026-12-16.md",
    "../docs/adr/0005-readonly-network-sources.md",
  ]) {
    assert(
      pipelineReadme.includes(`](${target})`),
      `${PIPELINE_README_PATH}: missing pointer link ${target}`,
    );
  }
  assertLocalLinksResolve(PIPELINE_README_PATH);
});

check("pipeline requirements: wheel and import set unchanged (stdlib-only mail expansion)", () => {
  const requirements = readRequired(REQUIREMENTS_PATH);
  const activeLines = requirements
    .split("\n")
    .filter((line) => line.trim() !== "" && !line.trim().startsWith("#"));
  const wheelNames = activeLines
    .map((line) => line.replace(/\s+#.*$/, "").trim().split(/[=<>!~;[]/)[0].trim().toLowerCase())
    .sort();
  const expectedWheels = [...EXPECTED_PIPELINE_WHEELS].sort();
  assert(
    JSON.stringify(wheelNames) === JSON.stringify(expectedWheels),
    `${REQUIREMENTS_PATH}: active wheel set changed (found: ${wheelNames.join(", ")}; expected: ${expectedWheels.join(", ")})`,
  );
  const imports = activeLines
    .map((line) => /#\s*import:\s*([A-Za-z0-9_]+)/.exec(line)?.[1])
    .filter(Boolean)
    .sort();
  const expectedImports = [...EXPECTED_PIPELINE_IMPORTS].sort();
  assert(
    JSON.stringify(imports) === JSON.stringify(expectedImports),
    `${REQUIREMENTS_PATH}: verified import set changed (found: ${imports.join(", ")}; expected: ${expectedImports.join(", ")})`,
  );
});

check("THIRD_PARTY_NOTICES.md: still covers the existing redistributed Python stack", () => {
  assertIncludesAll(
    readRequired(NOTICES_PATH),
    [
      "CPython",
      "PSF-2.0",
      "libpff-python",
      "LGPL-3.0-or-later",
      "mail-parser-reply",
      "beautifulsoup4",
      "python-dateutil",
      "numpy",
      "fastembed",
      "onnxruntime",
    ],
    NOTICES_PATH,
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

check("repository: only the documented synthetic PST fixture is tracked as a mail/binary fixture", () => {
  const allowedPst = "pipeline/tests/fixtures/synthetic_sent.pst";
  const tracked = gitOutput(["ls-files", "-z"]).split("\0").filter(Boolean);
  const unexpected = tracked.filter(
    (rel) =>
      /\.(exe|dll|msi|zip|tgz|gz|tar|7z|onnx|safetensors|pt|pth|bin|db|sqlite|pst)$/i.test(rel) &&
      rel !== allowedPst,
  );
  assert(
    unexpected.length === 0,
    `git ls-files reports unexpected tracked binary/mail fixture(s): ${unexpected.slice(0, 10).join(", ")}${unexpected.length > 10 ? ` (+${unexpected.length - 10} more)` : ""}`,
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

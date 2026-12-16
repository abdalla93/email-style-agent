// Inspect a Mail Source expansion proof Workspace and emit sanitized JSON.
// Usage:
//   node mail_verify_artifacts.mjs <proof-root> [--forbidden-secret-env NAME]
//   node mail_verify_artifacts.mjs <proof-root> --save-snapshot <file>
//   node mail_verify_artifacts.mjs <proof-root> --compare-snapshot <file>
// Paths in output are always relative (data/... or fixtures/...); no local
// machine paths, mail content, or secrets are emitted.
import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";

const args = process.argv.slice(2);
const proofRoot = args[0];
if (!proofRoot) {
  console.error("usage: mail_verify_artifacts.mjs <proof-root> [options]");
  process.exit(2);
}
function flagValue(name) {
  const index = args.indexOf(name);
  return index >= 0 ? args[index + 1] : null;
}
const forbiddenSecretEnv = flagValue("--forbidden-secret-env");
const saveSnapshot = flagValue("--save-snapshot");
const compareSnapshot = flagValue("--compare-snapshot");

const workspace = path.join(proofRoot, "Workspace");
const sourcesPath = path.join(workspace, "data", "safe", "sources.json");
const emlRoot = path.join(workspace, "data", "private", "eml");

function sha256(data) {
  return crypto.createHash("sha256").update(data).digest("hex");
}
function sha256File(file) {
  return sha256(fs.readFileSync(file));
}
function listFilesRecursive(root) {
  const files = [];
  if (!fs.existsSync(root)) return files;
  const stack = [root];
  while (stack.length > 0) {
    const current = stack.pop();
    const entries = fs.readdirSync(current, { withFileTypes: true });
    entries.sort((a, b) => a.name.localeCompare(b.name));
    for (const entry of entries) {
      const full = path.join(current, entry.name);
      if (entry.isDirectory()) stack.push(full);
      else if (entry.isFile()) files.push(full);
    }
  }
  return files.sort();
}
function relativeToWorkspace(file) {
  return path.relative(workspace, file).split(path.sep).join("/");
}
function relativeToProof(file) {
  return path.relative(proofRoot, file).split(path.sep).join("/");
}

function loadRegistry() {
  if (!fs.existsSync(sourcesPath)) {
    return { schema: null, sources: [], raw: null };
  }
  const raw = fs.readFileSync(sourcesPath, "utf8");
  try {
    const parsed = JSON.parse(raw);
    return { schema: parsed.schema, sources: parsed.sources ?? [], raw };
  } catch {
    return { schema: null, sources: [], raw, parseError: true };
  }
}

function snapshotWorkspace() {
  const registry = loadRegistry();
  const eml = {};
  for (const sourceDir of fs
    .readdirSync(emlRoot, { withFileTypes: true })
    .filter((entry) => entry.isDirectory())
    .map((entry) => entry.name)
    .sort()) {
    const dir = path.join(emlRoot, sourceDir);
    const files = {};
    for (const file of listFilesRecursive(dir)) {
      files[path.relative(dir, file).split(path.sep).join("/")] = sha256File(file);
    }
    eml[sourceDir] = files;
  }
  return {
    sourcesJsonPresent: fs.existsSync(sourcesPath),
    sourcesJsonSha256: fs.existsSync(sourcesPath)
      ? sha256File(sourcesPath)
      : null,
    sourceCount: registry.sources.length,
    sourceIds: registry.sources.map((source) => source.source_id),
    eml,
  };
}

function diffSnapshots(before, after) {
  const diffs = [];
  if (before.sourcesJsonPresent !== after.sourcesJsonPresent) {
    diffs.push("sources.json presence changed");
  }
  if (before.sourcesJsonSha256 !== after.sourcesJsonSha256) {
    diffs.push("sources.json bytes changed");
  }
  if (before.sourceCount !== after.sourceCount) {
    diffs.push("sources.json source count changed");
  }
  const ids = new Set([
    ...Object.keys(before.eml ?? {}),
    ...Object.keys(after.eml ?? {}),
  ]);
  for (const id of [...ids].sort()) {
    const beforeFiles = before.eml?.[id] ?? {};
    const afterFiles = after.eml?.[id] ?? {};
    const names = new Set([
      ...Object.keys(beforeFiles),
      ...Object.keys(afterFiles),
    ]);
    for (const name of [...names].sort()) {
      if (beforeFiles[name] !== afterFiles[name]) {
        diffs.push(`eml/${id}/${name} changed`);
      }
    }
  }
  return diffs;
}

function analyzeManifest(sourceId, emlDir) {
  const manifestPath = path.join(emlDir, "import_manifest.jsonl");
  if (!fs.existsSync(manifestPath)) {
    return { present: false };
  }
  const lines = fs
    .readFileSync(manifestPath, "utf8")
    .split(/\r?\n/)
    .filter((line) => line.trim().length > 0);
  const rows = [];
  let malformed = 0;
  for (const line of lines) {
    try {
      rows.push(JSON.parse(line));
    } catch {
      malformed += 1;
    }
  }
  const statuses = {};
  const reasons = {};
  let sourceIdConsistent = true;
  let requiredFieldsPresent = true;
  for (const row of rows) {
    statuses[row.status] = (statuses[row.status] ?? 0) + 1;
    if (row.reason) reasons[row.reason] = (reasons[row.reason] ?? 0) + 1;
    if (row.source_id !== sourceId) sourceIdConsistent = false;
    for (const key of ["source_id", "eml_file", "folder", "status", "reason"]) {
      if (!(key in row)) requiredFieldsPresent = false;
    }
  }
  return {
    present: true,
    rowCount: rows.length,
    malformedRows: malformed,
    statuses,
    reasons,
    sourceIdConsistent,
    requiredFieldsPresent,
  };
}

const prefixPatterns = {
  outlook_pst: /^src_outlook_\d{4}$/,
  outlook_new_pst: /^src_outlook_new_\d{4}$/,
  gmail_takeout: /^src_gmail_\d{4}$/,
  mbox_file: /^src_mbox_\d{4}$/,
  eml_files: /^src_eml_\d{4}$/,
  thunderbird: /^src_thunderbird_\d{4}$/,
  imap: /^src_imap_\d{4}$/,
  microsoft_graph: /^src_graph_\d{4}$/,
};

function artifactReport() {
  const registry = loadRegistry();
  const sources = [];
  const checks = {
    schemaIs1: registry.schema === 1,
    uniqueSourceIds: true,
    allSourceIdPrefixesMatchType: true,
    allManifestsValid: true,
  };
  for (const file of listFilesRecursive(emlRoot)) {
    const rel = relativeToWorkspace(file);
    if (rel.endsWith("/import_manifest.jsonl")) continue;
    if (!/\/msg-\d{4}\.eml$/.test(rel)) {
      checks.unexpectedEmlFile = true;
    }
  }
  const ids = new Set();
  for (const record of registry.sources) {
    if (ids.has(record.source_id)) checks.uniqueSourceIds = false;
    ids.add(record.source_id);
    const pattern = prefixPatterns[record.type];
    if (!pattern || !pattern.test(record.source_id)) {
      checks.allSourceIdPrefixesMatchType = false;
    }
    const emlRel = `data/private/eml/${record.source_id}`;
    const emlDir = path.join(workspace, "data", "private", "eml", record.source_id);
    const files = listFilesRecursive(emlDir).map((file) => ({
      file: path.relative(emlDir, file).split(path.sep).join("/"),
      bytes: fs.statSync(file).size,
      sha256: sha256File(file),
    }));
    const manifest = analyzeManifest(record.source_id, emlDir);
    if (
      !manifest.present ||
      manifest.malformedRows !== 0 ||
      !manifest.sourceIdConsistent ||
      !manifest.requiredFieldsPresent
    ) {
      checks.allManifestsValid = false;
    }
    const counts = record.import
      ? {
          imported: record.import.imported,
          skipped: record.import.skipped,
          dropped: record.import.dropped,
        }
      : null;
    sources.push({
      sourceId: record.source_id,
      type: record.type,
      label: record.label,
      status: record.status,
      createdAt: record.created_at,
      lastImportedAt: record.import?.imported_at ?? null,
      counts,
      emlDirectory: emlRel,
      manifestPath: `${emlRel}/import_manifest.jsonl`,
      files,
      manifest,
    });
  }

  // Original fixture files (including synthetic Thunderbird profile tree)
  // must match their pre-proof hashes.
  const fixtureManifestPath = path.join(proofRoot, "fixture-manifest.json");
  let fixtureCheck = { checked: 0, changed: [], missing: [] };
  if (fs.existsSync(fixtureManifestPath)) {
    const manifest = JSON.parse(fs.readFileSync(fixtureManifestPath, "utf8"));
    for (const [rel, expected] of Object.entries(manifest.files ?? {})) {
      const full = path.join(proofRoot, rel);
      fixtureCheck.checked += 1;
      if (!fs.existsSync(full)) {
        fixtureCheck.missing.push(rel);
      } else if (sha256File(full) !== expected) {
        fixtureCheck.changed.push(rel);
      }
    }
  }
  checks.fixtureOriginalsUntouched = {
    ...fixtureCheck,
    untouched:
      fixtureCheck.checked > 0 &&
      fixtureCheck.changed.length === 0 &&
      fixtureCheck.missing.length === 0,
  };

  // Seeded synthetic Network Source record/profile/.eml must remain after
  // Forget credentials.
  const seedMetaPath = path.join(proofRoot, "network-seed-meta.json");
  let seededNetworkSource = { present: false };
  if (fs.existsSync(seedMetaPath)) {
    const meta = JSON.parse(fs.readFileSync(seedMetaPath, "utf8"));
    const record = registry.sources.find(
      (item) => item.source_id === meta.sourceId
    );
    const emlFull = path.join(workspace, meta.eml.path);
    const manifestFull = path.join(workspace, meta.manifest.path);
    const profileFull = path.join(workspace, meta.profile.path);
    seededNetworkSource = {
      present: true,
      sourceId: meta.sourceId,
      recordKept: Boolean(record),
      labelKept: record?.label === meta.label,
      emlKept:
        fs.existsSync(emlFull) && sha256File(emlFull) === meta.eml.sha256,
      manifestKept:
        fs.existsSync(manifestFull) &&
        sha256File(manifestFull) === meta.manifest.sha256,
      profileKept:
        fs.existsSync(profileFull) &&
        sha256File(profileFull) === meta.profile.sha256,
      importedFileCount: record?.import?.imported ?? null,
    };
  }
  checks.seededNetworkSourceKept = seededNetworkSource;

  // Forbidden synthetic secret values must never appear anywhere in Workspace.
  let secretScan = { checked: false, filesScanned: 0, found: false };
  if (forbiddenSecretEnv) {
    const raw = process.env[forbiddenSecretEnv] ?? "";
    const needles = raw.split("|").filter((item) => item.length >= 8);
    if (needles.length > 0) {
      secretScan.checked = true;
      for (const file of listFilesRecursive(workspace)) {
        secretScan.filesScanned += 1;
        const text = fs.readFileSync(file).toString("utf8");
        if (needles.some((needle) => text.includes(needle))) {
          secretScan.found = true;
        }
      }
    }
  }
  const decoyNeedles = [
    "SYNTHETIC-PROFILE-DECOY-NOT-REAL",
    "SYNTHETIC-KEY4-DECOY-NOT-REAL",
    "SYNTHETIC-MSFF-INDEX",
  ];
  let decoyFound = false;
  for (const file of listFilesRecursive(workspace)) {
    const text = fs.readFileSync(file).toString("utf8");
    if (decoyNeedles.some((needle) => text.includes(needle))) decoyFound = true;
  }
  checks.profileDecoyNotImported = { foundInWorkspace: decoyFound };
  checks.forbiddenSecrets = secretScan;

  return {
    schemaVersion: 1,
    registry: {
      schema: registry.schema,
      sourceCount: registry.sources.length,
      sourceIds: registry.sources.map((source) => source.source_id),
      rawSourcesJsonSha256: fs.existsSync(sourcesPath)
        ? sha256File(sourcesPath)
        : null,
    },
    sources,
    checks,
  };
}

if (saveSnapshot) {
  const snapshot = snapshotWorkspace();
  fs.mkdirSync(path.dirname(saveSnapshot), { recursive: true });
  fs.writeFileSync(saveSnapshot, JSON.stringify(snapshot, null, 2) + "\n");
  console.log(
    JSON.stringify(
      {
        snapshotSaved: true,
        sourceCount: snapshot.sourceCount,
        emlSourceDirs: Object.keys(snapshot.eml).sort(),
      },
      null,
      2
    )
  );
} else if (compareSnapshot) {
  const before = JSON.parse(fs.readFileSync(compareSnapshot, "utf8"));
  const after = snapshotWorkspace();
  const diffs = diffSnapshots(before, after);
  console.log(
    JSON.stringify(
      {
        schemaVersion: 1,
        comparedToSnapshot: true,
        preserved: diffs.length === 0,
        diffs,
        sourceCountBefore: before.sourceCount,
        sourceCountAfter: after.sourceCount,
        emlSourceDirs: Object.keys(after.eml).sort(),
        sourcesJsonSha256Before: before.sourcesJsonSha256,
        sourcesJsonSha256After: after.sourcesJsonSha256,
      },
      null,
      2
    )
  );
  if (diffs.length > 0) process.exitCode = 1;
} else {
  console.log(JSON.stringify(artifactReport(), null, 2));
}

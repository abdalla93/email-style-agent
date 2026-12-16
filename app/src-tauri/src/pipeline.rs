//! Embedded Python pipeline runner workflow seam.
//!
//! The App ships a build-time-vendored CPython 3.13.17 embeddable runtime in
//! `pipeline/vendor/python` (dev) or `<resource dir>/pipeline` (packaged). All
//! pipeline scripts are invoked by absolute path with `std::process::Command`
//! (never through a shell), with stdout/stderr piped and parsed into safe,
//! structured results. Missing interpreter files or required wheels are
//! detected before any script starts and reported clearly.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

pub const EXPECTED_PYTHON_VERSION: &str = "3.13.17";
pub const PYTHON_EXE_REL: &str = "vendor/python/python.exe";
pub const PTH_REL: &str = "vendor/python/python313._pth";
pub const SITE_PACKAGES_REL: &str = "vendor/python/Lib/site-packages";
pub const VENDOR_MANIFEST_REL: &str = "vendor/python/Lib/site-packages/.vendor-manifest.json";
pub const RUN_TESTS_REL: &str = "run_tests.py";
pub const SMOKE_SCRIPT_REL: &str = "scripts/smoke.py";
pub const PST_ADAPTER_SCRIPT_REL: &str = "scripts/pst_adapter.py";
pub const IMAP_ADAPTER_SCRIPT_REL: &str = "scripts/imap_adapter.py";
pub const GRAPH_ADAPTER_SCRIPT_REL: &str = "scripts/graph_adapter.py";
pub const EML_ADAPTER_SCRIPT_REL: &str = "scripts/eml_adapter.py";
pub const GMAIL_TAKEOUT_ADAPTER_SCRIPT_REL: &str = "scripts/gmail_takeout_adapter.py";
pub const THUNDERBIRD_ADAPTER_SCRIPT_REL: &str = "scripts/thunderbird_adapter.py";
pub const MBOX_FILE_ADAPTER_SCRIPT_REL: &str = "scripts/mbox_file_adapter.py";
pub const MBOX_COMMON_SCRIPT_REL: &str = "scripts/mbox_common.py";
pub const PARSE_SCRIPT_REL: &str = "scripts/parse.py";
pub const INJECTION_SCAN_SCRIPT_REL: &str = "scripts/injection_scan.py";
pub const REDACT_SCRIPT_REL: &str = "scripts/redact.py";
pub const REDACT_AUDIT_SCRIPT_REL: &str = "scripts/redact_audit.py";
pub const RUN_PILOT_SCRIPT_REL: &str = "scripts/run_pilot.py";
pub const RUN_FULL_SCRIPT_REL: &str = "scripts/run_full.py";
pub const EMBEDDING_MODELS_SCRIPT_REL: &str = "scripts/embedding_models.py";
pub const BUILD_INDEX_SCRIPT_REL: &str = "scripts/build_index.py";
pub const RETRIEVE_SCRIPT_REL: &str = "scripts/retrieve.py";
pub const STATS_SCRIPT_REL: &str = "scripts/stats.py";
pub const EMAIL_TYPES_SCRIPT_REL: &str = "scripts/email_types.py";
pub const EMAIL_TYPES_COMMON_SCRIPT_REL: &str = "scripts/email_types_common.py";
pub const RECIPIENTS_SCRIPT_REL: &str = "scripts/recipients.py";
pub const PEOPLE_SCRIPT_REL: &str = "scripts/people.py";
pub const RECIPIENT_COMMON_SCRIPT_REL: &str = "scripts/recipient_common.py";
pub const REDACT_INCOMING_SCRIPT_REL: &str = "scripts/redact_incoming.py";
pub const ANSWER_BANK_SCRIPT_REL: &str = "scripts/answer_bank.py";
pub const ANSWER_BANK_COMMON_SCRIPT_REL: &str = "scripts/answer_bank_common.py";
pub const HISTORY_SCRIPT_REL: &str = "scripts/history.py";
pub const SUGGEST_SCRIPT_REL: &str = "scripts/suggest.py";
pub const VOICE_CHECK_SCRIPT_REL: &str = "scripts/voice_check.py";
pub const FACT_CHECK_SCRIPT_REL: &str = "scripts/fact_check.py";
pub const REDACT_FIELD_SCRIPT_REL: &str = "scripts/redact_field.py";
pub const SUGGESTION_ANSWERS_SCRIPT_REL: &str = "scripts/suggestion_answers.py";
pub const REPLY_COVERAGE_SCRIPT_REL: &str = "scripts/reply_coverage.py";
pub const LEARNING_SCRIPT_REL: &str = "scripts/learning.py";
pub const SUGGESTION_FEEDBACK_SCRIPT_REL: &str = "scripts/suggestion_feedback.py";
pub const LESSONS_SCRIPT_REL: &str = "scripts/lessons.py";
pub const EMBEDDING_SMOKE_SCRIPT_REL: &str = "scripts/embedding_smoke.py";
pub const EMBEDDING_CATALOG_REL: &str = "embedding_models.json";
pub const TESTS_DIR_REL: &str = "tests";
pub const TEST_TIMEOUT: Duration = Duration::from_secs(120);
pub const SMOKE_TIMEOUT: Duration = Duration::from_secs(30);
pub const VENDOR_HINT: &str = "On the build machine run `python pipeline/scripts/vendor_python.py` and `python pipeline/scripts/vendor_wheels.py`, then rebuild the App.";

const PIPELINE_RESULT_PREFIX: &str = "PIPELINE_RESULT ";

/// Where the app is running: dev tree or packaged resource directory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PipelineMode {
    Dev,
    Packaged,
}

/// Resolve the pipeline root without touching the filesystem's contents.
///
/// Dev: `app/src-tauri` -> repository root -> `pipeline/`.
/// Packaged: `<resource dir>/pipeline` (Tauri bundles `pipeline/` via
/// `tauri.conf.json` resources).
pub fn resolve_pipeline_root(
    mode: PipelineMode,
    resource_dir: Option<&Path>,
    manifest_dir: &Path,
) -> PathBuf {
    match mode {
        PipelineMode::Dev => manifest_dir
            .parent()
            .and_then(Path::parent)
            .unwrap_or(manifest_dir)
            .join("pipeline"),
        PipelineMode::Packaged => match resource_dir {
            Some(dir) => dir.join("pipeline"),
            None => manifest_dir
                .parent()
                .and_then(Path::parent)
                .unwrap_or(manifest_dir)
                .join("pipeline"),
        },
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PipelinePaths {
    pipeline_root: PathBuf,
}

impl PipelinePaths {
    pub fn new(pipeline_root: PathBuf) -> Self {
        Self { pipeline_root }
    }

    pub fn root(&self) -> &Path {
        &self.pipeline_root
    }

    pub fn python_home(&self) -> PathBuf {
        self.pipeline_root.join("vendor").join("python")
    }

    pub fn python_exe(&self) -> PathBuf {
        self.pipeline_root
            .join("vendor")
            .join("python")
            .join("python.exe")
    }

    pub fn pth_file(&self) -> PathBuf {
        self.python_home().join("python313._pth")
    }

    pub fn site_packages_dir(&self) -> PathBuf {
        self.python_home().join("Lib").join("site-packages")
    }

    pub fn vendor_manifest_file(&self) -> PathBuf {
        self.site_packages_dir().join(".vendor-manifest.json")
    }

    pub fn run_tests_script(&self) -> PathBuf {
        self.pipeline_root.join("run_tests.py")
    }

    pub fn smoke_script(&self) -> PathBuf {
        self.pipeline_root.join("scripts").join("smoke.py")
    }

    pub fn pst_adapter_script(&self) -> PathBuf {
        self.pipeline_root.join("scripts").join("pst_adapter.py")
    }

    pub fn imap_adapter_script(&self) -> PathBuf {
        self.pipeline_root.join("scripts").join("imap_adapter.py")
    }

    pub fn graph_adapter_script(&self) -> PathBuf {
        self.pipeline_root.join("scripts").join("graph_adapter.py")
    }

    pub fn eml_adapter_script(&self) -> PathBuf {
        self.pipeline_root.join("scripts").join("eml_adapter.py")
    }

    pub fn gmail_takeout_adapter_script(&self) -> PathBuf {
        self.pipeline_root
            .join("scripts")
            .join("gmail_takeout_adapter.py")
    }

    pub fn thunderbird_adapter_script(&self) -> PathBuf {
        self.pipeline_root
            .join("scripts")
            .join("thunderbird_adapter.py")
    }

    pub fn mbox_file_adapter_script(&self) -> PathBuf {
        self.pipeline_root
            .join("scripts")
            .join("mbox_file_adapter.py")
    }

    pub fn parse_script(&self) -> PathBuf {
        self.pipeline_root.join("scripts").join("parse.py")
    }

    pub fn injection_scan_script(&self) -> PathBuf {
        self.pipeline_root.join("scripts").join("injection_scan.py")
    }

    pub fn redact_script(&self) -> PathBuf {
        self.pipeline_root.join("scripts").join("redact.py")
    }

    pub fn redact_audit_script(&self) -> PathBuf {
        self.pipeline_root.join("scripts").join("redact_audit.py")
    }

    pub fn run_pilot_script(&self) -> PathBuf {
        self.pipeline_root.join("scripts").join("run_pilot.py")
    }

    pub fn run_full_script(&self) -> PathBuf {
        self.pipeline_root.join("scripts").join("run_full.py")
    }

    pub fn embedding_models_script(&self) -> PathBuf {
        self.pipeline_root
            .join("scripts")
            .join("embedding_models.py")
    }

    pub fn build_index_script(&self) -> PathBuf {
        self.pipeline_root.join("scripts").join("build_index.py")
    }

    pub fn retrieve_script(&self) -> PathBuf {
        self.pipeline_root.join("scripts").join("retrieve.py")
    }

    pub fn stats_script(&self) -> PathBuf {
        self.pipeline_root.join("scripts").join("stats.py")
    }

    pub fn email_types_script(&self) -> PathBuf {
        self.pipeline_root.join("scripts").join("email_types.py")
    }

    pub fn recipients_script(&self) -> PathBuf {
        self.pipeline_root.join("scripts").join("recipients.py")
    }

    pub fn people_script(&self) -> PathBuf {
        self.pipeline_root.join("scripts").join("people.py")
    }

    pub fn redact_incoming_script(&self) -> PathBuf {
        self.pipeline_root
            .join("scripts")
            .join("redact_incoming.py")
    }

    pub fn answer_bank_script(&self) -> PathBuf {
        self.pipeline_root.join("scripts").join("answer_bank.py")
    }

    pub fn history_script(&self) -> PathBuf {
        self.pipeline_root.join("scripts").join("history.py")
    }

    pub fn suggest_script(&self) -> PathBuf {
        self.pipeline_root.join("scripts").join("suggest.py")
    }

    pub fn voice_check_script(&self) -> PathBuf {
        self.pipeline_root.join("scripts").join("voice_check.py")
    }

    pub fn fact_check_script(&self) -> PathBuf {
        self.pipeline_root.join("scripts").join("fact_check.py")
    }

    pub fn redact_field_script(&self) -> PathBuf {
        self.pipeline_root.join("scripts").join("redact_field.py")
    }

    pub fn suggestion_answers_script(&self) -> PathBuf {
        self.pipeline_root
            .join("scripts")
            .join("suggestion_answers.py")
    }

    pub fn reply_coverage_script(&self) -> PathBuf {
        self.pipeline_root.join("scripts").join("reply_coverage.py")
    }

    pub fn learning_script(&self) -> PathBuf {
        self.pipeline_root.join("scripts").join("learning.py")
    }

    pub fn suggestion_feedback_script(&self) -> PathBuf {
        self.pipeline_root
            .join("scripts")
            .join("suggestion_feedback.py")
    }

    pub fn lessons_script(&self) -> PathBuf {
        self.pipeline_root.join("scripts").join("lessons.py")
    }

    pub fn embedding_smoke_script(&self) -> PathBuf {
        self.pipeline_root
            .join("scripts")
            .join("embedding_smoke.py")
    }

    pub fn embedding_catalog_file(&self) -> PathBuf {
        self.pipeline_root.join("embedding_models.json")
    }

    pub fn tests_dir(&self) -> PathBuf {
        self.pipeline_root.join("tests")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BundleInfo {
    pub pipeline_root: String,
    pub python_exe: String,
    pub python_version: String,
    pub required_imports: Vec<String>,
    pub installed_packages: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MissingBundle {
    pub missing: Vec<String>,
    pub message: String,
    pub hint: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "status",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum PipelineBundleView {
    Ready {
        bundle: BundleInfo,
    },
    Missing {
        missing: Vec<String>,
        message: String,
        hint: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TestStatus {
    Passed,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PipelineTestReport {
    pub status: TestStatus,
    pub passed: u32,
    pub failed: u32,
    pub skipped: u32,
    pub total: u32,
    pub exit_code: Option<i32>,
    pub failed_ids: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SmokeStatus {
    Passed,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PipelineSmokeReport {
    pub status: SmokeStatus,
    pub python_version: Option<String>,
    pub sqlite_version: Option<String>,
    pub fts5: bool,
    pub workspace_roundtrip: bool,
    pub nonce_verified: bool,
    pub exit_code: Option<i32>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PipelineFailureCode {
    MissingBundle,
    WorkspaceMissing,
    InvocationFailed,
    Timeout,
    MalformedOutput,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "status",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum PipelineDiagnosticsOutcome {
    Ran {
        bundle: BundleInfo,
        tests: PipelineTestReport,
        smoke: PipelineSmokeReport,
    },
    Failure {
        code: PipelineFailureCode,
        title: String,
        message: String,
        hint: String,
        #[serde(default)]
        missing: Vec<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunError {
    Invocation(String),
    Timeout { seconds: u64 },
    Malformed(String),
}

impl RunError {
    fn into_failure(self) -> PipelineDiagnosticsOutcome {
        match self {
            RunError::Invocation(message) => PipelineDiagnosticsOutcome::Failure {
                code: PipelineFailureCode::InvocationFailed,
                title: "Pipeline could not start".to_string(),
                message,
                hint: VENDOR_HINT.to_string(),
                missing: Vec::new(),
            },
            RunError::Timeout { seconds } => PipelineDiagnosticsOutcome::Failure {
                code: PipelineFailureCode::Timeout,
                title: "Pipeline timed out".to_string(),
                message: format!("The pipeline script did not finish within {seconds} seconds."),
                hint: "Try again. If it keeps timing out, check the pipeline scripts on the build machine."
                    .to_string(),
                missing: Vec::new(),
            },
            RunError::Malformed(message) => PipelineDiagnosticsOutcome::Failure {
                code: PipelineFailureCode::MalformedOutput,
                title: "Unexpected pipeline output".to_string(),
                message,
                hint: "Re-run the pipeline tests from the build machine and check the pipeline scripts."
                    .to_string(),
                missing: Vec::new(),
            },
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
#[serde(rename_all = "camelCase")]
struct VendorManifest {
    #[serde(default)]
    schema: u32,
    #[serde(default)]
    python_version: Option<String>,
    #[serde(default)]
    requirements: Vec<String>,
    #[serde(default)]
    required_imports: Vec<RequiredImportEntry>,
    #[serde(default)]
    verified_imports: Vec<String>,
    #[serde(default)]
    installed: Vec<InstalledPackage>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
struct RequiredImportEntry {
    requirement: String,
    module: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
struct InstalledPackage {
    name: String,
    version: String,
}

fn normalize_package_name(name: &str) -> String {
    name.trim().to_ascii_lowercase().replace('_', "-")
}

fn requirement_package_name(requirement: &str) -> String {
    let name = requirement
        .split(|ch: char| {
            matches!(ch, '<' | '>' | '=' | '!' | '~' | '[' | ';') || ch.is_whitespace()
        })
        .next()
        .unwrap_or(requirement);
    normalize_package_name(name)
}

fn missing_bundle(missing: Vec<String>) -> MissingBundle {
    MissingBundle {
        message: format!(
            "The bundled Python pipeline is incomplete: {}.",
            missing.join(", ")
        ),
        missing,
        hint: VENDOR_HINT.to_string(),
    }
}

/// Verify the bundled interpreter, `._pth` site-packages enablement, vendor
/// manifest, required wheels, and pipeline scripts are all present.
pub fn verify_bundle(paths: &PipelinePaths) -> Result<BundleInfo, MissingBundle> {
    let mut missing: Vec<String> = Vec::new();

    if !paths.python_exe().is_file() {
        missing.push(PYTHON_EXE_REL.to_string());
    }

    let mut pth_ok = false;
    if paths.pth_file().is_file()
        && let Ok(content) = fs::read_to_string(paths.pth_file())
    {
        let has_site_packages = content.lines().any(|line| {
            line.trim()
                .replace('/', "\\")
                .eq_ignore_ascii_case("lib\\site-packages")
        });
        let has_import_site = content
            .lines()
            .any(|line| line.trim().eq_ignore_ascii_case("import site"));
        pth_ok = has_site_packages && has_import_site;
    }
    if !pth_ok {
        missing.push(PTH_REL.to_string());
    }

    if !paths.site_packages_dir().is_dir() {
        missing.push(SITE_PACKAGES_REL.to_string());
    }

    let mut manifest: Option<VendorManifest> = None;
    let manifest_path = paths.vendor_manifest_file();
    if !manifest_path.is_file() {
        missing.push(VENDOR_MANIFEST_REL.to_string());
    } else {
        match fs::read_to_string(&manifest_path)
            .map_err(|_| ())
            .and_then(|text| serde_json::from_str::<VendorManifest>(&text).map_err(|_| ()))
        {
            Ok(parsed) => manifest = Some(parsed),
            Err(()) => missing.push(format!("{VENDOR_MANIFEST_REL} (unreadable)")),
        }
    }

    if let Some(manifest) = &manifest {
        if manifest.schema != 1 {
            missing.push(format!("{VENDOR_MANIFEST_REL} (unsupported schema)"));
        }
        let verified: BTreeSet<&str> = manifest
            .verified_imports
            .iter()
            .map(String::as_str)
            .collect();
        let installed_names: BTreeSet<String> = manifest
            .installed
            .iter()
            .map(|package| normalize_package_name(&package.name))
            .collect();
        for entry in &manifest.required_imports {
            let import_ok = verified.contains(entry.module.as_str());
            let installed_ok =
                installed_names.contains(&requirement_package_name(&entry.requirement));
            if !import_ok || !installed_ok {
                missing.push(format!(
                    "wheel {} (import {})",
                    entry.requirement, entry.module
                ));
            }
        }
    }

    for relative in [
        RUN_TESTS_REL,
        SMOKE_SCRIPT_REL,
        PST_ADAPTER_SCRIPT_REL,
        IMAP_ADAPTER_SCRIPT_REL,
        GRAPH_ADAPTER_SCRIPT_REL,
        EML_ADAPTER_SCRIPT_REL,
        GMAIL_TAKEOUT_ADAPTER_SCRIPT_REL,
        THUNDERBIRD_ADAPTER_SCRIPT_REL,
        MBOX_FILE_ADAPTER_SCRIPT_REL,
        MBOX_COMMON_SCRIPT_REL,
        PARSE_SCRIPT_REL,
        INJECTION_SCAN_SCRIPT_REL,
        REDACT_SCRIPT_REL,
        REDACT_AUDIT_SCRIPT_REL,
        RUN_PILOT_SCRIPT_REL,
        RUN_FULL_SCRIPT_REL,
        EMBEDDING_MODELS_SCRIPT_REL,
        BUILD_INDEX_SCRIPT_REL,
        RETRIEVE_SCRIPT_REL,
        STATS_SCRIPT_REL,
        EMAIL_TYPES_SCRIPT_REL,
        EMAIL_TYPES_COMMON_SCRIPT_REL,
        RECIPIENTS_SCRIPT_REL,
        PEOPLE_SCRIPT_REL,
        RECIPIENT_COMMON_SCRIPT_REL,
        REDACT_INCOMING_SCRIPT_REL,
        ANSWER_BANK_SCRIPT_REL,
        ANSWER_BANK_COMMON_SCRIPT_REL,
        HISTORY_SCRIPT_REL,
        SUGGEST_SCRIPT_REL,
        VOICE_CHECK_SCRIPT_REL,
        FACT_CHECK_SCRIPT_REL,
        REDACT_FIELD_SCRIPT_REL,
        SUGGESTION_ANSWERS_SCRIPT_REL,
        REPLY_COVERAGE_SCRIPT_REL,
        LEARNING_SCRIPT_REL,
        SUGGESTION_FEEDBACK_SCRIPT_REL,
        LESSONS_SCRIPT_REL,
        EMBEDDING_SMOKE_SCRIPT_REL,
        EMBEDDING_CATALOG_REL,
    ] {
        if !paths.root().join(relative).is_file() {
            missing.push(relative.to_string());
        }
    }
    if !paths.tests_dir().is_dir() {
        missing.push(TESTS_DIR_REL.to_string());
    }

    if !missing.is_empty() {
        return Err(missing_bundle(missing));
    }

    let manifest = manifest.unwrap_or_default();
    Ok(BundleInfo {
        pipeline_root: paths.root().to_string_lossy().into_owned(),
        python_exe: paths.python_exe().to_string_lossy().into_owned(),
        python_version: manifest
            .python_version
            .unwrap_or_else(|| EXPECTED_PYTHON_VERSION.to_string()),
        required_imports: manifest
            .required_imports
            .iter()
            .map(|entry| entry.module.clone())
            .collect(),
        installed_packages: manifest
            .installed
            .iter()
            .map(|package| format!("{} {}", package.name, package.version))
            .collect(),
    })
}

pub fn bundle_view(paths: &PipelinePaths) -> PipelineBundleView {
    match verify_bundle(paths) {
        Ok(bundle) => PipelineBundleView::Ready { bundle },
        Err(missing) => PipelineBundleView::Missing {
            missing: missing.missing,
            message: missing.message,
            hint: missing.hint,
        },
    }
}

struct ProcessOutput {
    status_code: Option<i32>,
    stdout: String,
    stderr: String,
    timed_out: bool,
}

fn working_directory(paths: &PipelinePaths, workspace: &Path) -> PathBuf {
    if workspace.is_dir() {
        workspace.to_path_buf()
    } else {
        paths.root().to_path_buf()
    }
}

fn run_python_script(
    paths: &PipelinePaths,
    script: &Path,
    args: &[OsString],
    stdin_data: Option<&str>,
    workspace: &Path,
    timeout: Duration,
) -> Result<ProcessOutput, RunError> {
    let python = paths.python_exe();
    if !python.is_absolute() || !script.is_absolute() {
        return Err(RunError::Invocation(
            "Pipeline entry points must be invoked by absolute path.".to_string(),
        ));
    }

    let mut command = Command::new(&python);
    command.arg(script);
    for arg in args {
        command.arg(arg);
    }
    command.current_dir(working_directory(paths, workspace));
    command
        .env_remove("PYTHONPATH")
        .env_remove("PYTHONHOME")
        .env_remove("PYTHONSTARTUP")
        .env_remove("PYTHONUSERBASE")
        .env("PYTHONUTF8", "1")
        .env("PYTHONIOENCODING", "utf-8")
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .stdin(if stdin_data.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = command.spawn().map_err(|err| {
        RunError::Invocation(format!(
            "The bundled Python interpreter could not be started ({:?}).",
            err.kind()
        ))
    })?;

    if let Some(data) = stdin_data {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(data.as_bytes());
            let _ = stdin.flush();
        }
    } else {
        let _ = child.stdin.take();
    }

    let stdout_handle = child.stdout.take().map(|mut pipe| {
        thread::spawn(move || {
            let mut buffer = Vec::new();
            let _ = pipe.read_to_end(&mut buffer);
            buffer
        })
    });
    let stderr_handle = child.stderr.take().map(|mut pipe| {
        thread::spawn(move || {
            let mut buffer = Vec::new();
            let _ = pipe.read_to_end(&mut buffer);
            buffer
        })
    });

    let deadline = Instant::now() + timeout;
    let mut timed_out = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => {
                if Instant::now() >= deadline {
                    timed_out = true;
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
                thread::sleep(Duration::from_millis(10));
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
        }
    };

    let stdout = stdout_handle
        .and_then(|handle| handle.join().ok())
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .unwrap_or_default();
    let stderr = stderr_handle
        .and_then(|handle| handle.join().ok())
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .unwrap_or_default();

    Ok(ProcessOutput {
        status_code: status.and_then(|exit| exit.code()),
        stdout,
        stderr,
        timed_out,
    })
}

fn is_safe_failure_line(line: &str) -> bool {
    if line.is_empty() || line.len() > 240 {
        return false;
    }
    let Some((class, rest)) = line.split_once(" at ") else {
        return false;
    };
    if class.is_empty()
        || !class
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
    {
        return false;
    }
    let Some((file, line_number)) = rest.rsplit_once(':') else {
        return false;
    };
    if file.is_empty() || !line_number.chars().all(|ch| ch.is_ascii_digit()) {
        return false;
    }
    file.chars()
        .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-' | '<' | '>'))
}

fn extract_safe_failure_line(stderr: &str) -> Option<String> {
    stderr
        .lines()
        .rev()
        .map(str::trim)
        .find(|line| is_safe_failure_line(line))
        .map(str::to_string)
}

#[derive(Deserialize)]
struct RawRunnerResult {
    passed: u32,
    failed: u32,
    #[serde(default)]
    skipped: u32,
    total: u32,
    #[serde(default)]
    tests: Vec<RawRunnerTest>,
}

#[derive(Deserialize)]
struct RawRunnerTest {
    id: String,
    status: String,
}

/// Parse the runner's `PIPELINE_RESULT {...}` line plus the process exit code.
pub fn parse_test_runner_output(
    stdout: &str,
    exit_code: Option<i32>,
) -> Result<PipelineTestReport, RunError> {
    let Some(payload) = stdout
        .lines()
        .rev()
        .find_map(|line| line.strip_prefix(PIPELINE_RESULT_PREFIX))
    else {
        return Err(RunError::Malformed(
            "The pipeline test runner did not report a result.".to_string(),
        ));
    };
    let raw: RawRunnerResult = serde_json::from_str(payload).map_err(|_| {
        RunError::Malformed("The pipeline test runner result could not be parsed.".to_string())
    })?;
    if raw
        .passed
        .saturating_add(raw.failed)
        .saturating_add(raw.skipped)
        != raw.total
    {
        return Err(RunError::Malformed(
            "The pipeline test runner reported inconsistent counts.".to_string(),
        ));
    }
    let failed_ids: Vec<String> = raw
        .tests
        .iter()
        .filter(|test| test.status == "failed")
        .map(|test| test.id.clone())
        .collect();
    let status = if raw.failed == 0 && raw.total > 0 && exit_code == Some(0) {
        TestStatus::Passed
    } else {
        TestStatus::Failed
    };
    Ok(PipelineTestReport {
        status,
        passed: raw.passed,
        failed: raw.failed,
        skipped: raw.skipped,
        total: raw.total,
        exit_code,
        failed_ids,
    })
}

pub fn run_pipeline_tests(
    paths: &PipelinePaths,
    workspace: &Path,
    timeout: Duration,
) -> Result<PipelineTestReport, RunError> {
    let args = vec![
        OsString::from("--workspace"),
        workspace.as_os_str().to_os_string(),
    ];
    let output = run_python_script(
        paths,
        &paths.run_tests_script(),
        &args,
        None,
        workspace,
        timeout,
    )?;
    if output.timed_out {
        return Err(RunError::Timeout {
            seconds: timeout.as_secs(),
        });
    }
    let exit_code = output.status_code;
    parse_test_runner_output(&output.stdout, exit_code).map_err(|err| match err {
        RunError::Malformed(message) => {
            let detail = extract_safe_failure_line(&output.stderr);
            RunError::Malformed(match detail {
                Some(line) => format!("{message} ({line})"),
                None => message,
            })
        }
        other => other,
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawSmokeResult {
    status: String,
    nonce: String,
    python_version: String,
    sqlite_version: String,
    fts5: bool,
    workspace_roundtrip: bool,
}

fn failed_smoke_report(exit_code: Option<i32>, error: String) -> PipelineSmokeReport {
    PipelineSmokeReport {
        status: SmokeStatus::Failed,
        python_version: None,
        sqlite_version: None,
        fts5: false,
        workspace_roundtrip: false,
        nonce_verified: false,
        exit_code,
        error: Some(error),
    }
}

pub fn run_pipeline_smoke(
    paths: &PipelinePaths,
    workspace: &Path,
    nonce: &str,
    timeout: Duration,
) -> Result<PipelineSmokeReport, RunError> {
    let args = vec![
        OsString::from("--workspace"),
        workspace.as_os_str().to_os_string(),
    ];
    let request = serde_json::json!({ "nonce": nonce }).to_string();
    let output = run_python_script(
        paths,
        &paths.smoke_script(),
        &args,
        Some(&request),
        workspace,
        timeout,
    )?;
    if output.timed_out {
        return Err(RunError::Timeout {
            seconds: timeout.as_secs(),
        });
    }
    let exit_code = output.status_code;
    let safe_failure = extract_safe_failure_line(&output.stderr);
    if exit_code != Some(0) {
        let error = safe_failure.unwrap_or_else(|| {
            format!(
                "The smoke script exited with code {}.",
                exit_code
                    .map(|code| code.to_string())
                    .unwrap_or_else(|| "unknown".to_string())
            )
        });
        return Ok(failed_smoke_report(exit_code, error));
    }

    let Some(payload) = output
        .stdout
        .lines()
        .rev()
        .find(|line| !line.trim().is_empty())
    else {
        return Ok(failed_smoke_report(
            exit_code,
            safe_failure.unwrap_or_else(|| "The smoke script returned no output.".to_string()),
        ));
    };
    let raw: RawSmokeResult = match serde_json::from_str(payload) {
        Ok(parsed) => parsed,
        Err(_) => {
            return Ok(failed_smoke_report(
                exit_code,
                safe_failure
                    .unwrap_or_else(|| "The smoke script returned invalid output.".to_string()),
            ));
        }
    };

    let nonce_verified = raw.nonce == nonce;
    let mut problems: Vec<String> = Vec::new();
    if raw.status != "ok" {
        problems.push("The smoke script did not report ok.".to_string());
    }
    if !nonce_verified {
        problems.push("The smoke roundtrip did not echo the request nonce.".to_string());
    }
    if !raw.fts5 {
        problems.push("The FTS5 roundtrip failed.".to_string());
    }
    if !raw.workspace_roundtrip {
        problems.push("The Workspace file roundtrip failed.".to_string());
    }
    let passed = problems.is_empty();

    Ok(PipelineSmokeReport {
        status: if passed {
            SmokeStatus::Passed
        } else {
            SmokeStatus::Failed
        },
        python_version: Some(raw.python_version),
        sqlite_version: Some(raw.sqlite_version),
        fts5: raw.fts5,
        workspace_roundtrip: raw.workspace_roundtrip,
        nonce_verified,
        exit_code,
        error: if passed {
            None
        } else {
            Some(problems.join(" "))
        },
    })
}

/// Captured output of an additional pipeline script run through the bundled
/// interpreter (used by the Source Adapter scripts).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptRunOutput {
    pub exit_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
}

impl ScriptRunOutput {
    /// The last safe `<ErrorClass> at <file>:<line>` line on stderr, if any.
    pub fn safe_failure_line(&self) -> Option<String> {
        extract_safe_failure_line(&self.stderr)
    }
}

/// Run a pipeline script by absolute path through the embedded interpreter,
/// with isolated environment variables and piped stdout/stderr.
pub fn run_pipeline_script(
    paths: &PipelinePaths,
    script: &Path,
    args: &[OsString],
    workspace: &Path,
    timeout: Duration,
) -> Result<ScriptRunOutput, RunError> {
    let output = run_python_script(paths, script, args, None, workspace, timeout)?;
    Ok(ScriptRunOutput {
        exit_code: output.status_code,
        stdout: output.stdout,
        stderr: output.stderr,
        timed_out: output.timed_out,
    })
}

/// Like [`run_pipeline_script`], but feeds `stdin_data` to the script over a
/// pipe (used to hand network credentials to an Adapter without argv/env).
pub fn run_pipeline_script_with_stdin(
    paths: &PipelinePaths,
    script: &Path,
    args: &[OsString],
    stdin_data: &str,
    workspace: &Path,
    timeout: Duration,
) -> Result<ScriptRunOutput, RunError> {
    let output = run_python_script(paths, script, args, Some(stdin_data), workspace, timeout)?;
    Ok(ScriptRunOutput {
        exit_code: output.status_code,
        stdout: output.stdout,
        stderr: output.stderr,
        timed_out: output.timed_out,
    })
}

/// Like [`run_pipeline_script`], but invokes `on_stdout_line` for each stdout
/// line as the script produces it (used for safe progress JSON lines).
pub fn run_pipeline_script_streaming(
    paths: &PipelinePaths,
    script: &Path,
    args: &[OsString],
    workspace: &Path,
    timeout: Duration,
    on_stdout_line: &mut (dyn FnMut(&str) + Send),
) -> Result<ScriptRunOutput, RunError> {
    let python = paths.python_exe();
    if !python.is_absolute() || !script.is_absolute() {
        return Err(RunError::Invocation(
            "Pipeline entry points must be invoked by absolute path.".to_string(),
        ));
    }

    let mut command = Command::new(&python);
    command.arg(script);
    for arg in args {
        command.arg(arg);
    }
    command.current_dir(working_directory(paths, workspace));
    command
        .env_remove("PYTHONPATH")
        .env_remove("PYTHONHOME")
        .env_remove("PYTHONSTARTUP")
        .env_remove("PYTHONUSERBASE")
        .env("PYTHONUTF8", "1")
        .env("PYTHONIOENCODING", "utf-8")
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = command.spawn().map_err(|err| {
        RunError::Invocation(format!(
            "The bundled Python interpreter could not be started ({:?}).",
            err.kind()
        ))
    })?;

    let (stdout, stderr, status_code, timed_out) = thread::scope(|scope| {
        let stdout_handle = child.stdout.take().map(|stdout| {
            scope.spawn(move || {
                use std::io::BufRead;
                let mut collected = String::new();
                let mut reader = std::io::BufReader::new(stdout);
                let mut buffer: Vec<u8> = Vec::new();
                loop {
                    buffer.clear();
                    match reader.read_until(b'\n', &mut buffer) {
                        Ok(0) => break,
                        Ok(_) => {
                            let line = String::from_utf8_lossy(&buffer);
                            let trimmed = line.trim_end_matches(['\r', '\n']);
                            on_stdout_line(trimmed);
                            collected.push_str(trimmed);
                            collected.push('\n');
                        }
                        Err(_) => break,
                    }
                }
                collected
            })
        });
        let stderr_handle = child.stderr.take().map(|mut stderr| {
            scope.spawn(move || {
                let mut bytes = Vec::new();
                let _ = stderr.read_to_end(&mut bytes);
                String::from_utf8_lossy(&bytes).into_owned()
            })
        });
        let deadline = Instant::now() + timeout;
        let mut timed_out = false;
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break Some(status),
                Ok(None) => {
                    if Instant::now() >= deadline {
                        timed_out = true;
                        let _ = child.kill();
                        let _ = child.wait();
                        break None;
                    }
                    thread::sleep(Duration::from_millis(10));
                }
                Err(_) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
            }
        };
        let stdout = stdout_handle
            .and_then(|handle| handle.join().ok())
            .unwrap_or_default();
        let stderr = stderr_handle
            .and_then(|handle| handle.join().ok())
            .unwrap_or_default();
        (
            stdout,
            stderr,
            status.and_then(|exit| exit.code()),
            timed_out,
        )
    });

    Ok(ScriptRunOutput {
        exit_code: status_code,
        stdout,
        stderr,
        timed_out,
    })
}

fn generate_nonce() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    format!("{:x}-{:x}", std::process::id(), nanos)
}

fn failure_outcome(
    code: PipelineFailureCode,
    title: &str,
    message: String,
    hint: String,
) -> PipelineDiagnosticsOutcome {
    PipelineDiagnosticsOutcome::Failure {
        code,
        title: title.to_string(),
        message,
        hint,
        missing: Vec::new(),
    }
}

/// Run bundle verification, the pipeline test suite, and the smoke roundtrip
/// against an existing Workspace.
pub fn run_diagnostics(paths: &PipelinePaths, workspace: &Path) -> PipelineDiagnosticsOutcome {
    let bundle = match verify_bundle(paths) {
        Ok(bundle) => bundle,
        Err(missing) => {
            return PipelineDiagnosticsOutcome::Failure {
                code: PipelineFailureCode::MissingBundle,
                title: "Bundled Python pipeline is missing".to_string(),
                message: missing.message,
                hint: missing.hint,
                missing: missing.missing,
            };
        }
    };

    if !workspace.is_dir() {
        return failure_outcome(
            PipelineFailureCode::WorkspaceMissing,
            "Workspace not found",
            format!(
                "The Workspace folder was not found: {}",
                workspace.display()
            ),
            "Open or finish Workspace setup, then run diagnostics again.".to_string(),
        );
    }

    let tests = match run_pipeline_tests(paths, workspace, TEST_TIMEOUT) {
        Ok(report) => report,
        Err(err) => return err.into_failure(),
    };
    let smoke = match run_pipeline_smoke(paths, workspace, &generate_nonce(), SMOKE_TIMEOUT) {
        Ok(report) => report,
        Err(err) => return err.into_failure(),
    };

    PipelineDiagnosticsOutcome::Ran {
        bundle,
        tests,
        smoke,
    }
}

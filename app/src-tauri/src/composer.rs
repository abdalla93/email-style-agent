//! Composer seam: turns a writer-only request into either a fake response
//! (headless tests) or a real `opencode run --format json` subprocess call.
//!
//! The App owns the writer-only boundary. Every invocation carries the
//! deny-all writer agent spec, and the real composer writes that spec to a
//! generated `opencode.json` in an isolated temporary run directory before
//! spawning the CLI.

use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Default free OpenCode model (DeepSeek V4.1 Flash 1017, $0 while free).
pub const FREE_MODEL_ID: &str = "opencode/deepseek-v4.1-flash-free";

/// Agent ID generated in `opencode.json` and passed to `opencode run --agent`.
pub const WRITER_AGENT_ID: &str = "email-writer";

static RUN_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermissionRule {
    pub action: String,
    pub resource: String,
    pub effect: String,
}

impl PermissionRule {
    /// OpenCode V2 deny-all rule.
    pub fn deny_all() -> Self {
        Self {
            action: "*".to_string(),
            resource: "*".to_string(),
            effect: "deny".to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WriterAgentSpec {
    pub name: String,
    pub description: String,
    pub mode: String,
    pub permissions: Vec<PermissionRule>,
}

impl WriterAgentSpec {
    /// Writer-only agent: text in, text out; every tool action is denied.
    pub fn writer_only() -> Self {
        Self {
            name: WRITER_AGENT_ID.to_string(),
            description:
                "Writer-only agent for Email Style Agent: return text only, never call tools."
                    .to_string(),
            mode: "primary".to_string(),
            permissions: vec![PermissionRule::deny_all()],
        }
    }

    pub fn is_deny_all(&self) -> bool {
        self.permissions
            .iter()
            .any(|rule| rule.action == "*" && rule.resource == "*" && rule.effect == "deny")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComposerInvocation {
    pub prompt: String,
    pub model: String,
    pub agent: WriterAgentSpec,
}

impl ComposerInvocation {
    /// Build the only kind of invocation the free path allows: writer-only
    /// agent with deny-all permissions on the free OpenCode model.
    pub fn writer_only(prompt: impl Into<String>) -> Self {
        Self {
            prompt: prompt.into(),
            model: FREE_MODEL_ID.to_string(),
            agent: WriterAgentSpec::writer_only(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawComposerOutput {
    pub exit_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

/// Structured Provider failure returned by direct-HTTP fallback Composer calls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProviderErrorCode {
    MissingKey,
    AuthFailed,
    CreditsExhausted,
    RateLimited,
    Timeout,
    Network,
    MalformedResponse,
    EmptyOutput,
    CredentialStoreFailed,
    HttpError,
    InvocationFailed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderFailure {
    pub code: ProviderErrorCode,
    pub title: String,
    pub message: String,
    pub hint: Option<String>,
    pub detail: Option<String>,
    pub can_switch_to_free: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ComposerFailure {
    /// The OpenCode CLI could not be found (missing from PATH or spawn NotFound).
    OpenCodeMissing,
    /// Any other failure to prepare or spawn the CLI process.
    SpawnFailed(String),
    /// A direct-HTTP fallback Provider failure (already scrubbed of secrets).
    Provider(ProviderFailure),
}

pub trait Composer {
    fn compose(
        &self,
        invocation: &ComposerInvocation,
    ) -> Result<RawComposerOutput, ComposerFailure>;
}

/// Generate the project-local `opencode.json` that defines the writer-only
/// deny-all agent for a single OpenCode run.
pub fn generated_opencode_config(agent: &WriterAgentSpec) -> String {
    let mut agents = serde_json::Map::new();
    agents.insert(
        agent.name.clone(),
        json!({
            "description": agent.description,
            "mode": agent.mode,
            "permissions": agent.permissions,
        }),
    );
    let mut root = serde_json::Map::new();
    root.insert("agents".to_string(), Value::Object(agents));
    serde_json::to_string_pretty(&Value::Object(root))
        .expect("writer agent configuration is serializable")
}

/// Exact CLI invocation for the free path:
/// `opencode run --format json --model opencode/deepseek-v4.1-flash-free
///  --agent email-writer --archived -- <prompt>`
pub fn build_run_args(invocation: &ComposerInvocation) -> Vec<String> {
    vec![
        "run".to_string(),
        "--format".to_string(),
        "json".to_string(),
        "--model".to_string(),
        invocation.model.clone(),
        "--agent".to_string(),
        invocation.agent.name.clone(),
        "--archived".to_string(),
        "--".to_string(),
        invocation.prompt.clone(),
    ]
}

#[derive(Debug, Clone)]
pub struct OpenCodeComposer {
    binary: Option<OsString>,
}

impl Default for OpenCodeComposer {
    fn default() -> Self {
        Self { binary: None }
    }
}

impl OpenCodeComposer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_binary(binary: impl Into<OsString>) -> Self {
        Self {
            binary: Some(binary.into()),
        }
    }
}

impl Composer for OpenCodeComposer {
    fn compose(
        &self,
        invocation: &ComposerInvocation,
    ) -> Result<RawComposerOutput, ComposerFailure> {
        let binary = match &self.binary {
            Some(binary) => PathBuf::from(binary),
            None => resolve_opencode_binary().ok_or(ComposerFailure::OpenCodeMissing)?,
        };
        let run_dir = create_run_dir()?;

        let result = (|| {
            let config_path = run_dir.join("opencode.json");
            fs::write(&config_path, generated_opencode_config(&invocation.agent)).map_err(
                |err| {
                    ComposerFailure::SpawnFailed(format!(
                        "failed to write generated OpenCode config: {err}"
                    ))
                },
            )?;

            let output = Command::new(&binary)
                .args(build_run_args(invocation))
                .current_dir(&run_dir)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .output();

            match output {
                Ok(output) => Ok(RawComposerOutput {
                    exit_code: output.status.code(),
                    stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
                    stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
                }),
                Err(err) if err.kind() == ErrorKind::NotFound => {
                    Err(ComposerFailure::OpenCodeMissing)
                }
                Err(err) => Err(ComposerFailure::SpawnFailed(err.to_string())),
            }
        })();

        let _ = fs::remove_dir_all(&run_dir);
        result
    }
}

fn create_run_dir() -> Result<PathBuf, ComposerFailure> {
    let base = std::env::temp_dir().join("email-style-agent");
    fs::create_dir_all(&base).map_err(|err| {
        ComposerFailure::SpawnFailed(format!("failed to create OpenCode run directory: {err}"))
    })?;
    let pid = std::process::id();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let counter = RUN_COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = base.join(format!("opencode-run-{pid}-{nanos}-{counter}"));
    fs::create_dir_all(&dir).map_err(|err| {
        ComposerFailure::SpawnFailed(format!("failed to create OpenCode run directory: {err}"))
    })?;
    Ok(dir)
}

/// Locate the OpenCode CLI without relying on shell shims.
///
/// On Windows npm installs `opencode.cmd` (and `.ps1`/shell shim) on PATH, and
/// the `.cmd` points at `node_modules/@opencode/cli/bin/opencode.exe`. We
/// resolve that target so the App launches the real binary with no console
/// window, and fall back to the shim only if the target cannot be read.
pub fn resolve_opencode_binary() -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH");
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"));
    let extra_dirs: Vec<PathBuf> = home
        .map(|home| vec![PathBuf::from(home).join(".opencode").join("bin")])
        .unwrap_or_default();
    resolve_opencode_binary_in(path_var.as_deref(), &extra_dirs)
}

pub fn resolve_opencode_binary_in(
    path_var: Option<&OsStr>,
    extra_dirs: &[PathBuf],
) -> Option<PathBuf> {
    let path_dirs = path_var.map(std::env::split_paths).into_iter().flatten();
    for dir in path_dirs.chain(extra_dirs.iter().cloned()) {
        if let Some(found) = resolve_in_dir(&dir) {
            return Some(found);
        }
    }
    None
}

fn resolve_in_dir(dir: &Path) -> Option<PathBuf> {
    #[cfg(windows)]
    {
        const CANDIDATES: [&str; 3] = ["opencode.exe", "opencode.cmd", "opencode.bat"];
        for name in CANDIDATES {
            let candidate = dir.join(name);
            if !candidate.is_file() {
                continue;
            }
            if name.ends_with(".cmd") || name.ends_with(".bat") {
                if let Some(exe) = npm_shim_exe_target(&candidate) {
                    return Some(exe);
                }
            }
            return Some(candidate);
        }
        None
    }
    #[cfg(not(windows))]
    {
        let candidate = dir.join("opencode");
        if candidate.is_file() {
            Some(candidate)
        } else {
            None
        }
    }
}

/// npm's `.cmd` shim on Windows contains a quoted line such as
/// `"%dp0%\node_modules\@opencode\cli\bin\opencode.exe" %*`.
/// Extract that executable path when it exists.
#[cfg(windows)]
fn npm_shim_exe_target(shim: &Path) -> Option<PathBuf> {
    let content = fs::read_to_string(shim).ok()?;
    let shim_dir = shim.parent()?;
    let shim_dir_text = shim_dir.to_string_lossy();
    for token in content.split('"') {
        let trimmed = token.trim();
        if !trimmed.to_lowercase().ends_with(".exe") {
            continue;
        }
        let expanded = trimmed
            .replace("%~dp0%", &shim_dir_text)
            .replace("%dp0%", &shim_dir_text);
        let path = PathBuf::from(expanded);
        if path.is_file() {
            return Some(path);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir()
            .join("email-style-agent-tests")
            .join(format!(
                "{label}-{}-{}",
                std::process::id(),
                RUN_COUNTER.fetch_add(1, Ordering::Relaxed)
            ));
        fs::create_dir_all(&dir).expect("create temp test dir");
        dir
    }

    #[test]
    fn writer_agent_spec_has_single_v2_deny_all_rule() {
        let spec = WriterAgentSpec::writer_only();
        assert_eq!(spec.name, WRITER_AGENT_ID);
        assert_eq!(spec.mode, "primary");
        assert_eq!(spec.permissions, vec![PermissionRule::deny_all()]);
        assert!(spec.is_deny_all());
    }

    #[test]
    fn resolves_opencode_executable_from_path_dirs() {
        let dir = temp_dir("resolve-exe");
        let exe_name = if cfg!(windows) {
            "opencode.exe"
        } else {
            "opencode"
        };
        let exe = dir.join(exe_name);
        fs::write(&exe, b"fake").expect("write fake binary");

        let path_var = std::env::join_paths([&dir]).expect("join paths");
        let found = resolve_opencode_binary_in(Some(path_var.as_os_str()), &[]);
        assert_eq!(found, Some(exe));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_path_dirs_resolve_to_none() {
        let dir = temp_dir("resolve-missing");
        let path_var = std::env::join_paths([&dir]).expect("join paths");
        assert_eq!(
            resolve_opencode_binary_in(Some(path_var.as_os_str()), &[]),
            None
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[test]
    fn npm_shim_resolves_to_underlying_exe() {
        let dir = temp_dir("resolve-shim");
        let bin_dir = dir.join("node_modules").join("pkg").join("bin");
        fs::create_dir_all(&bin_dir).expect("create bin dir");
        let exe = bin_dir.join("opencode.exe");
        fs::write(&exe, b"fake").expect("write fake exe");
        let shim = dir.join("opencode.cmd");
        fs::write(
            &shim,
            "@ECHO off\r\n\"%dp0%\\node_modules\\pkg\\bin\\opencode.exe\"   %*\r\n",
        )
        .expect("write fake shim");

        assert_eq!(npm_shim_exe_target(&shim), Some(exe.clone()));
        let path_var = std::env::join_paths([&dir]).expect("join paths");
        assert_eq!(
            resolve_opencode_binary_in(Some(path_var.as_os_str()), &[]),
            Some(exe)
        );
        let _ = fs::remove_dir_all(&dir);
    }
}

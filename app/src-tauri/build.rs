use std::fs;
use std::path::{Path, PathBuf};

fn requirement_package_name(requirement: &str) -> String {
    let name = requirement
        .split(|ch: char| {
            matches!(ch, '<' | '>' | '=' | '!' | '~' | '[' | ';') || ch.is_whitespace()
        })
        .next()
        .unwrap_or(requirement);
    name.trim().to_ascii_lowercase().replace('_', "-")
}

fn normalize_package_name(name: &str) -> String {
    name.trim().to_ascii_lowercase().replace('_', "-")
}

/// Build-time gate: fail compilation clearly when the embedded Python
/// interpreter, site-packages `._pth` line, vendor manifest, or required
/// wheels are missing from the gitignored pipeline/vendor/python bundle.
fn check_pipeline_bundle(pipeline_root: &Path) {
    let mut missing: Vec<String> = Vec::new();
    let python_home = pipeline_root.join("vendor").join("python");
    let pth_path = python_home.join("python313._pth");
    let site_packages = python_home.join("Lib").join("site-packages");
    let manifest_path = site_packages.join(".vendor-manifest.json");

    for watched in [
        python_home.join("python.exe"),
        pth_path.clone(),
        manifest_path.clone(),
        pipeline_root.join("run_tests.py"),
        pipeline_root.join("scripts").join("smoke.py"),
        pipeline_root.join("scripts").join("pst_adapter.py"),
        pipeline_root.join("scripts").join("imap_adapter.py"),
        pipeline_root.join("scripts").join("graph_adapter.py"),
        pipeline_root.join("scripts").join("eml_adapter.py"),
        pipeline_root
            .join("scripts")
            .join("gmail_takeout_adapter.py"),
        pipeline_root.join("scripts").join("thunderbird_adapter.py"),
        pipeline_root.join("scripts").join("mbox_file_adapter.py"),
        pipeline_root.join("scripts").join("mbox_common.py"),
        pipeline_root.join("scripts").join("parse.py"),
        pipeline_root.join("scripts").join("injection_scan.py"),
        pipeline_root.join("scripts").join("redact.py"),
        pipeline_root.join("scripts").join("redact_audit.py"),
        pipeline_root.join("scripts").join("run_pilot.py"),
        pipeline_root.join("scripts").join("run_full.py"),
        pipeline_root.join("scripts").join("email_types.py"),
        pipeline_root.join("scripts").join("email_types_common.py"),
        pipeline_root.join("scripts").join("recipients.py"),
        pipeline_root.join("scripts").join("people.py"),
        pipeline_root.join("scripts").join("recipient_common.py"),
        pipeline_root.join("scripts").join("answer_bank.py"),
        pipeline_root.join("scripts").join("answer_bank_common.py"),
        pipeline_root.join("scripts").join("history.py"),
        pipeline_root.join("scripts").join("suggest.py"),
        pipeline_root.join("scripts").join("voice_check.py"),
        pipeline_root.join("scripts").join("fact_check.py"),
        pipeline_root.join("scripts").join("redact_field.py"),
        pipeline_root.join("scripts").join("suggestion_answers.py"),
        pipeline_root.join("scripts").join("reply_coverage.py"),
        pipeline_root.join("scripts").join("learning.py"),
        pipeline_root.join("scripts").join("suggestion_feedback.py"),
        pipeline_root.join("scripts").join("lessons.py"),
        pipeline_root.join("scripts").join("embedding_models.py"),
        pipeline_root.join("scripts").join("build_index.py"),
        pipeline_root.join("scripts").join("retrieve.py"),
        pipeline_root.join("scripts").join("embedding_smoke.py"),
        pipeline_root.join("embedding_models.json"),
    ] {
        println!("cargo:rerun-if-changed={}", watched.display());
    }

    if !python_home.join("python.exe").is_file() {
        missing.push("vendor/python/python.exe".to_string());
    }

    let mut pth_enabled = false;
    if pth_path.is_file()
        && let Ok(content) = fs::read_to_string(&pth_path)
    {
        let has_site_packages = content.lines().any(|line| {
            line.trim()
                .replace('/', "\\")
                .eq_ignore_ascii_case("lib\\site-packages")
        });
        let has_import_site = content
            .lines()
            .any(|line| line.trim().eq_ignore_ascii_case("import site"));
        pth_enabled = has_site_packages && has_import_site;
    }
    if !pth_enabled {
        missing.push("vendor/python/python313._pth (site-packages not enabled)".to_string());
    }

    if !site_packages.is_dir() {
        missing.push("vendor/python/Lib/site-packages".to_string());
    }

    if !manifest_path.is_file() {
        missing.push("vendor/python/Lib/site-packages/.vendor-manifest.json".to_string());
    } else {
        match fs::read_to_string(&manifest_path)
            .map_err(|_| ())
            .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).map_err(|_| ()))
        {
            Ok(manifest) => {
                let verified: Vec<&str> = manifest
                    .get("verifiedImports")
                    .and_then(|value| value.as_array())
                    .map(|items| items.iter().filter_map(|item| item.as_str()).collect())
                    .unwrap_or_default();
                let installed: Vec<String> = manifest
                    .get("installed")
                    .and_then(|value| value.as_array())
                    .map(|items| {
                        items
                            .iter()
                            .filter_map(|item| item.get("name").and_then(|name| name.as_str()))
                            .map(normalize_package_name)
                            .collect()
                    })
                    .unwrap_or_default();
                if let Some(required) = manifest.get("requiredImports").and_then(|v| v.as_array()) {
                    for entry in required {
                        let requirement = entry
                            .get("requirement")
                            .and_then(|value| value.as_str())
                            .unwrap_or("");
                        let module = entry
                            .get("module")
                            .and_then(|value| value.as_str())
                            .unwrap_or("");
                        let import_ok = verified.contains(&module);
                        let installed_ok =
                            installed.contains(&requirement_package_name(requirement));
                        if !import_ok || !installed_ok {
                            missing.push(format!("wheel {requirement} (import {module})"));
                        }
                    }
                }
            }
            Err(()) => missing.push(
                "vendor/python/Lib/site-packages/.vendor-manifest.json (unreadable)".to_string(),
            ),
        }
    }

    for relative in [
        "run_tests.py",
        "scripts/smoke.py",
        "scripts/pst_adapter.py",
        "scripts/imap_adapter.py",
        "scripts/graph_adapter.py",
        "scripts/eml_adapter.py",
        "scripts/gmail_takeout_adapter.py",
        "scripts/thunderbird_adapter.py",
        "scripts/mbox_file_adapter.py",
        "scripts/mbox_common.py",
        "scripts/parse.py",
        "scripts/injection_scan.py",
        "scripts/redact.py",
        "scripts/redact_audit.py",
        "scripts/run_pilot.py",
        "scripts/run_full.py",
        "scripts/email_types.py",
        "scripts/email_types_common.py",
        "scripts/recipients.py",
        "scripts/people.py",
        "scripts/recipient_common.py",
        "scripts/answer_bank.py",
        "scripts/answer_bank_common.py",
        "scripts/history.py",
        "scripts/suggest.py",
        "scripts/voice_check.py",
        "scripts/fact_check.py",
        "scripts/redact_field.py",
        "scripts/suggestion_answers.py",
        "scripts/reply_coverage.py",
        "scripts/learning.py",
        "scripts/suggestion_feedback.py",
        "scripts/lessons.py",
        "scripts/embedding_models.py",
        "scripts/build_index.py",
        "scripts/retrieve.py",
        "scripts/embedding_smoke.py",
        "embedding_models.json",
    ] {
        if !pipeline_root.join(relative).is_file() {
            missing.push(relative.to_string());
        }
    }
    if !pipeline_root.join("tests").is_dir() {
        missing.push("tests".to_string());
    }

    if !missing.is_empty() {
        panic!(
            "Bundled Python pipeline is incomplete: {}.\nRun from the repository root:\n  python pipeline/scripts/vendor_python.py\n  python pipeline/scripts/vendor_wheels.py",
            missing.join(", ")
        );
    }
}

fn main() {
    tauri_build::build();
    let manifest_dir =
        PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let pipeline_root = manifest_dir.join("..").join("..").join("pipeline");
    check_pipeline_bundle(&pipeline_root);
}

//! Shared helpers for Stage 2 integration contract tests.
//!
//! The real embedded Python pipeline test suite takes about a minute per run.
//! Stage 2 workflow-seam tests exercise the real embedded interpreter and the
//! real pilot/review/redaction scripts, but most of them only need the test
//! gate to return a passing report. `fast_test_pipeline` keeps the real
//! interpreter, vendored wheels, and scripts while replacing only
//! `run_tests.py` with an instant passing stub. One dedicated pipeline
//! diagnostics contract plus one full Stage 2 success test keep the real suite
//! covered.
#![allow(dead_code)]

use std::fs;
use std::path::Path;

use email_style_agent_lib::pipeline::{PipelineMode, PipelinePaths, resolve_pipeline_root};

pub fn repo_pipeline_paths() -> PipelinePaths {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let root = resolve_pipeline_root(PipelineMode::Dev, None, manifest_dir);
    PipelinePaths::new(root)
}

pub fn copy_dir_all(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).expect("create dir");
    for entry in fs::read_dir(src).expect("read dir") {
        let entry = entry.expect("dir entry");
        let target = dst.join(entry.file_name());
        if entry.file_type().expect("file type").is_dir() {
            copy_dir_all(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).expect("copy file");
        }
    }
}

/// Recursively copy a directory using hard links when possible (falling back
/// to regular copies). Used for the large vendored Python tree, which tests
/// treat as read-only.
pub fn link_dir_all(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).expect("create dir");
    for entry in fs::read_dir(src).expect("read dir") {
        let entry = entry.expect("dir entry");
        let target = dst.join(entry.file_name());
        if entry.file_type().expect("file type").is_dir() {
            link_dir_all(&entry.path(), &target);
        } else if fs::hard_link(entry.path(), &target).is_err() {
            fs::copy(entry.path(), target).expect("copy file");
        }
    }
}

/// Build a fast Stage 2 pipeline bundle: real embedded interpreter, wheels,
/// scripts, and model catalog, with an instant passing `run_tests.py` stub.
pub fn fast_test_pipeline(temp_root: &Path) -> PipelinePaths {
    let real_root = repo_pipeline_paths();
    let root = temp_root.join("fast-pipeline");
    link_dir_all(
        &real_root.root().join("vendor").join("python"),
        &root.join("vendor").join("python"),
    );
    copy_dir_all(&real_root.root().join("scripts"), &root.join("scripts"));
    fs::create_dir_all(root.join("tests")).expect("create tests dir");
    fs::copy(
        real_root.root().join("embedding_models.json"),
        root.join("embedding_models.json"),
    )
    .expect("copy embedding catalog");
    fs::write(
        root.join("run_tests.py"),
        "import json\nprint(\"PIPELINE_RESULT \" + json.dumps({\"failed\": 0, \"passed\": 197, \"skipped\": 0, \"total\": 197, \"tests\": []}))\n",
    )
    .expect("write fast test runner stub");
    PipelinePaths::new(root)
}

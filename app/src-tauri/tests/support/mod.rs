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
use email_style_agent_lib::sources::{
    PROVIDER_EML_FILES, PROVIDER_GMAIL_TAKEOUT, PROVIDER_IMAP, PROVIDER_MBOX_FILE,
    PROVIDER_MICROSOFT_GRAPH, PROVIDER_OUTLOOK_NEW_PST, PROVIDER_OUTLOOK_PST, PROVIDER_THUNDERBIRD,
    SourceTypeDescriptor, provider_catalog, source_type_catalog,
};

/// One expected builtin Source Type in the agreed catalog order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExpectedSourceType {
    pub id: &'static str,
    pub label: &'static str,
    pub prefix: &'static str,
    pub network: bool,
}

/// Shared expected catalog fixture for the eight Mail Source Types.
pub const EXPECTED_SOURCE_TYPES: [ExpectedSourceType; 8] = [
    ExpectedSourceType {
        id: PROVIDER_OUTLOOK_PST,
        label: "Outlook (classic desktop)",
        prefix: "outlook",
        network: false,
    },
    ExpectedSourceType {
        id: PROVIDER_OUTLOOK_NEW_PST,
        label: "Outlook (new for Windows)",
        prefix: "outlook_new",
        network: false,
    },
    ExpectedSourceType {
        id: PROVIDER_GMAIL_TAKEOUT,
        label: "Gmail / Google Workspace",
        prefix: "gmail",
        network: false,
    },
    ExpectedSourceType {
        id: PROVIDER_MBOX_FILE,
        label: "MBOX file",
        prefix: "mbox",
        network: false,
    },
    ExpectedSourceType {
        id: PROVIDER_EML_FILES,
        label: "EML files",
        prefix: "eml",
        network: false,
    },
    ExpectedSourceType {
        id: PROVIDER_THUNDERBIRD,
        label: "Thunderbird",
        prefix: "thunderbird",
        network: false,
    },
    ExpectedSourceType {
        id: PROVIDER_IMAP,
        label: "IMAP (read-only)",
        prefix: "imap",
        network: true,
    },
    ExpectedSourceType {
        id: PROVIDER_MICROSOFT_GRAPH,
        label: "Microsoft 365 / Outlook.com (read-only)",
        prefix: "graph",
        network: true,
    },
];

pub fn expected_source_type(id: &str) -> &'static ExpectedSourceType {
    EXPECTED_SOURCE_TYPES
        .iter()
        .find(|item| item.id == id)
        .unwrap_or_else(|| panic!("unknown builtin Source Type: {id}"))
}

/// Assert the complete builtin Source Type catalog: order, labels, prefixes,
/// availability, descriptions, and Network Source flags.
pub fn assert_source_type_catalog_contract() {
    let descriptors = source_type_catalog();
    assert_eq!(descriptors.len(), EXPECTED_SOURCE_TYPES.len());
    let catalog = provider_catalog();
    assert_eq!(catalog.len(), EXPECTED_SOURCE_TYPES.len());
    for (index, expected) in EXPECTED_SOURCE_TYPES.iter().enumerate() {
        let descriptor = &descriptors[index];
        assert_eq!(descriptor.id, expected.id, "descriptor order at {index}");
        assert_eq!(descriptor.label, expected.label, "descriptor label");
        assert_eq!(descriptor.prefix, expected.prefix, "descriptor prefix");
        assert_eq!(descriptor.network, expected.network, "descriptor network");
        assert!(descriptor.available, "{} must be available", expected.id);
        assert!(
            descriptor.availability_note.is_none(),
            "{} must not have a coming-later note",
            expected.id
        );
        assert!(
            !descriptor.description.trim().is_empty(),
            "{} needs a description",
            expected.id
        );
        let option = &catalog[index];
        assert_eq!(option.id, expected.id, "catalog order at {index}");
        assert_eq!(option.label, expected.label, "catalog label");
        assert_eq!(option.network, expected.network, "catalog network");
        assert!(
            option.available,
            "{} catalog entry must be available",
            expected.id
        );
        assert!(
            option.availability_note.is_none(),
            "{} catalog entry must not have a coming-later note",
            expected.id
        );
        assert!(
            !option.description.trim().is_empty(),
            "{} catalog entry needs a description",
            expected.id
        );
    }
}

/// Per-adapter assertion: this Source Type is enabled in the shared catalog
/// with its expected label/prefix/network flag (other types are checked once
/// by the shared catalog contract test).
pub fn assert_source_type_enabled_in_catalog(id: &str) -> &'static SourceTypeDescriptor {
    let expected = expected_source_type(id);
    let catalog = provider_catalog();
    let option = catalog
        .iter()
        .find(|item| item.id == id)
        .unwrap_or_else(|| panic!("{id} missing from provider catalog"));
    assert_eq!(option.label, expected.label);
    assert!(option.available, "{id} must be available");
    assert!(
        option.availability_note.is_none(),
        "{id} must not have a coming-later note"
    );
    assert_eq!(option.network, expected.network);
    let descriptor = source_type_catalog()
        .iter()
        .find(|item| item.id == id)
        .unwrap_or_else(|| panic!("{id} missing from source_type_catalog"));
    assert_eq!(descriptor.label, expected.label);
    assert_eq!(descriptor.prefix, expected.prefix);
    assert_eq!(descriptor.network, expected.network);
    assert!(descriptor.available, "{id} descriptor must be available");
    assert!(
        descriptor.availability_note.is_none(),
        "{id} descriptor must not have a coming-later note"
    );
    descriptor
}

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

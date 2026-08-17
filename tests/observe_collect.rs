mod support;

use rust_shared_cache::domain::{ArtifactKind, CargoMessage};
use rust_shared_cache::features::observe::collect_artifacts;
use std::path::PathBuf;
use support::FakeLister;

fn message(reason: &str, package_id: &str, files: &[&str]) -> CargoMessage {
    CargoMessage {
        reason: reason.to_string(),
        package_id: package_id.to_string(),
        filenames: files.iter().map(PathBuf::from).collect(),
        target_kind: vec!["lib".to_string()],
        profile_debug: true,
    }
}

// vhco:test observe.collect_artifacts -- keeps only compiler-artifact messages and turns each existing filename into an ArtifactRef
#[test]
fn collect_parses_artifact_messages() {
    let messages = vec![message(
        "compiler-artifact",
        "serde 1.0.228 (registry+https://github.com/rust-lang/crates.io-index)",
        &["/t/libserde.rlib", "/t/libserde.rmeta"],
    )];
    let lister = FakeLister {
        existing: vec![
            PathBuf::from("/t/libserde.rlib"),
            PathBuf::from("/t/libserde.rmeta"),
        ],
    };

    let collected = collect_artifacts(&messages, &lister);

    assert_eq!(collected.artifacts.len(), 2);
    assert_eq!(collected.skipped_missing, 0);
    assert_eq!(collected.artifacts[0].package_name, "serde");
    assert_eq!(collected.artifacts[0].package_version, "1.0.228");
    assert_eq!(collected.artifacts[0].kind, ArtifactKind::Rlib);
    assert_eq!(collected.artifacts[1].kind, ArtifactKind::Rmeta);
    assert_eq!(collected.artifacts[0].profile, "dev");
}

// vhco:test observe.collect_artifacts -- an artifact path that does not exist is skipped and counted, never an error
#[test]
fn collect_skips_missing_files() {
    let messages = vec![message(
        "compiler-artifact",
        "serde 1.0.228",
        &["/t/present.rlib", "/t/absent.rlib"],
    )];
    let lister = FakeLister {
        existing: vec![PathBuf::from("/t/present.rlib")],
    };

    let collected = collect_artifacts(&messages, &lister);

    assert_eq!(collected.artifacts.len(), 1);
    assert_eq!(collected.skipped_missing, 1);
}

// vhco:test observe.collect_artifacts -- unknown message kinds are ignored so a future Cargo release cannot break the observer
#[test]
fn collect_ignores_unknown_message_kinds() {
    let messages = vec![
        message("build-script-executed", "cc 1.0.0", &["/t/a.rlib"]),
        message("compiler-message", "serde 1.0.228", &["/t/a.rlib"]),
        message("some-future-kind", "x 1.0.0", &["/t/a.rlib"]),
        message("compiler-artifact", "serde 1.0.228", &["/t/a.rlib"]),
    ];
    let lister = FakeLister {
        existing: vec![PathBuf::from("/t/a.rlib")],
    };

    let collected = collect_artifacts(&messages, &lister);

    assert_eq!(
        collected.artifacts.len(),
        1,
        "only compiler-artifact counts"
    );
}

// vhco:test observe.collect_artifacts -- both the classic and PackageIdSpec spellings of a package id parse to name and version
#[test]
fn collect_parses_both_package_id_spellings() {
    let classic = message(
        "compiler-artifact",
        "serde 1.0.228 (registry+https://github.com/rust-lang/crates.io-index)",
        &["/t/a.rlib"],
    );
    let modern = message(
        "compiler-artifact",
        "registry+https://github.com/rust-lang/crates.io-index#serde@1.0.228",
        &["/t/a.rlib"],
    );
    let lister = FakeLister {
        existing: vec![PathBuf::from("/t/a.rlib")],
    };

    for m in [classic, modern] {
        let collected = collect_artifacts(&[m], &lister);
        assert_eq!(collected.artifacts[0].package_name, "serde");
        assert_eq!(collected.artifacts[0].package_version, "1.0.228");
    }
}

// vhco:test observe.collect_artifacts -- an empty message stream yields an empty result rather than an error
#[test]
fn collect_handles_empty_stream() {
    let lister = FakeLister { existing: vec![] };
    let collected = collect_artifacts(&[], &lister);
    assert!(collected.artifacts.is_empty());
    assert_eq!(collected.skipped_missing, 0);
}

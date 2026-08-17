mod support;

use rust_shared_cache::domain::{
    BuildKey, CachePolicy, KeyDecision, Manifest, OutputFile, OutputRole, ParsedInvocation,
    UncacheableReason,
};
use rust_shared_cache::features::cache::{
    decide_cacheability, plan_restore, plan_store, ports::BundleStore, verify_hit,
};
use rust_shared_cache::infra::BundleStoreFs;
use std::path::PathBuf;

fn output(name: &str, role: OutputRole) -> OutputFile {
    OutputFile {
        role,
        relative_name: name.into(),
        size: 10,
        mode: 0o644,
    }
}

// vhco:test cache.plan_store -- every produced artifact is captured, so a restore can satisfy the emit set
#[test]
fn store_plan_captures_artifacts() {
    let parsed = ParsedInvocation {
        crate_name: "serde".into(),
        out_dir: PathBuf::from("/p/deps"),
        ..Default::default()
    };
    let produced = vec![
        output("libserde.rlib", OutputRole::Rlib),
        output("libserde.rmeta", OutputRole::Rmeta),
    ];
    let plan = plan_store(&BuildKey::new("k"), &parsed, &produced);
    assert_eq!(plan.files.len(), 2);
    assert_eq!(plan.crate_name, "serde");
}

// vhco:test cache.plan_store -- a .d file is never cached, because it records absolute paths into the project that produced it
#[test]
fn store_plan_excludes_dep_info() {
    let parsed = ParsedInvocation {
        out_dir: PathBuf::from("/p/deps"),
        ..Default::default()
    };
    let produced = vec![
        output("libserde.rlib", OutputRole::Rlib),
        output("serde.d", OutputRole::DepInfo),
    ];
    let plan = plan_store(&BuildKey::new("k"), &parsed, &produced);
    assert_eq!(plan.files.len(), 1);
    assert_eq!(plan.files[0].relative_name, "libserde.rlib");
}

// vhco:test cache.plan_restore -- cached files are placed into THIS invocation's output directory, which is what lets one entry serve any project
#[test]
fn restore_plan_reconstructs_paths() {
    let manifest = Manifest {
        schema_version: BuildKey::SCHEMA_VERSION,
        build_key: BuildKey::new("k"),
        crate_name: "serde".into(),
        outputs: vec![output("libserde.rlib", OutputRole::Rlib)],
    };
    let plan = plan_restore(&manifest, &PathBuf::from("/other/project/deps"));
    assert_eq!(
        plan.placements[0].destination,
        PathBuf::from("/other/project/deps/libserde.rlib")
    );
}

// vhco:test cache.plan_restore -- the stored file mode is preserved, because an executable that loses its executable bit breaks the build
#[test]
fn restore_plan_preserves_mode() {
    let manifest = Manifest {
        schema_version: BuildKey::SCHEMA_VERSION,
        build_key: BuildKey::new("k"),
        crate_name: "x".into(),
        outputs: vec![OutputFile {
            role: OutputRole::Binary,
            relative_name: "build-script-build".into(),
            size: 1,
            mode: 0o755,
        }],
    };
    let plan = plan_restore(&manifest, &PathBuf::from("/p"));
    assert_eq!(plan.placements[0].mode, 0o755);
}

// vhco:test cache.decide_cacheability -- a result the classifier already refused is never stored
#[test]
fn refused_invocation_is_not_stored() {
    let decision = KeyDecision::refuse(UncacheableReason::WorkspaceLocal);
    let outcome = decide_cacheability(&decision, 5_000, &CachePolicy::default());
    assert!(!outcome.store);
}

// vhco:test cache.decide_cacheability -- an invocation faster than the threshold is not stored, because hashing it costs more than recompiling it
#[test]
fn fast_invocation_is_not_stored() {
    let outcome = decide_cacheability(&KeyDecision::cacheable(), 10, &CachePolicy::default());
    assert!(!outcome.store);
    assert_eq!(outcome.reason, Some(UncacheableReason::BelowThreshold));
}

// vhco:test cache.decide_cacheability -- a slow invocation is worth storing
#[test]
fn slow_invocation_is_stored() {
    let outcome = decide_cacheability(&KeyDecision::cacheable(), 5_000, &CachePolicy::default());
    assert!(outcome.store);
}

// vhco:test cache.decide_cacheability -- read-only mode consumes the cache but never writes it
#[test]
fn read_only_never_stores() {
    let policy = CachePolicy {
        read_only: true,
        ..CachePolicy::default()
    };
    let outcome = decide_cacheability(&KeyDecision::cacheable(), 5_000, &policy);
    assert!(!outcome.store);
}

// vhco:test cache.verify_hit -- identical outputs verify clean
#[test]
fn identical_outputs_verify() {
    let files = vec![output("a.rlib", OutputRole::Rlib)];
    let bytes = vec![b"same".to_vec()];
    let verdict = verify_hit(&files, &bytes, &files, &bytes);
    assert!(verdict.identical);
}

// vhco:test cache.verify_hit -- differing bytes are a divergence and the offending file is named
#[test]
fn differing_bytes_are_reported() {
    let files = vec![output("a.rlib", OutputRole::Rlib)];
    let verdict = verify_hit(&files, &[b"one".to_vec()], &files, &[b"two".to_vec()]);
    assert!(!verdict.identical);
    assert_eq!(verdict.first_divergence.as_deref(), Some("a.rlib"));
}

// vhco:test cache.verify_hit -- a differing output SET is itself a divergence, not a detail
#[test]
fn differing_output_set_is_a_divergence() {
    let restored = vec![output("a.rlib", OutputRole::Rlib)];
    let recompiled = vec![
        output("a.rlib", OutputRole::Rlib),
        output("b.rmeta", OutputRole::Rmeta),
    ];
    let verdict = verify_hit(
        &restored,
        &[b"x".to_vec()],
        &recompiled,
        &[b"x".to_vec(), b"y".to_vec()],
    );
    assert!(!verdict.identical);
}

// vhco:test cache.verify_hit -- dep-info differences are ignored, because those files are regenerated per project by design
#[test]
fn dep_info_differences_are_not_divergences() {
    let restored = vec![
        output("a.rlib", OutputRole::Rlib),
        output("a.d", OutputRole::DepInfo),
    ];
    let recompiled = restored.clone();
    let verdict = verify_hit(
        &restored,
        &[b"same".to_vec(), b"project-a-paths".to_vec()],
        &recompiled,
        &[b"same".to_vec(), b"project-b-paths".to_vec()],
    );
    assert!(
        verdict.identical,
        "a .d difference must not be a divergence"
    );
}

// vhco:test cache.plan_store -- a stored entry round-trips through the real filesystem store
#[test]
fn store_and_restore_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let out_dir = dir.path().join("deps");
    let restore_dir = dir.path().join("other");
    std::fs::create_dir_all(&out_dir).unwrap();
    std::fs::create_dir_all(&restore_dir).unwrap();
    std::fs::write(out_dir.join("libx.rlib"), b"artifact-bytes").unwrap();

    let store = BundleStoreFs::new(dir.path().join("cache"));
    let key = BuildKey::new("abcdef0123456789");
    let parsed = ParsedInvocation {
        crate_name: "x".into(),
        out_dir: out_dir.clone(),
        ..Default::default()
    };
    let produced = vec![OutputFile {
        role: OutputRole::Rlib,
        relative_name: "libx.rlib".into(),
        size: 14,
        mode: 0o644,
    }];

    store.store(&plan_store(&key, &parsed, &produced)).unwrap();

    let manifest = store.load_manifest(&key).expect("manifest");
    store
        .restore(&plan_restore(&manifest, &restore_dir))
        .unwrap();

    assert_eq!(
        std::fs::read(restore_dir.join("libx.rlib")).unwrap(),
        b"artifact-bytes"
    );
}

// vhco:test cache.plan_restore -- an entry missing a file is treated as a miss rather than producing a partial restore
#[test]
fn incomplete_entry_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let out_dir = dir.path().join("deps");
    std::fs::create_dir_all(&out_dir).unwrap();
    std::fs::write(out_dir.join("libx.rlib"), b"bytes").unwrap();

    let store = BundleStoreFs::new(dir.path().join("cache"));
    let key = BuildKey::new("abcdef0123456789");
    let parsed = ParsedInvocation {
        crate_name: "x".into(),
        out_dir: out_dir.clone(),
        ..Default::default()
    };
    let produced = vec![OutputFile {
        role: OutputRole::Rlib,
        relative_name: "libx.rlib".into(),
        size: 5,
        mode: 0o644,
    }];
    store.store(&plan_store(&key, &parsed, &produced)).unwrap();

    // Simulate a damaged entry.
    let manifest = store.load_manifest(&key).unwrap();
    let entry_file = dir
        .path()
        .join("cache/invocations/ab/abcdef0123456789/files/libx.rlib");
    std::fs::remove_file(&entry_file).unwrap();

    let result = store.restore(&plan_restore(&manifest, &dir.path().join("dest")));
    assert!(result.is_err(), "a partial entry must not be restored");
}

// vhco:test cache.plan_store -- an entry written under a different schema version is never reused
#[test]
fn schema_version_mismatch_is_ignored() {
    let dir = tempfile::tempdir().unwrap();
    let store = BundleStoreFs::new(dir.path().join("cache"));
    let key = BuildKey::new("abcdef0123456789");
    let entry = dir.path().join("cache/invocations/ab/abcdef0123456789");
    std::fs::create_dir_all(&entry).unwrap();
    std::fs::write(
        entry.join("manifest.json"),
        r#"{"schema_version":999,"build_key":{"hex":"abcdef0123456789"},"crate_name":"x","outputs":[]}"#,
    )
    .unwrap();

    assert!(store.load_manifest(&key).is_none());
}

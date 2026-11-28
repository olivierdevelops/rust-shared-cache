mod support;

use rust_shared_cache::domain::{
    BuildKey, CachePolicy, KeyDecision, Manifest, OutputFile, OutputRole, ParsedInvocation,
    Strategy, UncacheableReason,
};
use rust_shared_cache::features::cache::{
    check_integrity, decide_cacheability, plan_restore, plan_store, ports::BundleStore, verify_hit,
};
use rust_shared_cache::infra::BundleStoreFs;
use std::path::PathBuf;

fn output(name: &str, role: OutputRole) -> OutputFile {
    OutputFile {
        role,
        relative_name: name.into(),
        size: 10,
        mode: 0o644,
        digest: String::new(),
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
            digest: String::new(),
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
    let policy = CachePolicy {
        minimum_compile_time_ms: 250,
        ..CachePolicy::default()
    };
    let outcome = decide_cacheability(&KeyDecision::cacheable(), 10, &policy);
    assert!(!outcome.store);
    assert_eq!(outcome.reason, Some(UncacheableReason::BelowThreshold));
}

// vhco:test cache.decide_cacheability -- with the default threshold of 0 even a very fast compile is stored, because storing is now a hard link and refusing it cost disk and hits
#[test]
fn default_policy_stores_a_fast_invocation() {
    let outcome = decide_cacheability(&KeyDecision::cacheable(), 3, &CachePolicy::default());
    assert!(outcome.store);
    assert_eq!(outcome.reason, None);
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
        digest: String::new(),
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
        digest: String::new(),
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

// ---- N4a: link ingest, digests, integrity ----------------------------------------------------

/// A temp cache plus a producer out-dir holding one artifact, stored under `strategy`.
fn stored_entry(strategy: Strategy) -> (tempfile::TempDir, BundleStoreFs, BuildKey, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let out_dir = dir.path().join("deps");
    std::fs::create_dir_all(&out_dir).unwrap();
    std::fs::write(out_dir.join("libx.rlib"), b"artifact-bytes").unwrap();
    let store = BundleStoreFs::with_strategy(dir.path().join("cache"), strategy);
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
        digest: String::new(),
    }];
    store.store(&plan_store(&key, &parsed, &produced)).unwrap();
    (dir, store, key, out_dir)
}

fn cached_file(dir: &tempfile::TempDir) -> PathBuf {
    dir.path()
        .join("cache/invocations/ab/abcdef0123456789/files/libx.rlib")
}

// vhco:test cache.plan_store -- storing a miss under the hardlink strategy makes the cache entry the producer's own file, so the bytes exist once on disk instead of twice
#[test]
fn hardlink_ingest_shares_the_producers_inode() {
    use std::os::unix::fs::MetadataExt;
    let (dir, _store, _key, out_dir) = stored_entry(Strategy::Hardlink);
    let produced = std::fs::metadata(out_dir.join("libx.rlib")).unwrap();
    let cached = std::fs::metadata(cached_file(&dir)).unwrap();
    assert_eq!(produced.ino(), cached.ino(), "one inode, two names");
    assert_eq!(cached.nlink(), 2);
}

// vhco:test cache.plan_store -- the copy strategy still gives the cache its own file, so RUST_CACHE_MATERIALIZE=copy fully disables link ingest
#[test]
fn copy_ingest_keeps_separate_inodes() {
    use std::os::unix::fs::MetadataExt;
    let (dir, _store, _key, out_dir) = stored_entry(Strategy::Copy);
    let produced = std::fs::metadata(out_dir.join("libx.rlib")).unwrap();
    let cached = std::fs::metadata(cached_file(&dir)).unwrap();
    assert_ne!(produced.ino(), cached.ino());
    assert_eq!(cached.nlink(), 1);
}

// vhco:test cache.plan_store -- every stored output records the BLAKE3 digest of its bytes, which is what makes an entry verifiable at restore
#[test]
fn stored_manifest_carries_a_digest_per_output() {
    let (_dir, store, key, _out) = stored_entry(Strategy::Copy);
    let manifest = store.load_manifest(&key).unwrap();
    assert_eq!(manifest.schema_version, BuildKey::SCHEMA_VERSION);
    assert_eq!(manifest.outputs.len(), 1);
    assert_eq!(
        manifest.outputs[0].digest,
        blake3::hash(b"artifact-bytes").to_hex().to_string()
    );
}

// vhco:test cache.plan_store -- a v4 manifest has no digest to verify against, so it is ignored and never misread
#[test]
fn schema_four_manifest_is_ignored() {
    let dir = tempfile::tempdir().unwrap();
    let store = BundleStoreFs::new(dir.path().join("cache"));
    let entry = dir.path().join("cache/invocations/ab/abcdef0123456789");
    std::fs::create_dir_all(&entry).unwrap();
    std::fs::write(
        entry.join("manifest.json"),
        r#"{"schema_version":4,"build_key":{"hex":"abcdef0123456789"},"crate_name":"x","outputs":[{"role":"Rlib","relative_name":"libx.rlib","size":1,"mode":420}]}"#,
    )
    .unwrap();
    assert!(store
        .load_manifest(&BuildKey::new("abcdef0123456789"))
        .is_none());
}

// vhco:test cache.plan_store -- T-08 (PROP-2026-0007) and T-13 (PROP-2026-0005): complete, digest-carrying manifests of schema 5 (v0.3.5..v0.3.7) and schema 6 (v0.3.8) are never served under schema 7 — schema 6 closure records held other projects' absolute OUT_DIR paths (INC-2026-0005)
#[test]
fn schema_six_manifest_is_ignored() {
    assert_eq!(BuildKey::SCHEMA_VERSION, 7);
    for old_schema in [5, 6] {
        let dir = tempfile::tempdir().unwrap();
        let store = BundleStoreFs::new(dir.path().join("cache"));
        let entry = dir.path().join("cache/invocations/ab/abcdef0123456789");
        std::fs::create_dir_all(entry.join("files")).unwrap();
        std::fs::write(entry.join("files/libx.rlib"), b"x").unwrap();
        let digest = blake3::hash(b"x").to_hex().to_string();
        std::fs::write(
            entry.join("manifest.json"),
            format!(
                r#"{{"schema_version":{old_schema},"build_key":{{"hex":"abcdef0123456789"}},"crate_name":"x","outputs":[{{"role":"Rlib","relative_name":"libx.rlib","size":1,"mode":420,"digest":"{digest}"}}]}}"#
            ),
        )
        .unwrap();
        assert!(
            store
                .load_manifest(&BuildKey::new("abcdef0123456789"))
                .is_none(),
            "schema {old_schema} manifest was served"
        );
    }
}

fn expected(name: &str, digest: &str) -> OutputFile {
    OutputFile {
        role: OutputRole::Rlib,
        relative_name: name.into(),
        size: 1,
        mode: 0o644,
        digest: digest.into(),
    }
}

// vhco:test cache.check_integrity -- an entry whose files all still match their recorded digests is intact
#[test]
fn matching_digests_are_intact() {
    let verdict = check_integrity(
        &[expected("a", "11"), expected("b", "22")],
        &vec![
            ("a".into(), Some("11".into())),
            ("b".into(), Some("22".into())),
        ],
    );
    assert!(verdict.intact);
    assert_eq!(verdict.first_mismatch, None);
}

// vhco:test cache.check_integrity -- a changed, missing or unreadable file, an unexpected extra file, and an empty recorded digest each fail the check and name the first offender in manifest order
#[test]
fn any_disagreement_is_a_mismatch() {
    // one differs: names the first failing file in manifest order
    let changed = check_integrity(
        &[expected("a", "11"), expected("b", "22")],
        &vec![
            ("a".into(), Some("11".into())),
            ("b".into(), Some("XX".into())),
        ],
    );
    assert_eq!(
        (changed.intact, changed.first_mismatch.as_deref()),
        (false, Some("b"))
    );

    // unreadable (None digest)
    let unreadable = check_integrity(&[expected("a", "11")], &vec![("a".into(), None)]);
    assert_eq!(unreadable.first_mismatch.as_deref(), Some("a"));

    // expected file never hashed
    let missing = check_integrity(
        &[expected("a", "11"), expected("b", "22")],
        &vec![("a".into(), Some("11".into()))],
    );
    assert_eq!(missing.first_mismatch.as_deref(), Some("b"));

    // a hashed file the manifest does not name
    let extra = check_integrity(
        &[expected("a", "11")],
        &vec![
            ("a".into(), Some("11".into())),
            ("z".into(), Some("99".into())),
        ],
    );
    assert_eq!(extra.first_mismatch.as_deref(), Some("z"));

    // a manifest with no recorded digest can never verify
    let blank = check_integrity(&[expected("a", "")], &vec![("a".into(), Some("".into()))]);
    assert!(!blank.intact);
}

// vhco:test cache.check_integrity -- a file modified in place after storing is detected, which is the exposure link ingest adds: the cache object IS the producer's file
#[test]
fn in_place_modification_of_a_linked_entry_is_detected() {
    use std::io::Write;
    let (dir, store, key, out_dir) = stored_entry(Strategy::Hardlink);
    let manifest = store.load_manifest(&key).unwrap();
    let names: Vec<String> = manifest
        .outputs
        .iter()
        .map(|o| o.relative_name.clone())
        .collect();

    let before = check_integrity(&manifest.outputs, &store.digest_outputs(&key, &names));
    assert!(before.intact);

    // The producing project rewrites its artifact IN PLACE (same inode, not a rename).
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .open(out_dir.join("libx.rlib"))
        .unwrap();
    file.write_all(b"TAMPERED-bytes").unwrap();
    drop(file);
    assert_eq!(
        std::fs::read(cached_file(&dir)).unwrap(),
        b"TAMPERED-bytes",
        "shared inode"
    );

    let after = check_integrity(&manifest.outputs, &store.digest_outputs(&key, &names));
    assert!(!after.intact);
    assert_eq!(after.first_mismatch.as_deref(), Some("libx.rlib"));
}

// vhco:test cache.check_integrity -- a rejected entry can be discarded, and discarding something already gone still reports success
#[test]
fn discard_removes_the_entry() {
    let (dir, store, key, _out) = stored_entry(Strategy::Copy);
    assert!(store.load_manifest(&key).is_some());
    assert!(store.discard(&key));
    assert!(!cached_file(&dir).exists());
    assert!(store.load_manifest(&key).is_none());
    assert!(
        store.discard(&key),
        "discarding an absent entry is not a failure"
    );
}

// vhco:test cache.plan_store -- a store that cannot place a file fails cleanly and leaves no staging directory or manifest behind
#[test]
fn failed_store_leaves_nothing_visible() {
    let dir = tempfile::tempdir().unwrap();
    let store = BundleStoreFs::with_strategy(dir.path().join("cache"), Strategy::Hardlink);
    let key = BuildKey::new("abcdef0123456789");
    let parsed = ParsedInvocation {
        crate_name: "x".into(),
        out_dir: dir.path().join("does-not-exist"),
        ..Default::default()
    };
    let produced = vec![OutputFile {
        role: OutputRole::Rlib,
        relative_name: "libx.rlib".into(),
        size: 1,
        mode: 0o644,
        digest: String::new(),
    }];
    let result = store.store(&plan_store(&key, &parsed, &produced));
    assert!(result.is_err());
    assert!(store.load_manifest(&key).is_none());
    assert!(!dir
        .path()
        .join("cache/invocations/ab/abcdef0123456789.staging")
        .exists());
}

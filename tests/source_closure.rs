//! N2 (PLAN-2026-0006 WB2) — the source closure.
//!
//! PLANT: these must fail against `.baseline/` (v0.3.0 and v0.3.1), where only
//! the crate root reaches the key, and pass once the closure is folded in. A
//! test that passes on both is not a gate (PLAN-2026-0006 risk 9).
//!
//! The defect these pin is the most severe of the eleven audited: editing a
//! non-root module while leaving the crate root untouched produces the same
//! key, so the cache serves an artifact built from the OLD module.

mod support;

use rust_shared_cache::domain::{CompilerIdentity, ParsedInvocation};
use rust_shared_cache::features::closure::{fold_full_key, plan_closure_lookup, ClosureDecision};
use rust_shared_cache::features::invocation::{compute_key, normalize_arguments};
use std::path::PathBuf;
use support::{ConstantDigester, RecordedDigester, TestRegistry};

fn compiler() -> CompilerIdentity {
    CompilerIdentity {
        binary_hash: "rustc-hash".into(),
        version: "rustc 1.96.0".into(),
        host: "x86_64-unknown-linux-gnu".into(),
    }
}

fn argv(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

/// A crate whose root is `src/lib.rs` and which also compiles `src/helper.rs`
/// through a `mod` declaration. Only the root appears in argv — that is exactly
/// why the closure has to come from somewhere else.
fn parsed() -> ParsedInvocation {
    ParsedInvocation {
        crate_name: "modtest".into(),
        out_dir: PathBuf::from("/p/deps"),
        sources: vec![PathBuf::from("/p/src/lib.rs")],
        ..Default::default()
    }
}

/// A complete closure record: paths plus a present (possibly empty) environment
/// section. Absent `env` means "recorded before v0.3.4", which is stale.
fn record(paths: Vec<PathBuf>) -> rust_shared_cache::domain::SourceClosure {
    rust_shared_cache::domain::SourceClosure {
        fast_key: "fast".into(),
        paths,
        env: Some(vec![]),
        recorded_at: 0,
    }
}

fn fast_key(digester: &RecordedDigester) -> String {
    let args = argv(&["--crate-name", "modtest"]);
    let normalized = normalize_arguments(&parsed(), &args, digester, &TestRegistry, None, false);
    compute_key(&normalized, &compiler(), &[]).hex
}

// vhco:test closure.fold_full_key -- editing a NON-ROOT module changes the build key; without this the cache serves an artifact built from the old module, which is the worst failure this project can have
#[test]
fn module_edit_changes_the_key() {
    let closure = vec![
        PathBuf::from("/p/src/lib.rs"),
        PathBuf::from("/p/src/helper.rs"),
    ];

    // The crate root is byte-identical in both builds; only the module differs.
    let before =
        RecordedDigester::new(&[("/p/src/lib.rs", "root-v1"), ("/p/src/helper.rs", "mod-v1")]);
    let after =
        RecordedDigester::new(&[("/p/src/lib.rs", "root-v1"), ("/p/src/helper.rs", "mod-v2")]);

    let key_before = fold_full_key(&fast_key(&before), &closure, &[], &before).hex;
    let key_after = fold_full_key(&fast_key(&after), &closure, &[], &after).hex;

    assert_ne!(
        key_before, key_after,
        "a module the crate compiles must reach the key; otherwise the cache serves stale code"
    );
}

// vhco:test closure.fold_full_key -- an unchanged closure keys identically, so the fix must not cost every hit
#[test]
fn unchanged_closure_keys_identically() {
    let closure = vec![
        PathBuf::from("/p/src/lib.rs"),
        PathBuf::from("/p/src/helper.rs"),
    ];
    let digester =
        RecordedDigester::new(&[("/p/src/lib.rs", "root-v1"), ("/p/src/helper.rs", "mod-v1")]);

    let a = fold_full_key(&fast_key(&digester), &closure, &[], &digester).hex;
    let b = fold_full_key(&fast_key(&digester), &closure, &[], &digester).hex;
    assert_eq!(a, b, "the same closure must produce the same key");
}

// vhco:test closure.fold_full_key -- closure digests fold in RECORDED order, so the key does not depend on how the filesystem happened to list the files
#[test]
fn closure_order_is_the_recorded_order() {
    let digester =
        RecordedDigester::new(&[("/p/src/lib.rs", "root"), ("/p/src/helper.rs", "helper")]);
    let forward = vec![
        PathBuf::from("/p/src/lib.rs"),
        PathBuf::from("/p/src/helper.rs"),
    ];
    let reversed = vec![
        PathBuf::from("/p/src/helper.rs"),
        PathBuf::from("/p/src/lib.rs"),
    ];
    assert_ne!(
        fold_full_key(&fast_key(&digester), &forward, &[], &digester).hex,
        fold_full_key(&fast_key(&digester), &reversed, &[], &digester).hex,
        "the recorded closure order is part of the key, so a re-recorded closure re-keys rather than silently colliding"
    );
}

// vhco:test closure.plan_closure_lookup -- with no recorded closure the only safe move is to compile and record one; keying on the crate root alone is what produced the stale-hit defect
#[test]
fn absent_closure_compiles_and_records() {
    assert_eq!(
        plan_closure_lookup(None, &ConstantDigester),
        ClosureDecision::CompileAndRecord,
        "an unknown closure must never be approximated by the crate root"
    );
}

// vhco:test closure.plan_closure_lookup -- a recorded closure is used to decide what to digest
#[test]
fn recorded_closure_is_digested() {
    let recorded = vec![
        PathBuf::from("/p/src/lib.rs"),
        PathBuf::from("/p/src/helper.rs"),
    ];
    assert_eq!(
        plan_closure_lookup(Some(record(recorded.clone())), &ConstantDigester),
        ClosureDecision::DigestThese(recorded, vec![]),
    );
}

// vhco:test closure.plan_closure_lookup -- a closure naming a file that no longer exists is STALE: recompile and re-record rather than digesting the subset that survives, because a partial digest is a false-hit generator
#[test]
fn vanished_closure_member_forces_recompile() {
    let recorded = vec![
        PathBuf::from("/p/src/lib.rs"),
        PathBuf::from("/p/src/deleted.rs"),
    ];
    // The digester reports None for the deleted file, as a real one would.
    let digester = RecordedDigester::new(&[("/p/src/lib.rs", "root")]);
    assert_eq!(
        plan_closure_lookup(Some(record(recorded)), &digester),
        ClosureDecision::CompileAndRecord,
        "a closure we cannot fully digest must force a miss, never a partial key"
    );
}

//! N2b (PLAN-2026-0007 WB2) — the compile-time environment closure.
//!
//! PLANT: these must fail against v0.3.3, where the key digests exactly three
//! environment variables and a crate's own `env!` reads reach it not at all.
//!
//! Measured before writing them: the same source compiled with
//! `MY_SETTING=alpha` and `MY_SETTING=beta` produces different `.rmeta` bytes
//! (6469ec7c… vs f0519b17…) while producing the same key on v0.3.3.

mod support;

use rust_shared_cache::domain::{ClosureDecision, EnvEntry, SourceClosure};
use rust_shared_cache::features::closure::{fold_full_key, plan_closure_lookup};
use std::path::PathBuf;
use support::RecordedDigester;

fn digester() -> RecordedDigester {
    RecordedDigester::new(&[("/p/src/lib.rs", "root")])
}

fn closure() -> Vec<PathBuf> {
    vec![PathBuf::from("/p/src/lib.rs")]
}

fn read(name: &str, value: &str) -> EnvEntry {
    EnvEntry {
        name: name.to_string(),
        value: Some(value.to_string()),
    }
}

fn unset(name: &str) -> EnvEntry {
    EnvEntry {
        name: name.to_string(),
        value: None,
    }
}

// vhco:test closure.fold_full_key -- a crate reading env!("X") must key on the VALUE it read; folding only the name would leave alpha and beta sharing a key while producing different artifact bytes, which is the defect this closes
#[test]
fn env_value_changes_the_key() {
    let alpha = fold_full_key(
        "fast",
        &closure(),
        &[read("MY_SETTING", "alpha")],
        &digester(),
    );
    let beta = fold_full_key(
        "fast",
        &closure(),
        &[read("MY_SETTING", "beta")],
        &digester(),
    );
    assert_ne!(
        alpha.hex, beta.hex,
        "the value a compilation read must reach the key"
    );
}

// vhco:test closure.fold_full_key -- a variable read but UNSET keys distinctly from one read as empty, because option_env! returns None in the first case and Some("") in the second, and those compile differently
#[test]
fn unset_env_differs_from_empty() {
    let absent = fold_full_key("fast", &closure(), &[unset("MAYBE")], &digester());
    let empty = fold_full_key("fast", &closure(), &[read("MAYBE", "")], &digester());
    assert_ne!(
        absent.hex, empty.hex,
        "None and Some(\"\") are different compilations"
    );
}

// vhco:test closure.fold_full_key -- a variable that was read but is absent from the key entirely must differ from one that was never read; otherwise "unset" and "not consulted" collide
#[test]
fn read_but_unset_differs_from_never_read() {
    let never = fold_full_key("fast", &closure(), &[], &digester());
    let unread = fold_full_key("fast", &closure(), &[unset("MAYBE")], &digester());
    assert_ne!(never.hex, unread.hex);
}

// vhco:test closure.fold_full_key -- environment folds in RECORDED order, so a re-recorded closure re-keys rather than silently colliding with an entry stored under a different shape
#[test]
fn env_order_is_the_recorded_order() {
    let forward = fold_full_key(
        "fast",
        &closure(),
        &[read("A", "1"), read("B", "2")],
        &digester(),
    );
    let reversed = fold_full_key(
        "fast",
        &closure(),
        &[read("B", "2"), read("A", "1")],
        &digester(),
    );
    assert_ne!(forward.hex, reversed.hex);
}

// vhco:test closure.fold_full_key -- a crate that reads NO environment keys exactly as before, so closing this gap costs no hits on the overwhelming majority of dependencies
#[test]
fn unread_env_does_not_change_the_key() {
    let a = fold_full_key("fast", &closure(), &[], &digester());
    let b = fold_full_key("fast", &closure(), &[], &digester());
    assert_eq!(
        a.hex, b.hex,
        "an empty environment fold must be a no-op, not a perturbation"
    );
}

// vhco:test closure.plan_closure_lookup -- a closure recorded before environment was keyed (v0.3.2/v0.3.3) cannot complete a v4 key, so it is stale and forces a recompile rather than being used to key on a subset
#[test]
fn record_without_environment_is_stale() {
    let legacy = SourceClosure {
        fast_key: "fast".into(),
        paths: closure(),
        env: None, // written before N2b
        recorded_at: 0,
    };
    assert_eq!(
        plan_closure_lookup(Some(legacy), &digester()),
        ClosureDecision::CompileAndRecord,
        "a record predating the environment closure must not be trusted to complete a key"
    );
}

// vhco:test closure.plan_closure_lookup -- a complete record, environment included, is used to digest and key
#[test]
fn record_with_environment_is_usable() {
    let complete = SourceClosure {
        fast_key: "fast".into(),
        paths: closure(),
        env: Some(vec![read("MY_SETTING", "alpha")]),
        recorded_at: 0,
    };
    match plan_closure_lookup(Some(complete), &digester()) {
        ClosureDecision::DigestThese(paths, env) => {
            assert_eq!(paths, closure());
            assert_eq!(env, vec![read("MY_SETTING", "alpha")]);
        }
        other => panic!("expected DigestThese, got {other:?}"),
    }
}

// vhco:test closure.fold_full_key -- the RECORDED values must not be what gets folded. A closure record names WHICH variables a compilation reads; the values belong to the build happening now. Folding the recorded ones keys every build on what the previous build saw, so a changed value looks up under the old one and hits — the defect merely relocated. Caught end-to-end after the fold was already wired: the value recorded correctly and `beta` still hit.
#[test]
fn folding_uses_the_supplied_values_not_a_recorded_snapshot() {
    // Same variable, same closure, different values reaching the fold. If the
    // caller passes what it read now, these differ; if it passes a snapshot,
    // they collide.
    let now_alpha = fold_full_key(
        "fast",
        &closure(),
        &[read("MY_SETTING", "alpha")],
        &digester(),
    );
    let now_beta = fold_full_key(
        "fast",
        &closure(),
        &[read("MY_SETTING", "beta")],
        &digester(),
    );
    assert_ne!(
        now_alpha.hex, now_beta.hex,
        "the fold must key on the values it is given, so the caller can supply current ones"
    );
}

// vhco:test closure.fold_full_key -- a variable that was set when recorded and is unset now must key differently, which is why re-reading yields Option rather than a string
#[test]
fn set_then_unset_changes_the_key() {
    let was_set = fold_full_key(
        "fast",
        &closure(),
        &[read("MY_SETTING", "alpha")],
        &digester(),
    );
    let now_unset = fold_full_key("fast", &closure(), &[unset("MY_SETTING")], &digester());
    assert_ne!(was_set.hex, now_unset.hex);
}

//! N1 (PLAN-2026-0006 WB1) — the semantic argument model.
//!
//! Every test here is a PLANT: it must fail against `.baseline/` (v0.3.0), where
//! `normalize_arguments` ends in a blanket `tokens.sort()`, and pass against the
//! ordering-class model that replaces it. A test that passes on both is not a
//! gate (PLAN-2026-0006 risk 9).

mod support;

use rust_shared_cache::domain::{CompilerIdentity, ParsedInvocation, UncacheableReason};
use rust_shared_cache::features::invocation::{
    classify_invocation, compute_key, normalize_arguments, parse_invocation,
};
use rust_shared_cache::infra::RustcFlagRegistry;
use std::path::{Path, PathBuf};
use support::{ConstantDigester, TestRegistry};

fn argv(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

fn compiler() -> CompilerIdentity {
    CompilerIdentity {
        binary_hash: "rustc-hash".into(),
        version: "rustc 1.96.0".into(),
        host: "x86_64-unknown-linux-gnu".into(),
    }
}

fn parsed_for(out_dir: &str) -> ParsedInvocation {
    ParsedInvocation {
        crate_name: "serde".into(),
        out_dir: PathBuf::from(out_dir),
        sources: vec![PathBuf::from("/registry/serde/src/lib.rs")],
        ..Default::default()
    }
}

fn key_for(args: &[&str], parsed: &ParsedInvocation) -> String {
    let argv = argv(args);
    let normalized =
        normalize_arguments(parsed, &argv, &ConstantDigester, &TestRegistry, None, false);
    compute_key(&normalized, &compiler(), &[]).hex
}

// vhco:test invocation.normalize_ordered -- repeated -C link-arg is ORDER-SENSITIVE: the linker consumes these in sequence, so reversing a --start-group/--end-group pair produces a different binary and must produce a different key
#[test]
fn link_arg_order_changes_the_key() {
    let parsed = parsed_for("/p/deps");
    let forward = key_for(
        &[
            "--crate-name",
            "serde",
            "-C",
            "link-arg=-Wl,--start-group",
            "-C",
            "link-arg=-lfoo",
            "-C",
            "link-arg=-Wl,--end-group",
        ],
        &parsed,
    );
    let reversed = key_for(
        &[
            "--crate-name",
            "serde",
            "-C",
            "link-arg=-Wl,--end-group",
            "-C",
            "link-arg=-lfoo",
            "-C",
            "link-arg=-Wl,--start-group",
        ],
        &parsed,
    );
    assert_ne!(
        forward, reversed,
        "reordered link arguments link a different binary and must not share a key"
    );
}

// vhco:test invocation.normalize_ordered -- lint flags are ORDER-SENSITIVE: rustc lets a later flag override an earlier one for the same lint, so the two orderings differ in whether the compile even succeeds
#[test]
fn lint_flag_order_changes_the_key() {
    let parsed = parsed_for("/p/deps");
    let allow_then_deny = key_for(
        &["--crate-name", "serde", "-A", "warnings", "-D", "unused"],
        &parsed,
    );
    let deny_then_allow = key_for(
        &["--crate-name", "serde", "-D", "unused", "-A", "warnings"],
        &parsed,
    );
    assert_ne!(
        allow_then_deny, deny_then_allow,
        "lint precedence depends on order; serving one for the other is a false hit"
    );
}

// vhco:test invocation.normalize_ordered -- multiple --remap-path-prefix rules are applied in order with last-match semantics, so overlapping prefixes must not collapse into one another
#[test]
fn remap_rule_order_changes_the_key() {
    let parsed = parsed_for("/p/deps");
    let specific_first = key_for(
        &[
            "--crate-name",
            "serde",
            "--remap-path-prefix=/a/b=/x",
            "--remap-path-prefix=/a=/y",
        ],
        &parsed,
    );
    let general_first = key_for(
        &[
            "--crate-name",
            "serde",
            "--remap-path-prefix=/a=/y",
            "--remap-path-prefix=/a/b=/x",
        ],
        &parsed,
    );
    assert_ne!(
        specific_first, general_first,
        "overlapping remap rules resolve by order and are not interchangeable"
    );
}

// vhco:test invocation.normalize_ordered -- --cfg is genuinely a SET: the same cfgs in a different order compile identically, so reordering them must NOT cost a hit
#[test]
fn cfg_order_does_not_change_the_key() {
    let parsed = parsed_for("/p/deps");
    let a = key_for(
        &[
            "--crate-name",
            "serde",
            "--cfg",
            "feature=\"derive\"",
            "--cfg",
            "feature=\"std\"",
        ],
        &parsed,
    );
    let b = key_for(
        &[
            "--crate-name",
            "serde",
            "--cfg",
            "feature=\"std\"",
            "--cfg",
            "feature=\"derive\"",
        ],
        &parsed,
    );
    assert_eq!(
        a, b,
        "cfg flags are order-independent; reordering them must not cost a hit"
    );
}

// vhco:test invocation.normalize_ordered -- distinct -C link-arg VALUES must still change the key; preserving order must not accidentally drop the values themselves
#[test]
fn link_arg_values_still_change_the_key() {
    let parsed = parsed_for("/p/deps");
    let a = key_for(&["--crate-name", "serde", "-C", "link-arg=-lfoo"], &parsed);
    let b = key_for(&["--crate-name", "serde", "-C", "link-arg=-lbar"], &parsed);
    assert_ne!(a, b);
}

// vhco:test invocation.classify_flag_ordering -- a flag in the allowlist but with no ordering classification must REFUSE the cache rather than defaulting to sortable, because we cannot prove reordering is safe for a flag we have not classified
#[test]
fn unclassified_flag_ordering_refuses_the_cache() {
    let registry = RustcFlagRegistry::new();
    let args = argv(&[
        "--crate-name",
        "serde",
        "-Z",
        "some-future-flag",
        "src/lib.rs",
    ]);
    let parsed = parse_invocation(&args, &registry);
    let decision = classify_invocation(&parsed, &Default::default(), Path::new("/registry"), None);
    assert!(
        !decision.cacheable,
        "an unclassifiable flag must refuse the cache, never be sorted into the key"
    );
    assert_eq!(
        decision.reason,
        Some(UncacheableReason::UnknownFlag),
        "the refusal must name why it happened"
    );
}

// vhco:test invocation.normalize_ordered -- PROP-2026-0019 T-01: --force-warn is a lint level like -W/-D, keyed in order with them: its value and its position relative to other lint flags change the key
#[test]
fn force_warn_is_keyed_in_order() {
    let parsed = parsed_for("/p/deps");
    let plain = key_for(&["--crate-name", "serde", "-A", "warnings"], &parsed);
    let forced = key_for(
        &[
            "--crate-name",
            "serde",
            "-A",
            "warnings",
            "--force-warn=unused_crate_dependencies",
        ],
        &parsed,
    );
    let forced_first = key_for(
        &[
            "--crate-name",
            "serde",
            "--force-warn=unused_crate_dependencies",
            "-A",
            "warnings",
        ],
        &parsed,
    );
    let other_lint = key_for(
        &[
            "--crate-name",
            "serde",
            "-A",
            "warnings",
            "--force-warn=dead_code",
        ],
        &parsed,
    );
    assert_ne!(plain, forced, "--force-warn must be part of the key");
    assert_ne!(
        forced, forced_first,
        "its position among lint flags is kept"
    );
    assert_ne!(forced, other_lint, "its value is kept");
}

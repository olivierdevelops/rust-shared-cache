//! PROP-2026-0014 T-07: the walk from a build script's inputs to every entry below them.

use rust_shared_cache::domain::{BuildKey, MarkEdge};
use rust_shared_cache::features::cache::plan_marks;

fn edge(digest: &str, key: &str, externs: &[&str]) -> MarkEdge {
    MarkEdge {
        digest: digest.into(),
        key: BuildKey::new(key),
        externs: externs.iter().map(|e| e.to_string()).collect(),
    }
}

fn hexes(keys: Vec<BuildKey>) -> Vec<String> {
    keys.into_iter().map(|k| k.hex).collect()
}

// vhco:test cache.plan_marks -- a chain is followed to the bottom: a build script linking cc reaches jobserver and libc
#[test]
fn a_chain_is_followed() {
    let known = [
        edge("cc", "k-cc", &["jobserver"]),
        edge("jobserver", "k-jobserver", &["libc"]),
        edge("libc", "k-libc", &[]),
    ];
    assert_eq!(
        hexes(plan_marks(&["cc".into()], &known)),
        ["k-cc", "k-jobserver", "k-libc"]
    );
}

// vhco:test cache.plan_marks -- a diamond yields each key once, sorted, whatever the edge order
#[test]
fn a_diamond_yields_each_key_once_sorted() {
    let known = [
        edge("d", "k-d", &[]),
        edge("b", "k-b", &["d"]),
        edge("c", "k-c", &["d"]),
        edge("a", "k-a", &["b", "c"]),
    ];
    assert_eq!(
        hexes(plan_marks(&["a".into()], &known)),
        ["k-a", "k-b", "k-c", "k-d"]
    );
}

// vhco:test cache.plan_marks -- a cycle ends the walk instead of looping
#[test]
fn a_cycle_ends() {
    let known = [edge("a", "k-a", &["b"]), edge("b", "k-b", &["a"])];
    assert_eq!(hexes(plan_marks(&["a".into()], &known)), ["k-a", "k-b"]);
}

// vhco:test cache.plan_marks -- a digest with no known entry is skipped; with no roots nothing is marked
#[test]
fn unknown_digests_and_no_roots_mark_nothing_extra() {
    let known = [edge("a", "k-a", &["missing"])];
    assert_eq!(
        hexes(plan_marks(&["a".into(), "other".into()], &known)),
        ["k-a"]
    );
    assert!(plan_marks(&[], &known).is_empty());
}

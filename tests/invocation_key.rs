mod support;

use rust_shared_cache::domain::{CompilerIdentity, InputDigest, ParsedInvocation};
use rust_shared_cache::features::invocation::{compute_key, normalize_arguments};
use std::path::PathBuf;
use support::{ConstantDigester, PathDigester, TestRegistry};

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
    let normalized = normalize_arguments(parsed, &argv, &ConstantDigester, &TestRegistry);
    compute_key(&normalized, &compiler(), &[]).hex
}

// vhco:test invocation.compute_key -- the same inputs always produce the same key; without this there are no hits at all
#[test]
fn key_is_deterministic() {
    let args = ["--crate-name", "serde", "-C", "opt-level=0"];
    let parsed = parsed_for("/p/deps");
    assert_eq!(key_for(&args, &parsed), key_for(&args, &parsed));
}

// vhco:test invocation.compute_key -- each compilation-relevant flag changes the key, because a shared key means the outputs are interchangeable
#[test]
fn key_changes_per_compilation_flag() {
    let parsed = parsed_for("/p/deps");
    let base = key_for(&["--crate-name", "serde", "-C", "opt-level=0"], &parsed);
    for variant in [
        vec!["--crate-name", "serde", "-C", "opt-level=3"],
        vec!["--crate-name", "serde", "-C", "debuginfo=2"],
        vec!["--crate-name", "serde", "-C", "panic=abort"],
        vec!["--crate-name", "serde", "-C", "lto=fat"],
        vec!["--crate-name", "serde", "-C", "codegen-units=1"],
        vec!["--crate-name", "serde", "--cfg", "feature=\"derive\""],
        vec!["--crate-name", "serde", "--target", "aarch64-apple-darwin"],
        vec!["--crate-name", "other", "-C", "opt-level=0"],
    ] {
        assert_ne!(
            base,
            key_for(&variant, &parsed),
            "variant {variant:?} must change the key"
        );
    }
}

// vhco:test invocation.compute_key -- a different compiler produces a different key
#[test]
fn key_changes_on_compiler() {
    let args = argv(&["--crate-name", "serde"]);
    let parsed = parsed_for("/p/deps");
    let normalized = normalize_arguments(&parsed, &args, &ConstantDigester, &TestRegistry);
    let a = compute_key(&normalized, &compiler(), &[]);
    let b = compute_key(
        &normalized,
        &CompilerIdentity {
            version: "rustc 1.97.0".into(),
            ..compiler()
        },
        &[],
    );
    assert_ne!(a, b);
}

// vhco:test invocation.compute_key -- source contents enter the key, so editing a source changes it
#[test]
fn key_follows_source_contents() {
    let args = argv(&["--crate-name", "serde"]);
    let parsed = parsed_for("/p/deps");
    let with_constant = compute_key(
        &normalize_arguments(&parsed, &args, &ConstantDigester, &TestRegistry),
        &compiler(),
        &[],
    );
    let with_path = compute_key(
        &normalize_arguments(&parsed, &args, &PathDigester, &TestRegistry),
        &compiler(),
        &[],
    );
    assert_ne!(with_constant, with_path, "input digests must reach the key");
}

// vhco:test invocation.compute_key -- environment inputs such as RUSTFLAGS enter the key
#[test]
fn key_changes_on_environment() {
    let args = argv(&["--crate-name", "serde"]);
    let parsed = parsed_for("/p/deps");
    let normalized = normalize_arguments(&parsed, &args, &ConstantDigester, &TestRegistry);
    let bare = compute_key(&normalized, &compiler(), &[]);
    let with_env = compute_key(
        &normalized,
        &compiler(),
        &[InputDigest {
            role: "RUSTFLAGS".into(),
            hash: rust_shared_cache::domain::ContentHash::new("abc"),
        }],
    );
    assert_ne!(bare, with_env);
}

// vhco:test invocation.normalize_arguments -- diagnostic flags never change the key, because they change messages rather than artifacts
#[test]
fn diagnostic_flags_do_not_change_the_key() {
    let parsed = parsed_for("/p/deps");
    let plain = key_for(&["--crate-name", "serde"], &parsed);
    let noisy = key_for(
        &[
            "--crate-name",
            "serde",
            "--error-format=json",
            "--json=artifacts",
            "--diagnostic-width=120",
        ],
        &parsed,
    );
    assert_eq!(plain, noisy);
}

// vhco:test invocation.normalize_arguments -- reordering equivalent flags does not change the key
#[test]
fn argument_order_does_not_change_the_key() {
    let parsed = parsed_for("/p/deps");
    let a = key_for(
        &["--crate-name", "serde", "-C", "opt-level=0", "-g"],
        &parsed,
    );
    let b = key_for(
        &["-g", "-C", "opt-level=0", "--crate-name", "serde"],
        &parsed,
    );
    assert_eq!(a, b);
}

// vhco:test invocation.normalize_arguments -- WITHOUT --remap-path-prefix the output directory stays in the key, because rustc embeds it in debug information and two projects would otherwise share bytes that legitimately differ
#[test]
fn out_dir_is_keyed_when_paths_are_not_remapped() {
    let a = key_for(
        &["--crate-name", "serde", "--out-dir", "/a/deps"],
        &parsed_for("/a/deps"),
    );
    let b = key_for(
        &["--crate-name", "serde", "--out-dir", "/b/deps"],
        &parsed_for("/b/deps"),
    );
    assert_ne!(
        a, b,
        "unremapped builds must not share a key across projects"
    );
}

// vhco:test invocation.normalize_arguments -- WITH --remap-path-prefix the output directory leaves the key, enabling the cross-project sharing the flag makes byte-safe
#[test]
fn out_dir_is_ignored_when_paths_are_remapped() {
    let a = key_for(
        &[
            "--crate-name",
            "serde",
            "--out-dir",
            "/a/deps",
            "--remap-path-prefix=/a=/build",
        ],
        &parsed_for("/a/deps"),
    );
    let b = key_for(
        &[
            "--crate-name",
            "serde",
            "--out-dir",
            "/b/deps",
            "--remap-path-prefix=/b=/build",
        ],
        &parsed_for("/b/deps"),
    );
    assert_eq!(
        a, b,
        "remapped builds in different projects must share one key"
    );
}

// vhco:test invocation.normalize_arguments -- remapping onto DIFFERENT destinations must not share a key, because the artifacts genuinely differ
#[test]
fn different_remap_destinations_do_not_share_a_key() {
    let a = key_for(
        &["--crate-name", "serde", "--remap-path-prefix=/a=/build-one"],
        &parsed_for("/a/deps"),
    );
    let b = key_for(
        &["--crate-name", "serde", "--remap-path-prefix=/b=/build-two"],
        &parsed_for("/b/deps"),
    );
    assert_ne!(a, b);
}

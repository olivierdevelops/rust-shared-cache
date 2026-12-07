mod support;

use rust_shared_cache::domain::{
    CompilerIdentity, InputDigest, ParsedInvocation, RemapPlan, RemapRule,
};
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
    let normalized =
        normalize_arguments(parsed, &argv, &ConstantDigester, &TestRegistry, None, false);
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
    let normalized = normalize_arguments(
        &parsed,
        &args,
        &ConstantDigester,
        &TestRegistry,
        None,
        false,
    );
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
        &normalize_arguments(
            &parsed,
            &args,
            &ConstantDigester,
            &TestRegistry,
            None,
            false,
        ),
        &compiler(),
        &[],
    );
    let with_path = compute_key(
        &normalize_arguments(&parsed, &args, &PathDigester, &TestRegistry, None, false),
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
    let normalized = normalize_arguments(
        &parsed,
        &args,
        &ConstantDigester,
        &TestRegistry,
        None,
        false,
    );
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

// vhco:test invocation.normalize_arguments -- PROP-2026-0012 T-02 (R3): for an own crate the diagnostic flags stay in the key, because its hit replays messages rendered as they asked; a dependency's key still ignores them
#[test]
fn own_crates_key_their_diagnostic_flags() {
    let parsed = parsed_for("/p/deps");
    let own = |args: &[&str]| {
        let normalized = normalize_arguments(
            &parsed,
            &argv(args),
            &ConstantDigester,
            &TestRegistry,
            None,
            true,
        );
        compute_key(&normalized, &compiler(), &[]).hex
    };
    let base = ["--crate-name", "app", "--error-format=json"];
    let short = own(&[&base[..], &["--diagnostic-width=80"]].concat());
    let wide = own(&[&base[..], &["--diagnostic-width=120"]].concat());
    let ansi = own(&[&base[..], &["--json=diagnostic-rendered-ansi"]].concat());
    assert_ne!(short, wide);
    assert_ne!(own(&base), ansi);
    assert_eq!(
        short,
        own(&[&base[..], &["--diagnostic-width=80"]].concat())
    );
    assert_eq!(
        key_for(&[&base[..], &["--diagnostic-width=80"]].concat(), &parsed),
        key_for(&[&base[..], &["--diagnostic-width=120"]].concat(), &parsed)
    );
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

fn key_owned(args: &[String], parsed: &ParsedInvocation, owned: Option<&RemapRule>) -> String {
    let normalized =
        normalize_arguments(parsed, args, &ConstantDigester, &TestRegistry, owned, false);
    compute_key(&normalized, &compiler(), &[]).hex
}

/// An absolute project root on this platform: the owned remap must be absolute, and "/a" is not
/// on Windows.
fn project(name: &str) -> String {
    if cfg!(windows) {
        format!("C:\\{name}")
    } else {
        format!("/{name}")
    }
}

fn injected(project: &str) -> (Vec<String>, ParsedInvocation, RemapRule) {
    let rule = RemapRule {
        from: format!("{project}/target"),
        to: RemapPlan::TARGET_DESTINATION.into(),
    };
    let out_dir = format!("{project}/target/debug/deps");
    let args = vec![
        "--crate-name".into(),
        "serde".into(),
        "--out-dir".into(),
        out_dir.clone(),
        format!("--remap-path-prefix={}={}", rule.from, rule.to),
    ];
    (args, parsed_for(&out_dir), rule)
}

// vhco:test invocation.normalize_arguments -- T-06: the wrapper's OWN injected remap, proven owned, takes the output directory out of the key, so two projects share one key
#[test]
fn owned_remap_shares_across_projects() {
    let (a_args, a_parsed, a_rule) = injected(&project("a"));
    let (b_args, b_parsed, b_rule) = injected(&project("b"));
    assert_eq!(
        key_owned(&a_args, &a_parsed, Some(&a_rule)),
        key_owned(&b_args, &b_parsed, Some(&b_rule))
    );
}

// vhco:test invocation.normalize_arguments -- T-06: without an ownership proof the very same argv keeps full path identity — None, a rule that differs from the token, a destination other than the wrapper's, a relative source, an output directory outside the rule, or a second remap beside it
#[test]
fn unproven_remaps_keep_path_identity() {
    let (a_args, a_parsed, a_rule) = injected(&project("a"));
    let (b_args, b_parsed, b_rule) = injected(&project("b"));
    let differ = |a: Option<&RemapRule>,
                  b: Option<&RemapRule>,
                  a_args: &[String],
                  b_args: &[String],
                  why: &str| {
        assert_ne!(
            key_owned(a_args, &a_parsed, a),
            key_owned(b_args, &b_parsed, b),
            "{why}"
        );
    };
    differ(None, None, &a_args, &b_args, "no ownership claimed");

    let wrong_from = |rule: &RemapRule| RemapRule {
        from: format!("{}-other", rule.from),
        to: rule.to.clone(),
    };
    differ(
        Some(&wrong_from(&a_rule)),
        Some(&wrong_from(&b_rule)),
        &a_args,
        &b_args,
        "rule differs from the argv token",
    );

    let mut extra_a = a_args.clone();
    extra_a.push("--remap-path-prefix=/src=/x".into());
    let mut extra_b = b_args.clone();
    extra_b.push("--remap-path-prefix=/src=/x".into());
    differ(
        Some(&a_rule),
        Some(&b_rule),
        &extra_a,
        &extra_b,
        "a caller remap beside the owned one",
    );

    let other_destination = |project: &str| {
        let rule = RemapRule {
            from: format!("{project}/target"),
            to: "/elsewhere".into(),
        };
        let mut args = injected(project).0;
        args[4] = format!("--remap-path-prefix={}={}", rule.from, rule.to);
        (args, rule)
    };
    let (oa, ra) = other_destination("/a");
    let (ob, rb) = other_destination("/b");
    differ(
        Some(&ra),
        Some(&rb),
        &oa,
        &ob,
        "destination is not the wrapper's",
    );

    let outside = |project: &str| {
        let rule = RemapRule {
            from: format!("{project}/elsewhere"),
            to: RemapPlan::TARGET_DESTINATION.into(),
        };
        let mut args = injected(project).0;
        args[4] = format!("--remap-path-prefix={}={}", rule.from, rule.to);
        (args, rule)
    };
    let (oa, ra) = outside("/a");
    let (ob, rb) = outside("/b");
    differ(
        Some(&ra),
        Some(&rb),
        &oa,
        &ob,
        "output directory outside the rule",
    );

    let relative = |project: &str| {
        let rule = RemapRule {
            from: format!("rel{project}/target"),
            to: RemapPlan::TARGET_DESTINATION.into(),
        };
        let mut args = injected(project).0;
        args[4] = format!("--remap-path-prefix={}={}", rule.from, rule.to);
        (args, rule)
    };
    let (oa, ra) = relative("/a");
    let (ob, rb) = relative("/b");
    differ(Some(&ra), Some(&rb), &oa, &ob, "relative source");
    let _ = (a_rule, b_rule);
}

// vhco:test invocation.normalize_arguments -- T-05 (F-02): caller remaps that differ only in their SOURCE side are different compilations and get different keys, in either spelling; identical arguments still share a key
#[test]
fn caller_remap_source_side_is_keyed() {
    let parsed = parsed_for("/p/deps");
    let inline = |from: &str| {
        key_for(
            &[
                "--crate-name",
                "serde",
                "--out-dir",
                "/p/deps",
                &format!("--remap-path-prefix={from}=/mapped"),
            ],
            &parsed,
        )
    };
    let separate = |from: &str| {
        key_for(
            &[
                "--crate-name",
                "serde",
                "--out-dir",
                "/p/deps",
                "--remap-path-prefix",
                &format!("{from}=/mapped"),
            ],
            &parsed,
        )
    };
    assert_ne!(inline("/p/src"), inline("/nothing"));
    assert_ne!(separate("/p/src"), separate("/nothing"));
    assert_eq!(inline("/p/src"), inline("/p/src"));
    assert_eq!(separate("/p/src"), separate("/p/src"));
}

// vhco:test invocation.normalize_arguments -- T-05: a caller remap no longer takes --out-dir out of the key, so caller-remapped builds reuse within one project and never across projects
#[test]
fn caller_remap_keeps_out_dir_in_the_key() {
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
            "--remap-path-prefix=/a=/build",
        ],
        &parsed_for("/b/deps"),
    );
    assert_ne!(
        a, b,
        "a caller remap must not make two output directories interchangeable"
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

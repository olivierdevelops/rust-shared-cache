mod support;

use rust_shared_cache::domain::{CachePolicy, ParsedInvocation, UncacheableReason};
use rust_shared_cache::features::invocation::classify_invocation;
use std::path::{Path, PathBuf};

fn dependency() -> ParsedInvocation {
    ParsedInvocation {
        crate_name: "serde".into(),
        extra_filename: "-0123456789abcdef".into(),
        out_dir: PathBuf::from("/p/target/debug/deps"),
        sources: vec![PathBuf::from(
            "/home/u/.cargo/registry/src/index.crates.io-1/serde-1.0.0/src/lib.rs",
        )],
        ..Default::default()
    }
}

fn cargo_home() -> &'static Path {
    Path::new("/home/u/.cargo")
}

// vhco:test invocation.classify_invocation -- a registry dependency is cacheable under default policy
#[test]
fn dependency_is_cacheable() {
    let decision = classify_invocation(&dependency(), &CachePolicy::default(), cargo_home(), None);
    assert!(decision.cacheable);
}

// vhco:test invocation.classify_invocation -- a probe is refused, and reported as a probe rather than a failure
#[test]
fn probe_is_refused() {
    let parsed = ParsedInvocation {
        is_probe: true,
        ..dependency()
    };
    let decision = classify_invocation(&parsed, &CachePolicy::default(), cargo_home(), None);
    assert!(!decision.cacheable);
    assert_eq!(decision.reason, Some(UncacheableReason::Probe));
}

// vhco:test invocation.classify_invocation -- an unrecognised flag makes the invocation uncacheable; we never guess it is irrelevant
#[test]
fn unknown_flag_is_refused() {
    let parsed = ParsedInvocation {
        unknown_flags: vec!["-Zfuture".into()],
        ..dependency()
    };
    let decision = classify_invocation(&parsed, &CachePolicy::default(), cargo_home(), None);
    assert!(!decision.cacheable);
    assert_eq!(decision.reason, Some(UncacheableReason::UnknownFlag));
}

// vhco:test invocation.classify_invocation -- -C incremental is refused because incremental state is mutable and project-local
#[test]
fn incremental_is_refused() {
    let parsed = ParsedInvocation {
        has_incremental: true,
        ..dependency()
    };
    let decision = classify_invocation(&parsed, &CachePolicy::default(), cargo_home(), None);
    assert!(!decision.cacheable);
    assert_eq!(decision.reason, Some(UncacheableReason::Incremental));
}

// vhco:test invocation.classify_invocation -- workspace-local crates are excluded by default policy
#[test]
fn workspace_crate_is_refused_by_default() {
    let parsed = ParsedInvocation {
        sources: vec![PathBuf::from("/home/u/dev/my-app/src/main.rs")],
        ..dependency()
    };
    let decision = classify_invocation(&parsed, &CachePolicy::default(), cargo_home(), None);
    assert!(!decision.cacheable);
    assert_eq!(decision.reason, Some(UncacheableReason::WorkspaceLocal));
}

// vhco:test invocation.classify_invocation -- workspace crates become cacheable only when policy explicitly opts in
#[test]
fn workspace_crate_cacheable_when_enabled() {
    let parsed = ParsedInvocation {
        sources: vec![PathBuf::from("/home/u/dev/my-app/src/main.rs")],
        ..dependency()
    };
    let policy = CachePolicy {
        cache_project_crates: true,
        ..CachePolicy::default()
    };
    assert!(classify_invocation(&parsed, &policy, cargo_home(), None).cacheable);
}

// vhco:test invocation.classify_invocation -- a git checkout counts as a dependency just as a registry crate does
#[test]
fn git_checkout_is_a_dependency() {
    let parsed = ParsedInvocation {
        sources: vec![PathBuf::from(
            "/home/u/.cargo/git/checkouts/x-1/abc/src/lib.rs",
        )],
        ..dependency()
    };
    assert!(classify_invocation(&parsed, &CachePolicy::default(), cargo_home(), None).cacheable);
}

// vhco:test invocation.classify_invocation -- without an output directory there is nothing to restore, so the invocation is refused
#[test]
fn missing_out_dir_is_refused() {
    let parsed = ParsedInvocation {
        out_dir: PathBuf::new(),
        ..dependency()
    };
    let decision = classify_invocation(&parsed, &CachePolicy::default(), cargo_home(), None);
    assert_eq!(decision.reason, Some(UncacheableReason::NoOutputDir));
}

// vhco:test invocation.classify_invocation -- without -C extra-filename (a workspace cdylib, staticlib or binary) the outputs cannot be told from the rest of the output directory, so the invocation is refused, own crate or dependency (TEST-2026-0023 T-04)
#[test]
fn missing_extra_filename_is_refused() {
    let policy = CachePolicy {
        cache_project_crates: true,
        ..CachePolicy::default()
    };
    for sources in [
        dependency().sources,
        vec![PathBuf::from("/home/u/work/app/src/lib.rs")],
    ] {
        let parsed = ParsedInvocation {
            extra_filename: String::new(),
            sources,
            ..dependency()
        };
        let decision = classify_invocation(&parsed, &policy, cargo_home(), None);
        assert_eq!(decision.reason, Some(UncacheableReason::NoOutputSuffix));
    }
}

// vhco:test invocation.classify_invocation -- PLAN-2026-0027 N-2: the missing-suffix refusal is checked after the policy and platform refusals, so an own crate without the opt-in reports workspace-local and a binary where linked outputs are not reproducible (macOS, Windows) reports linked-output-unreproducible, as before PLAN-2026-0025 N-6
#[test]
fn missing_extra_filename_does_not_hide_other_reasons() {
    let own_bin = ParsedInvocation {
        crate_name: "app".into(),
        crate_types: vec!["bin".into()],
        sources: vec![PathBuf::from("/home/u/work/app/src/main.rs")],
        ..dependency()
    }
    .without_suffix();
    let default = classify_invocation(&own_bin, &CachePolicy::default(), cargo_home(), None);
    assert_eq!(default.reason, Some(UncacheableReason::WorkspaceLocal));

    let opted_in_unlinked = CachePolicy {
        cache_project_crates: true,
        cache_linked_outputs: false,
        ..CachePolicy::default()
    };
    let decision = classify_invocation(&own_bin, &opted_in_unlinked, cargo_home(), None);
    assert_eq!(
        decision.reason,
        Some(UncacheableReason::LinkedOutputUnreproducible)
    );

    let opted_in = CachePolicy {
        cache_project_crates: true,
        ..CachePolicy::default()
    };
    let decision = classify_invocation(&own_bin, &opted_in, cargo_home(), None);
    assert_eq!(decision.reason, Some(UncacheableReason::NoOutputSuffix));
}

// vhco:test invocation.classify_invocation -- disabling dependency caching is honoured
#[test]
fn dependencies_can_be_disabled() {
    let policy = CachePolicy {
        cache_dependencies: false,
        ..CachePolicy::default()
    };
    let decision = classify_invocation(&dependency(), &policy, cargo_home(), None);
    assert_eq!(
        decision.reason,
        Some(UncacheableReason::DependenciesDisabled)
    );
}

fn with_sources(sources: &[&str]) -> ParsedInvocation {
    ParsedInvocation {
        sources: sources.iter().map(PathBuf::from).collect(),
        ..dependency()
    }
}

fn refused_as_local(parsed: &ParsedInvocation, home: &Path) -> bool {
    classify_invocation(parsed, &CachePolicy::default(), home, None).reason
        == Some(UncacheableReason::WorkspaceLocal)
}

// vhco:test invocation.classify_invocation -- T-20 (C-06): a crate whose source merely LOOKS like a registry path but sits outside the reported Cargo home is workspace-local; up to v0.3.7 a path-name fallback cached editable path dependencies in any `registry/src` or `git/checkouts` directory
#[test]
fn registry_shaped_path_outside_cargo_home_is_local() {
    for source in [
        "/work/vendor/registry/src/index/dep-0.1.0/src/lib.rs",
        "/work/vendor/git/checkouts/dep-1/abc/src/lib.rs",
    ] {
        assert!(
            refused_as_local(&with_sources(&[source]), cargo_home()),
            "{source}"
        );
    }
}

// vhco:test invocation.classify_invocation -- T-20: with no reported Cargo home nothing is a dependency; there is no HOME or path-name fallback
#[test]
fn empty_cargo_home_classifies_nothing_as_a_dependency() {
    assert!(refused_as_local(&dependency(), Path::new("")));
}

// vhco:test invocation.classify_invocation -- T-20: the prefix is matched by path COMPONENTS, so a sibling directory whose name merely starts with the Cargo home's is not inside it
#[test]
fn cargo_home_prefix_is_matched_by_component() {
    let parsed = with_sources(&["/home/u/.cargo-old/registry/src/i/serde-1.0.0/src/lib.rs"]);
    assert!(refused_as_local(&parsed, cargo_home()));
}

// vhco:test invocation.classify_invocation -- T-20: only registry/src and git/checkouts under the Cargo home count; other directories under it (bin, registry/cache) do not
#[test]
fn only_source_trees_under_cargo_home_count() {
    for source in [
        "/home/u/.cargo/bin/lib.rs",
        "/home/u/.cargo/registry/cache/x/lib.rs",
        "/home/u/.cargo/lib.rs",
    ] {
        assert!(
            refused_as_local(&with_sources(&[source]), cargo_home()),
            "{source}"
        );
    }
}

// vhco:test invocation.classify_invocation -- T-20: every crate root must be under the Cargo home; one root outside makes the whole invocation workspace-local
#[test]
fn mixed_roots_are_local() {
    let parsed = with_sources(&[
        "/home/u/.cargo/registry/src/i/serde-1.0.0/src/lib.rs",
        "/work/app/src/lib.rs",
    ]);
    assert!(refused_as_local(&parsed, cargo_home()));
}

// vhco:test invocation.classify_invocation -- PROP-2026-0017 / TEST-2026-0019 F-2: where linked outputs are not reproducible (macOS), a proc-macro, dylib, cdylib or binary is refused with its own reason; libraries stay cacheable, and elsewhere nothing changes
#[test]
fn unreproducible_linked_outputs_are_refused() {
    let macos_like = CachePolicy {
        cache_linked_outputs: false,
        ..CachePolicy::default()
    };
    for kind in ["proc-macro", "dylib", "cdylib", "bin"] {
        let parsed = ParsedInvocation {
            crate_types: vec![kind.to_string()],
            ..dependency()
        };
        let decision = classify_invocation(&parsed, &macos_like, cargo_home(), None);
        assert!(!decision.cacheable, "{kind}");
        assert_eq!(
            decision.reason,
            Some(rust_shared_cache::domain::UncacheableReason::LinkedOutputUnreproducible)
        );
        assert!(
            classify_invocation(&parsed, &CachePolicy::default(), cargo_home(), None).cacheable
        );
    }
    let library = ParsedInvocation {
        crate_types: vec!["lib".to_string()],
        ..dependency()
    };
    assert!(classify_invocation(&library, &macos_like, cargo_home(), None).cacheable);
}

fn build_script(out_dir: &str) -> ParsedInvocation {
    ParsedInvocation {
        crate_name: "build_script_build".into(),
        crate_types: vec!["bin".into()],
        out_dir: PathBuf::from(out_dir),
        ..dependency()
    }
    .without_suffix()
}

trait WithoutSuffix {
    fn without_suffix(self) -> Self;
}

impl WithoutSuffix for ParsedInvocation {
    fn without_suffix(mut self) -> Self {
        self.extra_filename.clear();
        self
    }
}

// vhco:test invocation.classify_invocation -- PROP-2026-0021 R1: an unsuffixed compile in its own Rust 1.100+ directory (build/<CARGO_PKG_NAME>/<16 hex>/out) is classified as usual: a registry build script is cacheable, an own binary, cdylib or staticlib is an own crate under the opt-in
#[test]
fn unsuffixed_compile_in_its_own_directory_is_classified_as_usual() {
    let dir = "/p/target/debug/build/libc/216666a0b4c4050d/out";
    let decision = classify_invocation(
        &build_script(dir),
        &CachePolicy::default(),
        cargo_home(),
        Some("libc"),
    );
    assert!(decision.cacheable, "{:?}", decision.reason);

    let policy = CachePolicy {
        cache_project_crates: true,
        ..CachePolicy::default()
    };
    for kind in ["bin", "cdylib", "staticlib"] {
        let own = ParsedInvocation {
            crate_name: "app".into(),
            crate_types: vec![kind.into()],
            out_dir: PathBuf::from("/w/target/release/build/app/f0edf57aecb03904/out"),
            sources: vec![PathBuf::from("/w/src/main.rs")],
            ..ParsedInvocation::default()
        };
        let decision = classify_invocation(&own, &policy, cargo_home(), Some("app"));
        assert!(
            decision.cacheable && decision.own_crate,
            "{kind}: {:?}",
            decision.reason
        );
    }
}

// vhco:test invocation.is_per_compile_dir -- PROP-2026-0021 R2: anything but exactly build/<package>/<16 lowercase hex>/out, with the package Cargo names, stays uncacheable (no-output-suffix): a shared deps/, a wrong-length or uppercase hash, another last component, another package, no or empty CARGO_PKG_NAME
#[test]
fn unsuffixed_compile_elsewhere_is_refused() {
    let refused = [
        ("/p/target/debug/deps", Some("libc")),
        (
            "/p/target/debug/build/libc-216666a0b4c4050d/out",
            Some("libc"),
        ),
        (
            "/p/target/debug/build/libc/216666a0b4c4050/out",
            Some("libc"),
        ),
        (
            "/p/target/debug/build/libc/216666a0b4c4050de/out",
            Some("libc"),
        ),
        (
            "/p/target/debug/build/libc/216666A0B4C4050D/out",
            Some("libc"),
        ),
        (
            "/p/target/debug/build/libc/216666a0b4c4050d/run",
            Some("libc"),
        ),
        (
            "/p/target/debug/build/libc/216666a0b4c4050d/out/sub",
            Some("libc"),
        ),
        (
            "/p/target/debug/notbuild/libc/216666a0b4c4050d/out",
            Some("libc"),
        ),
        (
            "/p/target/debug/build/libc/216666a0b4c4050d/out",
            Some("serde"),
        ),
        ("/p/target/debug/build/libc/216666a0b4c4050d/out", Some("")),
        ("/p/target/debug/build/libc/216666a0b4c4050d/out", None),
        ("build/libc/216666a0b4c4050d/out/..", Some("libc")),
    ];
    for (dir, package) in refused {
        let decision = classify_invocation(
            &build_script(dir),
            &CachePolicy::default(),
            cargo_home(),
            package,
        );
        assert_eq!(
            decision.reason,
            Some(UncacheableReason::NoOutputSuffix),
            "{dir} {package:?}"
        );
    }
    // The suffix rule alone: a suffixed compile anywhere is unaffected by the package.
    let decision = classify_invocation(&dependency(), &CachePolicy::default(), cargo_home(), None);
    assert!(decision.cacheable);
}

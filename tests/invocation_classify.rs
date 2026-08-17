mod support;

use rust_shared_cache::domain::{CachePolicy, ParsedInvocation, UncacheableReason};
use rust_shared_cache::features::invocation::classify_invocation;
use std::path::{Path, PathBuf};

fn dependency() -> ParsedInvocation {
    ParsedInvocation {
        crate_name: "serde".into(),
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
    let decision = classify_invocation(&dependency(), &CachePolicy::default(), cargo_home());
    assert!(decision.cacheable);
}

// vhco:test invocation.classify_invocation -- a probe is refused, and reported as a probe rather than a failure
#[test]
fn probe_is_refused() {
    let parsed = ParsedInvocation {
        is_probe: true,
        ..dependency()
    };
    let decision = classify_invocation(&parsed, &CachePolicy::default(), cargo_home());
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
    let decision = classify_invocation(&parsed, &CachePolicy::default(), cargo_home());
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
    let decision = classify_invocation(&parsed, &CachePolicy::default(), cargo_home());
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
    let decision = classify_invocation(&parsed, &CachePolicy::default(), cargo_home());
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
    assert!(classify_invocation(&parsed, &policy, cargo_home()).cacheable);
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
    assert!(classify_invocation(&parsed, &CachePolicy::default(), cargo_home()).cacheable);
}

// vhco:test invocation.classify_invocation -- without an output directory there is nothing to restore, so the invocation is refused
#[test]
fn missing_out_dir_is_refused() {
    let parsed = ParsedInvocation {
        out_dir: PathBuf::new(),
        ..dependency()
    };
    let decision = classify_invocation(&parsed, &CachePolicy::default(), cargo_home());
    assert_eq!(decision.reason, Some(UncacheableReason::NoOutputDir));
}

// vhco:test invocation.classify_invocation -- disabling dependency caching is honoured
#[test]
fn dependencies_can_be_disabled() {
    let policy = CachePolicy {
        cache_dependencies: false,
        ..CachePolicy::default()
    };
    let decision = classify_invocation(&dependency(), &policy, cargo_home());
    assert_eq!(
        decision.reason,
        Some(UncacheableReason::DependenciesDisabled)
    );
}

use crate::domain::{CachePolicy, KeyDecision, ParsedInvocation, UncacheableReason};
use std::path::{Component, Path};

// vhco:usecase invocation.classify_invocation(parsed: ParsedInvocation, policy: CachePolicy, cargo_home: PathBuf, package: Option<String>) -> KeyDecision
// vhco:label Classify and apply policy
// vhco:about Decides whether an invocation may be cached at all. Every refusal carries a typed cause so the reasons can be counted and reported.
pub fn classify_invocation(
    parsed: &ParsedInvocation,
    policy: &CachePolicy,
    cargo_home: &Path,
    package: Option<&str>,
) -> KeyDecision {
    // vhco:todo reject-probe -- a capability probe is not a compilation; report it as uncacheable rather than as a failure
    if parsed.is_probe {
        return KeyDecision::refuse(UncacheableReason::Probe);
    }

    // vhco:todo reject-unknown-flags -- we never assume a flag we do not recognise is irrelevant to the output
    if !parsed.unknown_flags.is_empty() {
        return KeyDecision::refuse(UncacheableReason::UnknownFlag);
    }

    // vhco:todo reject-unclassified-ordering -- a flag we can parse but whose ordering class is undeclared cannot be normalized safely: sorting it would make two different orderings share a key, and we have no proof they are equivalent. Refusing costs one recompile; guessing costs correctness
    // vhco:error unclassified-ordering -- a recognised flag has no declared ordering class => UncacheableReason::UnclassifiedFlagOrdering returns
    if !parsed.unordered_flags.is_empty() {
        return KeyDecision::refuse(UncacheableReason::UnclassifiedFlagOrdering);
    }

    // vhco:todo reject-incremental -- -C incremental is mutable per-project compiler state, which the design deliberately keeps local
    if parsed.has_incremental {
        return KeyDecision::refuse(UncacheableReason::Incremental);
    }

    // vhco:step Without an output directory we cannot restore anything, so there is nothing to cache.
    if parsed.out_dir.as_os_str().is_empty() {
        return KeyDecision::refuse(UncacheableReason::NoOutputDir);
    }

    // vhco:todo classify-origin -- a crate is a dependency only when it has crate roots and EVERY root lies, by path components, under <CARGO_HOME>/registry/src or <CARGO_HOME>/git/checkouts of the Cargo home Cargo reports; an empty Cargo home makes nothing a dependency. There is no path-name fallback: a directory merely named registry/src is the user's own code (C-06)
    let is_dependency = !parsed.sources.is_empty()
        && parsed
            .sources
            .iter()
            .all(|source| is_under_cargo_home(source, cargo_home));

    // vhco:todo apply-policy -- dependencies are cached by default and workspace-local crates are not, because local code changes constantly and carries the highest false-hit risk for the least benefit
    if is_dependency {
        if !policy.cache_dependencies {
            return KeyDecision::refuse(UncacheableReason::DependenciesDisabled);
        }
    } else if !policy.cache_project_crates {
        return KeyDecision::refuse(UncacheableReason::WorkspaceLocal);
    }

    // vhco:todo reject-unreproducible-linked -- where the platform's linker does not reproduce linked outputs byte for byte (macOS), a proc-macro, dylib, cdylib or binary is compiled, never served: refusing costs one link, serving a different file would break verification and debug info
    if !policy.cache_linked_outputs
        && parsed
            .crate_types
            .iter()
            .any(|kind| matches!(kind.as_str(), "proc-macro" | "dylib" | "cdylib" | "bin"))
    {
        return KeyDecision::refuse(UncacheableReason::LinkedOutputUnreproducible);
    }

    // vhco:todo reject-unsuffixed-outputs -- outputs are told from their neighbours in a shared output directory only by `-C extra-filename`; without it (Rust 1.89-1.99: a workspace cdylib, staticlib or binary in deps/) storing would take the whole directory, so the compile runs and nothing is stored. Checked last, after the policy and platform refusals, so it only stops compiles that would otherwise be cached and never hides their reason (PLAN-2026-0027 N-2). A directory Cargo gives to this one compile (Rust 1.100+: build/<package>/<hash>/out, every build script and own binary) holds only its outputs, so the compile is classified as usual (PROP-2026-0021 C-01); the store still checks every file there is named for the crate (C-02)
    // vhco:error no-output-suffix -- no -C extra-filename outside a per-compile directory => UncacheableReason::NoOutputSuffix returns
    if parsed.extra_filename.is_empty() && !is_per_compile_dir(&parsed.out_dir, package) {
        return KeyDecision::refuse(UncacheableReason::NoOutputSuffix);
    }

    if is_dependency {
        KeyDecision::cacheable()
    } else {
        KeyDecision::own_crate()
    }
}

// vhco:usecase invocation.is_per_compile_dir(out_dir: PathBuf, package: Option<String>) -> bool
// vhco:label Recognise a per-compile output directory
// vhco:about Rust 1.100 and later give every compile its own `<profile>/build/<package>/<hash>/out`. True only when the last four path components are exactly `build`, the package Cargo names in CARGO_PKG_NAME, a 16-digit lowercase hex hash and `out`; no file system access (PROP-2026-0021 R1, R2).
pub fn is_per_compile_dir(out_dir: &Path, package: Option<&str>) -> bool {
    // vhco:todo match-unit-dir-shape -- true only for exactly build/<package>/<16 lowercase hex>/out at the end, by normal path components, with the package Cargo names; an unset or empty package, `..`, a longer or shorter hash, uppercase hex or any other last component is false (PROP-2026-0021 R2)
    let Some(package) = package.filter(|name| !name.is_empty()) else {
        return false;
    };
    let mut tail = out_dir.components().rev();
    let mut next = || match tail.next() {
        Some(Component::Normal(name)) => name.to_str(),
        _ => None,
    };
    let (Some(out), Some(hash), Some(owner), Some(build)) = (next(), next(), next(), next()) else {
        return false;
    };
    out == "out" && is_unit_hash(hash) && owner == package && build == "build"
}

/// Cargo's unit hash: 16 lowercase hex digits.
fn is_unit_hash(text: &str) -> bool {
    text.len() == 16
        && text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// Registry and git sources live under the Cargo home Cargo reports;
/// workspace and path-dependency code does not.
///
/// Only the two source trees count, matched by path components
/// (`Path::starts_with`), so `/home/u/.cargo-old` is not inside
/// `/home/u/.cargo`. Up to v0.3.7 a fallback also accepted any path CONTAINING
/// `/registry/src/` or `/git/checkouts/`, which cached editable path
/// dependencies that merely lived in such a directory. Cargo exports
/// `CARGO_HOME` to rustc even when the caller never set it, so the fallback
/// bought nothing for real builds.
fn is_under_cargo_home(source: &Path, cargo_home: &Path) -> bool {
    if cargo_home.as_os_str().is_empty() {
        return false;
    }
    source.starts_with(cargo_home.join("registry").join("src"))
        || source.starts_with(cargo_home.join("git").join("checkouts"))
}

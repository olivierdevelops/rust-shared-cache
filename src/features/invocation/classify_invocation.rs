use crate::domain::{CachePolicy, KeyDecision, ParsedInvocation, UncacheableReason};
use std::path::Path;

// vhco:usecase invocation.classify_invocation(parsed: ParsedInvocation, policy: CachePolicy, cargo_home: PathBuf) -> KeyDecision
// vhco:label Classify and apply policy
// vhco:about Decides whether an invocation may be cached at all. Every refusal carries a typed cause so the reasons can be counted and reported.
pub fn classify_invocation(
    parsed: &ParsedInvocation,
    policy: &CachePolicy,
    cargo_home: &Path,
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

    // vhco:todo classify-origin -- a crate is a dependency when its source lives under the Cargo home registry or git checkouts; anything else is workspace-local
    let is_dependency = parsed
        .sources
        .iter()
        .any(|source| is_under_cargo_home(source, cargo_home));

    // vhco:todo apply-policy -- dependencies are cached by default and workspace-local crates are not, because local code changes constantly and carries the highest false-hit risk for the least benefit
    if is_dependency {
        if !policy.cache_dependencies {
            return KeyDecision::refuse(UncacheableReason::DependenciesDisabled);
        }
    } else if !policy.cache_project_crates {
        return KeyDecision::refuse(UncacheableReason::WorkspaceLocal);
    }

    KeyDecision::cacheable()
}

/// Registry and git sources live under the Cargo home; workspace code does not.
fn is_under_cargo_home(source: &Path, cargo_home: &Path) -> bool {
    if !cargo_home.as_os_str().is_empty() && source.starts_with(cargo_home) {
        return true;
    }
    // Fall back to the canonical directory names, so the check still works when
    // CARGO_HOME is unset or the path is spelled differently.
    let text = source.to_string_lossy();
    text.contains("/registry/src/") || text.contains("/git/checkouts/")
}

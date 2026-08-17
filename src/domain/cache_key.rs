use serde::{Deserialize, Serialize};

// vhco:domain BuildKey { hex: String }
// vhco:about The identity of one compilation. Two invocations sharing a build key must be interchangeable, or the cache serves wrong code.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct BuildKey {
    pub hex: String,
}

impl BuildKey {
    /// Bumping this invalidates every stored entry. Change it whenever the keying
    /// rules change, so entries keyed by older logic can never be reused.
    pub const SCHEMA_VERSION: u32 = 1;

    pub fn new(hex: impl Into<String>) -> Self {
        BuildKey { hex: hex.into() }
    }

    pub fn short(&self) -> &str {
        &self.hex[..self.hex.len().min(12)]
    }
}

// vhco:domain UncacheableReason { reason: String }
// vhco:about Why an invocation was not cached. A typed cause, not a string, so `stats` can report which reasons dominate and thereby show what to support next.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum UncacheableReason {
    /// A capability probe (`-vV`, `--print`), not a compilation.
    Probe,
    /// A flag we do not recognise; it may affect output, so we refuse to guess.
    UnknownFlag,
    /// `-C incremental` — mutable, project-local compiler state.
    Incremental,
    /// A workspace-local crate, excluded by default policy.
    WorkspaceLocal,
    /// Policy disabled caching for dependencies.
    DependenciesDisabled,
    /// Compiled faster than the configured threshold.
    BelowThreshold,
    /// No output directory could be determined.
    NoOutputDir,
}

impl UncacheableReason {
    pub fn label(&self) -> &'static str {
        match self {
            UncacheableReason::Probe => "probe",
            UncacheableReason::UnknownFlag => "unknown-flag",
            UncacheableReason::Incremental => "incremental",
            UncacheableReason::WorkspaceLocal => "workspace-local",
            UncacheableReason::DependenciesDisabled => "dependencies-disabled",
            UncacheableReason::BelowThreshold => "below-threshold",
            UncacheableReason::NoOutputDir => "no-output-dir",
        }
    }
}

// vhco:domain KeyDecision { cacheable: bool; reason: Option<UncacheableReason> }
// vhco:about Whether this invocation may be cached, and if not, why.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyDecision {
    pub cacheable: bool,
    pub reason: Option<UncacheableReason>,
}

impl KeyDecision {
    pub fn cacheable() -> Self {
        KeyDecision {
            cacheable: true,
            reason: None,
        }
    }

    pub fn refuse(reason: UncacheableReason) -> Self {
        KeyDecision {
            cacheable: false,
            reason: Some(reason),
        }
    }
}

// vhco:domain CompilerIdentity { binary_hash: String; version: String; host: String }
// vhco:about Which compiler produced an artifact. The same source built by a different rustc is a different compilation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompilerIdentity {
    pub binary_hash: String,
    pub version: String,
    pub host: String,
}

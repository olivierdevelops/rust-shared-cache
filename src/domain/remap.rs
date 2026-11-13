// vhco:domain RemapInput { cacheable: bool; caller_remapped: bool; disabled: bool; out_dir: Option<String>; target_dir: Option<String> }
// vhco:about Everything the remap decision depends on for one compilation, gathered at the edge as plain values.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RemapInput {
    /// The invocation passed classification and may be cached.
    pub cacheable: bool,
    /// The caller already supplied `--remap-path-prefix` (directly or via RUSTFLAGS).
    pub caller_remapped: bool,
    /// `RUST_CACHE_NO_AUTO_REMAP` is set.
    pub disabled: bool,
    /// The invocation's `--out-dir`, when it is absolute UTF-8.
    pub out_dir: Option<String>,
    /// The Cargo target directory that contains `out_dir`, when one was found.
    pub target_dir: Option<String>,
}

// vhco:domain RemapStatus { status: String }
// vhco:about Why the wrapper did or did not add a remap to a compilation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemapStatus {
    /// `RUST_CACHE_NO_AUTO_REMAP` is set.
    Disabled,
    /// The caller supplied its own remap; it is respected untouched.
    CallerSupplied,
    /// Not a cacheable compilation (workspace crate, probe, ...): its debuginfo is the user's own.
    NotApplicable,
    /// The target directory could not be established, so no remap is safe to add.
    Unavailable,
    /// A remap was added.
    Injected,
}

// vhco:domain RemapRule { from: String; to: String }
// vhco:about One `--remap-path-prefix=<from>=<to>` argument.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemapRule {
    pub from: String,
    pub to: String,
}

// vhco:domain RemapPlan { status: RemapStatus; rules: Vec<RemapRule> }
// vhco:about The remap decision and, when one is added, its rules.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemapPlan {
    pub status: RemapStatus,
    pub rules: Vec<RemapRule>,
}

impl RemapPlan {
    /// Where the Cargo target directory is mapped to. Debuggers need this to find files under it.
    pub const TARGET_DESTINATION: &'static str = "/__rust_cache_target__";

    pub fn none(status: RemapStatus) -> Self {
        RemapPlan {
            status,
            rules: Vec::new(),
        }
    }

    /// The arguments to append to the compiler's argument list, in rule order.
    pub fn arguments(&self) -> Vec<String> {
        self.rules
            .iter()
            .map(|rule| format!("--remap-path-prefix={}={}", rule.from, rule.to))
            .collect()
    }
}

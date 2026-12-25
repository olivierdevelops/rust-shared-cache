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
    ///
    /// v2 (N1, PLAN-2026-0006): argument ordering became class-aware rather than
    /// globally sorted, extern digests carry their crate name, and `-L` and
    /// `--sysroot` contents entered the key. A v1 entry was keyed by rules that
    /// could collide two different compilations, so v1 entries must never be
    /// served under v2 rules.
    ///
    /// v3 (N2): the key covers the whole source closure rather than the crate
    /// root alone. A v2 entry could be served for a compilation whose non-root
    /// modules had changed since it was stored, so v2 entries must never be
    /// served under v3 rules either.
    /// v4 (N2b): the key covers the compile-time environment rustc reports, so
    /// a crate reading `env!("X")` is keyed on the value it actually read. A v3
    /// entry could be served for a compilation that read a different value, so
    /// v3 entries must never be served under v4 rules.
    ///
    /// v5 (N4a): every manifest output carries a BLAKE3 digest that is checked
    /// before an entry is restored. A v4 manifest has no digest, so it cannot be
    /// verified and must never be served under v5 rules.
    ///
    /// v6 (PROP-2026-0005): a restored hit writes the dep-info environment
    /// records Cargo needs to notice an `env!` value change. The stored bytes
    /// are unchanged, but v5 entries were restored under a broken freshness
    /// contract, so the namespace starts clean; projects need one `cargo clean`
    /// to drop target directories created from the old dep-info.
    ///
    /// v7 (PROP-2026-0007): closure records save target-directory members
    /// relative to the target directory, and each project resolves them to its
    /// own files. A v6 record holds another project's absolute `OUT_DIR` paths
    /// and was how a stale generated file reproduced an old key (INC-2026-0005),
    /// so neither v6 records nor v6 entries are read again.
    pub const SCHEMA_VERSION: u32 = 7;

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
    /// A flag we can parse but whose ordering class is not yet declared. We
    /// cannot prove that reordering its occurrences is safe, and assuming it is
    /// would be a false hit rather than a slow build.
    UnclassifiedFlagOrdering,
    /// A `-L` search directory whose contents could not be enumerated, so the
    /// native inputs reachable from it cannot enter the key.
    LibPathUnenumerable,
    /// The set of source files the compilation reads could not be established,
    /// so the key would cover only the crate root — which omits every file
    /// reached through a `mod` declaration.
    ClosureUnavailable,
    /// The compile-time environment the compilation reads could not be
    /// established. Keying without it would let a crate reading `env!("X")` be
    /// served an artifact built against a different value.
    EnvironmentUnavailable,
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
    /// No `-C extra-filename`, and the outputs cannot be told from other files: the output
    /// directory is shared (Rust 1.89-1.99 `deps/`, where Cargo leaves the suffix out for a
    /// workspace member's `cdylib`, `staticlib` or binary, TEST-2026-0023 T-04), or it is a
    /// per-compile directory holding a file not named for the crate (PROP-2026-0021 R2, R3).
    NoOutputSuffix,
    /// A restored hit's dep-info could not be rendered or written, so Cargo
    /// could not be told what the compilation read; the hit is declined and
    /// the compiler runs instead.
    DepInfoUnavailable,
    /// An alternative spelling of a recorded module file exists or could not
    /// be inspected, so the remembered closure cannot prove rustc would read
    /// the same files; the compiler runs and nothing is stored.
    ModuleLayoutUnverified,
    /// The compilation read a value naming the target directory, which was keyed
    /// relative to it, and a file to be stored contains the absolute target path
    /// (or could not be searched). Shared, it would carry this project's path
    /// into another (PROP-2026-0007 C-03).
    EmbedsTargetPath,
    /// A linked output (proc-macro, dylib, cdylib, bin) on a platform whose linker does not
    /// reproduce it byte for byte (macOS; PROP-2026-0017, TEST-2026-0019 F-2).
    LinkedOutputUnreproducible,
    /// An own crate's compile printed something that could not be recorded (not UTF-8, or
    /// stderr unreadable); without its record the entry is not stored (PROP-2026-0012 R4).
    DiagnosticsUnrecorded,
    /// A C call that is not one plain compile: no `-c`, `-E`, `-S`, or a link (PROP-2026-0020 R2).
    CLink,
    /// A C compile with a flag outside the allowlist (R2).
    CUnknownFlag,
    /// A C compile naming more than one source, or none (R2).
    CMultipleSources,
    /// A compiler that is not gcc or clang by its `--version` (MSVC included) (R2, PLAN-2026-0026 N-4).
    CUnknownCompiler,
    /// The compile writes its own dependency file (`-M*`, `DEPENDENCIES_OUTPUT`) (R12).
    CDependencyFile,
    /// The object holds the target directory's path (R5).
    CEmbedsTargetPath,
    /// A file the compile read names `__DATE__`, `__TIME__` or `__TIMESTAMP__` (R12).
    CTimeMacro,
    /// A file the compile read changed while it ran (R12, ccache's race rule).
    CInputChanged,
    /// A `__has_include` whose operand is not a literal, so its answer cannot be re-checked (R11).
    CDynamicIncludeProbe,
    /// The compile's dependency list, or the compiler's search path, could not be read (R3).
    CDepsUnavailable,
    /// A `GCC_`, `CLANG_` or `CCC_` variable the key does not know (R3, PLAN-2026-0026 N-4).
    CCompilerEnvironment,
}

impl UncacheableReason {
    pub fn label(&self) -> &'static str {
        match self {
            UncacheableReason::Probe => "probe",
            UncacheableReason::UnknownFlag => "unknown-flag",
            UncacheableReason::UnclassifiedFlagOrdering => "unclassified-flag-ordering",
            UncacheableReason::LibPathUnenumerable => "lib-path-unenumerable",
            UncacheableReason::ClosureUnavailable => "closure-unavailable",
            UncacheableReason::EnvironmentUnavailable => "environment-unavailable",
            UncacheableReason::Incremental => "incremental",
            UncacheableReason::WorkspaceLocal => "workspace-local",
            UncacheableReason::DependenciesDisabled => "dependencies-disabled",
            UncacheableReason::BelowThreshold => "below-threshold",
            UncacheableReason::NoOutputDir => "no-output-dir",
            UncacheableReason::NoOutputSuffix => "no-output-suffix",
            UncacheableReason::DepInfoUnavailable => "dep-info-unavailable",
            UncacheableReason::ModuleLayoutUnverified => "module-layout-unverified",
            UncacheableReason::EmbedsTargetPath => "embeds-target-path",
            UncacheableReason::LinkedOutputUnreproducible => "linked-output-unreproducible",
            UncacheableReason::DiagnosticsUnrecorded => "diagnostics-unrecorded",
            UncacheableReason::CLink => "c-link",
            UncacheableReason::CUnknownFlag => "c-unknown-flag",
            UncacheableReason::CMultipleSources => "c-multiple-sources",
            UncacheableReason::CUnknownCompiler => "c-unknown-compiler",
            UncacheableReason::CDependencyFile => "c-dependency-file",
            UncacheableReason::CEmbedsTargetPath => "c-embeds-target-path",
            UncacheableReason::CTimeMacro => "c-time-macro",
            UncacheableReason::CInputChanged => "c-input-changed",
            UncacheableReason::CDynamicIncludeProbe => "c-dynamic-include-probe",
            UncacheableReason::CDepsUnavailable => "c-deps-unavailable",
            UncacheableReason::CCompilerEnvironment => "c-compiler-environment",
        }
    }
}

// vhco:domain KeyDecision { cacheable: bool; reason: Option<UncacheableReason>; own_crate: bool }
// vhco:about Whether this invocation may be cached, and if not, why. `own_crate`: cacheable as the user's own code (RUST_CACHE_WORKSPACE), whose hits replay the compile's messages (PROP-2026-0012).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyDecision {
    pub cacheable: bool,
    pub reason: Option<UncacheableReason>,
    pub own_crate: bool,
}

impl KeyDecision {
    pub fn cacheable() -> Self {
        KeyDecision {
            cacheable: true,
            reason: None,
            own_crate: false,
        }
    }

    /// Cacheable as the user's own crate (PROP-2026-0012).
    pub fn own_crate() -> Self {
        KeyDecision {
            own_crate: true,
            ..KeyDecision::cacheable()
        }
    }

    pub fn refuse(reason: UncacheableReason) -> Self {
        KeyDecision {
            cacheable: false,
            reason: Some(reason),
            own_crate: false,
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

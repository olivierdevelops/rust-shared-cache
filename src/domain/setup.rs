use std::path::PathBuf;

/// The wrapper's executable file name, which is how a configured
/// `build.rustc-wrapper` is recognized as this tool's (PROP-2026-0009 CMD-01/02).
pub const WRAPPER_FILE_NAME: &str = "rust-cache-rustc";

/// Whether a configured wrapper path names this tool's wrapper: the file name is
/// `rust-cache-rustc`, or `rust-cache-rustc.exe` (Windows, PROP-2026-0017 C-10).
pub fn is_wrapper_path(value: &str) -> bool {
    let path = std::path::Path::new(value);
    path.file_stem()
        .is_some_and(|stem| stem == WRAPPER_FILE_NAME)
        && path
            .extension()
            .is_none_or(|extension| extension.eq_ignore_ascii_case("exe"))
}

// vhco:domain EnableDecision { decision: String }
// vhco:about variants: Set { wrapper: String } | AlreadyEnabled | Replace { previous: String; wrapper: String } | Conflict { previous: String }
// vhco:about What `enable` does to `build.rustc-wrapper`: set it, leave it, replace an old or (with --force) foreign value, or refuse to overwrite another program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EnableDecision {
    Set { wrapper: String },
    AlreadyEnabled,
    Replace { previous: String, wrapper: String },
    Conflict { previous: String },
}

// vhco:domain DisableDecision { decision: String }
// vhco:about variants: NotEnabled | Remove | Foreign { value: String }
// vhco:about What `disable` does: nothing when unset, remove this tool's value, or refuse to touch another program's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DisableDecision {
    NotEnabled,
    Remove,
    Foreign { value: String },
}

// vhco:domain ConfigError { message: String }
// vhco:about variants: Unparsable(String) | NotATable(String) | Io(String)
// vhco:about Why the Cargo config could not be read or written. Every variant leaves the file unchanged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigError {
    Unparsable(String),
    NotATable(String),
    Io(String),
}

impl ConfigError {
    pub fn message(&self) -> &str {
        match self {
            ConfigError::Unparsable(m) | ConfigError::NotATable(m) | ConfigError::Io(m) => m,
        }
    }
}

// vhco:domain WrapperStatus { status: String }
// vhco:about variants: EnabledInFile { path: PathBuf } | EnabledByEnv { value: String } | NotEnabled | Foreign { value: String; path: PathBuf }
// vhco:about Whether Cargo will run this tool's wrapper, and from where it is configured (doctor, PROP-2026-0009 CMD-04).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum WrapperStatus {
    EnabledInFile {
        path: PathBuf,
    },
    EnabledByEnv {
        value: String,
    },
    #[default]
    NotEnabled,
    Foreign {
        value: String,
        path: PathBuf,
    },
}

// vhco:domain AutoGcStatus { status: String }
// vhco:about variants: Off | NeverRun { max_bytes: u64; days: i64 } | LastRun { at: i64; max_bytes: u64; days: i64 }
// vhco:about Whether automatic gc is on, its limits, and when it last started (doctor, PROP-2026-0009 CMD-04).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum AutoGcStatus {
    #[default]
    Off,
    NeverRun {
        max_bytes: u64,
        days: i64,
    },
    LastRun {
        at: i64,
        max_bytes: u64,
        days: i64,
    },
}

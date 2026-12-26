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

/// The stand-in compilers' executable names (PROP-2026-0022 CMD-04, CMD-05).
pub const C_STAND_IN: &str = "rust-cache-cc";
pub const CXX_STAND_IN: &str = "rust-cache-cxx";

fn names_program(command: &str, names: &[&str]) -> bool {
    let first = command.split_whitespace().next().unwrap_or_default();
    let path = std::path::Path::new(first);
    path.file_stem()
        .and_then(|stem| stem.to_str())
        .is_some_and(|stem| names.contains(&stem))
        && path
            .extension()
            .is_none_or(|extension| extension.eq_ignore_ascii_case("exe"))
}

/// Whether a compiler command's first word names one of this tool's programs.
pub fn is_own_program(command: &str) -> bool {
    names_program(command, &[C_STAND_IN, CXX_STAND_IN, WRAPPER_FILE_NAME])
}

/// Whether a compiler command's first word names one of the stand-in compilers.
pub fn is_stand_in(command: &str) -> bool {
    names_program(command, &[C_STAND_IN, CXX_STAND_IN])
}

// vhco:domain CRoute { host_cc: Option<String>; host_cxx: Option<String>; enabled: Option<String> }
// vhco:about The three `[env]` entries that route C compiles to the cache, as the user's Cargo config holds them: HOST_CC, HOST_CXX and RUST_CACHE_C (PROP-2026-0022 TYPE-01).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CRoute {
    pub host_cc: Option<String>,
    pub host_cxx: Option<String>,
    pub enabled: Option<String>,
}

// vhco:domain CRouteDecision { decision: String }
// vhco:about variants: Unchanged | Set { entries: Vec<(String, String)> } | Conflict { key: String; previous: String }
// vhco:about What `enable` does to the C routing entries: nothing, write exactly the listed ones, or refuse because one holds another value (PROP-2026-0022 TYPE-02).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CRouteDecision {
    Unchanged,
    Set { entries: Vec<(String, String)> },
    Conflict { key: String, previous: String },
}

// vhco:domain ConfigEdit { wrapper: Option<Option<String>>; env: Vec<(String,Option<String>)> }
// vhco:about One write of the Cargo config. `wrapper`: None leaves build.rustc-wrapper, Some(None) removes it, Some(Some) sets it. `env`: per name, None removes the entry and Some sets it (PROP-2026-0022 TYPE-03).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConfigEdit {
    pub wrapper: Option<Option<String>>,
    pub env: Vec<(String, Option<String>)>,
}

impl ConfigEdit {
    pub fn is_empty(&self) -> bool {
        self.wrapper.is_none() && self.env.is_empty()
    }
}

// vhco:domain CRouteStatus { status: String }
// vhco:about variants: OnInFile { path: PathBuf } | OnByEnv { variable: String } | Off | NotRouted | RoutedButOff
// vhco:about Whether C compiles of build scripts reach the cache, and through which setting (doctor, PROP-2026-0022 TYPE-04).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum CRouteStatus {
    OnInFile {
        path: PathBuf,
    },
    OnByEnv {
        variable: String,
    },
    #[default]
    Off,
    NotRouted,
    RoutedButOff,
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

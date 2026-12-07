//! A build script's C or C++ compile, served in direct mode (PROP-2026-0020 r3).

use super::cache_key::BuildKey;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// What every recorded path and keyed argument says instead of this project's target directory, so
/// the same compile in another target directory computes the same key (PROP-2026-0020 R3).
pub const TARGET_TOKEN: &str = "${RUST_CACHE_TARGET}";

/// What R6's `-ffile-prefix-map` maps the target directory to inside an object.
pub const TARGET_MAP_DESTINATION: &str = "/__rust_cache_target__";

// vhco:domain CompilerFamily { family: String }
// vhco:about variants: Gcc, Clang. The compiler families whose plain compiles are cached; anything else (MSVC, unknown) is passed through.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CompilerFamily {
    Gcc,
    Clang,
}

impl CompilerFamily {
    /// The family from a `--version` banner; `None` for anything that is not gcc or clang.
    pub fn from_banner(banner: &str) -> Option<Self> {
        let first = banner
            .lines()
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        if first.contains("clang") {
            Some(CompilerFamily::Clang)
        } else if first.contains("gcc")
            || first.contains("g++")
            || banner.contains("Free Software Foundation")
        {
            Some(CompilerFamily::Gcc)
        } else {
            None
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            CompilerFamily::Gcc => "gcc",
            CompilerFamily::Clang => "clang",
        }
    }
}

// vhco:domain CCompilerIdentity { path: String; family: CompilerFamily; version: String; binary_hash: String }
// vhco:about The C compiler a compile ran: its resolved path, family, `--version` text and the BLAKE3 of its binary. All four enter the direct key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CCompilerIdentity {
    pub path: String,
    pub family: CompilerFamily,
    pub version: String,
    pub binary_hash: String,
}

// vhco:domain ParsedCCompile { source: String; output: String; language: String; keyed_args: Vec<String>; include_dirs: Vec<String>; search_args: Vec<String> }
// vhco:about A plain compile (`-c`, one source, one `-o`) whose every flag is allowed. `keyed_args`: every argument except `-o` and its value, in order. `include_dirs`: the `-I`, `-iquote`, `-isystem`, `-idirafter` directories as written. `search_args`: the arguments that change where headers are found or what is predefined (for the compiler's own search-path report).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ParsedCCompile {
    pub source: String,
    pub output: String,
    pub language: String,
    pub keyed_args: Vec<String>,
    pub include_dirs: Vec<String>,
    pub search_args: Vec<String>,
}

// vhco:domain CSearchPath { quote: Vec<PathBuf>; bracket: Vec<PathBuf> }
// vhco:about Where the compiler looks for headers, in its own order, as `-E -v` reports it: `quote` for `#include "…"` only (after the includer's directory), `bracket` for both.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CSearchPath {
    pub quote: Vec<std::path::PathBuf>,
    pub bracket: Vec<std::path::PathBuf>,
}

impl CSearchPath {
    /// Every directory in resolution order: the quote-only list, then the bracket list.
    pub fn ordered(&self) -> Vec<&Path> {
        self.quote
            .iter()
            .chain(self.bracket.iter())
            .map(|p| p.as_path())
            .collect()
    }
}

// vhco:domain ScannedFile { path: PathBuf; digest: String; mtime_ns: i128; time_macro: bool; dynamic_probe: bool; probed_names: Vec<String> }
// vhco:about One file a compile read, as read after the compile: its digest and mtime, whether it names __DATE__/__TIME__/__TIMESTAMP__, the literal names its __has_include/__has_include_next ask about, and whether one of them is not a literal.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ScannedFile {
    pub path: std::path::PathBuf,
    pub digest: String,
    pub mtime_ns: i128,
    pub time_macro: bool,
    pub dynamic_probe: bool,
    pub probed_names: Vec<String>,
}

// vhco:domain ProbeState { state: String }
// vhco:about variants: Absent, Present(digest). What a probed path held when the compile was stored; a lookup matches only if it holds the same now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProbeState {
    Absent,
    Present(String),
}

// vhco:domain CReadFile { path: String; digest: String }
// vhco:about One file a stored compile read: its path (target directory tokenised) and its BLAKE3.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CReadFile {
    pub path: String,
    pub digest: String,
}

// vhco:domain CProbe { path: String; state: ProbeState }
// vhco:about One path whose presence could change what the compile reads (a header earlier in the search path, a __has_include answer), with what it held at store time (PROP-2026-0020 R11).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CProbe {
    pub path: String,
    pub state: ProbeState,
}

// vhco:domain CVariant { files: Vec<CReadFile>; probes: Vec<CProbe>; entry: BuildKey }
// vhco:about One stored outcome of a direct key: the files the compile read, the probes, and the entry holding its object. It matches when every file and probe is as recorded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CVariant {
    pub files: Vec<CReadFile>,
    pub probes: Vec<CProbe>,
    pub entry: BuildKey,
}

impl CVariant {
    /// The entry key: the direct key, then every file and probe as recorded. Two variants of one
    /// direct key that read different bytes are two entries.
    pub fn entry_key(direct: &BuildKey, files: &[CReadFile], probes: &[CProbe]) -> BuildKey {
        let mut hasher = blake3::Hasher::new();
        hasher.update(b"c-entry-v1\0");
        hasher.update(direct.hex.as_bytes());
        for file in files {
            hasher.update(b"\0f\0");
            hasher.update(file.path.as_bytes());
            hasher.update(b"\0");
            hasher.update(file.digest.as_bytes());
        }
        for probe in probes {
            hasher.update(b"\0p\0");
            hasher.update(probe.path.as_bytes());
            hasher.update(b"\0");
            match &probe.state {
                ProbeState::Absent => hasher.update(b"-"),
                ProbeState::Present(digest) => hasher.update(digest.as_bytes()),
            };
        }
        BuildKey::new(hasher.finalize().to_hex().to_string())
    }
}

// vhco:domain CManifest { schema: u32; variants: Vec<CVariant> }
// vhco:about The variants stored under one direct key, newest first, at most MAX_VARIANTS (PROP-2026-0020 IO-03).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct CManifest {
    pub schema: u32,
    pub variants: Vec<CVariant>,
}

impl CManifest {
    pub const SCHEMA: u32 = 1;
    pub const MAX_VARIANTS: usize = 16;

    /// Put `variant` first, drop an older copy of the same entry, keep at most MAX_VARIANTS.
    pub fn with_variant(mut self, variant: CVariant) -> Self {
        self.schema = Self::SCHEMA;
        self.variants.retain(|v| v.entry != variant.entry);
        self.variants.insert(0, variant);
        self.variants.truncate(Self::MAX_VARIANTS);
        self
    }
}

// vhco:domain CVariantPlan { files: Vec<CReadFile>; probe_paths: Vec<PathBuf> }
// vhco:about What a miss records: the files read (absolute paths, digests) and the paths to probe; their states are read at the edge.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CVariantPlan {
    pub files: Vec<CReadFile>,
    pub probe_paths: Vec<std::path::PathBuf>,
}

/// `text` with every whole occurrence of `target` replaced by [`TARGET_TOKEN`]: one followed by a
/// path separator, `=`, `:`, a space, a quote or the end, so `/w/t` is not taken out of `/w/tx`.
/// Without a target the text is unchanged.
pub fn tokenize(text: &str, target: Option<&Path>) -> String {
    let Some(target) = target
        .and_then(|t| t.to_str())
        .map(|t| t.trim_end_matches(['/', '\\']))
        .filter(|t| !t.is_empty())
    else {
        return text.to_string();
    };
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(target) {
        let after = &rest[at + target.len()..];
        let whole = after
            .chars()
            .next()
            .is_none_or(|c| matches!(c, '/' | '\\' | '=' | ':' | ' ' | '"' | '\''));
        out.push_str(&rest[..at]);
        out.push_str(if whole { TARGET_TOKEN } else { target });
        rest = after;
    }
    out.push_str(rest);
    out
}

/// The inverse of [`tokenize`] for this project's target directory. A token with no target to
/// put back is left as it is, so the path does not exist and a lookup misses.
pub fn detokenize(text: &str, target: Option<&Path>) -> String {
    match target.and_then(|t| t.to_str()) {
        Some(target) => text.replace(TARGET_TOKEN, target),
        None => text.to_string(),
    }
}

/// `path` without `.` components and with each `..` applied to the component before it, without
/// touching the filesystem. Used only to decide which search directory a header lies in.
pub fn normalize_lexically(path: &Path) -> std::path::PathBuf {
    use std::path::Component;
    let mut out = std::path::PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push("..");
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

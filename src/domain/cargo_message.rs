use serde::{Deserialize, Serialize};
use std::path::PathBuf;

// vhco:domain CargoMessage { reason: String; package_id: String; filenames: Vec<PathBuf>; target_kind: Vec<String>; profile_debug: bool }
// vhco:about The subset of Cargo's --message-format=json stream the observer reads. Deliberately partial: unknown fields and unknown message kinds are ignored so a future Cargo release cannot break us.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CargoMessage {
    pub reason: String,
    #[serde(default)]
    pub package_id: String,
    #[serde(default)]
    pub filenames: Vec<PathBuf>,
    #[serde(default)]
    pub target_kind: Vec<String>,
    #[serde(default)]
    pub profile_debug: bool,
}

impl CargoMessage {
    pub const COMPILER_ARTIFACT: &'static str = "compiler-artifact";

    pub fn is_compiler_artifact(&self) -> bool {
        self.reason == Self::COMPILER_ARTIFACT
    }

    /// Cargo package ids come in several spellings across versions:
    ///   `serde 1.0.228 (registry+https://...)`   (classic)
    ///   `registry+https://...#serde@1.0.228`     (PackageIdSpec, 1.77+)
    /// Both must yield ("serde", "1.0.228") or the per-package report is nonsense.
    pub fn parse_package_id(&self) -> (String, String) {
        let id = self.package_id.trim();
        if let Some(frag) = id.rsplit('#').next().filter(|f| *f != id) {
            if let Some((name, version)) = frag.rsplit_once('@') {
                return (name.to_string(), version.to_string());
            }
            // `...#1.0.228` — name is the last path segment of the url part.
            if frag.chars().next().is_some_and(|c| c.is_ascii_digit()) {
                let name = id
                    .split('#')
                    .next()
                    .and_then(|u| u.trim_end_matches('/').rsplit('/').next())
                    .unwrap_or("unknown");
                return (name.to_string(), frag.to_string());
            }
            return (frag.to_string(), String::new());
        }
        let mut parts = id.split_whitespace();
        let name = parts.next().unwrap_or("unknown").to_string();
        let version = parts.next().unwrap_or("").to_string();
        (name, version)
    }

    pub fn profile(&self) -> &'static str {
        if self.profile_debug {
            "dev"
        } else {
            "release"
        }
    }
}

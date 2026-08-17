use serde::{Deserialize, Serialize};
use std::path::PathBuf;

// vhco:domain ArtifactKind { kind: String }
// vhco:about The class of a compiled output. Metadata and code deduplicate at very different rates, so the report is broken down by this.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ArtifactKind {
    Rlib,
    Rmeta,
    DyLib,
    Object,
    Binary,
    Other,
}

impl ArtifactKind {
    /// Classify by file extension, the only signal Cargo's artifact messages reliably give us.
    pub fn from_path(path: &std::path::Path) -> Self {
        match path.extension().and_then(|e| e.to_str()) {
            Some("rlib") => ArtifactKind::Rlib,
            Some("rmeta") => ArtifactKind::Rmeta,
            Some("so") | Some("dylib") | Some("dll") => ArtifactKind::DyLib,
            Some("o") => ArtifactKind::Object,
            None => ArtifactKind::Binary,
            _ => ArtifactKind::Other,
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            ArtifactKind::Rlib => "rlib",
            ArtifactKind::Rmeta => "rmeta",
            ArtifactKind::DyLib => "dylib",
            ArtifactKind::Object => "object",
            ArtifactKind::Binary => "binary",
            ArtifactKind::Other => "other",
        }
    }
}

// vhco:domain FileIdentity { device: u64; inode: u64 }
// vhco:about Physical file identity. Two paths sharing a (device, inode) are ONE file on disk — the observer must never count them twice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FileIdentity {
    pub device: u64,
    pub inode: u64,
}

// vhco:domain ArtifactRef { package_name: String; package_version: String; path: PathBuf; kind: ArtifactKind; profile: String }
// vhco:about One compiled output produced by a build, before it has been hashed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactRef {
    pub package_name: String,
    pub package_version: String,
    pub path: PathBuf,
    pub kind: ArtifactKind,
    pub profile: String,
}

// vhco:domain ContentHash { hex: String }
// vhco:about A BLAKE3 content digest. Identical content anywhere on the machine yields the same value — that is what makes deduplication measurable.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ContentHash {
    pub hex: String,
}

impl ContentHash {
    pub fn new(hex: impl Into<String>) -> Self {
        ContentHash { hex: hex.into() }
    }

    pub fn short(&self) -> &str {
        &self.hex[..self.hex.len().min(12)]
    }
}

// vhco:domain HashedArtifact { artifact: ArtifactRef; hash: ContentHash; size: u64; identity: FileIdentity }
// vhco:about An artifact with its content hash, byte size, and physical identity — the unit the duplication analysis consumes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HashedArtifact {
    pub artifact: ArtifactRef,
    pub hash: ContentHash,
    pub size: u64,
    pub identity: FileIdentity,
}

/// What a `ContentHasher` returns for one file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HashedFile {
    pub hash: ContentHash,
    pub size: u64,
    pub identity: FileIdentity,
}

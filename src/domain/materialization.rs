use serde::{Deserialize, Serialize};

// vhco:domain Strategy { strategy: String }
// vhco:about How a cached artifact is placed into a project. Hard links consume no extra blocks, reflinks share blocks until written, copies always work.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Strategy {
    /// Choose the cheapest strategy the filesystem supports.
    Auto,
    Hardlink,
    Reflink,
    Copy,
}

impl Strategy {
    pub fn label(&self) -> &'static str {
        match self {
            Strategy::Auto => "auto",
            Strategy::Hardlink => "hardlink",
            Strategy::Reflink => "reflink",
            Strategy::Copy => "copy",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "auto" => Some(Strategy::Auto),
            "hardlink" => Some(Strategy::Hardlink),
            "reflink" => Some(Strategy::Reflink),
            "copy" => Some(Strategy::Copy),
            _ => None,
        }
    }
}

// vhco:domain FsCapabilities { same_device: bool; hardlink: bool; reflink: bool }
// vhco:about What the filesystem between the cache and a project can actually do. Probed, never assumed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FsCapabilities {
    pub same_device: bool,
    pub hardlink: bool,
    pub reflink: bool,
}

impl FsCapabilities {
    /// The always-safe answer when nothing could be probed: copy works everywhere.
    pub fn none() -> Self {
        FsCapabilities {
            same_device: false,
            hardlink: false,
            reflink: false,
        }
    }
}

use std::path::PathBuf;

use crate::domain::EnvEntry;

// vhco:domain AnchorError { error: String }
// vhco:about Why a closure could not be saved relative to its target directory. A member that already looks anchored could not be told apart from one that is, so the closure is not recorded and the entry is not stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnchorError {
    /// A member already begins with the target token
    /// (`RemapPlan::TARGET_DESTINATION`); no real file does.
    AmbiguousMember(PathBuf),
}

// vhco:domain RelocatedEnv { entries: Vec<EnvEntry>; relocated: bool }
// vhco:about The environment as it is folded into the key: values naming a path inside the owned target directory are written relative to it, so the same dependency keys alike in every project. `relocated` says whether any value was rewritten, which obliges the store path to prove the outputs do not embed the absolute path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelocatedEnv {
    /// Same order and length as the input.
    pub entries: Vec<EnvEntry>,
    /// At least one value was rewritten.
    pub relocated: bool,
}

// vhco:domain PathFreeVerdict { verdict: String }
// vhco:about Whether the files about to be stored are proven free of the absolute target-directory path. Anything but PathFree refuses the store: an `env!("OUT_DIR")` literal is not rewritten by --remap-path-prefix, so an entry containing one would carry this project's path into another.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PathFreeVerdict {
    /// No file contains the path.
    PathFree,
    /// The first file, in input order, that contains the path.
    Embeds(PathBuf),
    /// The first file that could not be searched, or the first file when the
    /// path itself is unusable as a needle.
    Unverifiable(PathBuf),
}

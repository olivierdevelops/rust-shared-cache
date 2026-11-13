use std::path::PathBuf;

// vhco:domain PathPresence { presence: String }
// vhco:about What a metadata lookup established about one path. Only `Missing` is proof of absence; an error that is not "not found" proves nothing either way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathPresence {
    /// The lookup reported "not found".
    Missing,
    /// Something exists at the path: a file, a directory or a symlink (even a dangling one).
    Present,
    /// The lookup failed for another reason (permissions, not a directory, ...).
    Unknown,
}

// vhco:domain ModuleLayoutReason { reason: String }
// vhco:about Why the module-layout guard refused a closure. Internal: never printed, because the refusal label alone is the stable diagnostic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModuleLayoutReason {
    /// An alternative module file exists.
    Present,
    /// An alternative module file could not be inspected.
    Uninspectable,
    /// More than 4096 alternatives; refused before any probe.
    TooManyCandidates,
    /// An empty closure, an unusable path, or a `mod.rs` without a usable directory name.
    InvalidPath,
}

// vhco:domain ModuleLayoutVerdict { reusable: bool; candidate: Option<PathBuf>; reason: Option<ModuleLayoutReason> }
// vhco:about Whether a remembered closure may be reused without rustc resolving modules again. `reusable` is true exactly when both options are None; `candidate` names the first alternative that blocked reuse when one was probed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleLayoutVerdict {
    pub reusable: bool,
    pub candidate: Option<PathBuf>,
    pub reason: Option<ModuleLayoutReason>,
}

impl ModuleLayoutVerdict {
    pub fn reusable() -> Self {
        ModuleLayoutVerdict {
            reusable: true,
            candidate: None,
            reason: None,
        }
    }

    pub fn refuse(reason: ModuleLayoutReason, candidate: Option<PathBuf>) -> Self {
        ModuleLayoutVerdict {
            reusable: false,
            candidate,
            reason: Some(reason),
        }
    }
}

use super::ports::PathProbe;
use crate::domain::{ModuleLayoutReason, ModuleLayoutVerdict, PathPresence};
use std::collections::BTreeSet;
use std::path::PathBuf;

/// More alternatives than this are refused before any filesystem call.
pub const MAX_CANDIDATES: usize = 4096;

// vhco:usecase closure.guard_module_layout(paths: Vec<PathBuf>) -> ModuleLayoutVerdict needs PathProbe
// vhco:label Prove no alternative module file exists
// vhco:about A remembered closure lists the files a compilation read, not the files it would have rejected. `mod foo;` accepts foo.rs or foo/mod.rs and rustc refuses the crate when both exist (E0761); adding the second file changes no digested input, so without this check the old hit is served (F-03). The guard requires every alternative spelling of every recorded source to be provably missing.
// vhco:example paths=["/p/src/lib.rs","/p/src/foo.rs"], nothing else exists => reusable
pub fn guard_module_layout(paths: &[PathBuf], probe: &dyn PathProbe) -> ModuleLayoutVerdict {
    // vhco:todo require-paths -- an empty closure proves nothing, so it is refused as InvalidPath rather than treated as nothing to check
    if paths.is_empty() {
        return ModuleLayoutVerdict::refuse(ModuleLayoutReason::InvalidPath, None);
    }

    let mut candidates: BTreeSet<PathBuf> = BTreeSet::new();
    for path in paths {
        let candidate = match alternative(path) {
            Ok(Some(candidate)) => candidate,
            Ok(None) => continue,
            Err(()) => return ModuleLayoutVerdict::refuse(ModuleLayoutReason::InvalidPath, None),
        };
        candidates.insert(candidate);
        // vhco:todo bound-the-candidates -- deduplicate and sort candidates; more than 4096 is TooManyCandidates, decided before any probe, so a huge closure costs no filesystem calls
        if candidates.len() > MAX_CANDIDATES {
            return ModuleLayoutVerdict::refuse(ModuleLayoutReason::TooManyCandidates, None);
        }
    }

    // vhco:todo every-alternative-must-be-missing -- probe candidates in sorted order; anything present (file, directory, symlink, even dangling) or uninspectable refuses with that candidate. Only when every alternative is provably missing is the closure reusable — this is the transition rustc rejects with E0761 that a remembered closure cannot see (F-03)
    for candidate in candidates {
        let reason = match probe.presence(&candidate) {
            PathPresence::Missing => continue,
            PathPresence::Present => ModuleLayoutReason::Present,
            PathPresence::Unknown => ModuleLayoutReason::Uninspectable,
        };
        return ModuleLayoutVerdict::refuse(reason, Some(candidate));
    }
    ModuleLayoutVerdict::reusable()
}

/// The other spelling rustc would accept for the module this file could be.
/// `Ok(None)` for a non-`.rs` path; `Err` for a path that cannot be reasoned
/// about.
fn alternative(path: &std::path::Path) -> Result<Option<PathBuf>, ()> {
    // vhco:todo refuse-unusable-paths -- an empty or non-UTF-8 path, or a mod.rs with no usable directory name, is InvalidPath; non-.rs paths add no candidate
    let text = path.to_str().ok_or(())?;
    if text.is_empty() {
        return Err(());
    }
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
        return Err(());
    };
    if !name.ends_with(".rs") {
        return Ok(None);
    }
    // vhco:todo derive-alternative-spellings -- for every recorded .rs path derive the other spelling rustc would also accept for a module: foo.rs -> foo/mod.rs, and foo/mod.rs -> foo.rs (append .rs to the directory name, never replace a dotted extension). Crate roots and #[path] files included: the guard cannot tell which files came from a plain `mod`, so it may refuse a valid layout, never accept an ambiguous one
    if name == "mod.rs" {
        let directory = path.parent().ok_or(())?;
        let directory_name = directory
            .file_name()
            .and_then(|name| name.to_str())
            .filter(|name| !name.is_empty())
            .ok_or(())?;
        let grandparent = directory.parent().unwrap_or(std::path::Path::new(""));
        return Ok(Some(grandparent.join(format!("{directory_name}.rs"))));
    }
    let stem = &text[..text.len() - ".rs".len()];
    if stem.is_empty() || stem.ends_with('/') {
        return Err(());
    }
    Ok(Some(PathBuf::from(stem).join("mod.rs")))
}

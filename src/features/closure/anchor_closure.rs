use crate::domain::{AnchorError, RemapPlan, SourceClosure};
use std::path::{Path, PathBuf};

/// The token that stands for "this project's target directory" in a saved
/// closure: the destination the wrapper's own remap already uses.
pub(super) fn token() -> &'static Path {
    Path::new(RemapPlan::TARGET_DESTINATION)
}

// vhco:usecase closure.anchor_closure(closure: SourceClosure, target: Option<PathBuf>) -> Result<SourceClosure,AnchorError>
// vhco:label Save target-directory members relative to the target
// vhco:about A closure is remembered per fast key, and with the wrapper's own remap the fast key is the same in every project. Members inside the target directory (generated OUT_DIR files) belong to ONE project, so they are saved relative to it; registry sources and the sysroot are shared and stay absolute.
// vhco:example closure={"paths":["/p/target/debug/build/x-1/out/gen.rs"]} target="/p/target" => {"paths":["/__rust_cache_target__/debug/build/x-1/out/gen.rs"]}
pub fn anchor_closure(
    closure: SourceClosure,
    target: Option<&Path>,
) -> Result<SourceClosure, AnchorError> {
    // vhco:todo no-target-no-change -- without an owned target directory the closure is returned unchanged: such builds keep --out-dir in the fast key, so their records are never shared
    let Some(target) = target else {
        return Ok(closure);
    };

    let mut paths = Vec::with_capacity(closure.paths.len());
    for member in closure.paths {
        // vhco:todo refuse-ambiguous-member -- a member that already starts with the token /__rust_cache_target__ could not be told apart from an anchored one, so the closure is refused with AnchorError::AmbiguousMember and nothing is stored
        // vhco:error ambiguous-member -- a member already begins with the token => AnchorError::AmbiguousMember returns
        if member.starts_with(token()) {
            return Err(AnchorError::AmbiguousMember(member));
        }
        // vhco:todo anchor-members-under-target -- each member under the target directory by path components (not by string prefix: /p/target2 is not under /p/target) is rewritten to the token joined with its relative path; other members, the fast key, env and timestamp are kept, in order (PROP-2026-0007 C-01, F-04)
        // vhco:step anchor strip_prefix -- Path::strip_prefix compares whole components
        let anchored = match member.strip_prefix(target) {
            Ok(relative) => join_relative(token(), relative),
            Err(_) => member,
        };
        paths.push(anchored);
    }
    Ok(SourceClosure { paths, ..closure })
}

/// `base` joined with `relative`; an empty remainder is `base` itself.
pub(super) fn join_relative(base: &Path, relative: &Path) -> PathBuf {
    if relative.as_os_str().is_empty() {
        base.to_path_buf()
    } else {
        base.join(relative)
    }
}

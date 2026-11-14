use crate::domain::{AnchorError, EnvEntry, RelocatedEnv, RemapPlan, SourceClosure};
use std::path::{Path, PathBuf};

/// The token that stands for "this project's target directory" in a saved
/// closure: the destination the wrapper's own remap already uses.
fn token() -> &'static Path {
    Path::new(RemapPlan::TARGET_DESTINATION)
}

// vhco:usecase closure.anchor_closure(closure: SourceClosure, target: Option<PathBuf>) -> Result<SourceClosure, AnchorError>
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

// vhco:usecase closure.resolve_closure(recorded: SourceClosure, target: Option<PathBuf>) -> Option<SourceClosure>
// vhco:label Resolve anchored members against this project's target
// vhco:about The other half of anchor_closure: a saved record is turned back into THIS project's paths before anything is digested, so a project never keys on, or reports to Cargo, another project's generated files (INC-2026-0005).
// vhco:example recorded={"paths":["/__rust_cache_target__/debug/build/x-1/out/gen.rs"]} target="/q/target" => {"paths":["/q/target/debug/build/x-1/out/gen.rs"]}
pub fn resolve_closure(recorded: SourceClosure, target: Option<&Path>) -> Option<SourceClosure> {
    let mut paths = Vec::with_capacity(recorded.paths.len());
    for member in recorded.paths {
        match member.strip_prefix(token()) {
            // vhco:todo resolve-token-members -- each member starting with the token is rewritten to the CURRENT target directory joined with its remainder, so a project only digests its own generated files; order is kept
            Ok(relative) => {
                // vhco:todo token-without-target-is-stale -- a record with a token member and no owned target directory cannot be resolved; None makes the caller compile and re-record
                // vhco:error unresolvable-member -- a token member and no target => None returns
                let target = target?;
                paths.push(join_relative(target, relative));
            }
            Err(_) => paths.push(member),
        }
    }
    Some(SourceClosure { paths, ..recorded })
}

/// `base` joined with `relative`; an empty remainder is `base` itself.
fn join_relative(base: &Path, relative: &Path) -> PathBuf {
    if relative.as_os_str().is_empty() {
        base.to_path_buf()
    } else {
        base.join(relative)
    }
}

// vhco:usecase closure.relocate_env(env: Vec<EnvEntry>, target: Option<PathBuf>) -> RelocatedEnv
// vhco:label Key target-relative environment values
// vhco:about OUT_DIR is <target>/debug/build/<pkg>-<hash>/out, so keying it verbatim gives every project a different key for byte-identical outputs (RPT-2026-0015 r2: serde, serde_core, thiserror, rustversion). Keyed relative to the owned target directory, the value is the same everywhere; the store path must then prove the outputs do not embed the absolute path (cache.check_path_free).
// vhco:example env=[{"name":"OUT_DIR","value":"/p/target/debug/build/s-1/out"}] target="/p/target" => {"entries":[{"name":"OUT_DIR","value":"/__rust_cache_target__/debug/build/s-1/out"}],"relocated":true}
pub fn relocate_env(env: &[EnvEntry], target: Option<&Path>) -> RelocatedEnv {
    // vhco:todo identity-without-target -- no owned target directory, or one that is not UTF-8: entries unchanged and relocated=false
    let Some(target) = target.and_then(Path::to_str) else {
        return RelocatedEnv {
            entries: env.to_vec(),
            relocated: false,
        };
    };

    let mut relocated = false;
    let entries = env
        .iter()
        .map(|entry| {
            // vhco:todo replace-target-prefix -- a value equal to the target directory, or starting with it followed by '/', has that prefix replaced by the token; unset values and all others are unchanged; order and length kept (PROP-2026-0007 C-02)
            // vhco:step match strip_prefix -- `/p/target2` is not inside `/p/target`: the remainder must be empty or start with '/'
            let value = entry.value.as_deref().and_then(|value| {
                let rest = value.strip_prefix(target)?;
                (rest.is_empty() || rest.starts_with('/'))
                    .then(|| format!("{}{rest}", RemapPlan::TARGET_DESTINATION))
            });
            match value {
                Some(value) => {
                    relocated = true;
                    EnvEntry {
                        name: entry.name.clone(),
                        value: Some(value),
                    }
                }
                None => entry.clone(),
            }
        })
        .collect();
    // vhco:todo report-whether-replaced -- relocated is true iff at least one value was replaced, which obliges the store path to prove the outputs do not embed the target path
    RelocatedEnv { entries, relocated }
}

// vhco:usecase closure.redact_closure(closure: SourceClosure) -> SourceClosure
// vhco:label Keep only variable names in a saved closure
// vhco:about A saved closure needs the NAMES of the variables a compilation read: every lookup re-reads their current values. Up to v0.3.10 the values were saved too, in plain text, including any secret a dependency read with env! (PROP-2026-0008).
// vhco:example closure={"env":[{"name":"API_TOKEN","value":"s3cret"}]} => {"env":[{"name":"API_TOKEN","value":null}]}
pub fn redact_closure(closure: SourceClosure) -> SourceClosure {
    // vhco:todo null-every-value -- every env entry keeps its name and position with value set to null; paths, fast key and timestamp unchanged; a record without an env section stays without one. Lookups re-read current values by name, so nothing a key or hit depends on is lost (PROP-2026-0008 C-01)
    let env = closure.env.map(|entries| {
        entries
            .into_iter()
            .map(|entry| EnvEntry {
                name: entry.name,
                value: None,
            })
            .collect()
    });
    SourceClosure { env, ..closure }
}

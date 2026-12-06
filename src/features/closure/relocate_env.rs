use crate::domain::{EnvEntry, RelocatedEnv, RemapPlan};
use std::path::Path;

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
                (rest.is_empty() || rest.starts_with(std::path::is_separator))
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

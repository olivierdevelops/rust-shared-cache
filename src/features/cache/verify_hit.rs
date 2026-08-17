use crate::domain::{OutputFile, OutputRole, VerifyVerdict};

// vhco:usecase cache.verify_hit(restored: Vec<OutputFile>, restored_bytes: Vec<Vec<u8>>, recompiled: Vec<OutputFile>, recompiled_bytes: Vec<Vec<u8>>) -> VerifyVerdict
// vhco:label Verify a hit against a real compile
// vhco:about The only empirical check that a build key captured every input. A divergence means the key is incomplete and the cache is unsafe.
pub fn verify_hit(
    restored: &[OutputFile],
    restored_bytes: &[Vec<u8>],
    recompiled: &[OutputFile],
    recompiled_bytes: &[Vec<u8>],
) -> VerifyVerdict {
    // vhco:todo compare-file-set -- the two output sets must name the same files; a difference in the set is itself a divergence, not a detail
    // Dependency-info files are excluded on both sides: they record absolute paths
    // into the producing project and are regenerated per project rather than cached,
    // so comparing them would flag a difference that is by design.
    let comparable = |f: &&OutputFile| f.role != OutputRole::DepInfo;
    let mut restored_names: Vec<&str> = restored
        .iter()
        .filter(comparable)
        .map(|f| f.relative_name.as_str())
        .collect();
    let mut recompiled_names: Vec<&str> = recompiled
        .iter()
        .filter(comparable)
        .map(|f| f.relative_name.as_str())
        .collect();
    restored_names.sort_unstable();
    recompiled_names.sort_unstable();

    if restored_names != recompiled_names {
        let missing = recompiled_names
            .iter()
            .find(|name| !restored_names.contains(name))
            .or_else(|| {
                restored_names
                    .iter()
                    .find(|name| !recompiled_names.contains(name))
            });
        return VerifyVerdict {
            identical: false,
            first_divergence: Some(format!(
                "output set differs (e.g. {})",
                missing.copied().unwrap_or("unknown")
            )),
        };
    }

    // vhco:todo compare-bytes -- compare every output byte for byte and report the first file that differs, so a keying bug is named rather than merely detected
    for (index, file) in restored.iter().enumerate() {
        // Excluded for the same reason as above: a .d file is regenerated per
        // project, so its bytes differ by design and say nothing about the key.
        if file.role == OutputRole::DepInfo {
            continue;
        }
        let position = recompiled
            .iter()
            .position(|f| f.relative_name == file.relative_name);
        let (Some(position), Some(left)) = (position, restored_bytes.get(index)) else {
            continue;
        };
        let Some(right) = recompiled_bytes.get(position) else {
            continue;
        };
        if left != right {
            return VerifyVerdict {
                identical: false,
                first_divergence: Some(file.relative_name.clone()),
            };
        }
    }

    VerifyVerdict {
        identical: true,
        first_divergence: None,
    }
}

use crate::domain::c_compile::detokenize;
use crate::domain::CVariant;
use crate::features::cache::ports::FileProbe;
use std::path::Path;

// vhco:usecase cache.match_c_variant(variant: CVariant, target: Option<PathBuf>) -> bool needs FileProbe
// vhco:label Check a stored C variant against the files now
// vhco:about The second half of a direct-mode lookup (PROP-2026-0020 R3, R11): a variant is served only if every file it read still has its recorded digest and every probe still has its recorded state, with the target-directory token read as this project's target directory. Stops at the first difference.
// vhco:example variant="2 files, 3 probes" => "true"
pub fn match_c_variant(variant: &CVariant, target: Option<&Path>, probe: &dyn FileProbe) -> bool {
    // vhco:todo digest-files -- every listed file must digest to its recorded value; a missing or changed file is a miss
    for file in &variant.files {
        // vhco:step digest probe.digest -- one read of each file, in recorded order
        let path = detokenize(&file.path, target);
        if probe.digest(Path::new(&path)).as_deref() != Some(file.digest.as_str()) {
            return false;
        }
    }
    // vhco:todo check-probes -- every probe must hold what it held at store time: a header that appeared earlier in the search path, or a __has_include answer that changed, is a miss
    for recorded in &variant.probes {
        // vhco:step stat probe.state -- a stat, and a digest only for a probe recorded present
        let path = detokenize(&recorded.path, target);
        if probe.state(Path::new(&path)) != recorded.state {
            return false;
        }
    }
    true
}

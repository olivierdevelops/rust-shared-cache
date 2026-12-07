use crate::domain::{BuildKey, OutputFile, OutputRole, ParsedInvocation, StorePlan};

// vhco:usecase cache.plan_store(key: BuildKey, parsed: ParsedInvocation, produced: Vec<OutputFile>) -> StorePlan
// vhco:label Plan how to store outputs
// vhco:about Decides which produced files enter the cache and under what names.
pub fn plan_store(key: &BuildKey, parsed: &ParsedInvocation, produced: &[OutputFile]) -> StorePlan {
    // vhco:todo capture-emit-set -- include every file the compilation produced; a restore missing even one will not satisfy Cargo and the hit is worthless
    // vhco:todo relative-names -- store each output under its file name alone, never an absolute path, so the entry can be restored into any project's output directory
    // vhco:todo exclude-dep-info -- a .d file records absolute paths into the producing project's target directory, so restoring one into a different project would hand Cargo dependency information naming a directory that project does not own. Cargo regenerates it cheaply, so it is deliberately never cached.
    let files: Vec<OutputFile> = produced
        .iter()
        .filter(|file| !file.relative_name.contains('/'))
        .filter(|file| file.role != OutputRole::DepInfo)
        .cloned()
        .collect();

    StorePlan {
        build_key: key.clone(),
        crate_name: parsed.crate_name.clone(),
        files,
        source_dir: parsed.out_dir.clone(),
        // Set by the caller for an own crate, from the compile's captured stderr.
        diagnostics: None,
    }
}

use crate::domain::OutputFile;

// vhco:usecase cache.outputs_named_for(crate_name: String, outputs: Vec<OutputFile>) -> bool
// vhco:label Check a per-compile directory holds only the crate's files
// vhco:about Without `-C extra-filename` the scan takes every file in the output directory. A per-compile directory (Rust 1.100+) should hold only this compile's outputs, and rustc names them from the crate: `<crate>`, `<crate>.d`, `lib<crate>.so`, `<crate>.dll`, `<crate>.pdb`. A file named otherwise is not this compile's, so nothing is stored (PROP-2026-0021 R3).
// vhco:example crate_name="app" outputs=["app", "app.d"] => true
// vhco:example crate_name="app" outputs=["app", "stray.txt"] => false
pub fn outputs_named_for(crate_name: &str, outputs: &[OutputFile]) -> bool {
    // vhco:todo refuse-foreign-output -- one file not named for the crate refuses the whole store; an empty crate name proves nothing
    if crate_name.is_empty() {
        return false;
    }
    outputs.iter().all(|output| {
        let name = output.relative_name.as_str();
        name.starts_with(crate_name)
            || name
                .strip_prefix("lib")
                .is_some_and(|rest| rest.starts_with(crate_name))
    })
}

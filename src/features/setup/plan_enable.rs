use crate::domain::{EnableDecision, WRAPPER_FILE_NAME};
use std::path::Path;

// vhco:usecase setup.plan_enable(current: Option<String>, wrapper: PathBuf, force: bool) -> EnableDecision
// vhco:label Decide what enable does
// vhco:about Decides what `cargo shared-cache enable` does with the configured `build.rustc-wrapper`: set it when absent, leave it when it already names this wrapper, replace an older install of this tool, and never overwrite another program unless forced (PROP-2026-0009 C-01).
// vhco:example current=null => "Set"
pub fn plan_enable(current: Option<&str>, wrapper: &Path, force: bool) -> EnableDecision {
    // vhco:todo never-replace-a-foreign-wrapper -- another program in build.rustc-wrapper (sccache, a custom script) is the user's choice; replacing it silently would change every build on the machine, so it is refused unless --force is given
    // vhco:todo idempotent -- a second enable with the same wrapper must write nothing, so running it twice or from a script is harmless
    // vhco:todo upgrade-own-install -- a value whose file name is rust-cache-rustc is this tool installed elsewhere; pointing it at the current install needs no --force
    let wrapper = wrapper.to_string_lossy().to_string();
    // vhco:step absent -- nothing configured => Set
    let Some(previous) = current else {
        return EnableDecision::Set { wrapper };
    };
    // vhco:step same -- already this wrapper => AlreadyEnabled, nothing written
    if previous == wrapper {
        return EnableDecision::AlreadyEnabled;
    }
    // vhco:step ours-elsewhere -- an older install of this tool => Replace without --force
    let ours = Path::new(previous)
        .file_name()
        .is_some_and(|name| name == WRAPPER_FILE_NAME);
    if ours || force {
        return EnableDecision::Replace {
            previous: previous.to_string(),
            wrapper,
        };
    }
    // vhco:error foreign-wrapper -- another program is configured and --force was not given => EnableDecision::Conflict returns
    EnableDecision::Conflict {
        previous: previous.to_string(),
    }
}

use super::ports::FsLinker;
use crate::domain::Strategy;
use std::path::Path;

// vhco:usecase materialize.materialize_file(strategy: Strategy, source: PathBuf, destination: PathBuf) -> Strategy needs FsLinker
// vhco:label Materialize one cached file
// vhco:about Places one file and reports which strategy actually succeeded, which may differ from the one requested.
pub fn materialize_file(
    strategy: Strategy,
    source: &Path,
    destination: &Path,
    linker: &dyn FsLinker,
) -> Option<Strategy> {
    // vhco:todo attempt-chosen -- try the chosen strategy first and report what actually worked, so the caller and doctor can describe what the filesystem did rather than what was asked
    match strategy {
        Strategy::Hardlink | Strategy::Auto => {
            if linker.hardlink(source, destination) {
                return Some(Strategy::Hardlink);
            }
        }
        Strategy::Reflink => {
            if linker.reflink(source, destination) {
                return Some(Strategy::Reflink);
            }
        }
        Strategy::Copy => {
            return linker.copy(source, destination).then_some(Strategy::Copy);
        }
    }

    // vhco:todo degrade-on-failure -- a cross-device link or an exhausted link count must never break a compile, so walk down the chain to copy rather than failing
    if strategy != Strategy::Copy && linker.reflink(source, destination) {
        return Some(Strategy::Reflink);
    }
    linker.copy(source, destination).then_some(Strategy::Copy)
}

use super::ports::ArtifactLister;
use crate::domain::{ArtifactKind, ArtifactRef, CargoMessage};

/// Artifacts found, plus how many Cargo named that were not on disk.
pub struct Collected {
    pub artifacts: Vec<ArtifactRef>,
    pub skipped_missing: usize,
}

// vhco:usecase observe.collect_artifacts(messages: Vec<CargoMessage>) -> Vec<ArtifactRef> needs ArtifactLister
// vhco:label Collect artifacts from a Cargo build
// vhco:about Turns Cargo's JSON message stream into the list of compiled outputs to hash.
pub fn collect_artifacts(messages: &[CargoMessage], lister: &dyn ArtifactLister) -> Collected {
    let mut artifacts = Vec::new();
    let mut skipped_missing = 0usize;

    // vhco:step Walk every message Cargo emitted, in order.
    for message in messages {
        // vhco:todo parse-stream -- keep only compiler-artifact messages; every other kind is ignored so a future Cargo release cannot break the observer
        if !message.is_compiler_artifact() {
            continue;
        }
        // vhco:step Resolve the package identity once per message, not once per file.
        let (package_name, package_version) = message.parse_package_id();
        let profile = message.profile().to_string();

        for path in &message.filenames {
            // vhco:todo skip-missing -- Cargo names paths that may not exist (e.g. an rmeta-only unit); count them and move on rather than failing
            if !lister.exists(path) {
                skipped_missing += 1;
                continue;
            }
            // vhco:step Classify by extension and record one ArtifactRef per real file.
            artifacts.push(ArtifactRef {
                package_name: package_name.clone(),
                package_version: package_version.clone(),
                path: path.clone(),
                kind: ArtifactKind::from_path(path),
                profile: profile.clone(),
            });
        }
    }

    Collected {
        artifacts,
        skipped_missing,
    }
}

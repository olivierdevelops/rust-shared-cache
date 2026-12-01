use crate::domain::{TargetCandidate, TrimSelection};

// vhco:usecase trim.select_trim_targets(requested: Vec<TargetCandidate>, recorded: Vec<TargetCandidate>) -> TrimSelection
// vhco:label Choose which target directories to trim
// vhco:about With paths given, trims those that validate as Cargo target directories and reports the rest, which refuses the command. Without paths, trims every recorded target directory that still validates and forgets the records that no longer do (PROP-2026-0016 C-01, C-03).
// vhco:example requested=[] recorded=[{path:"/a/target",valid:true},{path:"/gone/target",valid:false}] => {targets:["/a/target"],forget:["/gone/target"],invalid:[]}
pub fn select_trim_targets(
    requested: &[TargetCandidate],
    recorded: &[TargetCandidate],
) -> TrimSelection {
    let paths = |candidates: &[TargetCandidate], valid: bool| {
        let mut out: Vec<String> = candidates
            .iter()
            .filter(|candidate| candidate.valid == valid)
            .map(|candidate| candidate.path.clone())
            .collect();
        out.sort();
        out.dedup();
        out
    };
    // vhco:todo validate-before-removing -- only a directory that validates as a Cargo target directory is ever trimmed; a requested path that does not is reported so the command can refuse before removing anything
    // vhco:step requested valid -- given paths: valid ones are trimmed, invalid ones refuse the run
    if !requested.is_empty() {
        return TrimSelection {
            targets: paths(requested, true),
            forget: Vec::new(),
            invalid: paths(requested, false),
        };
    }
    // vhco:todo forget-vanished-records -- without requested paths, every recorded target directory that still validates is trimmed, and records that no longer validate are forgotten so the registry does not grow with deleted projects
    // vhco:step recorded valid -- no paths: recorded dirs that validate are trimmed, the rest forgotten
    TrimSelection {
        targets: paths(recorded, true),
        forget: paths(recorded, false),
        invalid: Vec::new(),
    }
}

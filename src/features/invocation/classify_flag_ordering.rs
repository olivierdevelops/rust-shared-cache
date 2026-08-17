use super::ports::FlagRegistry;
use crate::domain::FlagOrdering;

// vhco:usecase invocation.classify_flag_ordering(flag: String) -> FlagOrdering needs FlagRegistry
// vhco:label Classify a flag's ordering
// vhco:about Answers whether repeating a flag in a different order can change what rustc produces. This is what replaced v0.3.0's blanket sort of the whole command line.
pub fn classify_flag_ordering(flag: &str, registry: &dyn FlagRegistry) -> FlagOrdering {
    // vhco:todo look-up-ordering -- ask the registry for the flag's declared ordering class; the registry is the single place a classification is stated, so a new rustc flag is classified once and every caller agrees
    // vhco:step lookup registry.lookup -- resolves both `--flag value` and the glued `-Cdebuginfo=2` spelling, the latter inheriting its short flag's class
    match registry.lookup(flag) {
        Some(spec) => spec.ordering,
        // vhco:todo refuse-unregistered -- a flag absent from the registry has no proven ordering, so report Unclassified rather than assuming it is sortable; the caller turns that into a cache refusal
        // vhco:error unregistered-flag -- the flag is not in the allowlist => FlagOrdering::Unclassified returns
        None => FlagOrdering::Unclassified,
    }
}

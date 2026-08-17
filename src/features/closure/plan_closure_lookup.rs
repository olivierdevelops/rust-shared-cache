use crate::domain::ClosureDecision;
use crate::features::invocation::SourceDigester;
use std::path::PathBuf;

// vhco:usecase closure.plan_closure_lookup(recorded: Option<Vec<PathBuf>>) -> ClosureDecision needs SourceDigester
// vhco:label Decide what the closure requires
// vhco:about Given whatever closure was remembered for this fast key, decides whether the key can be completed from it or whether the compiler must run and re-record. There is deliberately no branch that keys on part of a closure.
// vhco:example recorded=null => "CompileAndRecord"
pub fn plan_closure_lookup(
    recorded: Option<Vec<PathBuf>>,
    digester: &dyn SourceDigester,
) -> ClosureDecision {
    // vhco:todo require-a-record -- with no remembered closure there is nothing to digest beyond the crate root, and the crate root alone is exactly the v0.3.1 defect: it omits every file reached through a `mod` declaration. Compile, let rustc report what it read, and record that
    // vhco:step absent match -- no record => CompileAndRecord, never an approximation
    // vhco:error no-closure-recorded -- nothing was remembered for this fast key => ClosureDecision::CompileAndRecord returns
    let Some(paths) = recorded else {
        return ClosureDecision::CompileAndRecord;
    };

    // vhco:todo reject-empty-record -- a record naming no files cannot complete a key; treat it as absent rather than as "nothing to add"
    if paths.is_empty() {
        return ClosureDecision::CompileAndRecord;
    }

    // vhco:todo verify-every-member-is-digestible -- a remembered file that has since been deleted or become unreadable makes the record stale. Digesting the survivors would key on a SUBSET of what the compiler reads, which is how a cache serves code it never compiled, so the whole record is discarded and the compiler re-runs
    // vhco:step verify digester.digest -- probe each remembered path; one failure invalidates the record
    // vhco:error closure-member-vanished -- a recorded path can no longer be digested => ClosureDecision::CompileAndRecord returns
    for path in &paths {
        if digester.digest(path).is_none() {
            return ClosureDecision::CompileAndRecord;
        }
    }

    // vhco:step accept return -- every member digested, so these files complete the key
    ClosureDecision::DigestThese(paths)
}

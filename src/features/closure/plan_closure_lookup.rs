use crate::domain::{ClosureDecision, SourceClosure};
use crate::features::invocation::SourceDigester;

// vhco:usecase closure.plan_closure_lookup(recorded: Option<SourceClosure>) -> ClosureDecision needs SourceDigester
// vhco:label Decide what the closure requires
// vhco:about Given whatever closure was remembered for this fast key, decides whether the key can be completed from it or whether the compiler must run and re-record. There is deliberately no branch that keys on part of a closure.
// vhco:example recorded=null => "CompileAndRecord"
pub fn plan_closure_lookup(
    recorded: Option<SourceClosure>,
    digester: &dyn SourceDigester,
) -> ClosureDecision {
    // vhco:todo require-a-record -- with no remembered closure there is nothing to digest beyond the crate root, and the crate root alone is exactly the v0.3.1 defect: it omits every file reached through a `mod` declaration. Compile, let rustc report what it read, and record that
    // vhco:step absent match -- no record => CompileAndRecord, never an approximation
    // vhco:error no-closure-recorded -- nothing was remembered for this fast key => ClosureDecision::CompileAndRecord returns
    let Some(record) = recorded else {
        return ClosureDecision::CompileAndRecord;
    };

    // vhco:todo reject-empty-record -- a record naming no files cannot complete a key; treat it as absent rather than as "nothing to add"
    if record.paths.is_empty() {
        return ClosureDecision::CompileAndRecord;
    }

    // vhco:todo reject-records-predating-the-environment-closure -- a record written by v0.3.2 or v0.3.3 has no environment section at all. That is not the same as "this compilation read no environment": it means we never asked. Using it would key on a subset, so the record is stale and the compiler re-runs
    // vhco:step env-section match -- absent section => CompileAndRecord; an empty-but-present section is a legitimate "read nothing"
    // vhco:error closure-predates-environment -- the record carries no environment section => ClosureDecision::CompileAndRecord returns
    let Some(env) = record.env else {
        return ClosureDecision::CompileAndRecord;
    };

    // vhco:todo verify-every-member-is-digestible -- a remembered file that has since been deleted or become unreadable makes the record stale. Digesting the survivors would key on a SUBSET of what the compiler reads, which is how a cache serves code it never compiled, so the whole record is discarded and the compiler re-runs
    // vhco:step verify digester.digest -- probe each remembered path; one failure invalidates the record
    // vhco:error closure-member-vanished -- a recorded path can no longer be digested => ClosureDecision::CompileAndRecord returns
    for path in &record.paths {
        if digester.digest(path).is_none() {
            return ClosureDecision::CompileAndRecord;
        }
    }

    // vhco:step accept return -- every member digested and the environment known, so these complete the key
    ClosureDecision::DigestThese(record.paths, env)
}

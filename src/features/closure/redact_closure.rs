use crate::domain::{EnvEntry, SourceClosure};

// vhco:usecase closure.redact_closure(closure: SourceClosure) -> SourceClosure
// vhco:label Keep only variable names in a saved closure
// vhco:about A saved closure needs the NAMES of the variables a compilation read: every lookup re-reads their current values. Up to v0.3.10 the values were saved too, in plain text, including any secret a dependency read with env! (PROP-2026-0008).
// vhco:example closure={"env":[{"name":"API_TOKEN","value":"s3cret"}]} => {"env":[{"name":"API_TOKEN","value":null}]}
pub fn redact_closure(closure: SourceClosure) -> SourceClosure {
    // vhco:todo null-every-value -- every env entry keeps its name and position with value set to null; paths, fast key and timestamp unchanged; a record without an env section stays without one. Lookups re-read current values by name, so nothing a key or hit depends on is lost (PROP-2026-0008 C-01)
    let env = closure.env.map(|entries| {
        entries
            .into_iter()
            .map(|entry| EnvEntry {
                name: entry.name,
                value: None,
            })
            .collect()
    });
    SourceClosure { env, ..closure }
}

use crate::domain::{BuildKey, MarkEdge};
use std::collections::{BTreeSet, HashMap, HashSet};

// vhco:usecase cache.plan_marks(roots: Vec<String>, known: Vec<MarkEdge>) -> Vec<BuildKey>
// vhco:label Find the entries a build script depends on
// vhco:about From the digest prefixes of the files a build script links, the cache entries below it: those that produced the files, and recursively the entries behind their recorded dependencies (PROP-2026-0014).
pub fn plan_marks(roots: &[String], known: &[MarkEdge]) -> Vec<BuildKey> {
    let by_digest: HashMap<&str, &MarkEdge> = known
        .iter()
        .map(|edge| (edge.digest.as_str(), edge))
        .collect();
    let mut seen: HashSet<&str> = HashSet::new();
    let mut keys: BTreeSet<String> = BTreeSet::new();
    let mut pending: Vec<&str> = roots.iter().map(String::as_str).collect();
    while let Some(digest) = pending.pop() {
        // vhco:todo bounded-walk -- visit each digest once and ignore digests with no known entry, so a cycle or an unexplained entry ends the walk instead of looping or failing the build
        if !seen.insert(digest) {
            continue;
        }
        let Some(edge) = by_digest.get(digest) else {
            continue;
        };
        keys.insert(edge.key.hex.clone());
        // vhco:todo follow-dependencies -- start from the digests of the files a build script links and follow each entry's recorded dependency digests, so every entry below the script is marked, not only the ones it names directly; bat's scripts link cc, which reaches libc through jobserver
        pending.extend(edge.externs.iter().map(String::as_str));
    }
    // vhco:todo stable-order -- return each key once, sorted, so the marks written do not depend on the order edges were read
    keys.into_iter().map(BuildKey::new).collect()
}

use crate::domain::{BuildKey, EnvEntry};
use crate::features::invocation::SourceDigester;
use std::path::Path;

// vhco:usecase closure.fold_full_key(fast_key: String, closure: Vec<PathBuf>, env: Vec<EnvEntry>) -> BuildKey needs SourceDigester
// vhco:label Fold the closure into the key
// vhco:about Completes a build key by hashing everything the compilation reads — every source file, not just the crate root, and every environment variable it consulted. This is what makes editing a module, or changing a value the crate reads at compile time, change the key.
// vhco:example fast_key="abc" closure=["src/lib.rs"] env=[{"name":"MY_SETTING","value":"alpha"}] => { "hex": "…" }
pub fn fold_full_key(
    fast_key: &str,
    closure: &[impl AsRef<Path>],
    env: &[EnvEntry],
    digester: &dyn SourceDigester,
) -> BuildKey {
    let mut hasher = blake3::Hasher::new();

    // vhco:todo bind-to-the-fast-key -- start from the key computed over the compiler, arguments, externs and process environment, so the closure EXTENDS that identity rather than replacing it; two compilations differing only in flags must still differ here
    // vhco:step seed hasher.update -- the fast key anchors everything the closure does not cover
    hasher.update(fast_key.as_bytes());

    // vhco:todo digest-each-member-in-recorded-order -- hash every file the compiler read, in the order rustc reported them. The ORDER is folded in deliberately: a re-recorded closure that lists the same files differently produces a different key, so it misses and re-records rather than colliding with an entry keyed under the old shape
    // vhco:step members digester.digest -- the crate root and every file reached through a `mod` declaration
    for path in closure {
        match digester.digest(path.as_ref()) {
            Some(hash) => {
                hasher.update(hash.hex.as_bytes());
            }
            // vhco:todo poison-on-undigestible-member -- a member we cannot read must not silently drop out of the key, or the remaining files would key as if the compilation were smaller than it is. Fold a marker naming the path instead, so the key is distinct from both the complete closure and any other incomplete one; the caller's plan_closure_lookup normally prevents this, and this is the belt to that braces
            // vhco:error member-not-digestible -- a closure member could not be read => a path-tagged marker is folded, producing a key that can never collide with a complete one
            None => {
                hasher.update(b"\0undigestible\0");
                hasher.update(path.as_ref().to_string_lossy().as_bytes());
            }
        }
    }

    // vhco:todo fold-environment-name-and-value -- fold each variable the compilation read, in recorded order, hashing the NAME and the VALUE. Folding only names would leave `MY_SETTING=alpha` and `=beta` sharing a key while producing different artifact bytes — measured, and exactly the defect this closes
    // vhco:step env-marker hasher.update -- a section marker separates the environment from the file digests, so a variable named like a path cannot be confused with one
    hasher.update(b"\0env\0");
    for entry in env {
        hasher.update(entry.name.as_bytes());
        match &entry.value {
            // vhco:step env-value hasher.update -- the value is length-prefixed by its own separator, so ("AB","C") and ("A","BC") cannot fold identically
            Some(value) => {
                hasher.update(b"=");
                hasher.update(value.as_bytes());
            }
            // vhco:todo distinguish-unset-from-empty -- a variable READ AND FOUND UNSET folds a distinct marker rather than an empty value, because option_env! yields None in that case and Some("") when the variable is set but empty, and those two compile differently
            // vhco:step env-unset hasher.update -- the unset marker can never be produced by any value, since a value is always preceded by `=`
            None => {
                hasher.update(b"\0unset\0");
            }
        }
        hasher.update(b"\0");
    }

    // vhco:step finalize hasher.finalize -- the full key, covering everything the compilation actually reads
    BuildKey::new(hasher.finalize().to_hex().to_string())
}

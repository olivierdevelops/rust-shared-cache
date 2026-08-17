use crate::domain::{BuildKey, CompilerIdentity, InputDigest, NormalizedInvocation};

// vhco:usecase invocation.compute_key(normalized: NormalizedInvocation, compiler: CompilerIdentity, env: Vec<InputDigest>) -> BuildKey
// vhco:label Compute the build key
// vhco:about Folds every compilation-relevant input into one digest. Two invocations sharing this key must be interchangeable, so nothing that affects output may be omitted.
pub fn compute_key(
    normalized: &NormalizedInvocation,
    compiler: &CompilerIdentity,
    env: &[InputDigest],
) -> BuildKey {
    let mut hasher = blake3::Hasher::new();

    // vhco:todo bind-schema-version -- lead with the schema version so changing the keying rules themselves invalidates every entry keyed by the old rules, instead of silently reusing them
    absorb(&mut hasher, b"schema");
    absorb(&mut hasher, &BuildKey::SCHEMA_VERSION.to_le_bytes());

    // vhco:todo fold-compiler -- the same source built by a different rustc is a different compilation
    absorb(&mut hasher, b"compiler");
    absorb(&mut hasher, compiler.binary_hash.as_bytes());
    absorb(&mut hasher, compiler.version.as_bytes());
    absorb(&mut hasher, compiler.host.as_bytes());

    // vhco:todo fold-inputs -- absorb the canonical tokens, every input digest and the environment allowlist, each length-prefixed so two different input sets can never produce the same byte stream
    absorb(&mut hasher, b"tokens");
    for token in &normalized.tokens {
        absorb(&mut hasher, token.as_bytes());
    }
    absorb(&mut hasher, b"inputs");
    for input in &normalized.inputs {
        absorb(&mut hasher, input.role.as_bytes());
        absorb(&mut hasher, input.hash.hex.as_bytes());
    }
    absorb(&mut hasher, b"env");
    for entry in env {
        absorb(&mut hasher, entry.role.as_bytes());
        absorb(&mut hasher, entry.hash.hex.as_bytes());
    }

    BuildKey::new(hasher.finalize().to_hex().to_string())
}

/// Length-prefixed absorption. Without the prefix, ["ab","c"] and ["a","bc"]
/// would hash identically and two different compilations could collide.
fn absorb(hasher: &mut blake3::Hasher, bytes: &[u8]) {
    hasher.update(&(bytes.len() as u64).to_le_bytes());
    hasher.update(bytes);
}

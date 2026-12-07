use crate::domain::c_compile::tokenize;
use crate::domain::{BuildKey, CCompilerIdentity, EnvEntry, ParsedCCompile};
use std::path::Path;

// vhco:usecase invocation.c_direct_key(parsed: ParsedCCompile, compiler: CCompilerIdentity, cwd: PathBuf, source_digest: String, env: Vec<EnvEntry>, target: Option<PathBuf>) -> BuildKey
// vhco:label Compute a C compile's direct key
// vhco:about The first half of a direct-mode lookup (PROP-2026-0020 R3): everything about a C compile except the headers it reads, which the manifest the key names lists per variant. The target directory is replaced by a token in the arguments and the working directory, so the same compile in another target directory has the same key; `-o` is not keyed.
// vhco:example parsed="-O2 -c src/a.c" cwd="/reg/zlib" target="/p/target" => "BuildKey"
pub fn c_direct_key(
    parsed: &ParsedCCompile,
    compiler: &CCompilerIdentity,
    cwd: &Path,
    source_digest: &str,
    env: &[EnvEntry],
    target: Option<&Path>,
) -> BuildKey {
    let mut hasher = blake3::Hasher::new();
    // vhco:todo bind-schema -- lead with a C-specific tag and the store schema, so neither a rustc key nor an entry keyed by older rules can ever collide with this one
    absorb(&mut hasher, b"c-direct-v1");
    absorb(&mut hasher, &BuildKey::SCHEMA_VERSION.to_le_bytes());

    // vhco:todo fold-compiler -- the compiler's resolved path, family, --version text and binary digest: another gcc is another compile
    absorb(&mut hasher, compiler.path.as_bytes());
    absorb(&mut hasher, compiler.family.label().as_bytes());
    absorb(&mut hasher, compiler.version.as_bytes());
    absorb(&mut hasher, compiler.binary_hash.as_bytes());

    // vhco:todo fold-arguments -- the language and every argument except -o and its value, in order, with the target directory tokenised (R3, E-02: the target appears only in -o, -I and the working directory)
    absorb(&mut hasher, b"lang");
    absorb(&mut hasher, parsed.language.as_bytes());
    absorb(&mut hasher, b"args");
    for arg in &parsed.keyed_args {
        absorb(&mut hasher, tokenize(arg, target).as_bytes());
    }

    // vhco:todo fold-working-directory -- relative sources and includes resolve against it, and debug info records it: tokenised likewise
    absorb(&mut hasher, b"cwd");
    absorb(
        &mut hasher,
        tokenize(&cwd.to_string_lossy(), target).as_bytes(),
    );

    // vhco:todo fold-source -- the source file's digest; the headers it reads are the manifest's business
    absorb(&mut hasher, b"source");
    absorb(&mut hasher, source_digest.as_bytes());

    // vhco:todo fold-environment -- every keyed compiler variable by name, set or unset, in name order, its value tokenised
    let mut env: Vec<&EnvEntry> = env.iter().collect();
    env.sort_by(|a, b| a.name.cmp(&b.name));
    absorb(&mut hasher, b"env");
    for entry in env {
        absorb(&mut hasher, entry.name.as_bytes());
        match &entry.value {
            Some(value) => absorb(&mut hasher, tokenize(value, target).as_bytes()),
            None => absorb(&mut hasher, b"\xffunset"),
        }
    }
    BuildKey::new(hasher.finalize().to_hex().to_string())
}

/// Length-prefixed, so two different input sequences never give the same byte stream.
fn absorb(hasher: &mut blake3::Hasher, bytes: &[u8]) {
    hasher.update(&(bytes.len() as u64).to_le_bytes());
    hasher.update(bytes);
}

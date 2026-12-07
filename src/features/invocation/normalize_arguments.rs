use super::classify_flag_ordering::classify_flag_ordering;
use super::parse_invocation::DIAGNOSTIC_FLAGS;
use super::ports::{FlagRegistry, SourceDigester};
use crate::domain::{
    FlagOrdering, InputDigest, NormalizedInvocation, ParsedInvocation, RemapPlan, RemapRule,
};
use std::path::Path;

/// Flags whose values are absolute, project-specific paths. Their presence is
/// irrelevant to the compilation; their contents are captured as digests instead.
const PATH_FLAGS: &[&str] = &["--out-dir", "-L", "--extern", "--sysroot"];

/// The remap token the wrapper injected, if — and only if — it can be proven
/// to be the wrapper's own: an absolute source, the fixed destination, an
/// output directory below the source, and no other remap anywhere in argv,
/// written exactly as injected.
///
/// Measured, not assumed: with debug information enabled, rustc embeds the
/// output directory into the artifact. The owned remap maps that directory
/// onto `/__rust_cache_target__`, which is what lets the output directory
/// leave the key and projects share entries. A CALLER's remap proves nothing
/// of the kind — its source side may not cover the output directory at all —
/// and up to v0.3.7 treating any remap as proof keyed two different
/// compilations alike (F-02).
fn owned_token(
    parsed: &ParsedInvocation,
    argv: &[String],
    owned: Option<&RemapRule>,
) -> Option<String> {
    let rule = owned?;
    let from = Path::new(&rule.from);
    if !from.is_absolute()
        || rule.to != RemapPlan::TARGET_DESTINATION
        || !parsed.out_dir.starts_with(from)
    {
        return None;
    }
    let token = format!("--remap-path-prefix={}={}", rule.from, rule.to);
    let mut remaps = argv.iter().filter(|arg| is_remap(arg));
    match (remaps.next(), remaps.next()) {
        (Some(only), None) if *only == token => Some(token),
        _ => None,
    }
}

/// Either spelling of the remap flag: `--remap-path-prefix=A=B`, or
/// `--remap-path-prefix` followed by `A=B` as the next token.
fn is_remap(arg: &str) -> bool {
    arg == "--remap-path-prefix" || arg.starts_with("--remap-path-prefix=")
}

/// One token plus the ordering class of the flag that produced it. `Sequence`
/// tokens carry the position they appeared at, because their relative order is
/// part of the compilation.
struct ClassifiedToken {
    text: String,
    ordering: FlagOrdering,
    position: usize,
}

// vhco:usecase invocation.normalize_arguments(parsed: ParsedInvocation, argv: Vec<String>, owned_remap: Option<RemapRule>, keep_diagnostic_flags: bool) -> NormalizedInvocation needs SourceDigester, FlagRegistry
// vhco:label Normalize an invocation for keying
// vhco:about Produces a canonical, path-free view of the command line plus digests of everything it reads. Two projects compiling identical code must reach the same result — but two DIFFERENT compilations must not, which is why ordering is preserved per flag rather than sorted away.
pub fn normalize_arguments(
    parsed: &ParsedInvocation,
    argv: &[String],
    digester: &dyn SourceDigester,
    registry: &dyn FlagRegistry,
    owned_remap: Option<&RemapRule>,
    keep_diagnostic_flags: bool,
) -> NormalizedInvocation {
    // vhco:todo validate-owned-remap -- treat the injected rule as owned only if it is absolute, maps onto /__rust_cache_target__, contains the output directory, and is the ONLY remap in argv, written exactly as injected; only then is its source side replaced by the destination identity. Any other shape keeps full path identity
    let owned = owned_token(parsed, argv, owned_remap);
    let mut classified: Vec<ClassifiedToken> = Vec::with_capacity(argv.len());
    let mut index = 0usize;

    while index < argv.len() {
        let arg = &argv[index];

        // A bare argument is a source path: excluded here, digested below.
        if !arg.starts_with('-') {
            index += 1;
            continue;
        }

        let (name, has_inline) = match arg.split_once('=') {
            Some((n, _)) => (n.to_string(), true),
            None => (arg.clone(), false),
        };

        // vhco:todo classify-ordering -- resolve this flag's ordering class BEFORE emitting a token, so the token can be sorted with its peers or pinned to its position; v0.3.0 sorted every token alike, which made reordered -C link-arg occurrences share a key even though they link a different binary
        // vhco:step classify classify_flag_ordering -- Set is sortable, Sequence is pinned, LastWins collapses to its final occurrence
        let ordering = classify_flag_ordering(&name, registry);

        // vhco:todo strip-absolute-paths -- --out-dir, -L, --extern and --sysroot carry absolute project-specific paths; keeping them would give two projects compiling identical code different keys, so they are dropped here and their CONTENTS digested instead
        if PATH_FLAGS.contains(&name.as_str()) {
            // vhco:todo keep-out-dir-unless-owned -- with debug info rustc embeds the output directory into the artifact, so it stays in the key unless the ONE remap the wrapper itself injected maps it away; a caller's remap proves nothing about the output directory, and dropping it for one let a different compilation be served (F-02)
            if name == "--out-dir" && owned.is_none() {
                let value = if has_inline {
                    arg.clone()
                } else {
                    argv.get(index + 1).cloned().unwrap_or_default()
                };
                classified.push(ClassifiedToken {
                    text: format!("--out-dir={value}"),
                    ordering: FlagOrdering::LastWins,
                    position: index,
                });
            }
            index += if has_inline { 1 } else { 2 };
            continue;
        }

        // vhco:todo drop-diagnostic-flags -- these change how messages are rendered, never the artifacts produced
        // vhco:todo key-diagnostic-flags-of-own-crates -- an own crate's hit replays the messages its compile printed, and those are rendered as these flags asked; so they stay in its key (PROP-2026-0012 R3). Dependencies compile with --cap-lints allow, print nothing, and keep dropping them
        if DIAGNOSTIC_FLAGS.contains(&name.as_str()) && !keep_diagnostic_flags {
            index += if has_inline { 1 } else { 2 };
            continue;
        }

        if owned.as_deref() == Some(arg.as_str()) {
            // The owned rule's source side is this project's target directory;
            // only the destination it maps onto is compilation identity.
            classified.push(ClassifiedToken {
                text: format!("--remap-path-prefix-to={}", RemapPlan::TARGET_DESTINATION),
                ordering,
                position: index,
            });
            index += 1;
            continue;
        }
        // vhco:todo key-caller-remaps-verbatim -- a caller-written --remap-path-prefix is keyed exactly as written, source side included, in argv order, in either spelling; its source side decides which paths are rewritten, so two remaps sharing a destination are different compilations. Caller-remapped builds reuse within one project and do not share across projects
        // (No branch needed: the flag is Sequence-ordered, the inline spelling
        // falls through verbatim and the separate spelling is paired with its
        // value just below.)

        // vhco:todo pair-flag-with-value -- when a flag's value is a SEPARATE argv token (`-C opt-level=3`, `--cfg feature="x"`), it must be folded into the same token; keeping only the flag name would make -C opt-level=0 and -C opt-level=3 share a key, which is a false hit
        if !has_inline {
            if let Some(value) = argv.get(index + 1) {
                if !value.starts_with('-') {
                    classified.push(ClassifiedToken {
                        text: format!("{arg} {value}"),
                        ordering,
                        position: index,
                    });
                    index += 2;
                    continue;
                }
            }
        }

        classified.push(ClassifiedToken {
            text: arg.clone(),
            ordering,
            position: index,
        });
        index += 1;
    }

    let tokens = canonicalize(classified);

    let mut inputs: Vec<InputDigest> = Vec::new();

    // vhco:todo hash-source-closure -- digest every source the invocation names, so the key follows the bytes being compiled rather than where they sit
    for source in &parsed.sources {
        if let Some(hash) = digester.digest(source) {
            inputs.push(InputDigest {
                role: "source".to_string(),
                hash,
            });
        }
    }

    // vhco:todo hash-extern-inputs -- digest each dependency artifact's contents, so a dependency rebuilt differently changes this key even though its path did not. The digest is tagged with the extern's NAME: v0.3.0 discarded the name and sorted by hash, so swapping which file two extern names referred to produced one key for two different compilations
    let mut externs = parsed.externs.clone();
    externs.sort();
    for dependency in &externs {
        if let Some(hash) = digester.digest(&dependency.path) {
            inputs.push(InputDigest {
                role: format!("extern:{}", dependency.name),
                hash,
            });
        }
    }

    // vhco:todo hash-native-lib-paths -- digest the libraries reachable from each NATIVE -L directory, so replacing a .a under a vendored search path changes the key; v0.3.0 dropped -L entirely and never digested it, leaving native inputs invisible to the cache
    //
    // Measured, not assumed: Cargo passes `-L dependency=<project>/target/debug/deps`
    // on every invocation. That directory is project-specific AND its contents
    // grow as unrelated crates in the same build finish, so digesting it would
    // both split the key across projects — defeating the sharing
    // --remap-path-prefix exists to enable — and make one project's key depend
    // on how far its own build had progressed. The crates actually consumed from
    // it arrive through `--extern`, which IS digested by name above, so the
    // dependency search path adds no input that is not already covered.
    //
    // A `native=` path is different: it is where a build script put a vendored
    // `.a`, nothing else names its contents, and changing that library changes
    // the link. Those are the ones that must reach the key.
    let mut lib_paths = parsed.lib_paths.clone();
    lib_paths.sort();
    for lib in &lib_paths {
        if !is_native_search_path(&lib.kind) {
            continue;
        }
        if let Some(hash) = digester.digest_directory(&lib.path) {
            inputs.push(InputDigest {
                role: format!("lib-path:{}", lib.kind),
                hash,
            });
        }
    }

    // vhco:todo hash-sysroot-identity -- digest the sysroot so a swapped standard library changes the key even when the rustc driver binary is byte-identical; the driver hash alone cannot distinguish them
    if let Some(sysroot) = &parsed.sysroot {
        if let Some(hash) = digester.digest_directory(sysroot) {
            inputs.push(InputDigest {
                role: "sysroot".to_string(),
                hash,
            });
        }
    }

    // vhco:todo canonical-input-order -- sort digests by ROLE first so the ordering is stable and name-tagged externs cannot swap places with one another
    inputs.sort_by(|a, b| (&a.role, &a.hash.hex).cmp(&(&b.role, &b.hash.hex)));

    NormalizedInvocation { tokens, inputs }
}

/// Fold classified tokens into the canonical sequence that gets hashed.
///
/// The whole point of N1: `Set` tokens sort (so an equivalent reordering still
/// hits), `Sequence` tokens keep their relative argv order (so a genuinely
/// different ordering misses), and `LastWins` collapses to its final occurrence.
fn canonicalize(classified: Vec<ClassifiedToken>) -> Vec<String> {
    // vhco:step partition -- split by ordering class; each class has its own canonical form
    let mut sortable: Vec<String> = Vec::new();
    let mut sequenced: Vec<(usize, String)> = Vec::new();
    let mut last_wins: Vec<(usize, String)> = Vec::new();

    for token in classified {
        match token.ordering {
            FlagOrdering::Set => sortable.push(token.text),
            FlagOrdering::Sequence => sequenced.push((token.position, token.text)),
            // An Unclassified flag reaches here only when the caller ignored the
            // refusal; treat it as order-significant so it cannot silently
            // collapse with a peer.
            FlagOrdering::Unclassified => sequenced.push((token.position, token.text)),
            FlagOrdering::LastWins => last_wins.push((token.position, token.text)),
        }
    }

    // vhco:step sort-set -- order-independent tokens sort, so `--cfg a --cfg b` and `--cfg b --cfg a` share a key
    sortable.sort();

    // vhco:step pin-sequence -- order-significant tokens keep their argv order, so reversed -C link-arg pairs produce different keys
    sequenced.sort_by_key(|(position, _)| *position);

    // vhco:step collapse-last-wins -- keep only the final occurrence of each last-wins flag, so `--edition 2015 --edition 2021` keys as `--edition 2021`, which is what rustc compiles
    last_wins.sort_by_key(|(position, _)| *position);
    let mut collapsed: Vec<String> = Vec::new();
    for (_, text) in last_wins.into_iter().rev() {
        let flag = flag_of(&text);
        if !collapsed.iter().any(|kept| flag_of(kept) == flag) {
            collapsed.push(text);
        }
    }
    collapsed.reverse();
    collapsed.sort();

    // vhco:step assemble -- the three groups are concatenated in a fixed order (set, sequence, last-wins) so the whole vector is deterministic without being globally sorted
    let mut tokens = sortable;
    tokens.extend(sequenced.into_iter().map(|(_, text)| text));
    tokens.extend(collapsed);
    tokens
}

/// The flag name a token starts with, used to decide which last-wins
/// occurrences override each other. `--edition 2021` and `--edition=2021`
/// both reduce to `--edition`.
fn flag_of(token: &str) -> &str {
    let head = token.split(' ').next().unwrap_or(token);
    head.split('=').next().unwrap_or(head)
}

/// Whether a `-L` search path holds libraries that nothing else in the key
/// names.
///
/// `dependency=` (and the bare/`all=` form Cargo uses for it) points at the
/// project's own `target/deps`, whose crates already reach the key through
/// `--extern`. `native=`, `framework=` and `crate=` point at libraries that are
/// linked but never otherwise enumerated, so their contents are genuine inputs.
fn is_native_search_path(kind: &str) -> bool {
    matches!(kind, "native" | "framework" | "crate")
}

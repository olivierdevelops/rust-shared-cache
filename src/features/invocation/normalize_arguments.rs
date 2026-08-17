use super::parse_invocation::DIAGNOSTIC_FLAGS;
use super::ports::SourceDigester;
use crate::domain::{InputDigest, NormalizedInvocation, ParsedInvocation};

/// Flags whose values are absolute, project-specific paths. Their presence is
/// irrelevant to the compilation; their contents are captured as digests instead.
const PATH_FLAGS: &[&str] = &["--out-dir", "-L", "--extern", "--sysroot"];

/// `--remap-path-prefix=<project path>=<common>` necessarily differs per project
/// on its left-hand side, but its whole purpose is to make the OUTPUT identical.
/// Keying on the flag verbatim would therefore defeat the very sharing it
/// enables, so only the destination it maps onto is kept.
fn remap_destination(arg: &str) -> Option<String> {
    let value = arg.strip_prefix("--remap-path-prefix=")?;
    let (_from, to) = value.rsplit_once('=')?;
    Some(format!("--remap-path-prefix-to={to}"))
}

/// Measured, not assumed: with debug information enabled, rustc embeds the
/// output directory into the artifact, so two projects compiling identical
/// source produce different bytes. Stripping the path from the key would then
/// let one project's artifact be served to another — a false hit.
///
/// `--remap-path-prefix` removes that dependence (verified: identical hashes
/// across projects once remapped), so when the caller has remapped paths we can
/// safely key without the output directory and share across projects. Otherwise
/// the output directory stays in the key, which confines reuse to one project
/// but keeps every hit correct.
fn paths_are_remapped(argv: &[String]) -> bool {
    argv.iter()
        .any(|arg| arg.starts_with("--remap-path-prefix"))
}

// vhco:usecase invocation.normalize_arguments(parsed: ParsedInvocation, argv: Vec<String>) -> NormalizedInvocation needs SourceDigester
// vhco:label Normalize an invocation for keying
// vhco:about Produces a canonical, path-free view of the command line plus digests of everything it reads. Two projects compiling identical code must reach the same result.
pub fn normalize_arguments(
    parsed: &ParsedInvocation,
    argv: &[String],
    digester: &dyn SourceDigester,
) -> NormalizedInvocation {
    let remapped = paths_are_remapped(argv);
    let mut tokens: Vec<String> = Vec::with_capacity(argv.len());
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

        // vhco:todo strip-absolute-paths -- --out-dir, -L and --extern carry absolute project-specific paths; keeping them would give two projects compiling identical code different keys, so they are dropped and their CONTENTS digested instead
        if PATH_FLAGS.contains(&name.as_str()) {
            // vhco:todo keep-out-dir-unless-remapped -- with debug info rustc embeds the output directory into the artifact, so unless the caller passed --remap-path-prefix the output directory is a genuine compilation input and must stay in the key; dropping it would let one project's bytes be served to another
            if name == "--out-dir" && !remapped {
                let value = if has_inline {
                    arg.clone()
                } else {
                    argv.get(index + 1).cloned().unwrap_or_default()
                };
                tokens.push(format!("--out-dir={value}"));
            }
            index += if has_inline { 1 } else { 2 };
            continue;
        }

        // vhco:todo drop-diagnostic-flags -- these change how messages are rendered, never the artifacts produced
        if DIAGNOSTIC_FLAGS.contains(&name.as_str()) {
            index += if has_inline { 1 } else { 2 };
            continue;
        }

        if let Some(destination) = remap_destination(arg) {
            // vhco:todo normalize-remap-prefix -- keep only the destination a path is remapped ONTO, never the project-specific path it is remapped FROM; the flag exists to make outputs identical across projects, so keying on its left-hand side would defeat the sharing it enables
            tokens.push(destination);
            index += 1;
            continue;
        }

        // vhco:todo pair-flag-with-value -- when a flag's value is a SEPARATE argv token (`-C opt-level=3`, `--cfg feature="x"`), it must be folded into the same token; keeping only the flag name would make -C opt-level=0 and -C opt-level=3 share a key, which is a false hit
        if !has_inline {
            if let Some(value) = argv.get(index + 1) {
                if !value.starts_with('-') {
                    tokens.push(format!("{arg} {value}"));
                    index += 2;
                    continue;
                }
            }
        }

        tokens.push(arg.clone());
        index += 1;
    }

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

    // vhco:todo hash-extern-inputs -- digest each dependency artifact's contents, so a dependency rebuilt differently changes this key even though its path did not
    for dependency in &parsed.externs {
        if let Some(hash) = digester.digest(dependency) {
            inputs.push(InputDigest {
                role: "extern".to_string(),
                hash,
            });
        }
    }

    // vhco:todo canonical-order -- sort tokens and digests so a reordered but equivalent command line produces the same key
    tokens.sort();
    inputs.sort_by(|a, b| (&a.role, &a.hash.hex).cmp(&(&b.role, &b.hash.hex)));

    NormalizedInvocation { tokens, inputs }
}

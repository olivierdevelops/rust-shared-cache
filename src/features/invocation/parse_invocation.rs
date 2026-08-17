use super::ports::FlagRegistry;
use crate::domain::{Extern, FlagOrdering, LibPath, ParsedInvocation};
use std::path::PathBuf;

/// Flags that alter diagnostics only. Recognised so they never count as
/// unknown, but dropped during normalization because they cannot change output.
pub const DIAGNOSTIC_FLAGS: &[&str] =
    &["--error-format", "--json", "--diagnostic-width", "--color"];

// vhco:usecase invocation.parse_invocation(argv: Vec<String>) -> ParsedInvocation needs FlagRegistry
// vhco:label Parse a rustc invocation
// vhco:about Breaks a rustc command line into the parts that matter for caching. Anything not understood is recorded, never ignored.
pub fn parse_invocation(argv: &[String], registry: &dyn FlagRegistry) -> ParsedInvocation {
    let mut parsed = ParsedInvocation::default();

    // vhco:todo detect-probe -- -vV, any --print, or source read from stdin marks a capability probe Cargo parses; it must always pass through untouched
    for arg in argv {
        if arg == "-vV" || arg == "--version" || arg.starts_with("--print") || arg == "-" {
            parsed.is_probe = true;
        }
    }
    if parsed.is_probe {
        return parsed;
    }

    let mut index = 0usize;
    while index < argv.len() {
        let arg = &argv[index];

        // A bare (non-flag) argument is a source path.
        if !arg.starts_with('-') {
            // vhco:step The crate root and any further inputs are the code being compiled.
            parsed.sources.push(PathBuf::from(arg));
            index += 1;
            continue;
        }

        // Split `--flag=value` so both spellings are handled identically.
        let (name, inline_value) = match arg.split_once('=') {
            Some((n, v)) => (n.to_string(), Some(v.to_string())),
            None => (arg.clone(), None),
        };

        // vhco:todo allowlist-flags -- a flag absent from the registry may change the output, so record it; classification will refuse to cache the invocation
        let spec = registry.lookup(&name);
        let takes_value = match &spec {
            Some(spec) => {
                // vhco:todo record-unclassified-ordering -- a flag we can PARSE but whose ordering we have not proven is recorded separately; normalization would otherwise have to guess whether reordering it is safe, and guessing wrong is a false hit rather than a slow build
                if spec.ordering == FlagOrdering::Unclassified {
                    parsed.unordered_flags.push(name.clone());
                }
                spec.arity.takes_value
            }
            None => {
                parsed.unknown_flags.push(name.clone());
                inline_value.is_none() && looks_like_value(argv.get(index + 1))
            }
        };

        let value = match inline_value {
            Some(value) => {
                index += 1;
                Some(value)
            }
            None if takes_value => {
                let value = argv.get(index + 1).cloned();
                index += 2;
                value
            }
            None => {
                index += 1;
                None
            }
        };

        // vhco:todo extract-roles -- pull the fields that identify the compilation and locate its outputs, and note whether Cargo asked for incremental state
        record_role(&mut parsed, &name, value.as_deref());
    }

    parsed
}

/// Assign a recognised flag's value to its typed field.
fn record_role(parsed: &mut ParsedInvocation, name: &str, value: Option<&str>) {
    let Some(value) = value else { return };
    match name {
        "--crate-name" => parsed.crate_name = value.to_string(),
        "--crate-type" => parsed
            .crate_types
            .extend(value.split(',').map(|s| s.to_string())),
        "--emit" => parsed.emit.extend(value.split(',').map(|s| s.to_string())),
        "--out-dir" => parsed.out_dir = PathBuf::from(value),
        "--target" => parsed.target = Some(value.to_string()),
        "--extern" => {
            // `name=path` — BOTH halves matter. The path is digested; the name
            // is how source refers to the crate, so two invocations that swap
            // which file each name points at are different compilations.
            if let Some((name, path)) = value.split_once('=') {
                parsed.externs.push(Extern {
                    name: name.to_string(),
                    path: PathBuf::from(path),
                });
            }
        }
        // `-L [kind=]path` — a native library search directory. Its contents are
        // compilation inputs, so the directory is recorded and digested later.
        "-L" => {
            let (kind, path) = match value.split_once('=') {
                Some((kind, path))
                    if matches!(
                        kind,
                        "native" | "crate" | "dependency" | "framework" | "all"
                    ) =>
                {
                    (kind.to_string(), path.to_string())
                }
                _ => ("all".to_string(), value.to_string()),
            };
            parsed.lib_paths.push(LibPath {
                kind,
                path: PathBuf::from(path),
            });
        }
        "--sysroot" => parsed.sysroot = Some(PathBuf::from(value)),
        "-C" | "--codegen" => {
            if let Some(rest) = value.strip_prefix("metadata=") {
                parsed.metadata = rest.to_string();
            } else if let Some(rest) = value.strip_prefix("extra-filename=") {
                parsed.extra_filename = rest.to_string();
            } else if value.starts_with("incremental=") {
                parsed.has_incremental = true;
            }
        }
        _ => {}
    }
}

/// A following token is a value only if it does not itself look like a flag.
fn looks_like_value(next: Option<&String>) -> bool {
    match next {
        Some(token) => !token.starts_with('-') || token == "-",
        None => false,
    }
}

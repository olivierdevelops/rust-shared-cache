use crate::domain::EnvEntry;
use crate::features::closure::{DepInfo, DepInfoReader};
use std::path::{Path, PathBuf};

// vhco:infra FsDepInfoReader -- reads the source and environment closure out of a rustc .d file
// vhco:about rustc already resolves every `mod` declaration AND records every environment variable the crate read at compile time. Reading its answer is the only way to know either without reimplementing the compiler — and a reimplementation would drift from it at every edition change.
// vhco:file read the rustc-produced dependency-info file
pub struct FsDepInfoReader;

impl DepInfoReader for FsDepInfoReader {
    fn read(&self, dep_info: &Path) -> Option<DepInfo> {
        let text = std::fs::read_to_string(dep_info).ok()?;
        parse_dep_info(&text)
    }
}

/// Extract the source paths and environment reads from Makefile-style
/// dependency-info.
///
/// rustc writes each output's prerequisites on a `target: dep dep` line, then
/// repeats every dependency as a bare `path:` line with no prerequisites (so
/// `make` does not fail on a deleted file). The bare lines are the source
/// closure and are already deduplicated, which is why they are what we read.
///
/// Environment reads follow as comments, verified against real rustc output:
///
/// ```text
/// # env-dep:MY_SETTING=alpha     read, with that value
/// # env-dep:MAYBE_UNSET          read, and found unset
/// ```
///
/// The distinction matters: `option_env!` yields `None` in the second case and
/// `Some("")` for `NAME=`, and those compile differently.
///
/// rustc escapes three characters in both names and values (`\\`, `\n`,
/// `\r`, verified against rustc 1.96.0); those are decoded here and nothing
/// else is. Everything after `env-dep:` is significant — a value may end in
/// spaces — so environment lines are never trimmed. A record this parser
/// cannot read exactly (an unknown or dangling escape, an empty name, one name
/// with two values) makes the whole file unusable: `None`, which the caller
/// treats as an unknown closure, never as a partial one.
fn parse_dep_info(text: &str) -> Option<DepInfo> {
    let mut paths = Vec::new();
    let mut env: Vec<EnvEntry> = Vec::new();

    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("# env-dep:") {
            // `NAME=VALUE` splits at the FIRST `=`, because a value may itself
            // contain one; `NAME` alone means read-and-unset.
            let entry = match rest.split_once('=') {
                Some((name, value)) => EnvEntry {
                    name: unescape_env(name)?,
                    value: Some(unescape_env(value)?),
                },
                None => EnvEntry {
                    name: unescape_env(rest)?,
                    value: None,
                },
            };
            if entry.name.is_empty() {
                return None;
            }
            match env.iter().find(|seen| seen.name == entry.name) {
                Some(seen) if seen.value == entry.value => {}
                Some(_) => return None,
                None => env.push(entry),
            }
            continue;
        }

        let line = line.trim_end();
        // A rule line (`out: a b`) has content after the colon; a bare
        // dependency line ends at it.
        let Some(stripped) = line.strip_suffix(':') else {
            continue;
        };
        if stripped.is_empty() || stripped.starts_with('#') {
            continue;
        }
        // rustc escapes spaces in paths as `\ `; nothing else is escaped.
        paths.push(PathBuf::from(stripped.replace("\\ ", " ")));
    }

    Some(DepInfo { paths, env })
}

/// Decode rustc's env-dep escaping: `\\` → `\`, `\n` → LF, `\r` → CR. Any
/// other escape, or a trailing backslash, is not something rustc writes, so
/// the record is refused rather than guessed at.
fn unescape_env(text: &str) -> Option<String> {
    let mut decoded = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            decoded.push(c);
            continue;
        }
        match chars.next()? {
            '\\' => decoded.push('\\'),
            'n' => decoded.push('\n'),
            'r' => decoded.push('\r'),
            _ => return None,
        }
    }
    Some(decoded)
}

#[cfg(test)]
mod tests {
    use super::parse_dep_info;
    use std::path::PathBuf;

    #[test]
    fn reads_the_bare_dependency_lines() {
        // Exactly the shape rustc emits, verified against a real .d file.
        let text = "out/modtest.d: src/lib.rs src/helper.rs\n\n\
                    out/libmodtest.rmeta: src/lib.rs src/helper.rs\n\n\
                    src/lib.rs:\nsrc/helper.rs:\n";
        assert_eq!(
            parse_dep_info(text).unwrap().paths,
            vec![PathBuf::from("src/lib.rs"), PathBuf::from("src/helper.rs")]
        );
    }

    #[test]
    fn handles_escaped_spaces() {
        assert_eq!(
            parse_dep_info("src/my\\ file.rs:\n").unwrap().paths,
            vec![PathBuf::from("src/my file.rs")]
        );
    }

    #[test]
    fn reads_environment_with_a_value() {
        // Verified against real rustc output for `env!("MY_SETTING")`.
        let info = parse_dep_info("src/lib.rs:\n\n# env-dep:MY_SETTING=alpha\n").unwrap();
        assert_eq!(info.env.len(), 1);
        assert_eq!(info.env[0].name, "MY_SETTING");
        assert_eq!(info.env[0].value.as_deref(), Some("alpha"));
    }

    #[test]
    fn reads_environment_that_was_unset() {
        // Verified: `option_env!("MAYBE_UNSET")` with the variable unset emits
        // the name with no `=`. This must NOT be read as an empty value.
        let info = parse_dep_info("src/lib.rs:\n\n# env-dep:MAYBE_UNSET\n").unwrap();
        assert_eq!(info.env.len(), 1);
        assert_eq!(info.env[0].name, "MAYBE_UNSET");
        assert_eq!(info.env[0].value, None);
    }

    #[test]
    fn distinguishes_unset_from_empty() {
        let unset = parse_dep_info("# env-dep:X\n").unwrap();
        let empty = parse_dep_info("# env-dep:X=\n").unwrap();
        assert_eq!(unset.env[0].value, None);
        assert_eq!(empty.env[0].value.as_deref(), Some(""));
    }

    #[test]
    fn a_value_may_contain_equals_signs() {
        let info = parse_dep_info("# env-dep:FLAGS=-C opt-level=3\n").unwrap();
        assert_eq!(info.env[0].name, "FLAGS");
        assert_eq!(info.env[0].value.as_deref(), Some("-C opt-level=3"));
    }

    #[test]
    fn a_comment_is_not_mistaken_for_a_source_path() {
        let info = parse_dep_info("# some other comment:\nsrc/lib.rs:\n").unwrap();
        assert_eq!(info.paths, vec![PathBuf::from("src/lib.rs")]);
    }
}

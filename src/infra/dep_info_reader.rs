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
        Some(parse_dep_info(&text))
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
fn parse_dep_info(text: &str) -> DepInfo {
    let mut paths = Vec::new();
    let mut env = Vec::new();

    for line in text.lines() {
        let line = line.trim_end();

        if let Some(rest) = line.strip_prefix("# env-dep:") {
            // `NAME=VALUE` splits at the FIRST `=`, because a value may itself
            // contain one; `NAME` alone means read-and-unset.
            let entry = match rest.split_once('=') {
                Some((name, value)) => EnvEntry {
                    name: name.to_string(),
                    value: Some(value.to_string()),
                },
                None => EnvEntry {
                    name: rest.to_string(),
                    value: None,
                },
            };
            env.push(entry);
            continue;
        }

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

    DepInfo { paths, env }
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
            parse_dep_info(text).paths,
            vec![PathBuf::from("src/lib.rs"), PathBuf::from("src/helper.rs")]
        );
    }

    #[test]
    fn handles_escaped_spaces() {
        assert_eq!(
            parse_dep_info("src/my\\ file.rs:\n").paths,
            vec![PathBuf::from("src/my file.rs")]
        );
    }

    #[test]
    fn reads_environment_with_a_value() {
        // Verified against real rustc output for `env!("MY_SETTING")`.
        let info = parse_dep_info("src/lib.rs:\n\n# env-dep:MY_SETTING=alpha\n");
        assert_eq!(info.env.len(), 1);
        assert_eq!(info.env[0].name, "MY_SETTING");
        assert_eq!(info.env[0].value.as_deref(), Some("alpha"));
    }

    #[test]
    fn reads_environment_that_was_unset() {
        // Verified: `option_env!("MAYBE_UNSET")` with the variable unset emits
        // the name with no `=`. This must NOT be read as an empty value.
        let info = parse_dep_info("src/lib.rs:\n\n# env-dep:MAYBE_UNSET\n");
        assert_eq!(info.env.len(), 1);
        assert_eq!(info.env[0].name, "MAYBE_UNSET");
        assert_eq!(info.env[0].value, None);
    }

    #[test]
    fn distinguishes_unset_from_empty() {
        let unset = parse_dep_info("# env-dep:X\n");
        let empty = parse_dep_info("# env-dep:X=\n");
        assert_eq!(unset.env[0].value, None);
        assert_eq!(empty.env[0].value.as_deref(), Some(""));
    }

    #[test]
    fn a_value_may_contain_equals_signs() {
        let info = parse_dep_info("# env-dep:FLAGS=-C opt-level=3\n");
        assert_eq!(info.env[0].name, "FLAGS");
        assert_eq!(info.env[0].value.as_deref(), Some("-C opt-level=3"));
    }

    #[test]
    fn a_comment_is_not_mistaken_for_a_source_path() {
        let info = parse_dep_info("# some other comment:\nsrc/lib.rs:\n");
        assert_eq!(info.paths, vec![PathBuf::from("src/lib.rs")]);
    }
}

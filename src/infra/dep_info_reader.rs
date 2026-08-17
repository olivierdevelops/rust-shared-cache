use crate::features::closure::DepInfoReader;
use std::path::{Path, PathBuf};

// vhco:infra FsDepInfoReader -- reads the source closure out of a rustc .d file
// vhco:about rustc already resolves every `mod` declaration and reports the files it read. Reading its answer is the only way to know the closure without reimplementing module resolution — and a reimplementation would drift from the compiler at every edition change.
// vhco:file read the rustc-produced dependency-info file
pub struct FsDepInfoReader;

impl DepInfoReader for FsDepInfoReader {
    fn read(&self, dep_info: &Path) -> Option<Vec<PathBuf>> {
        let text = std::fs::read_to_string(dep_info).ok()?;
        Some(parse_dep_info(&text))
    }
}

/// Extract the source paths from Makefile-style dependency-info.
///
/// rustc writes each output's prerequisites on a `target: dep dep` line, then
/// repeats every dependency as a bare `path:` line with no prerequisites (so
/// `make` does not fail on a deleted file). The bare lines are the closure and
/// are already deduplicated, which is why they are what we read.
fn parse_dep_info(text: &str) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    for line in text.lines() {
        let line = line.trim_end();
        // A rule line (`out: a b`) has content after the colon; a bare
        // dependency line ends at it.
        let Some(stripped) = line.strip_suffix(':') else {
            continue;
        };
        if stripped.is_empty() {
            continue;
        }
        // rustc escapes spaces in paths as `\ `; nothing else is escaped.
        paths.push(PathBuf::from(stripped.replace("\\ ", " ")));
    }
    paths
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
            parse_dep_info(text),
            vec![PathBuf::from("src/lib.rs"), PathBuf::from("src/helper.rs")]
        );
    }

    #[test]
    fn handles_escaped_spaces() {
        assert_eq!(
            parse_dep_info("src/my\\ file.rs:\n"),
            vec![PathBuf::from("src/my file.rs")]
        );
    }
}

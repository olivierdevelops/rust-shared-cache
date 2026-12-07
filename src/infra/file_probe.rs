use crate::domain::{ProbeState, ScannedFile};
use crate::features::cache::FileProbe;
use std::path::Path;

// vhco:infra FsFileProbe -- reads the files a C compile depends on, and the paths it probes
// vhco:file read headers and sources a C compile read, and stat the paths it could have read instead
pub struct FsFileProbe;

impl FileProbe for FsFileProbe {
    fn digest(&self, path: &Path) -> Option<String> {
        let bytes = std::fs::read(path).ok()?;
        Some(blake3::hash(&bytes).to_hex().to_string())
    }

    fn scan(&self, path: &Path) -> Option<ScannedFile> {
        let bytes = std::fs::read(path).ok()?;
        let mtime_ns = std::fs::metadata(path)
            .ok()?
            .modified()
            .ok()?
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?
            .as_nanos() as i128;
        let (probed_names, dynamic_probe) = has_include_names(&bytes);
        Some(ScannedFile {
            path: path.to_path_buf(),
            digest: blake3::hash(&bytes).to_hex().to_string(),
            mtime_ns,
            time_macro: [&b"__DATE__"[..], b"__TIME__", b"__TIMESTAMP__"]
                .iter()
                .any(|needle| contains(&bytes, needle)),
            dynamic_probe,
            probed_names,
        })
    }

    fn state(&self, path: &Path) -> ProbeState {
        match std::fs::metadata(path) {
            Ok(meta) if meta.is_file() => match self.digest(path) {
                Some(digest) => ProbeState::Present(digest),
                // Present but unreadable: a state no stored probe has, so a lookup misses.
                None => ProbeState::Present(String::new()),
            },
            _ => ProbeState::Absent,
        }
    }
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

/// The literal names every `__has_include` / `__has_include_next` asks about, and whether one has
/// an operand that is not a literal (a macro). `defined __has_include`, `#ifdef __has_include` and
/// `defined(__has_include)` ask whether the operator exists, not about a file: no operand.
// invariant has-include-scan (PROP-2026-0020 R11) -- an occurrence followed (after blanks) by `(` is a probe: `<name>` or `"name"` is literal, anything else is dynamic; an occurrence not followed by `(` is not a probe
pub fn has_include_names(bytes: &[u8]) -> (Vec<String>, bool) {
    const WORD: &[u8] = b"__has_include";
    let mut names = Vec::new();
    let mut dynamic = false;
    let mut at = 0;
    while let Some(found) = find(&bytes[at..], WORD) {
        let mut i = at + found + WORD.len();
        at = i;
        if bytes[i..].starts_with(b"_next") {
            i += 5;
        }
        // Part of a longer identifier: not the operator.
        if bytes
            .get(i)
            .is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_')
        {
            continue;
        }
        let skip_blanks = |mut i: usize| {
            while bytes.get(i).is_some_and(|c| matches!(c, b' ' | b'\t')) {
                i += 1;
            }
            i
        };
        i = skip_blanks(i);
        if bytes.get(i) != Some(&b'(') {
            continue;
        }
        i = skip_blanks(i + 1);
        let close = match bytes.get(i) {
            Some(b'<') => b'>',
            Some(b'"') => b'"',
            _ => {
                dynamic = true;
                continue;
            }
        };
        let start = i + 1;
        let end = bytes[start..]
            .iter()
            .position(|c| *c == close || *c == b'\n')
            .map(|p| start + p);
        match end {
            Some(end) if bytes[end] == close && end > start => {
                names.push(
                    String::from_utf8_lossy(&bytes[start..end])
                        .trim()
                        .to_string(),
                );
            }
            _ => dynamic = true,
        }
    }
    names.sort();
    names.dedup();
    (names, dynamic)
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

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
        let found = scan_markers(&bytes);
        Some(ScannedFile {
            path: path.to_path_buf(),
            digest: blake3::hash(&bytes).to_hex().to_string(),
            mtime_ns,
            time_macro: found.time_macro,
            dynamic_probe: found.dynamic,
            probed_names: found.names,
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

/// What one pass over a file finds: whether it names `__DATE__`, `__TIME__` or `__TIMESTAMP__`, the
/// literal names its `__has_include`s ask about, and whether one of them is not a literal.
struct Markers {
    time_macro: bool,
    names: Vec<String>,
    dynamic: bool,
}

/// One pass over the bytes, stopping only where `__` starts (every marker begins with it), instead
/// of one search per marker: a C miss scans every header the compile read (TEST-2026-0025).
fn scan_markers(bytes: &[u8]) -> Markers {
    const TIME: [&[u8]; 3] = [b"__DATE__", b"__TIME__", b"__TIMESTAMP__"];
    const WORD: &[u8] = b"__has_include";
    let mut found = Markers {
        time_macro: false,
        names: Vec::new(),
        dynamic: false,
    };
    let mut from = 0;
    while let Some(offset) = bytes[from..].iter().position(|c| *c == b'_') {
        let at = from + offset;
        from = at + 1;
        let rest = &bytes[at..];
        if rest.get(1) != Some(&b'_') {
            continue;
        }
        if !found.time_macro && TIME.iter().any(|marker| rest.starts_with(marker)) {
            found.time_macro = true;
        } else if rest.starts_with(WORD) && !is_defined_here(&bytes[..at]) {
            read_probe(bytes, at + WORD.len(), &mut found);
        }
    }
    found.names.sort();
    found.names.dedup();
    found
}

/// The literal names every `__has_include` / `__has_include_next` asks about, and whether one has
/// an operand that is not a literal (a macro). `defined __has_include`, `#ifdef __has_include` and
/// `defined(__has_include)` ask whether the operator exists, not about a file: no operand.
// invariant has-include-scan (PROP-2026-0020 R11) -- an occurrence followed (after blanks) by `(` is a probe: `<name>` or `"name"` is literal, anything else is dynamic; an occurrence not followed by `(` is not a probe; nor is the name right after `#define ` (Apple's sys/cdefs.h defines a fallback), whose replacement text is still scanned
pub fn has_include_names(bytes: &[u8]) -> (Vec<String>, bool) {
    let found = scan_markers(bytes);
    (found.names, found.dynamic)
}

/// One `__has_include` occurrence whose word ends at `i`.
fn read_probe(bytes: &[u8], mut i: usize, found: &mut Markers) {
    if bytes[i..].starts_with(b"_next") {
        i += 5;
    }
    // Part of a longer identifier: not the operator.
    if bytes
        .get(i)
        .is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_')
    {
        return;
    }
    let skip_blanks = |mut i: usize| {
        while bytes.get(i).is_some_and(|c| matches!(c, b' ' | b'\t')) {
            i += 1;
        }
        i
    };
    i = skip_blanks(i);
    if bytes.get(i) != Some(&b'(') {
        return;
    }
    i = skip_blanks(i + 1);
    let close = match bytes.get(i) {
        Some(b'<') => b'>',
        Some(b'"') => b'"',
        _ => {
            found.dynamic = true;
            return;
        }
    };
    let start = i + 1;
    let end = bytes[start..]
        .iter()
        .position(|c| *c == close || *c == b'\n')
        .map(|p| start + p);
    match end {
        Some(end) if bytes[end] == close && end > start => {
            found.names.push(
                String::from_utf8_lossy(&bytes[start..end])
                    .trim()
                    .to_string(),
            );
        }
        _ => found.dynamic = true,
    }
}

/// Whether the text before a name is `#define `: the name is being defined, not used.
fn is_defined_here(before: &[u8]) -> bool {
    let trim = |b: &[u8]| {
        b.len()
            - b.iter()
                .rev()
                .take_while(|c| matches!(c, b' ' | b'\t'))
                .count()
    };
    let end = trim(before);
    if end == before.len() || !before[..end].ends_with(b"define") {
        return false;
    }
    let hash = &before[..end - b"define".len()];
    hash[..trim(hash)].ends_with(b"#")
}

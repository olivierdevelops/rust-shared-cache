use crate::domain::{DepInfoError, EnvEntry};
use std::path::PathBuf;

// vhco:usecase closure.render_dep_info(outputs: Vec<PathBuf>, sources: Vec<PathBuf>, env: Vec<EnvEntry>) -> Result<String,DepInfoError>
// vhco:label Render this project's dep-info for a restored hit
// vhco:about A restored hit never ran rustc, so the wrapper must write the `.d` file Cargo reads to decide freshness. Cargo rebuilds a crate when a source in it changes AND when a recorded `env-dep` value differs from the current environment, so the file must carry both halves. v0.3.7 wrote only the sources, which is how a changed `env!` value went unnoticed (F-01).
// vhco:example outputs=["out/libdemo.rlib","out/demo.d"], sources=["src/lib.rs"], env=[MODE=alpha] => "out/libdemo.rlib: src/lib.rs\nout/demo.d: src/lib.rs\n\nsrc/lib.rs:\n\n# env-dep:MODE=alpha\n"
pub fn render_dep_info(
    outputs: &[PathBuf],
    sources: &[PathBuf],
    env: &[EnvEntry],
) -> Result<String, DepInfoError> {
    // vhco:todo require-outputs-and-sources -- a dep-info file with no target or no prerequisite tells Cargo nothing it can check, so an empty list is InvalidPath rather than an empty file
    if outputs.is_empty() || sources.is_empty() {
        return Err(DepInfoError::InvalidPath);
    }
    let outputs = render_paths(outputs)?;
    let sources = render_paths(sources)?;
    let env = canonical_env(env)?;

    let prerequisites = sources.join(" ");
    let mut text = String::new();
    // vhco:todo one-rule-per-output -- emit '<output>: <sources>' for every output, the dep-info file included, deduplicated in first-occurrence order, exactly as rustc names its targets
    for output in &outputs {
        text.push_str(output);
        text.push_str(": ");
        text.push_str(&prerequisites);
        text.push('\n');
    }
    text.push('\n');
    // vhco:todo bare-rule-per-source -- repeat each source, deduplicated in first-occurrence order, as a bare 'path:' rule so a deleted source does not make the file unusable
    for source in &sources {
        text.push_str(source);
        text.push_str(":\n");
    }

    // vhco:todo render-environment-records -- emit one '# env-dep:NAME=VALUE' line per variable the compilation read, sorted by name, so Cargo rebuilds when a value changes — the record v0.3.7 omitted (F-01)
    if !env.is_empty() {
        text.push('\n');
    }
    for entry in &env {
        text.push_str("# env-dep:");
        text.push_str(&escape_env(&entry.name));
        // vhco:todo distinguish-unset-from-empty -- a variable read and found unset is written as the bare name, an empty one as 'NAME=': option_env! yields None and Some("") for them, and Cargo compares them differently
        if let Some(value) = &entry.value {
            text.push('=');
            text.push_str(&escape_env(value));
        }
        text.push('\n');
    }
    Ok(text)
}

/// Validate, deduplicate (first occurrence wins) and escape a path list.
fn render_paths(paths: &[PathBuf]) -> Result<Vec<String>, DepInfoError> {
    let mut rendered: Vec<String> = Vec::with_capacity(paths.len());
    for path in paths {
        // vhco:todo refuse-unrepresentable-paths -- accept only nonempty paths without NUL, LF, CR, tab, '#' or '$'; on Unix also without ':' or backslash, on Windows with backslash as a separator (never last) and ':' only as the drive colon, written as rustc writes them there (PROP-2026-0017 C-07, E-03). Cargo and rustc share no escaping for anything else, so inventing one would write a file Cargo misreads. Refusing costs one real compile
        let Some(text) = path.to_str() else {
            return Err(DepInfoError::InvalidPath);
        };
        let representable = if cfg!(windows) {
            representable_on_windows(text)
        } else {
            representable_on_unix(text)
        };
        if !representable {
            return Err(DepInfoError::InvalidPath);
        }
        // vhco:todo escape-spaces -- write a space in a path as '\ ', the one path escape rustc and Cargo share
        let escaped = text.replace(' ', "\\ ");
        if !rendered.contains(&escaped) {
            rendered.push(escaped);
        }
    }
    Ok(rendered)
}

/// Characters no dep-info file can carry on any platform.
fn has_unrepresentable_char(text: &str) -> bool {
    text.is_empty()
        || text
            .chars()
            .any(|c| matches!(c, '\0' | '\n' | '\r' | '\t' | '#' | '$'))
}

/// Unix: no ':' (a rule separator) and no backslash (an escape).
fn representable_on_unix(text: &str) -> bool {
    !has_unrepresentable_char(text) && !text.contains([':', '\\'])
}

/// Windows: rustc writes `C:\dir\file.rs` as is, and Cargo splits a rule at the first `": "` and
/// its prerequisites at whitespace, reading a trailing backslash as an escaped space. So backslashes
/// are kept (never last), and a colon only as the drive colon right before a separator: `C:\`,
/// `C:/`, or the same after the verbatim prefix `\\?\`.
fn representable_on_windows(text: &str) -> bool {
    if has_unrepresentable_char(text) || text.ends_with('\\') {
        return false;
    }
    let body = text.strip_prefix(r"\\?\").unwrap_or(text);
    let bytes = body.as_bytes();
    let drive = bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && matches!(bytes[2], b'\\' | b'/');
    let rest = if drive { &body[2..] } else { body };
    !rest.contains(':')
}

/// Validate the environment, collapse identical duplicates and sort by name.
fn canonical_env(env: &[EnvEntry]) -> Result<Vec<EnvEntry>, DepInfoError> {
    let mut entries: Vec<EnvEntry> = Vec::with_capacity(env.len());
    for entry in env {
        // vhco:todo reject-invalid-environment -- an empty name, a name containing '=' or NUL, a value containing NUL, or one name with two different values is InvalidEnvironment; identical duplicates collapse
        if entry.name.is_empty() || entry.name.contains(['=', '\0']) {
            return Err(DepInfoError::InvalidEnvironment);
        }
        if entry.value.as_deref().is_some_and(|v| v.contains('\0')) {
            return Err(DepInfoError::InvalidEnvironment);
        }
        match entries.iter().find(|seen| seen.name == entry.name) {
            Some(seen) if seen.value == entry.value => {}
            Some(_) => return Err(DepInfoError::InvalidEnvironment),
            None => entries.push(entry.clone()),
        }
    }
    entries.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(entries)
}

// vhco:todo escape-environment-text -- escape backslash, LF and CR in names and values as rustc does ('\\', '\n', '\r') and keep every other character, trailing spaces included
fn escape_env(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' => escaped.push_str("\\\\"),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            other => escaped.push(other),
        }
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::{representable_on_unix, representable_on_windows};

    #[test]
    fn windows_accepts_drive_and_backslash_paths() {
        for ok in [
            r"C:\Users\me\.cargo\registry\src\index.crates.io-1949cf8c6b5b557f\memchr-2.8.4\src\lib.rs",
            r"D:\a\target\debug\deps\libmemchr-abc.rlib",
            "C:/Users/me/src/lib.rs",
            r"\\?\C:\Users\me\src\lib.rs",
            r"src\lib.rs",
            r"C:\Program Files\x\lib.rs",
        ] {
            assert!(representable_on_windows(ok), "{ok}");
        }
    }

    #[test]
    fn windows_refuses_what_cargo_would_misread() {
        for bad in [
            "",
            r"C:\dir\",
            r"C:\a:b\lib.rs",
            "C:lib.rs",
            r"C:\a#b\lib.rs",
            r"C:\a$b\lib.rs",
            "C:\\a\tb",
            r"\\?\C:",
        ] {
            assert!(!representable_on_windows(bad), "{bad:?}");
        }
    }

    #[test]
    fn unix_rule_is_unchanged() {
        assert!(representable_on_unix("/home/me/src/lib.rs"));
        assert!(representable_on_unix("/home/me/my dir/lib.rs"));
        for bad in ["", "/a:b", r"/a\b", "/a#b", "/a$b", "/a\nb"] {
            assert!(!representable_on_unix(bad), "{bad:?}");
        }
    }
}

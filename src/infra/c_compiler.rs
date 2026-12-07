use crate::domain::{CCompilerIdentity, CSearchPath, CompilerFamily};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

// vhco:infra CCompilerTool -- identifies, runs and questions the C compiler a build script uses
// vhco:arg invoke <cc> --version to identify it, <cc> ... -E -v - for its search path, and <cc> <args> -MD -MF <scratch> on a miss
// vhco:file readwrite the C compiler identity memo under the cache root
pub struct CCompilerTool {
    root: PathBuf,
}

#[derive(Serialize, Deserialize)]
struct Memo {
    mtime_ns: i64,
    size: u64,
    identity: CCompilerIdentity,
}

impl CCompilerTool {
    pub fn new(root: PathBuf) -> Self {
        CCompilerTool { root }
    }

    /// The compiler's absolute path: a name is looked up in `PATH`; symlinks are resolved (`cc` is
    /// usually a link to a versioned gcc), so the identity is that of the binary that runs.
    pub fn resolve(&self, compiler: &str) -> Option<PathBuf> {
        let path = Path::new(compiler);
        let found = if path.components().count() > 1 {
            std::env::current_dir().ok()?.join(path)
        } else {
            std::env::split_paths(&std::env::var_os("PATH")?)
                .map(|dir| dir.join(compiler))
                .find(|candidate| candidate.is_file())?
        };
        std::fs::canonicalize(found).ok()
    }

    /// The identity of a gcc or clang, memoised on the binary's (mtime, size); `None` for any other
    /// compiler, or when it cannot be run.
    pub fn identify(&self, resolved: &Path) -> Option<CCompilerIdentity> {
        let meta = std::fs::metadata(resolved).ok()?;
        let mtime_ns = meta
            .modified()
            .ok()?
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?
            .as_nanos() as i64;
        let memo_path = self.root.join("memo").join("c-compiler").join(format!(
            "{}.json",
            blake3::hash(resolved.to_string_lossy().as_bytes()).to_hex()
        ));
        if let Some(memo) = std::fs::read_to_string(&memo_path)
            .ok()
            .and_then(|text| serde_json::from_str::<Memo>(&text).ok())
            .filter(|memo| memo.mtime_ns == mtime_ns && memo.size == meta.len())
        {
            return Some(memo.identity);
        }
        let output = Command::new(resolved)
            .arg("--version")
            .stdin(Stdio::null())
            .output()
            .ok()?;
        let banner = String::from_utf8_lossy(&output.stdout).to_string();
        let family = CompilerFamily::from_banner(&banner)?;
        let identity = CCompilerIdentity {
            path: resolved.to_string_lossy().to_string(),
            family,
            version: banner.trim().to_string(),
            binary_hash: blake3::hash(&std::fs::read(resolved).ok()?)
                .to_hex()
                .to_string(),
        };
        let memo = Memo {
            mtime_ns,
            size: meta.len(),
            identity: identity.clone(),
        };
        if let (Some(parent), Ok(text)) = (memo_path.parent(), serde_json::to_string(&memo)) {
            let temp = memo_path.with_extension(format!("{}.tmp", std::process::id()));
            let _ = std::fs::create_dir_all(parent)
                .and_then(|_| std::fs::write(&temp, text))
                .and_then(|_| std::fs::rename(&temp, &memo_path));
        }
        Some(identity)
    }

    /// The compiler's own header search order for these arguments: the lines between
    /// `#include "..." search starts here:`, `#include <...> search starts here:` and
    /// `End of search list.` of `<cc> <search args> -x <lang> -E -v -` (empty input), each made
    /// absolute against the working directory. `None` when it cannot be run or the report is absent.
    pub fn search_path(
        &self,
        compiler: &Path,
        search_args: &[String],
        language: &str,
    ) -> Option<CSearchPath> {
        let cwd = std::env::current_dir().ok()?;
        let output = Command::new(compiler)
            .args(search_args)
            .args(["-x", language, "-E", "-v", "-"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .output()
            .ok()?;
        let text = String::from_utf8_lossy(&output.stderr);
        let mut search = CSearchPath::default();
        let mut section = 0;
        let mut ended = false;
        for line in text.lines() {
            if line.starts_with("#include \"...\" search starts here") {
                section = 1;
            } else if line.starts_with("#include <...> search starts here") {
                section = 2;
            } else if line.starts_with("End of search list") {
                ended = true;
                break;
            } else if section > 0 && line.starts_with(' ') {
                let dir = line.trim().trim_end_matches(" (framework directory)");
                let dir = cwd.join(dir);
                if section == 1 {
                    search.quote.push(dir);
                } else {
                    search.bracket.push(dir);
                }
            }
        }
        ended.then_some(search)
    }
}

/// The files a compile read, from the dependency file `-MD -MF` wrote: every prerequisite of the
/// first rule, in order, made absolute against `cwd`. `None` when the file is missing or has no rule.
// invariant make-rule (PROP-2026-0020 R3) -- continuation lines are joined, `\ ` is a space inside a name, `$$` is `$`; the rule's target is everything before the first `: `
pub fn read_dependency_list(file: &Path, cwd: &Path) -> Option<Vec<PathBuf>> {
    let text = std::fs::read_to_string(file).ok()?;
    let joined = text.replace("\\\r\n", " ").replace("\\\n", " ");
    let rule = joined.lines().next()?;
    let (_, prerequisites) = rule.split_once(": ")?;
    let mut paths = Vec::new();
    let mut current = String::new();
    let mut chars = prerequisites.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' if chars.peek() == Some(&' ') => {
                current.push(' ');
                chars.next();
            }
            '$' if chars.peek() == Some(&'$') => {
                current.push('$');
                chars.next();
            }
            c if c.is_whitespace() => {
                if !current.is_empty() {
                    paths.push(cwd.join(std::mem::take(&mut current)));
                }
            }
            c => current.push(c),
        }
    }
    if !current.is_empty() {
        paths.push(cwd.join(current));
    }
    let mut seen = std::collections::BTreeSet::new();
    paths.retain(|path| seen.insert(path.clone()));
    (!paths.is_empty()).then_some(paths)
}

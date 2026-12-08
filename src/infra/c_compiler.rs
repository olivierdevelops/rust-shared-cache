use crate::domain::{CCompilerIdentity, CSearchPath, CompilerFamily};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

// vhco:infra CCompilerTool -- identifies, runs and questions the C compiler a build script uses
// vhco:arg invoke <cc> --version to identify it, <cc> ... -E -v - for its search path, and <cc> <args> -MD -MF <scratch> on a miss
// vhco:file readwrite the C compiler identity and search-path memos under the cache root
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
        write_atomically(&memo_path, &memo);
        Some(identity)
    }

    /// The compiler's own header search order for these arguments: the lines between
    /// `#include "..." search starts here:`, `#include <...> search starts here:` and
    /// `End of search list.` of `<cc> <search args> -x <lang> -E -v -` (empty input), each made
    /// absolute against the working directory. `None` when it cannot be run or the report is absent.
    ///
    /// Memoised under the cache root (PLAN-2026-0026 deviation, TEST-2026-0025): keyed by the
    /// compiler's identity, the search arguments, the language, the working directory and the
    /// include-path variables; used only while every directory the report listed still is one and
    /// every directory it ignored as nonexistent still is absent, the two ways the same arguments
    /// can give another report.
    pub fn search_path(
        &self,
        compiler: &Path,
        identity: &CCompilerIdentity,
        search_args: &[String],
        language: &str,
    ) -> Option<CSearchPath> {
        let cwd = std::env::current_dir().ok()?;
        let memo_path = self.search_memo_path(identity, search_args, language, &cwd);
        if let Some(memo) = std::fs::read_to_string(&memo_path)
            .ok()
            .and_then(|text| serde_json::from_str::<SearchMemo>(&text).ok())
            .filter(SearchMemo::still_holds)
        {
            return Some(CSearchPath {
                quote: memo.quote,
                bracket: memo.bracket,
            });
        }
        let output = Command::new(compiler)
            .args(search_args)
            .args(["-x", language, "-E", "-v", "-"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .output()
            .ok()?;
        let (search, ignored) =
            parse_search_report(&String::from_utf8_lossy(&output.stderr), &cwd)?;
        let memo = SearchMemo {
            quote: search.quote.clone(),
            bracket: search.bracket.clone(),
            ignored,
        };
        if memo.still_holds() {
            write_atomically(&memo_path, &memo);
        }
        Some(search)
    }

    fn search_memo_path(
        &self,
        identity: &CCompilerIdentity,
        search_args: &[String],
        language: &str,
        cwd: &Path,
    ) -> PathBuf {
        let mut hasher = blake3::Hasher::new();
        let mut field = |bytes: &[u8]| {
            hasher.update(&(bytes.len() as u64).to_le_bytes());
            hasher.update(bytes);
        };
        field(b"c-search-v1");
        field(identity.path.as_bytes());
        field(identity.binary_hash.as_bytes());
        field(language.as_bytes());
        field(cwd.to_string_lossy().as_bytes());
        field(&(search_args.len() as u64).to_le_bytes());
        for arg in search_args {
            field(arg.as_bytes());
        }
        for name in SEARCH_ENV {
            match std::env::var_os(name) {
                Some(value) => {
                    field(b"set");
                    field(value.to_string_lossy().as_bytes());
                }
                None => field(b"unset"),
            }
        }
        self.root
            .join("memo")
            .join("c-search")
            .join(format!("{}.json", hasher.finalize().to_hex()))
    }
}

/// Variables that change the compiler's header search path (a subset of the keyed variables).
const SEARCH_ENV: &[&str] = &[
    "CPATH",
    "C_INCLUDE_PATH",
    "CPLUS_INCLUDE_PATH",
    "OBJC_INCLUDE_PATH",
    "COMPILER_PATH",
    "GCC_EXEC_PREFIX",
];

#[derive(Serialize, Deserialize)]
struct SearchMemo {
    quote: Vec<PathBuf>,
    bracket: Vec<PathBuf>,
    /// Directories the report said it ignored because they do not exist.
    ignored: Vec<PathBuf>,
}

impl SearchMemo {
    fn still_holds(&self) -> bool {
        self.quote
            .iter()
            .chain(self.bracket.iter())
            .all(|dir| dir.is_dir())
            && self.ignored.iter().all(|dir| !dir.exists())
    }
}

fn write_atomically<T: Serialize>(path: &Path, value: &T) {
    if let (Some(parent), Ok(text)) = (path.parent(), serde_json::to_string(value)) {
        let temp = path.with_extension(format!("{}.tmp", std::process::id()));
        let _ = std::fs::create_dir_all(parent)
            .and_then(|_| std::fs::write(&temp, text))
            .and_then(|_| std::fs::rename(&temp, path));
    }
}

/// The search path of a `-E -v` report, and the directories it ignored as nonexistent (gcc and
/// clang both print `ignoring nonexistent directory "<dir>"`). `None` without `End of search list.`
pub fn parse_search_report(text: &str, cwd: &Path) -> Option<(CSearchPath, Vec<PathBuf>)> {
    let mut search = CSearchPath::default();
    let mut ignored = Vec::new();
    let mut section = 0;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("ignoring nonexistent directory ") {
            ignored.push(cwd.join(rest.trim().trim_matches('"')));
        } else if line.starts_with("#include \"...\" search starts here") {
            section = 1;
        } else if line.starts_with("#include <...> search starts here") {
            section = 2;
        } else if line.starts_with("End of search list") {
            return Some((search, ignored));
        } else if section > 0 && line.starts_with(' ') {
            let dir = cwd.join(line.trim().trim_end_matches(" (framework directory)"));
            if section == 1 {
                search.quote.push(dir);
            } else {
                search.bracket.push(dir);
            }
        }
    }
    None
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

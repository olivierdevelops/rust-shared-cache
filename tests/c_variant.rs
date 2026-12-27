//! PROP-2026-0020 R3, R11, R12: what a C miss records, and when a stored variant matches.

use rust_shared_cache::domain::c_compile::TARGET_TOKEN;
use rust_shared_cache::domain::{
    BuildKey, CProbe, CReadFile, CSearchPath, CVariant, ProbeState, ScannedFile, UncacheableReason,
};
use rust_shared_cache::features::cache::{match_c_variant, plan_c_variant, FileProbe};
use rust_shared_cache::infra::c_compiler::read_dependency_list;
use rust_shared_cache::infra::file_probe::has_include_names;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

fn scanned(path: &str) -> ScannedFile {
    ScannedFile {
        path: PathBuf::from(path),
        digest: format!("d:{path}"),
        mtime_ns: 10,
        ..Default::default()
    }
}

fn search() -> CSearchPath {
    CSearchPath {
        quote: vec![],
        bracket: vec!["/p/inc1".into(), "/p/inc2".into(), "/usr/include".into()],
    }
}

// vhco:test cache.plan_c_variant -- a header found in the second search directory is probed in the first and in every includer's directory; a literal __has_include name is probed everywhere; files read are recorded with tokenised paths; a probe of a file that was read is left out
#[test]
fn probes_cover_shadowing_and_has_include() {
    let mut a = scanned("/p/src/a.c");
    a.probed_names = vec!["opt.h".into()];
    let read = [a, scanned("/p/inc2/shadow.h"), scanned("/w/t/o/gen.h")];
    let plan = plan_c_variant(&read, &search(), 100, Some(Path::new("/w/t"))).unwrap();
    let probes = &plan.probe_paths;
    for expected in [
        "/p/inc1/shadow.h",
        "/p/src/shadow.h",
        "/w/t/o/shadow.h",
        "/p/inc1/opt.h",
        "/usr/include/opt.h",
        "/p/src/opt.h",
    ] {
        assert!(
            probes.contains(&PathBuf::from(expected)),
            "{expected} in {probes:?}"
        );
    }
    assert!(!probes.contains(&PathBuf::from("/p/inc2/shadow.h")));
    // Sorted by bytes, without duplicates: the entry key depends on the order (TEST-2026-0025).
    let bytes: Vec<&[u8]> = probes
        .iter()
        .map(|p| p.as_os_str().as_encoded_bytes())
        .collect();
    assert!(bytes.windows(2).all(|pair| pair[0] < pair[1]));
    assert!(plan
        .files
        .iter()
        .any(|f| f.path == format!("{TARGET_TOKEN}/o/gen.h")));
}

// vhco:test cache.plan_c_variant -- a time macro (c-time-macro), a non-literal __has_include (c-dynamic-include-probe) and a file modified at or after the compile's start (c-input-changed) are not stored
#[test]
fn refusals() {
    let mut stamped = scanned("/p/src/a.c");
    stamped.time_macro = true;
    let mut dynamic = scanned("/p/src/a.c");
    dynamic.dynamic_probe = true;
    let mut changed = scanned("/p/src/a.c");
    changed.mtime_ns = 100;
    for (file, reason) in [
        (stamped, UncacheableReason::CTimeMacro),
        (dynamic, UncacheableReason::CDynamicIncludeProbe),
        (changed, UncacheableReason::CInputChanged),
    ] {
        assert_eq!(
            plan_c_variant(&[file], &search(), 100, None).err(),
            Some(reason)
        );
    }
}

struct FakeProbe(HashMap<String, String>);

impl FileProbe for FakeProbe {
    fn digest(&self, path: &Path) -> Option<String> {
        self.0.get(path.to_str()?).cloned()
    }
    fn scan(&self, _: &Path) -> Option<ScannedFile> {
        None
    }
    fn state(&self, path: &Path) -> ProbeState {
        match self.digest(path) {
            Some(d) => ProbeState::Present(d),
            None => ProbeState::Absent,
        }
    }
}

// vhco:test cache.match_c_variant -- a variant matches only when every file digests as recorded and every probe holds its recorded state, with the token read as this project's target directory
#[test]
fn a_variant_matches_only_as_recorded() {
    let variant = CVariant {
        files: vec![CReadFile {
            path: format!("{TARGET_TOKEN}/o/gen.h"),
            digest: "g".into(),
        }],
        probes: vec![CProbe {
            path: "/p/inc1/shadow.h".into(),
            state: ProbeState::Absent,
        }],
        entry: BuildKey::new("e"),
    };
    let target = Some(Path::new("/w/t2"));
    let mut files = HashMap::from([("/w/t2/o/gen.h".to_string(), "g".to_string())]);
    assert!(match_c_variant(&variant, target, &FakeProbe(files.clone())));
    assert!(!match_c_variant(&variant, None, &FakeProbe(files.clone())));
    files.insert("/p/inc1/shadow.h".into(), "s".into());
    assert!(!match_c_variant(
        &variant,
        target,
        &FakeProbe(files.clone())
    ));
    files.remove("/p/inc1/shadow.h");
    files.insert("/w/t2/o/gen.h".into(), "changed".into());
    assert!(!match_c_variant(&variant, target, &FakeProbe(files)));
}

// vhco:test cache.plan_c_variant -- the __has_include scan: literal names in <> and "", _next, blanks; `defined __has_include`, `#ifdef __has_include` and `defined(__has_include)` are not probes; a macro operand is dynamic; `#define __has_include(x) 0` defines the name and is not a probe
#[test]
fn has_include_scan() {
    let (names, dynamic) = has_include_names(
        b"#if defined __has_include && __has_include (<a.h>)\n#ifdef __has_include\n\
          #if __has_include_next(\"b/c.h\") || defined(__has_include)\n",
    );
    assert_eq!(names, vec!["a.h", "b/c.h"]);
    assert!(!dynamic);
    assert!(has_include_names(b"#define H(x) __has_include(x)\n").1);
    // Defining the name is not a probe: Apple's sys/cdefs.h has this fallback, and nearly every C
    // file on macOS reads it. What the definition maps to is still scanned.
    for text in [
        "#ifndef __has_include\n#define __has_include(x) 0\n#endif\n",
        " # \t define \t__has_include(x) 0\n",
    ] {
        assert_eq!(
            has_include_names(text.as_bytes()),
            (vec![], false),
            "{text}"
        );
    }
    for text in [
        "#define __has_include(x) __has_include_next(x)\n",
        "undefine __has_include(x)\n",
        "define __has_include(x)\n",
        "#define\n__has_include(x)\n",
    ] {
        assert!(has_include_names(text.as_bytes()).1, "{text}");
    }
}

// vhco:test cache.plan_c_variant -- the -MD dependency file: continuation lines, escaped spaces and relative paths made absolute against the working directory
#[test]
fn dependency_list_parse() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("x.d");
    std::fs::write(
        &file,
        "out/x.o: src/x.c \\\n /usr/include/stdio.h a\\ b.h \\\n inc/y.h\n",
    )
    .unwrap();
    let list = read_dependency_list(&file, Path::new("/reg/p")).unwrap();
    assert_eq!(
        list,
        vec![
            PathBuf::from("/reg/p/src/x.c"),
            PathBuf::from("/usr/include/stdio.h"),
            PathBuf::from("/reg/p/a b.h"),
            PathBuf::from("/reg/p/inc/y.h"),
        ]
    );
}

/// TEST-2026-0025: the search-path report is parsed with the directories it ignored, which the
/// memo re-checks before it is used again.
#[test]
fn search_report_lists_ignored_directories() {
    use rust_shared_cache::infra::c_compiler::parse_search_report;
    let report = "\
ignoring nonexistent directory \"/usr/local/include/x86_64-linux-gnu\"
ignoring nonexistent directory \"missing\"
ignoring duplicate directory \"/usr/include\"
#include \"...\" search starts here:
 quoted
#include <...> search starts here:
 include
 /usr/lib/gcc/x86_64-linux-gnu/13/include
 /usr/include
End of search list.
";
    let (search, ignored) = parse_search_report(report, Path::new("/w")).unwrap();
    assert_eq!(search.quote, vec![PathBuf::from("/w/quoted")]);
    assert_eq!(
        search.bracket,
        vec![
            PathBuf::from("/w/include"),
            PathBuf::from("/usr/lib/gcc/x86_64-linux-gnu/13/include"),
            PathBuf::from("/usr/include"),
        ]
    );
    assert_eq!(
        ignored,
        vec![
            PathBuf::from("/usr/local/include/x86_64-linux-gnu"),
            PathBuf::from("/w/missing"),
        ]
    );
    assert!(
        parse_search_report("#include <...> search starts here:\n /a\n", Path::new("/")).is_none()
    );
}

/// The memoised report is used again only while the directories it ignored are still absent.
#[test]
fn search_memo_rechecks_ignored_directories() {
    use rust_shared_cache::domain::{CCompilerIdentity, CompilerFamily};
    use rust_shared_cache::infra::CCompilerTool;
    let Some(cc) = ["/usr/bin/cc", "/usr/bin/gcc", "/usr/bin/clang"]
        .iter()
        .map(PathBuf::from)
        .find(|p| p.exists())
    else {
        return;
    };
    let root = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let tool = CCompilerTool::new(root.path().to_path_buf());
    let identity = CCompilerIdentity {
        path: cc.to_string_lossy().to_string(),
        family: CompilerFamily::Gcc,
        version: "test".into(),
        binary_hash: "test".into(),
    };
    let later = work.path().join("later");
    let args = vec!["-I".to_string(), later.to_string_lossy().to_string()];
    let first = tool.search_path(&cc, &identity, &args, "c").unwrap();
    assert!(!first.ordered().contains(&later.as_path()));
    let memos = std::fs::read_dir(root.path().join("memo/c-search"))
        .unwrap()
        .count();
    assert_eq!(memos, 1);
    std::fs::create_dir(&later).unwrap();
    let second = tool.search_path(&cc, &identity, &args, "c").unwrap();
    assert!(second.ordered().contains(&later.as_path()));
}

/// TEST-2026-0025: the one-pass scan finds each time macro, also next to underscores and after a
/// `__has_include`, and only whole markers.
#[test]
fn scan_finds_time_macros_in_one_pass() {
    use rust_shared_cache::features::cache::FileProbe;
    use rust_shared_cache::infra::file_probe::FsFileProbe;
    let dir = tempfile::tempdir().unwrap();
    let cases: [(&str, bool, &[&str]); 6] = [
        ("const char *d = __DATE__;\n", true, &[]),
        ("x___TIME__y\n", true, &[]),
        (
            "#if __has_include(<a.h>)\n#endif\nchar t[] = __TIMESTAMP__;\n",
            true,
            &["a.h"],
        ),
        (
            "__DATE_ __TIME _TIMESTAMP__ __has_includes(<b.h>)\n",
            false,
            &[],
        ),
        (
            "#if __has_include_next(\"c.h\") && __has_include(<a.h>)\n",
            false,
            &["a.h", "c.h"],
        ),
        ("___has_include(<d.h>) __", false, &["d.h"]),
    ];
    for (i, (text, time, names)) in cases.iter().enumerate() {
        let path = dir.path().join(format!("{i}.h"));
        std::fs::write(&path, text).unwrap();
        let scanned = FsFileProbe.scan(&path).unwrap();
        assert_eq!(scanned.time_macro, *time, "{text}");
        assert_eq!(scanned.probed_names, *names, "{text}");
        assert!(!scanned.dynamic_probe, "{text}");
    }
}

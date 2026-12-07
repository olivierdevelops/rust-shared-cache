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

// vhco:test cache.plan_c_variant -- the __has_include scan: literal names in <> and "", _next, blanks; `defined __has_include`, `#ifdef __has_include` and `defined(__has_include)` are not probes; a macro operand is dynamic
#[test]
fn has_include_scan() {
    let (names, dynamic) = has_include_names(
        b"#if defined __has_include && __has_include (<a.h>)\n#ifdef __has_include\n\
          #if __has_include_next(\"b/c.h\") || defined(__has_include)\n",
    );
    assert_eq!(names, vec!["a.h", "b/c.h"]);
    assert!(!dynamic);
    assert!(has_include_names(b"#define H(x) __has_include(x)\n").1);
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

//! PROP-2026-0005 C-03 — the bounded alternative-module guard.
//!
//! T-09 drives the pure guard through a fake probe that records every call;
//! T-10 checks the real metadata adapter. PLANT: before v0.3.8 nothing probed
//! alternatives at all, so `module_layout_transition` (e2e) served a hit
//! where rustc fails with E0761.
#![cfg_attr(not(unix), allow(unused_imports, dead_code))] // Unix-only tests below (symlinks, modes)

use rust_shared_cache::domain::{ModuleLayoutReason, ModuleLayoutVerdict, PathPresence};
use rust_shared_cache::features::closure::{guard_module_layout, PathProbe};
use rust_shared_cache::infra::FsPathProbe;
use std::cell::RefCell;
use std::path::{Path, PathBuf};

struct FakeProbe {
    present: Vec<PathBuf>,
    unknown: Vec<PathBuf>,
    calls: RefCell<Vec<PathBuf>>,
}

impl FakeProbe {
    fn new(present: &[&str], unknown: &[&str]) -> Self {
        FakeProbe {
            present: present.iter().map(PathBuf::from).collect(),
            unknown: unknown.iter().map(PathBuf::from).collect(),
            calls: RefCell::new(Vec::new()),
        }
    }
    fn calls(&self) -> Vec<String> {
        self.calls
            .borrow()
            .iter()
            .map(|p| p.display().to_string())
            .collect()
    }
}

impl PathProbe for FakeProbe {
    fn presence(&self, path: &Path) -> PathPresence {
        self.calls.borrow_mut().push(path.to_path_buf());
        if self.present.iter().any(|p| p == path) {
            PathPresence::Present
        } else if self.unknown.iter().any(|p| p == path) {
            PathPresence::Unknown
        } else {
            PathPresence::Missing
        }
    }
}

fn paths(list: &[&str]) -> Vec<PathBuf> {
    list.iter().map(PathBuf::from).collect()
}

// ---------------------------------------------------------------- T-09

// vhco:test closure.guard_module_layout -- the usual layout is reusable, and every .rs file's alternative spelling is probed once, in sorted order: foo.rs -> foo/mod.rs, bar/mod.rs -> bar.rs, crate root included
#[test]
fn derives_and_probes_each_alternative_in_order() {
    let probe = FakeProbe::new(&[], &[]);
    let verdict = guard_module_layout(
        &paths(&[
            "/p/src/lib.rs",
            "/p/src/foo.rs",
            "/p/src/bar/mod.rs",
            "/p/src/foo.rs",
        ]),
        &probe,
    );
    assert_eq!(verdict, ModuleLayoutVerdict::reusable());
    assert_eq!(
        as_paths(probe.calls()),
        as_paths(["/p/src/bar.rs", "/p/src/foo/mod.rs", "/p/src/lib/mod.rs"])
    );
}

// vhco:test closure.guard_module_layout -- an existing alternative refuses with that candidate; an uninspectable one refuses too; the FIRST failure in sorted order is reported
#[test]
fn present_or_unknown_refuses_with_the_first_candidate() {
    let probe = FakeProbe::new(&["/p/src/foo/mod.rs"], &["/p/src/bar.rs"]);
    let verdict = guard_module_layout(&paths(&["/p/src/foo.rs", "/p/src/bar/mod.rs"]), &probe);
    assert_eq!(
        verdict,
        ModuleLayoutVerdict::refuse(
            ModuleLayoutReason::Uninspectable,
            Some(PathBuf::from("/p/src/bar.rs"))
        )
    );
    let probe = FakeProbe::new(&["/p/src/foo/mod.rs"], &[]);
    let verdict = guard_module_layout(&paths(&["/p/src/foo.rs"]), &probe);
    assert_eq!(verdict.reason, Some(ModuleLayoutReason::Present));
    assert_eq!(verdict.candidate, Some(PathBuf::from("/p/src/foo/mod.rs")));
    assert!(!verdict.reusable);
}

// vhco:test closure.guard_module_layout -- a dotted directory name gains .rs rather than losing its "extension"; relative paths keep lexical form; non-.rs files add no candidate
#[test]
fn dotted_relative_and_non_rust_paths() {
    let probe = FakeProbe::new(&[], &[]);
    guard_module_layout(
        &paths(&[
            "src/v1.2/mod.rs",
            "src/a.b.rs",
            "build/out.txt",
            "src/gen.in",
        ]),
        &probe,
    );
    assert_eq!(
        as_paths(probe.calls()),
        as_paths(["src/a.b/mod.rs", "src/v1.2.rs"])
    );
}

// vhco:test closure.guard_module_layout -- a closure of only non-.rs files is reusable with no probes (its digests still gate the key)
#[test]
fn no_rust_paths_means_no_probes() {
    let probe = FakeProbe::new(&[], &[]);
    assert!(guard_module_layout(&paths(&["include/data.bin"]), &probe).reusable);
    assert!(probe.calls().is_empty());
}

// vhco:test closure.guard_module_layout -- an empty closure, an empty path, or a mod.rs with no usable directory name is InvalidPath, with no candidate and no probe
#[test]
fn invalid_input_is_refused_without_probing() {
    for list in [vec![], vec![""], vec!["mod.rs"], vec!["/mod.rs"]] {
        let probe = FakeProbe::new(&[], &[]);
        let verdict = guard_module_layout(&paths(&list), &probe);
        assert_eq!(
            verdict,
            ModuleLayoutVerdict::refuse(ModuleLayoutReason::InvalidPath, None),
            "{list:?}"
        );
        assert!(probe.calls().is_empty(), "{list:?}");
    }
}

// vhco:test closure.guard_module_layout -- exactly 4096 unique candidates are probed; 4097 are refused as TooManyCandidates before a single probe
#[test]
fn candidate_bound_is_enforced_before_probing() {
    let at_limit: Vec<PathBuf> = (0..4096)
        .map(|n| PathBuf::from(format!("/p/{n}.rs")))
        .collect();
    let probe = FakeProbe::new(&[], &[]);
    assert!(guard_module_layout(&at_limit, &probe).reusable);
    assert_eq!(probe.calls().len(), 4096);

    let mut over = at_limit.clone();
    over.push(PathBuf::from("/p/4096.rs"));
    let probe = FakeProbe::new(&[], &[]);
    assert_eq!(
        guard_module_layout(&over, &probe),
        ModuleLayoutVerdict::refuse(ModuleLayoutReason::TooManyCandidates, None)
    );
    assert!(probe.calls().is_empty());

    // Duplicates do not count towards the bound.
    let mut duplicated = at_limit.clone();
    duplicated.extend(at_limit.iter().cloned());
    assert!(guard_module_layout(&duplicated, &FakeProbe::new(&[], &[])).reusable);
}

// ---------------------------------------------------------------- T-10

// vhco:test closure.guard_module_layout -- the real probe: only "not found" is Missing; a file, a directory and a dangling symlink are all Present; a path through a regular file (ENOTDIR) is Unknown
#[cfg(unix)]
#[test]
fn filesystem_probe_distinguishes_absence_from_uncertainty() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join("file.rs"), "").unwrap();
    std::fs::create_dir(root.join("dir")).unwrap();
    std::os::unix::fs::symlink(root.join("nowhere"), root.join("dangling")).unwrap();
    assert_eq!(
        FsPathProbe.presence(&root.join("absent.rs")),
        PathPresence::Missing
    );
    assert_eq!(
        FsPathProbe.presence(&root.join("file.rs")),
        PathPresence::Present
    );
    assert_eq!(
        FsPathProbe.presence(&root.join("dir")),
        PathPresence::Present
    );
    assert_eq!(
        FsPathProbe.presence(&root.join("dangling")),
        PathPresence::Present
    );
    assert_eq!(
        FsPathProbe.presence(&root.join("file.rs/mod.rs")),
        PathPresence::Unknown
    );
}

// vhco:test closure.guard_module_layout -- a directory the user cannot search makes its entries Unknown, never Missing (skipped when running as root, which ignores permissions)
#[cfg(unix)]
#[test]
fn unsearchable_directory_is_unknown() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let locked = dir.path().join("locked");
    std::fs::create_dir(&locked).unwrap();
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
    let probe = FsPathProbe.presence(&locked.join("foo.rs"));
    let readable = std::fs::read_dir(&locked).is_ok();
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
    if readable {
        eprintln!("running with permission override (root); skipping");
        return;
    }
    assert_eq!(probe, PathPresence::Unknown);
}

/// Paths compared by component: the use case joins with the platform separator, so on Windows
/// "/p/src\\bar.rs" is the same path as "/p/src/bar.rs".
fn as_paths<S: AsRef<str>>(items: impl IntoIterator<Item = S>) -> Vec<PathBuf> {
    items
        .into_iter()
        .map(|s| PathBuf::from(s.as_ref()))
        .collect()
}

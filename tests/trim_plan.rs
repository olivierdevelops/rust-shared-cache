//! PROP-2026-0016: the trim rules (pure) and the target-directory scanner on
//! synthetic target directories.
#![cfg_attr(not(unix), allow(unused_imports, dead_code))] // Unix-only tests below (symlinks, modes)

use rust_shared_cache::domain::{
    AgedEntry, ProfileSnapshot, TargetCandidate, TargetSnapshot, UnitRecord,
};
use rust_shared_cache::features::trim::{plan_trim, select_trim_targets, TargetDirScanner};
use rust_shared_cache::infra::FsTargetDirScanner;
use std::fs::{self, File, FileTimes};
use std::path::Path;
use std::time::{Duration, SystemTime};

const DAY: i64 = 86_400;
const NOW: i64 = 1_000 * DAY;

fn unit(package: &str, kind: &str, hash: &str, last_use: i64) -> UnitRecord {
    UnitRecord {
        package: package.to_string(),
        kinds: vec![kind.to_string()],
        hash: hash.to_string(),
        last_use,
        paths: vec![
            format!("/t/debug/.fingerprint/{package}-{hash}"),
            format!("/t/debug/deps/{package}-{hash}"),
        ],
        bytes: 100,
    }
}

fn snapshot(units: Vec<UnitRecord>) -> TargetSnapshot {
    TargetSnapshot {
        target_dir: "/t".to_string(),
        profiles: vec![ProfileSnapshot {
            dir: "/t/debug".to_string(),
            locked: false,
            units,
            incremental: Vec::new(),
        }],
        tmp: Vec::new(),
        tmp_locked: false,
    }
}

fn removed(plan: &rust_shared_cache::domain::TrimPlan) -> Vec<String> {
    plan.actions
        .iter()
        .map(|action| action.path.clone())
        .collect()
}

// vhco:test trim.plan_trim -- PROP-2026-0016 T-01: the newest unit of a group stays however old; an older one unused for more than N days goes with all its paths, its bytes counted once
#[test]
fn newest_stays_and_old_superseded_goes() {
    let plan = plan_trim(
        &snapshot(vec![
            unit("app", "test-bin-app", "aaaaaaaaaaaaaaaa", NOW - 30 * DAY),
            unit("app", "test-bin-app", "bbbbbbbbbbbbbbbb", NOW - 20 * DAY),
        ]),
        NOW,
        2 * DAY,
    );
    assert_eq!(
        removed(&plan),
        vec![
            "/t/debug/.fingerprint/app-aaaaaaaaaaaaaaaa",
            "/t/debug/deps/app-aaaaaaaaaaaaaaaa"
        ]
    );
    assert_eq!(plan.freed_bytes, 100);
}

// vhco:test trim.plan_trim -- PROP-2026-0016 T-01: a superseded unit used within N days stays, and exactly N days is not more than N
#[test]
fn recent_or_exactly_n_days_stays() {
    for age in [DAY, 2 * DAY] {
        let plan = plan_trim(
            &snapshot(vec![
                unit("app", "test-bin-app", "aaaaaaaaaaaaaaaa", NOW - age),
                unit("app", "test-bin-app", "bbbbbbbbbbbbbbbb", NOW),
            ]),
            NOW,
            2 * DAY,
        );
        assert!(plan.actions.is_empty(), "age {age}: {:?}", plan.actions);
    }
}

// vhco:test trim.plan_trim -- PROP-2026-0016 T-01: units of different kinds or packages never supersede each other
#[test]
fn groups_are_per_package_and_kind() {
    let plan = plan_trim(
        &snapshot(vec![
            unit("app", "lib-app", "aaaaaaaaaaaaaaaa", NOW - 30 * DAY),
            unit("app", "test-bin-app", "bbbbbbbbbbbbbbbb", NOW),
            unit("other", "lib-other", "cccccccccccccccc", NOW - 30 * DAY),
        ]),
        NOW,
        2 * DAY,
    );
    assert!(plan.actions.is_empty(), "{:?}", plan.actions);
}

// vhco:test trim.plan_trim -- PROP-2026-0016 T-01, T-03: a busy profile is skipped, and target/tmp with it
#[test]
fn busy_profile_and_tmp_are_skipped() {
    let mut snap = snapshot(Vec::new());
    snap.profiles[0].locked = true;
    snap.tmp_locked = true;
    snap.tmp = vec![AgedEntry {
        group: "x".into(),
        path: "/t/tmp/x".into(),
        newest: 0,
        bytes: 5,
    }];
    let plan = plan_trim(&snap, NOW, 2 * DAY);
    assert!(plan.actions.is_empty());
    assert_eq!(plan.skipped, vec!["/t/debug", "/t/tmp"]);
}

// vhco:test trim.plan_trim -- PROP-2026-0016 T-01: incremental dirs per crate keep the newest; tmp entries go by age alone
#[test]
fn incremental_and_tmp_rules() {
    let mut snap = snapshot(Vec::new());
    let aged = |group: &str, path: &str, newest: i64| AgedEntry {
        group: group.into(),
        path: path.into(),
        newest,
        bytes: 10,
    };
    snap.profiles[0].incremental = vec![
        aged("app", "/t/debug/incremental/app-1", NOW - 30 * DAY),
        aged("app", "/t/debug/incremental/app-2", NOW - 20 * DAY),
        aged("lone", "/t/debug/incremental/lone-1", NOW - 30 * DAY),
    ];
    snap.tmp = vec![
        aged("old", "/t/tmp/old", NOW - 3 * DAY),
        aged("new", "/t/tmp/new", NOW - DAY),
    ];
    let plan = plan_trim(&snap, NOW, 2 * DAY);
    assert_eq!(
        removed(&plan),
        vec!["/t/debug/incremental/app-1", "/t/tmp/old"]
    );
    assert_eq!(plan.freed_bytes, 20);
}

// vhco:test trim.select_trim_targets -- PROP-2026-0016 T-05, T-06: requested paths must all validate; without paths, recorded dirs that no longer validate are forgotten
#[test]
fn selection_rules() {
    let candidate = |path: &str, valid: bool| TargetCandidate {
        path: path.into(),
        valid,
    };
    let given = select_trim_targets(
        &[candidate("/b/target", true), candidate("/notes", false)],
        &[candidate("/a/target", true)],
    );
    assert_eq!(given.targets, vec!["/b/target"]);
    assert_eq!(given.invalid, vec!["/notes"]);
    assert!(given.forget.is_empty());

    let recorded = select_trim_targets(
        &[],
        &[
            candidate("/z/target", true),
            candidate("/a/target", true),
            candidate("/gone/target", false),
        ],
    );
    assert_eq!(recorded.targets, vec!["/a/target", "/z/target"]);
    assert_eq!(recorded.forget, vec!["/gone/target"]);
    assert!(recorded.invalid.is_empty());
}

fn age(path: &Path, days: u64) {
    let time = SystemTime::now() - Duration::from_secs(days * 86_400);
    let times = FileTimes::new().set_accessed(time).set_modified(time);
    File::open(path).unwrap().set_times(times).unwrap();
}

/// Ages a symlink itself, not what it points to.
#[cfg(unix)]
fn age_link(path: &Path, days: i64) {
    use std::os::unix::ffi::OsStrExt;
    let seconds = now_real() - days * DAY;
    let stamp = libc::timespec {
        tv_sec: seconds as libc::time_t,
        tv_nsec: 0,
    };
    let c_path = std::ffi::CString::new(path.as_os_str().as_bytes()).unwrap();
    let result = unsafe {
        libc::utimensat(
            libc::AT_FDCWD,
            c_path.as_ptr(),
            [stamp, stamp].as_ptr(),
            libc::AT_SYMLINK_NOFOLLOW,
        )
    };
    assert_eq!(result, 0);
}

fn write(path: &Path, bytes: usize) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, vec![7u8; bytes]).unwrap();
}

/// A synthetic target dir: two variants of `app`'s test unit (old `aaaa…`, new
/// `bbbb…`), an uplifted file, an old tmp entry holding a symlink to outside.
#[cfg(unix)]
fn fake_target(root: &Path, outside: &Path) -> std::path::PathBuf {
    let target = root.join("target");
    write(&target.join("CACHEDIR.TAG"), 0);
    fs::write(
        target.join("CACHEDIR.TAG"),
        "Signature: 8a477f597d28d172789f06886806bc55\n",
    )
    .unwrap();
    let debug = target.join("debug");
    for (hash, days) in [("aaaaaaaaaaaaaaaa", 10), ("bbbbbbbbbbbbbbbb", 0)] {
        let fingerprint = debug.join(format!(".fingerprint/app-{hash}"));
        write(&fingerprint.join("test-bin-app"), 16);
        write(&fingerprint.join("test-bin-app.json"), 16);
        write(&debug.join(format!("deps/app-{hash}")), 64 * 1024);
        write(&debug.join(format!("deps/app-{hash}.d")), 10);
        if days > 0 {
            for file in ["test-bin-app", "test-bin-app.json"] {
                age(&fingerprint.join(file), days);
            }
            age(&fingerprint, days);
        }
    }
    // The old unit's rlib is also linked from the "cache": it frees nothing.
    write(&outside.join("cached.rlib"), 64 * 1024);
    fs::hard_link(
        outside.join("cached.rlib"),
        debug.join("deps/libapp-aaaaaaaaaaaaaaaa.rlib"),
    )
    .unwrap();
    // A symlink named like the old unit, pointing outside: removed as a link only.
    std::os::unix::fs::symlink(outside, debug.join("deps/app-aaaaaaaaaaaaaaaa.dSYM")).unwrap();
    // Uplifted file without a hash: never touched.
    write(&debug.join("app"), 10);
    // Old scratch with a symlink to outside inside it.
    let scratch = target.join("tmp/old-run");
    fs::create_dir_all(&scratch).unwrap();
    std::os::unix::fs::symlink(outside, scratch.join("escape")).unwrap();
    age_link(&scratch.join("escape"), 10);
    age(&scratch, 10);
    target
}

// vhco:test trim.plan_trim -- PROP-2026-0016 T-08, T-13: on a real directory tree the old variant goes, bytes count single-link files only, and nothing outside the target dir or outside the patterns is touched
#[cfg(unix)]
#[test]
fn scanner_frees_honest_bytes_and_stays_inside() {
    let dir = tempfile::tempdir().unwrap();
    let outside = dir.path().join("outside");
    fs::create_dir_all(&outside).unwrap();
    write(&outside.join("keep.txt"), 10);
    let target = fake_target(dir.path(), &outside);
    let scanner = FsTargetDirScanner::new(&dir.path().join("cache"));
    let candidate = scanner.candidate(dir.path().to_str().unwrap());
    assert!(candidate.valid, "project dir resolves to its target/");
    let snap = scanner.snapshot(&candidate.path);
    let plan = plan_trim(&snap, now_real(), 2 * DAY);
    let failed = scanner.remove(&plan);
    scanner.release(&candidate.path);
    assert!(failed.is_empty(), "{failed:?}");

    let debug = target.join("debug");
    assert!(!debug.join(".fingerprint/app-aaaaaaaaaaaaaaaa").exists());
    assert!(!debug.join("deps/app-aaaaaaaaaaaaaaaa").exists());
    assert!(!debug.join("deps/libapp-aaaaaaaaaaaaaaaa.rlib").exists());
    assert!(fs::symlink_metadata(debug.join("deps/app-aaaaaaaaaaaaaaaa.dSYM")).is_err());
    assert!(debug.join("deps/app-bbbbbbbbbbbbbbbb").exists());
    assert!(debug.join(".fingerprint/app-bbbbbbbbbbbbbbbb").exists());
    assert!(debug.join("app").exists(), "uplifted file untouched");
    assert!(!target.join("tmp/old-run").exists());
    assert!(
        outside.join("keep.txt").exists(),
        "symlink target untouched"
    );
    assert!(outside.join("cached.rlib").exists(), "cache copy untouched");

    // 64 KiB executable + small files; the hard-linked rlib adds nothing.
    assert!(plan.freed_bytes >= 64 * 1024, "{}", plan.freed_bytes);
    assert!(plan.freed_bytes < 2 * 64 * 1024, "{}", plan.freed_bytes);
}

fn now_real() -> i64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
}

// vhco:test trim.select_trim_targets -- PROP-2026-0016 T-05, T-13: a plain directory, a symlink to a target dir and the cache itself are not target directories
#[cfg(unix)]
#[test]
fn candidates_validate() {
    let dir = tempfile::tempdir().unwrap();
    let outside = dir.path().join("outside");
    fs::create_dir_all(&outside).unwrap();
    let target = fake_target(dir.path(), &outside);
    let link = dir.path().join("link");
    std::os::unix::fs::symlink(&target, &link).unwrap();
    let scanner = FsTargetDirScanner::new(&target);
    assert!(!scanner.candidate(outside.to_str().unwrap()).valid);
    assert!(!scanner.candidate(link.to_str().unwrap()).valid);
    assert!(
        !scanner.candidate(target.to_str().unwrap()).valid,
        "a target dir inside the cache root is refused"
    );
}

// vhco:test trim.select_trim_targets -- PROP-2026-0018 T-03 (INC-2026-0008 D-1): a directory with only the standard CACHEDIR.TAG (as uv and virtualenv write into every venv) is not a Cargo target directory, and its old tmp/ is left alone
#[test]
fn venv_like_dir_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let venv = dir.path().join(".venv");
    fs::create_dir_all(venv.join("tmp/old")).unwrap();
    fs::write(
        venv.join("CACHEDIR.TAG"),
        "Signature: 8a477f597d28d172789f06886806bc55\n# This file is a cache directory tag created by uv.\n",
    )
    .unwrap();
    write(&venv.join("tmp/old/data"), 10);
    age(&venv.join("tmp/old"), 10);
    let scanner = FsTargetDirScanner::new(&dir.path().join("cache"));
    let candidate = scanner.candidate(venv.to_str().unwrap());
    assert!(!candidate.valid, "a venv validated as a target dir");
    assert!(venv.join("tmp/old/data").exists());
}

// vhco:test trim.plan_trim -- PROP-2026-0018 T-04 (INC-2026-0008 D-2): a target directory nested inside another is not read as part of the outer one, so its bytes are never counted twice
#[cfg(unix)]
#[test]
fn nested_target_counted_once() {
    let dir = tempfile::tempdir().unwrap();
    let outside = dir.path().join("outside");
    fs::create_dir_all(&outside).unwrap();
    let outer = fake_target(dir.path(), &outside);
    // A second project's target dir inside the first one (as pyfast/target/pyrock-tests/target).
    let inner_root = outer.join("tests-project");
    let inner_outside = dir.path().join("outside2");
    fs::create_dir_all(&inner_outside).unwrap();
    let inner = fake_target(&inner_root, &inner_outside);
    fs::write(inner.join(".rustc_info.json"), "{}").unwrap();
    let scanner = FsTargetDirScanner::new(&dir.path().join("cache"));
    let outer_snap = scanner.snapshot(outer.to_str().unwrap());
    scanner.release(outer.to_str().unwrap());
    let inner_text = inner.to_string_lossy().into_owned();
    let profiles: Vec<&str> = outer_snap.profiles.iter().map(|p| p.dir.as_str()).collect();
    assert!(
        profiles.iter().all(|p| !p.starts_with(&inner_text)),
        "outer snapshot reads the nested target: {profiles:?}"
    );
    let outer_plan = plan_trim(&outer_snap, now_real(), 2 * DAY);
    let inner_snap = scanner.snapshot(&inner_text);
    scanner.release(&inner_text);
    let inner_plan = plan_trim(&inner_snap, now_real(), 2 * DAY);
    assert!(outer_plan
        .actions
        .iter()
        .all(|a| !a.path.starts_with(&inner_text)));
    assert!(
        !inner_plan.actions.is_empty(),
        "the nested dir is trimmed on its own"
    );
}

// vhco:test trim.plan_trim -- PROP-2026-0018 T-08: a path trim cannot remove is reported with the operating system's reason, in the text line and in JSON
#[cfg(unix)]
#[test]
fn failure_reason_reported() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let outside = dir.path().join("outside");
    fs::create_dir_all(&outside).unwrap();
    let target = fake_target(dir.path(), &outside);
    let deps = target.join("debug/deps");
    fs::set_permissions(&deps, fs::Permissions::from_mode(0o555)).unwrap();
    let scanner = FsTargetDirScanner::new(&dir.path().join("cache"));
    let root = target.to_str().unwrap();
    let snap = scanner.snapshot(root);
    let plan = plan_trim(&snap, now_real(), 2 * DAY);
    let failures = scanner.remove(&plan);
    scanner.release(root);
    fs::set_permissions(&deps, fs::Permissions::from_mode(0o755)).unwrap();
    if unsafe { libc::geteuid() } == 0 {
        return; // root ignores the read-only directory
    }
    assert!(!failures.is_empty());
    assert!(
        failures.iter().all(|f| f.path.contains("/deps/")),
        "{failures:?}"
    );
    assert!(
        failures
            .iter()
            .all(|f| f.error.contains("Permission denied")),
        "{failures:?}"
    );
    let report = rust_shared_cache::io::cli::trim_target_report(&plan, failures);
    assert_eq!(report.failed.len(), report.failures.len());
    let text = rust_shared_cache::io::cli::render_trim(
        &rust_shared_cache::domain::TrimReport {
            dry_run: false,
            older_than_days: 2,
            freed_bytes: report.freed_bytes,
            targets: vec![report],
            forgotten: 0,
        },
        None,
    );
    assert!(text.contains(": failed to remove "), "{text}");
    assert!(text.contains(": Permission denied"), "{text}");
}

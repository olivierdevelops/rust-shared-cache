//! PROP-2026-0016 end to end: real Cargo builds through the wrapper, then
//! `cargo shared-cache trim`, `gc --auto` and `doctor`.

use std::collections::BTreeSet;
use std::fs::{self, File, FileTimes};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, SystemTime};

fn bin(name: &str) -> PathBuf {
    // Cargo's own path to the binary: test binaries moved in newer Cargo (Rust 1.100).
    match name {
        "cargo-shared-cache" => PathBuf::from(env!("CARGO_BIN_EXE_cargo-shared-cache")),
        "rust-cache-rustc" => PathBuf::from(env!("CARGO_BIN_EXE_rust-cache-rustc")),
        other => panic!("unknown binary {other}"),
    }
}

/// A crate with a feature, a unit test and a real dependency.
fn project(root: &Path) {
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(
        root.join("Cargo.toml"),
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[features]\nextra = []\n\n[dependencies]\nanyhow = \"1\"\n",
    )
    .unwrap();
    fs::write(
        root.join("src/lib.rs"),
        "pub fn f() -> anyhow::Result<u8> { Ok(if cfg!(feature = \"extra\") { 2 } else { 1 }) }\n#[test]\nfn t() { assert!(f().unwrap() > 0); }\n",
    )
    .unwrap();
}

fn cargo(dir: &Path, cache: &Path, args: &[&str], env: &[(&str, &str)]) -> Output {
    let mut command = Command::new("cargo");
    // Plain text: CI sets CARGO_TERM_COLOR=always, and the assertions match words.
    command.env("CARGO_TERM_COLOR", "never");
    command
        .args(args)
        .current_dir(dir)
        .env("RUSTC_WRAPPER", bin("rust-cache-rustc"))
        .env("RUST_CACHE_NO_AUTO_GC", "1")
        .env("XDG_CACHE_HOME", cache);
    for (key, value) in env {
        command.env(key, value);
    }
    let output = command.output().expect("cargo");
    assert!(
        output.status.success(),
        "cargo {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    output
}

fn cli(cache: &Path, args: &[&str], env: &[(&str, &str)]) -> Output {
    let mut command = Command::new(bin("cargo-shared-cache"));
    command
        .args(args)
        .env("XDG_CACHE_HOME", cache)
        .env_remove("RUST_CACHE_TRIM_AFTER_DAYS")
        .env_remove("RUST_CACHE_NO_AUTO_TRIM")
        .env_remove("RUST_CACHE_NO_AUTO_GC");
    for (key, value) in env {
        command.env(key, value);
    }
    command.output().expect("cargo-shared-cache")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).to_string()
}

fn fingerprints(target: &Path) -> BTreeSet<String> {
    fs::read_dir(target.join("debug/.fingerprint"))
        .unwrap()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect()
}

fn age_tree(path: &Path, days: u64) {
    if path.is_dir() {
        for entry in fs::read_dir(path).unwrap().flatten() {
            age_tree(&entry.path(), days);
        }
    }
    let time = SystemTime::now() - Duration::from_secs(days * 86_400);
    let times = FileTimes::new().set_accessed(time).set_modified(time);
    File::open(path).unwrap().set_times(times).unwrap();
}

/// Builds the tests without and then with `extra`; returns the fingerprint
/// directories only the first configuration has, aged 3 days.
fn two_configurations(app: &Path, cache: &Path) -> Vec<String> {
    let target = app.join("target");
    cargo(app, cache, &["test", "--no-run"], &[]);
    let first = fingerprints(&target);
    cargo(
        app,
        cache,
        &["test", "--no-run", "--features", "extra"],
        &[],
    );
    let second = fingerprints(&target);
    // Cargo keeps the first configuration's units; the project's own units are
    // new for the second one, the dependency's are shared by both.
    let only_first: Vec<String> = first
        .iter()
        .filter(|name| name.starts_with("app-"))
        .cloned()
        .collect();
    assert!(
        !only_first.is_empty() && only_first.len() < first.len(),
        "{only_first:?}"
    );
    assert!(
        second.len() > first.len(),
        "the second configuration added units"
    );
    for name in &only_first {
        age_tree(&target.join("debug/.fingerprint").join(name), 3);
    }
    only_first
}

fn hash_of(name: &str) -> &str {
    name.rsplit_once('-').unwrap().1
}

fn deps_with(target: &Path, hash: &str) -> usize {
    fs::read_dir(target.join("debug/deps"))
        .unwrap()
        .flatten()
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .contains(&format!("-{hash}"))
        })
        .count()
}

// vhco:test trim.plan_trim -- PROP-2026-0016 T-02, T-04, T-09: a superseded configuration unused for 3 days is removed (dry run first changes nothing), the current one then builds with nothing compiled, and the old one rebuilds correctly with 0 divergences
#[test]
fn superseded_unit_is_removed() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let app = dir.path().join("app");
    project(&app);
    let target = app.join("target");
    let old = two_configurations(&app, &cache);

    let dry = cli(&cache, &["trim", "--dry-run", app.to_str().unwrap()], &[]);
    assert!(dry.status.success(), "{}", text(&dry.stderr));
    let dry_out = text(&dry.stdout);
    assert!(dry_out.contains("would remove"), "{dry_out}");
    for name in &old {
        assert!(target.join("debug/.fingerprint").join(name).exists());
    }

    let real = cli(&cache, &["trim", app.to_str().unwrap()], &[]);
    assert!(real.status.success(), "{}", text(&real.stderr));
    let real_out = text(&real.stdout);
    assert_eq!(
        dry_out
            .replace("would remove", "removed")
            .replace("would free", "freed"),
        real_out,
        "the dry run printed the same plan"
    );
    for name in &old {
        assert!(
            !target.join("debug/.fingerprint").join(name).exists(),
            "{name}"
        );
        assert_eq!(deps_with(&target, hash_of(name)), 0, "{name}");
    }

    // Cargo's fingerprint log says why, should the current configuration recompile.
    let current = cargo(
        &app,
        &cache,
        &["test", "--no-run", "--features", "extra"],
        &[("CARGO_LOG", "cargo::core::compiler::fingerprint=info")],
    );
    assert!(
        !text(&current.stderr).contains("Compiling"),
        "current configuration recompiled: {}",
        text(&current.stderr)
    );
    let back = cargo(
        &app,
        &cache,
        &["test", "--no-run"],
        &[("RUST_CACHE_VERIFY", "1"), ("RUST_CACHE_VERBOSE", "1")],
    );
    let back_err = text(&back.stderr);
    assert!(back_err.contains("Compiling app"), "{back_err}");
    assert!(
        !back_err.contains("Compiling anyhow"),
        "dependency came back: {back_err}"
    );
    assert!(!back_err.to_lowercase().contains("diverge"), "{back_err}");
}

// vhco:test trim.plan_trim -- PROP-2026-0016 T-03: a profile whose build lock is held is skipped, with target/tmp, and nothing is removed
#[test]
fn busy_profile_is_skipped() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let app = dir.path().join("app");
    project(&app);
    let old = two_configurations(&app, &cache);
    // Cargo's own lock, as a running build holds it (std uses flock / LockFileEx like Cargo).
    let lock = File::open(app.join("target/debug/.cargo-lock")).unwrap();
    lock.lock().unwrap();

    let out = cli(&cache, &["trim", app.to_str().unwrap()], &[]);
    assert_eq!(out.status.code(), Some(0));
    let stdout = text(&out.stdout);
    assert!(
        stdout.contains(": skipped debug (build running)"),
        "{stdout}"
    );
    assert!(stdout.contains(": skipped tmp (build running)"), "{stdout}");
    assert!(stdout.contains("(1 profiles skipped;"), "{stdout}");
    for name in &old {
        assert!(app.join("target/debug/.fingerprint").join(name).exists());
    }
}

// vhco:test trim.select_trim_targets -- PROP-2026-0016 T-05: a path that is not a target dir, or --older-than-days 1, exits 2 and removes nothing; an invalid RUST_CACHE_TRIM_AFTER_DAYS warns and uses 2
#[test]
fn invalid_input() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let notes = dir.path().join("notes");
    fs::create_dir_all(&notes).unwrap();

    let out = cli(&cache, &["trim", notes.to_str().unwrap()], &[]);
    assert_eq!(out.status.code(), Some(2));
    assert!(text(&out.stderr).contains("is not a Cargo target directory"));

    let out = cli(&cache, &["trim", "--older-than-days", "1"], &[]);
    assert_eq!(out.status.code(), Some(2));
    assert!(text(&out.stderr).contains("between 2 and 3650"));

    let out = cli(&cache, &["trim"], &[("RUST_CACHE_TRIM_AFTER_DAYS", "soon")]);
    assert_eq!(out.status.code(), Some(0));
    assert!(text(&out.stderr).contains("ignoring invalid RUST_CACHE_TRIM_AFTER_DAYS"));
    assert!(text(&out.stdout).contains("trim: no target directories recorded yet"));
}

// vhco:test trim.select_trim_targets -- PROP-2026-0016 T-06: the wrapper records the target dir once; trim forgets it after the directory is deleted
#[test]
fn target_dirs_are_recorded() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let app = dir.path().join("app");
    project(&app);
    cargo(&app, &cache, &["build"], &[]);
    let records = cache.join("rust-cache/targets");
    let files: Vec<_> = fs::read_dir(&records).unwrap().flatten().collect();
    assert_eq!(files.len(), 1);
    let recorded = fs::read_to_string(files[0].path()).unwrap();
    assert_eq!(
        recorded.trim_end(),
        fs::canonicalize(app.join("target"))
            .unwrap()
            .to_str()
            .unwrap()
    );

    let json = cli(&cache, &["trim", "--dry-run", "--json"], &[]);
    let report: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(report["targets"].as_array().unwrap().len(), 1);
    assert_eq!(report["dry_run"], true);
    assert_eq!(report["older_than_days"], 2);

    fs::remove_dir_all(app.join("target")).unwrap();
    let out = cli(&cache, &["trim"], &[]);
    assert!(text(&out.stdout).contains("no target directories recorded yet"));
    assert_eq!(
        fs::read_dir(&records).unwrap().count(),
        0,
        "record forgotten"
    );
}

// vhco:test trim.plan_trim -- PROP-2026-0016 T-07: gc --auto trims recorded target dirs and logs it; RUST_CACHE_NO_AUTO_TRIM stops that; doctor shows the auto trim line
#[test]
fn auto_gc_trims() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let app = dir.path().join("app");
    project(&app);
    let old = two_configurations(&app, &cache);
    let log = cache.join("rust-cache/gc/last-run.log");

    cli(
        &cache,
        &["gc", "--auto"],
        &[("RUST_CACHE_NO_AUTO_TRIM", "1")],
    );
    let text_off = fs::read_to_string(&log).unwrap();
    assert!(!text_off.contains("trim:"), "{text_off}");
    assert!(app.join("target/debug/.fingerprint").join(&old[0]).exists());

    let doctor = text(&cli(&cache, &["doctor"], &[]).stdout);
    assert!(
        doctor.contains("auto trim           on, units unused for 2 days, 1 target dirs recorded"),
        "{doctor}"
    );
    let doctor_off = text(&cli(&cache, &["doctor"], &[("RUST_CACHE_NO_AUTO_TRIM", "1")]).stdout);
    assert!(doctor_off.contains("auto trim           off (RUST_CACHE_NO_AUTO_TRIM)"));

    cli(&cache, &["gc", "--auto"], &[]);
    let text_on = fs::read_to_string(&log).unwrap();
    assert!(text_on.contains("trim: freed"), "{text_on}");
    assert!(text_on.contains("superseded units"), "{text_on}");
    for name in &old {
        assert!(!app.join("target/debug/.fingerprint").join(name).exists());
    }
}

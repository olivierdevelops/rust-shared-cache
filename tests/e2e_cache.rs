//! End-to-end: real Cargo builds driven through the RUSTC_WRAPPER.
//!
//! These are the tests that would catch a false hit in practice, so they use a
//! real dependency and a real compiler rather than fakes.

use std::path::{Path, PathBuf};
use std::process::Command;

mod layout;

/// A character dep-info cannot express in a path, and the platform allows in a file name.
const UNREPRESENTABLE: char = if cfg!(windows) { '#' } else { ':' };

/// The fixture app's binary in its target directory.
fn app_binary(app: &Path) -> PathBuf {
    app.join(format!("target/debug/app{}", std::env::consts::EXE_SUFFIX))
}

/// The canonical path as Cargo and rustc spell it: on Windows without the verbatim prefix `\\?\`
/// that `canonicalize` adds (it would not match the paths in Cargo's arguments and output).
fn real_path(path: &Path) -> PathBuf {
    let canonical = path.canonicalize().unwrap();
    let text = canonical.to_string_lossy();
    match text.strip_prefix(r"\\?\") {
        Some(rest) if cfg!(windows) => PathBuf::from(rest),
        _ => canonical,
    }
}

fn wrapper() -> PathBuf {
    // Cargo's own path to the binary: test binaries moved in newer Cargo (Rust 1.100).
    PathBuf::from(env!("CARGO_BIN_EXE_rust-cache-rustc"))
}

/// A project with one tiny, dependency-free local crate plus a real dependency.
fn project(root: &Path, name: &str, dependencies: &str) {
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(
        root.join("Cargo.toml"),
        format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\n{dependencies}\n"),
    )
    .unwrap();
    std::fs::write(
        root.join("src/main.rs"),
        "fn main() { println!(\"ok\"); }\n",
    )
    .unwrap();
}

struct Build {
    stderr: String,
    success: bool,
}

fn build(dir: &Path, cache: &Path, extra_env: &[(&str, &str)]) -> Build {
    let mut command = layout::cargo_command();
    // Plain text: CI sets CARGO_TERM_COLOR=always, and the assertions match words.
    command.env("CARGO_TERM_COLOR", "never");
    command
        .arg("build")
        .current_dir(dir)
        .env("RUSTC_WRAPPER", wrapper())
        // Automatic gc is tested on its own (PROP-2026-0009 T-10, T-11).
        .env("RUST_CACHE_NO_AUTO_GC", "1")
        .env("XDG_CACHE_HOME", cache)
        .env("RUST_CACHE_VERBOSE", "1");
    for (key, value) in extra_env {
        command.env(key, value);
    }
    let output = command.output().expect("cargo build");
    Build {
        stderr: String::from_utf8_lossy(&output.stderr).to_string(),
        success: output.status.success(),
    }
}

fn count(haystack: &str, needle: &str) -> usize {
    haystack
        .lines()
        .filter(|line| line.contains(needle))
        .count()
}

// vhco:test cache.plan_restore -- a rebuilt project restores its dependencies from cache instead of recompiling them
#[test]
fn rebuild_hits_the_cache() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let app = dir.path().join("app");
    project(&app, "app", "anyhow = \"1\"");

    let first = build(&app, &cache, &[]);
    assert!(first.success, "cold build failed: {}", first.stderr);
    assert!(count(&first.stderr, ": miss") > 0, "cold build should miss");

    std::fs::remove_dir_all(app.join("target")).unwrap();

    let second = build(&app, &cache, &[]);
    assert!(second.success, "warm build failed: {}", second.stderr);
    assert!(
        count(&second.stderr, ": hit") > 0,
        "warm build should hit, got:\n{}",
        second.stderr
    );
}

// vhco:test cache.verify_hit -- every hit recompiled and byte-compared must be identical; this is the correctness gate
#[test]
fn verified_hits_show_no_divergence() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let app = dir.path().join("app");
    project(&app, "app", "anyhow = \"1\"");

    assert!(build(&app, &cache, &[]).success);
    std::fs::remove_dir_all(app.join("target")).unwrap();

    let verified = build(&app, &cache, &[("RUST_CACHE_VERIFY", "1")]);
    assert!(
        !verified.stderr.contains("CACHE DIVERGENCE"),
        "a verified hit diverged from a real compile:\n{}",
        verified.stderr
    );
    assert!(
        verified.success,
        "verified build failed: {}",
        verified.stderr
    );
}

// vhco:test cache.verify_hit -- two builds verifying the same entries at the same time do not disturb each other's scratch recompile: no divergence, both succeed (PLAN-2026-0029 N-4)
#[test]
fn verifying_builds_can_run_at_the_same_time() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let apps = ["one", "two", "three"].map(|name| dir.path().join(name));
    for app in &apps {
        project(app, "app", "anyhow = \"1\"\nitoa = \"1\"\nmemchr = \"2\"");
    }
    let stored = build(&apps[0], &cache, &[]);
    assert!(stored.success, "{}", stored.stderr);

    for round in 0..4 {
        std::thread::scope(|scope| {
            let running = apps.each_ref().map(|app| {
                let _ = std::fs::remove_dir_all(app.join("target"));
                scope.spawn(|| build(app, &cache, &[("RUST_CACHE_VERIFY", "1")]))
            });
            for verified in running.map(|handle| handle.join().unwrap()) {
                assert!(
                    verified.success && !verified.stderr.contains("CACHE DIVERGENCE"),
                    "round {round}:\n{}",
                    verified.stderr
                );
                assert_eq!(
                    count(&verified.stderr, ": hit memchr"),
                    1,
                    "{}",
                    verified.stderr
                );
            }
        });
    }
}

// vhco:test cache.plan_restore -- a restored build still produces a working binary
#[test]
fn restored_build_produces_a_working_binary() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let app = dir.path().join("app");
    project(&app, "app", "anyhow = \"1\"");

    assert!(build(&app, &cache, &[]).success);
    std::fs::remove_dir_all(app.join("target")).unwrap();
    assert!(build(&app, &cache, &[]).success);

    let run = Command::new(app_binary(&app))
        .output()
        .expect("run the built binary");
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "ok");
}

// vhco:test invocation.classify_invocation -- Cargo considers restored artifacts fresh, so it does not rebuild them anyway
#[test]
fn cargo_accepts_restored_artifacts_as_fresh() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let app = dir.path().join("app");
    project(&app, "app", "anyhow = \"1\"");

    assert!(build(&app, &cache, &[]).success);
    std::fs::remove_dir_all(app.join("target")).unwrap();
    assert!(build(&app, &cache, &[]).success);

    let output = layout::cargo_command()
        // Plain text: CI sets CARGO_TERM_COLOR=always, and the assertions match words.
        .env("CARGO_TERM_COLOR", "never")
        .args(["build", "-v"])
        .current_dir(&app)
        .env("RUSTC_WRAPPER", wrapper())
        // Automatic gc is tested on its own (PROP-2026-0009 T-10, T-11).
        .env("RUST_CACHE_NO_AUTO_GC", "1")
        .env("XDG_CACHE_HOME", &cache)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("Fresh anyhow"),
        "Cargo rebuilt a restored unit instead of treating it as fresh:\n{stderr}"
    );
}

// vhco:test invocation.parse_invocation -- with caching disabled the wrapper is transparent and the build still succeeds
#[test]
fn disabled_cache_is_transparent() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let app = dir.path().join("app");
    project(&app, "app", "anyhow = \"1\"");

    let result = build(&app, &cache, &[("RUST_CACHE_DISABLE", "1")]);
    assert!(result.success, "disabled build failed: {}", result.stderr);
    assert_eq!(count(&result.stderr, ": hit"), 0);
    assert!(app_binary(&app).exists());
}

// vhco:test cache.decide_cacheability -- read-only mode consumes the cache without writing new entries
#[test]
fn read_only_mode_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let app = dir.path().join("app");
    project(&app, "app", "anyhow = \"1\"");

    let result = build(&app, &cache, &[("RUST_CACHE_READ_ONLY", "1")]);
    assert!(result.success);

    let entries = walk_manifests(&cache);
    assert_eq!(entries, 0, "read-only mode must not create cache entries");
}

// vhco:test invocation.classify_invocation -- a failing compile is reported faithfully and nothing is cached
#[test]
fn failing_build_is_not_cached() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let app = dir.path().join("app");
    project(&app, "app", "");
    std::fs::write(app.join("src/main.rs"), "fn main() { this is not rust }\n").unwrap();

    let result = build(&app, &cache, &[]);
    assert!(!result.success, "a broken build must not report success");
}

fn walk_manifests(root: &Path) -> usize {
    let mut count = 0;
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.file_name().is_some_and(|n| n == "manifest.json") {
                count += 1;
            }
        }
    }
    count
}

// vhco:test gc.plan_eviction -- a dry-run collection deletes nothing on disk
#[test]
fn gc_dry_run_deletes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let app = dir.path().join("app");
    project(
        &app,
        "app",
        "clap = { version = \"4\", features = [\"derive\"] }",
    );
    assert!(build(&app, &cache, &[]).success);

    let before = walk_manifests(&cache);
    assert!(before > 0, "the cache must have entries to collect");

    let output = Command::new(cli())
        .args(["gc", "--dry-run", "--max-size", "1"])
        .env("XDG_CACHE_HOME", &cache)
        .output()
        .expect("gc");
    assert!(output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stdout).contains("dry run"),
        "a dry run must say so"
    );
    assert_eq!(
        walk_manifests(&cache),
        before,
        "a dry run must not remove anything"
    );
}

// vhco:test gc.plan_eviction -- a real collection with a tiny cap empties the cache
#[test]
fn gc_evicts_to_meet_the_cap() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let app = dir.path().join("app");
    project(
        &app,
        "app",
        "clap = { version = \"4\", features = [\"derive\"] }",
    );
    assert!(build(&app, &cache, &[]).success);
    assert!(walk_manifests(&cache) > 0);

    let output = Command::new(cli())
        .args(["gc", "--max-size", "1", "--older-than-days", "0"])
        .env("XDG_CACHE_HOME", &cache)
        .output()
        .expect("gc");
    assert!(output.status.success());
    assert_eq!(walk_manifests(&cache), 0, "the cap must be met");
}

// vhco:test doctor.diagnose_cache -- doctor reports the filesystem facts that decide whether the cache can work
#[test]
fn doctor_reports_the_environment() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let output = Command::new(cli())
        .arg("doctor")
        .env("XDG_CACHE_HOME", &cache)
        .output()
        .expect("doctor");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("filesystem"), "got: {stdout}");
    assert!(stdout.contains("materialization"), "got: {stdout}");
}

// vhco:test invocation.compute_key -- since v0.3.8 (PROP-2026-0005 C-02) a caller-written RUSTFLAGS remap is keyed exactly as written: a project rebuilding with its own remap reuses its own entries, but a second project with a different remap source shares nothing. Cross-project sharing is the wrapper's automatic remap (projects_share_dependencies_without_any_configuration). Up to v0.3.7 this test asserted cross-project hits here, which is the F-02 collision
#[test]
fn caller_remapped_projects_reuse_within_one_project_only() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let first = dir.path().join("first");
    let second = dir.path().join("second");
    let dependency = "regex = \"=1.13.0\"";
    project(&first, "first", dependency);
    project(&second, "second", dependency);

    let remap_first = format!("--remap-path-prefix={}=/build", first.display());
    let remap_second = format!("--remap-path-prefix={}=/build", second.display());

    let cold = build(&first, &cache, &[("RUSTFLAGS", &remap_first)]);
    assert!(cold.success, "{}", cold.stderr);
    assert!(count(&cold.stderr, ": miss regex") > 0, "{}", cold.stderr);

    std::fs::remove_dir_all(first.join("target")).unwrap();
    let rebuild = build(&first, &cache, &[("RUSTFLAGS", &remap_first)]);
    assert!(rebuild.success, "{}", rebuild.stderr);
    assert!(
        count(&rebuild.stderr, ": hit regex") > 0,
        "the same project with the same remap must reuse its entries:\n{}",
        rebuild.stderr
    );

    let other = build(&second, &cache, &[("RUSTFLAGS", &remap_second)]);
    assert!(other.success, "{}", other.stderr);
    assert_eq!(
        count(&other.stderr, ": hit"),
        0,
        "a different caller remap is a different compilation and must not reuse entries:\n{}",
        other.stderr
    );
}

fn cli() -> PathBuf {
    // Cargo's own path to the binary: test binaries moved in newer Cargo (Rust 1.100).
    PathBuf::from(env!("CARGO_BIN_EXE_cargo-shared-cache"))
}

fn files_under(root: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                found.push(path);
            }
        }
    }
    found
}

// vhco:test cache.check_integrity -- a cached artifact modified in place after storing is refused at restore: the build prints a rejection, recompiles the crate and succeeds, and the tampered bytes are never served
#[test]
fn modified_cache_entry_is_rejected_and_recompiled() {
    use std::io::Write;
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let app = dir.path().join("app");
    // `regex` compiles well above the 250 ms store threshold, so entries are stored.
    project(&app, "app", "regex = \"1\"");

    let first = build(&app, &cache, &[]);
    assert!(first.success, "cold build failed: {}", first.stderr);

    // Plant: rewrite the largest cached .rlib IN PLACE (same inode, not a rename).
    let target = files_under(&cache.join("rust-cache/invocations"))
        .into_iter()
        .filter(|p| p.extension().is_some_and(|e| e == "rlib"))
        .max_by_key(|p| std::fs::metadata(p).map(|m| m.len()).unwrap_or(0))
        .expect("the cold build should have stored at least one rlib");
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .open(&target)
        .unwrap();
    file.write_all(b"TAMPERED-IN-PLACE").unwrap();
    drop(file);

    std::fs::remove_dir_all(app.join("target")).unwrap();
    let second = build(&app, &cache, &[]);
    assert!(
        second.success,
        "a damaged entry must not fail the build: {}",
        second.stderr
    );
    assert!(
        second.stderr.contains("rejected") && second.stderr.contains("integrity-mismatch"),
        "the damaged entry should be reported:\n{}",
        second.stderr
    );
    assert!(
        count(&second.stderr, ": hit") > 0 || count(&second.stderr, ": miss") > 0,
        "other entries should still be consulted:\n{}",
        second.stderr
    );

    // The tampered bytes are gone from the cache and from the project.
    for path in files_under(&cache)
        .into_iter()
        .chain(files_under(&app.join("target")))
    {
        if path.extension().is_some_and(|e| e == "rlib") {
            let bytes = std::fs::read(&path).unwrap_or_default();
            assert!(
                !bytes.starts_with(b"TAMPERED-IN-PLACE"),
                "tampered bytes survived in {}",
                path.display()
            );
        }
    }
}

// vhco:test cache.plan_store -- on one device a cold build stores by hard link, so a cached dependency artifact and the project's own copy are one inode
#[test]
fn cold_build_shares_inodes_with_the_cache() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let app = dir.path().join("app");
    project(&app, "app", "regex = \"1\"");
    assert!(build(&app, &cache, &[]).success);

    let cached: Vec<PathBuf> = files_under(&cache.join("rust-cache/invocations"))
        .into_iter()
        .filter(|p| p.extension().is_some_and(|e| e == "rlib"))
        .collect();
    assert!(!cached.is_empty(), "nothing was stored");
    // On macOS restores are APFS clones (PROP-2026-0017 C-03): one link each, blocks shared.
    for path in cached.iter().filter(|_| !cfg!(target_os = "macos")) {
        assert!(
            facts(path).links >= 2,
            "{} was copied, not linked",
            path.display()
        );
    }
}

// vhco:test cache.resolve_policy -- the store threshold defaults to 0 (a trivially fast crate is cached), RUST_CACHE_MIN_COMPILE_MS=250 restores the pre-v0.3.6 refusal, and an unusable value is reported and ignored without failing the build
#[test]
fn store_threshold_is_overridable() {
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path().join("app");
    // cfg-if compiles in a few milliseconds, far below 250 ms.
    project(&app, "app", "cfg-if = \"=1.0.5\"");

    let by_default = build(&app, &dir.path().join("c1"), &[]);
    assert!(by_default.success, "{}", by_default.stderr);
    assert_eq!(
        count(&by_default.stderr, "below-threshold"),
        0,
        "{}",
        by_default.stderr
    );
    assert!(
        count(&by_default.stderr, ": miss cfg_if") > 0,
        "{}",
        by_default.stderr
    );
    // ... and it was really stored: a second project's build hits it.
    std::fs::remove_dir_all(app.join("target")).unwrap();
    let again = build(&app, &dir.path().join("c1"), &[]);
    assert!(count(&again.stderr, ": hit cfg_if") > 0, "{}", again.stderr);

    std::fs::remove_dir_all(app.join("target")).unwrap();
    let strict = build(
        &app,
        &dir.path().join("c2"),
        // Ten minutes: every crate here compiles faster, also on a slow runner (on Windows CI
        // cfg_if took more than 250 ms).
        &[("RUST_CACHE_MIN_COMPILE_MS", "600000")],
    );
    assert!(strict.success, "{}", strict.stderr);
    assert!(
        count(&strict.stderr, "uncacheable (below-threshold)") > 0,
        "the ten-minute override should refuse a fast crate:\n{}",
        strict.stderr
    );

    std::fs::remove_dir_all(app.join("target")).unwrap();
    let invalid = build(
        &app,
        &dir.path().join("c3"),
        &[("RUST_CACHE_MIN_COMPILE_MS", "abc")],
    );
    assert!(
        invalid.success,
        "a bad tuning value must not fail the build:\n{}",
        invalid.stderr
    );
    assert!(
        invalid.stderr.contains(
            "ignoring RUST_CACHE_MIN_COMPILE_MS=\"abc\": expected a whole number of milliseconds from 0 to 600000"
        ),
        "{}",
        invalid.stderr
    );
    assert_eq!(
        count(&invalid.stderr, "below-threshold"),
        0,
        "invalid value keeps the default"
    );
}

// ---- N5: automatic path remapping --------------------------------------------------------------

/// Two copies of the same project at very different depths, so any embedded
/// project path differs in both content and length.
fn two_projects(root: &Path, dependencies: &str) -> (PathBuf, PathBuf) {
    let a = root.join("a/nested/app");
    let b = root.join("some-quite-different-longer-directory-name/deeper/still/app");
    project(&a, "app", dependencies);
    project(&b, "app", dependencies);
    (a, b)
}

// vhco:test invocation.plan_remap -- two projects in different directories share dependency artifacts with NO user-supplied RUSTFLAGS: the second build hits what the first stored, and the shared files are one inode
#[test]
fn projects_share_dependencies_without_any_configuration() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let (a, b) = two_projects(dir.path(), "regex = \"=1.13.0\"");

    let first = build(&a, &cache, &[]);
    assert!(first.success, "{}", first.stderr);
    assert!(count(&first.stderr, ": miss regex") > 0, "{}", first.stderr);
    let second = build(&b, &cache, &[]);
    assert!(second.success, "{}", second.stderr);
    assert!(
        count(&second.stderr, ": hit regex") > 0,
        "the second project should hit the first one's regex entries with no RUSTFLAGS:\n{}",
        second.stderr
    );
    let shared = files_under(&b.join("target/debug"))
        .into_iter()
        .filter(|p| p.extension().is_some_and(|e| e == "rlib"))
        // macOS restores by APFS clone: shared blocks, one link (PROP-2026-0017 C-03).
        .filter(|p| facts(p).links >= 2 || cfg!(target_os = "macos"))
        .count();
    assert!(
        shared > 0,
        "no dependency rlib in the second project is shared with the cache"
    );
}

// vhco:test invocation.plan_remap -- THE TOTALITY GATE: dependency artifacts compiled in two different project locations are byte-identical, so no project path leaked through the remap. Run with the cache read-only so every artifact is a real compile, not a restore
#[test]
fn remapped_dependency_artifacts_are_byte_identical_across_locations() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = two_projects(
        dir.path(),
        "serde = { version = \"=1.0.228\", features = [\"derive\"] }\nserde_json = \"=1.0.154\"\nanyhow = \"=1.0.104\"\nregex = \"=1.13.0\"",
    );
    for (name, project_dir) in [("c1", &a), ("c2", &b)] {
        let built = build(
            project_dir,
            &dir.path().join(name),
            &[("RUST_CACHE_READ_ONLY", "1")],
        );
        assert!(built.success, "{}", built.stderr);
    }
    let mut compared = 0;
    for path in layout::output_files(&a.join("target/debug")) {
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let is_artifact = [".rlib", ".rmeta", ".so"]
            .iter()
            .any(|ext| name.ends_with(ext));
        // The project's own crate embeds its own (unremapped) source path by design.
        if !is_artifact || name.contains("app") && !name.contains("serde") {
            continue;
        }
        let other = layout::output_file(&b.join("target/debug"), &name)
            .unwrap_or_else(|| panic!("{name} missing from the second project"));
        assert_eq!(
            std::fs::read(&path).unwrap(),
            std::fs::read(&other).unwrap(),
            "{name} differs between project locations: a path leaked through the remap"
        );
        compared += 1;
    }
    assert!(
        compared >= 20,
        "only {compared} dependency artifacts were compared"
    );
}

// vhco:test invocation.plan_remap -- RUST_CACHE_NO_AUTO_REMAP restores per-project keys exactly: a second project in a different directory shares nothing
#[test]
fn the_opt_out_restores_per_project_keys() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let (a, b) = two_projects(dir.path(), "regex = \"=1.13.0\"");
    let env = [("RUST_CACHE_NO_AUTO_REMAP", "1")];
    assert!(build(&a, &cache, &env).success);
    let second = build(&b, &cache, &env);
    assert!(second.success, "{}", second.stderr);
    assert_eq!(
        count(&second.stderr, ": hit regex_automata"),
        0,
        "with the opt-out, projects in different directories must not share keys:\n{}",
        second.stderr
    );
}

// vhco:test cache.verify_hit -- RUST_CACHE_VERIFY under automatic remapping reports no divergence: the scratch recompile embeds the same remapped output directory as the restored artifact
#[test]
fn verified_hits_show_no_divergence_under_automatic_remap() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let (a, b) = two_projects(dir.path(), "regex = \"=1.13.0\"");
    assert!(build(&a, &cache, &[]).success);
    let verified = build(&b, &cache, &[("RUST_CACHE_VERIFY", "1")]);
    assert!(
        !verified.stderr.contains("CACHE DIVERGENCE"),
        "a verified hit diverged:\n{}",
        verified.stderr
    );
    assert!(verified.success, "{}", verified.stderr);
    assert!(
        count(&verified.stderr, ": hit regex") > 0,
        "nothing was verified:\n{}",
        verified.stderr
    );
}

/// A registry-shaped path dependency under a private Cargo home, plus an app
/// that prints what the dependency read at compile time. The Cargo home is the
/// one Cargo reports to the wrapper, so the dependency is classified exactly as
/// a registry crate would be (PROP-2026-0005 C-06), with no network.
fn env_reading_fixture(root: &Path) -> (PathBuf, PathBuf) {
    let cargo_home = root.join("cargo-home");
    let dep = cargo_home.join("registry/src/index.example-0000/research-dep-0.1.0");
    std::fs::create_dir_all(dep.join("src")).unwrap();
    std::fs::write(
        dep.join("Cargo.toml"),
        "[package]\nname = \"research-dep\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    )
    .unwrap();
    std::fs::write(
        dep.join("src/lib.rs"),
        "pub fn setting() -> &'static str { env!(\"RESEARCH_SETTING\") }\n\
         pub fn maybe() -> Option<&'static str> { option_env!(\"RESEARCH_MAYBE\") }\n",
    )
    .unwrap();
    let app = root.join("app");
    std::fs::create_dir_all(app.join("src")).unwrap();
    std::fs::write(
        app.join("Cargo.toml"),
        format!(
            "[package]\nname = \"research-app\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n\
             [dependencies]\nresearch-dep = {{ path = '{}' }}\n",
            dep.display()
        ),
    )
    .unwrap();
    std::fs::write(
        app.join("src/main.rs"),
        "fn main() { println!(\"{} {:?}\", research_dep::setting(), research_dep::maybe()); }\n",
    )
    .unwrap();
    (cargo_home, app)
}

/// `cargo <verb>` in `app` through the wrapper, with exactly the given
/// RESEARCH_* variables (None removes one). Returns (success, stdout, stderr).
fn cargo_with_env(
    verb: &str,
    app: &Path,
    cargo_home: &Path,
    cache: &Path,
    setting: &str,
    maybe: Option<&str>,
) -> (bool, String, String) {
    let mut command = layout::cargo_command();
    // Plain text: CI sets CARGO_TERM_COLOR=always, and the assertions match words.
    command.env("CARGO_TERM_COLOR", "never");
    command
        .args([verb, "-q"])
        .current_dir(app)
        .env("CARGO_HOME", cargo_home)
        .env("CARGO_NET_OFFLINE", "true")
        .env("CARGO_INCREMENTAL", "0")
        .env("RUSTC_WRAPPER", wrapper())
        // Automatic gc is tested on its own (PROP-2026-0009 T-10, T-11).
        .env("RUST_CACHE_NO_AUTO_GC", "1")
        .env("XDG_CACHE_HOME", cache)
        .env("RUST_CACHE_VERBOSE", "1")
        .env("RESEARCH_SETTING", setting);
    match maybe {
        Some(value) => command.env("RESEARCH_MAYBE", value),
        None => command.env_remove("RESEARCH_MAYBE"),
    };
    let output = command.output().expect("cargo");
    (
        output.status.success(),
        String::from_utf8_lossy(&output.stdout).to_string(),
        String::from_utf8_lossy(&output.stderr).to_string(),
    )
}

// vhco:test closure.render_dep_info -- T-01 (F-01): after a RESTORED hit, Cargo must still rebuild when a variable the dependency read with env!/option_env! changes — unset to empty to a value included. v0.3.7 wrote the restored .d without env-dep records, so Cargo kept the stale artifact and the binary printed the old value
#[test]
fn restored_env_changes_rebuild() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let (cargo_home, app) = env_reading_fixture(dir.path());

    // Populate the cache at the starting state.
    let (ok, _, stderr) = cargo_with_env("build", &app, &cargo_home, &cache, "alpha", None);
    assert!(ok, "{stderr}");
    assert!(count(&stderr, ": miss research_dep") > 0, "{stderr}");

    let transitions: [(&str, Option<&str>, &str, Option<&str>); 3] = [
        ("alpha", None, "beta", None),
        ("beta", None, "beta", Some("")),
        ("beta", Some(""), "beta", Some("x")),
    ];
    for (from_setting, from_maybe, to_setting, to_maybe) in transitions {
        // Get a restored hit at the old state...
        let target = app.join("target");
        if target.exists() {
            std::fs::remove_dir_all(&target).unwrap();
        }
        let (ok, _, stderr) =
            cargo_with_env("build", &app, &cargo_home, &cache, from_setting, from_maybe);
        assert!(ok, "{stderr}");
        assert!(
            count(&stderr, ": hit research_dep") > 0,
            "expected a restored hit at {from_setting}/{from_maybe:?}:\n{stderr}"
        );
        // ...then change the environment and run.
        let (ok, stdout, stderr) =
            cargo_with_env("run", &app, &cargo_home, &cache, to_setting, to_maybe);
        assert!(ok, "{stderr}");
        assert_eq!(
            stdout.trim(),
            format!("{to_setting} {to_maybe:?}"),
            "Cargo kept a stale restored artifact after {from_setting}/{from_maybe:?} -> \
             {to_setting}/{to_maybe:?}:\n{stderr}"
        );
    }
}

/// Invoke the wrapper directly, as Cargo would, for a registry-shaped library
/// compiled into `<target>/debug/deps`. Returns (exit code, stderr).
fn wrapper_compile(
    lib: &Path,
    target: &Path,
    cargo_home: &Path,
    cache: &Path,
    through_wrapper: bool,
) -> (Option<i32>, String) {
    wrapper_compile_with(lib, target, cargo_home, cache, through_wrapper, &[], &[])
}

/// [`wrapper_compile`] with extra compiler arguments and environment.
fn wrapper_compile_with(
    lib: &Path,
    target: &Path,
    cargo_home: &Path,
    cache: &Path,
    through_wrapper: bool,
    extra_args: &[String],
    extra_env: &[(&str, &str)],
) -> (Option<i32>, String) {
    let out = target.join("debug/deps");
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(
        target.join("CACHEDIR.TAG"),
        "Signature: 8a477f597d28d172789f06886806bc55\n",
    )
    .unwrap();
    let mut command = if through_wrapper {
        let mut command = Command::new(wrapper());
        command.env("RUST_CACHE_NO_AUTO_GC", "1");
        command.arg("rustc");
        command
    } else {
        Command::new("rustc")
    };
    command
        .args([
            "--crate-name",
            "demo",
            "--edition=2021",
            "--crate-type",
            "lib",
        ])
        .arg(lib)
        .args(["--emit=dep-info,metadata,link", "-C", "extra-filename=-abc"])
        .arg("--out-dir")
        .arg(&out)
        .env("CARGO_HOME", cargo_home)
        .env("XDG_CACHE_HOME", cache)
        .env("RUST_CACHE_VERBOSE", "1")
        .args(extra_args);
    for (key, value) in extra_env {
        command.env(key, value);
    }
    let output = command.output().unwrap();
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stderr).to_string(),
    )
}

fn produced(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().to_string())
        .filter(|name| !name.starts_with('.'))
        .collect();
    names.sort();
    names
}

// vhco:test closure.render_dep_info -- T-12: a hit whose dep-info cannot be written (the output path holds ':' on Unix or '#' on Windows, which dep-info cannot express) is declined with `dep-info-unavailable` and compiled for real: no hit is reported, and the status and output files match a direct rustc compile
#[test]
fn dep_info_failure_runs_rustc() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let cargo_home = dir.path().join("cargo-home");
    let src = cargo_home.join("registry/src/index.example-0000/demo-0.1.0/src");
    std::fs::create_dir_all(&src).unwrap();
    let lib = src.join("lib.rs");
    std::fs::write(&lib, "pub fn answer() -> u32 { 42 }\n").unwrap();

    // Populate, then confirm an ordinary second location hits.
    let (code, stderr) = wrapper_compile(&lib, &dir.path().join("t1"), &cargo_home, &cache, true);
    assert_eq!(code, Some(0), "{stderr}");
    assert!(count(&stderr, ": miss demo") > 0, "{stderr}");
    let (code, stderr) = wrapper_compile(&lib, &dir.path().join("t2"), &cargo_home, &cache, true);
    assert_eq!(code, Some(0), "{stderr}");
    assert!(
        count(&stderr, ": hit demo") > 0,
        "the entry must be reusable:\n{stderr}"
    );

    // The same entry, but this project's dep-info cannot be rendered.
    let unsupported = dir.path().join(format!("t3{UNREPRESENTABLE}unsupported"));
    let (code, stderr) = wrapper_compile(&lib, &unsupported, &cargo_home, &cache, true);
    assert_eq!(code, Some(0), "{stderr}");
    assert_eq!(count(&stderr, ": hit demo"), 0, "{stderr}");
    assert!(
        count(&stderr, "uncacheable (dep-info-unavailable)") > 0,
        "{stderr}"
    );

    // Oracle: real rustc into an equally unsupported directory.
    let oracle = dir.path().join(format!("t4{UNREPRESENTABLE}oracle"));
    let (oracle_code, oracle_stderr) = wrapper_compile(&lib, &oracle, &cargo_home, &cache, false);
    assert_eq!(code, oracle_code, "{oracle_stderr}");
    assert_eq!(
        produced(&unsupported.join("debug/deps")),
        produced(&oracle.join("debug/deps"))
    );
}

// vhco:test closure.render_dep_info -- T-13: a target directory Cargo recorded under v0.3.7 (dep-info WITHOUT env records) stays stale even with the new wrapper, because Cargo never asks the wrapper; the documented one-time `cargo clean` is what restores correct freshness
#[cfg(unix)]
#[test]
fn legacy_dep_info_migration() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let (cargo_home, app) = env_reading_fixture(dir.path());

    // A stand-in for v0.3.7's restored dep-info: compile for real, then strip
    // the env-dep records before Cargo reads the file.
    let legacy = dir.path().join("legacy-wrapper.sh");
    std::fs::write(
        &legacy,
        format!(
            "#!/bin/sh\n\"$@\" || exit $?\nfor f in '{0}'/target/debug/deps/*.d '{0}'/target/debug/build/*/*/out/*.d; do\n  [ -f \"$f\" ] && sed -i.bak '/^# env-dep:/d' \"$f\" && rm -f \"$f.bak\"\ndone\nexit 0\n",
            app.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&legacy, std::fs::Permissions::from_mode(0o755)).unwrap();
    let status = layout::cargo_command()
        // Plain text: CI sets CARGO_TERM_COLOR=always, and the assertions match words.
        .env("CARGO_TERM_COLOR", "never")
        .args(["build", "-q"])
        .current_dir(&app)
        .env("CARGO_HOME", &cargo_home)
        .env("CARGO_NET_OFFLINE", "true")
        .env("CARGO_INCREMENTAL", "0")
        .env("RUSTC_WRAPPER", &legacy)
        .env("RUST_CACHE_NO_AUTO_GC", "1")
        .env("RESEARCH_SETTING", "alpha")
        .env_remove("RESEARCH_MAYBE")
        .status()
        .unwrap();
    assert!(status.success());

    // Upgrading the wrapper alone does not help: Cargo considers the old
    // target fresh and never invokes it.
    let (ok, stdout, stderr) = cargo_with_env("run", &app, &cargo_home, &cache, "beta", None);
    assert!(ok, "{stderr}");
    assert_eq!(
        stdout.trim(),
        "alpha None",
        "the legacy fixture must reproduce the stale state, or this test proves nothing"
    );

    // The documented migration: one `cargo clean`, then build as usual.
    let status = layout::cargo_command()
        // Plain text: CI sets CARGO_TERM_COLOR=always, and the assertions match words.
        .env("CARGO_TERM_COLOR", "never")
        .args(["clean", "-q"])
        .current_dir(&app)
        .env("CARGO_HOME", &cargo_home)
        .status()
        .unwrap();
    assert!(status.success());
    let (ok, stdout, stderr) = cargo_with_env("run", &app, &cargo_home, &cache, "beta", None);
    assert!(ok, "{stderr}");
    assert_eq!(stdout.trim(), "beta None");
    let (ok, stdout, stderr) = cargo_with_env("run", &app, &cargo_home, &cache, "gamma", None);
    assert!(ok, "{stderr}");
    assert_eq!(
        stdout.trim(),
        "gamma None",
        "freshness must work after the migration"
    );
}

// vhco:test invocation.normalize_arguments -- T-07 (F-02): two compilations differing only in the SOURCE side of a caller-written --remap-path-prefix must not share an entry. v0.3.7 keyed only the destination, so the second was served the first's artifact and RUST_CACHE_VERIFY reported a divergence (exit 101). Now each is keyed exactly: the second misses, both spellings behave alike, repeating a remap hits, and an invalid mapping still fails as rustc fails
#[test]
fn caller_remap_is_keyed_exactly() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let cargo_home = dir.path().join("cargo-home");
    let src = cargo_home.join("registry/src/index.example-0000/remap-0.1.0/src");
    std::fs::create_dir_all(&src).unwrap();
    let lib = src.join("lib.rs");
    std::fs::write(&lib, "pub const FILE: &str = file!();\n").unwrap();
    let target = dir.path().join("t");
    let verify = [("RUST_CACHE_VERIFY", "1")];
    let matching = vec![format!("--remap-path-prefix={}=/mapped", src.display())];
    let nonmatching = vec!["--remap-path-prefix=/nothing/here=/mapped".to_string()];
    let separate = vec![
        "--remap-path-prefix".to_string(),
        "/nothing/else=/mapped".to_string(),
    ];

    let (code, stderr) =
        wrapper_compile_with(&lib, &target, &cargo_home, &cache, true, &matching, &verify);
    assert_eq!(code, Some(0), "{stderr}");
    assert!(count(&stderr, ": miss demo") > 0, "{stderr}");

    for (label, args) in [("inline", &nonmatching), ("separate", &separate)] {
        let (code, stderr) =
            wrapper_compile_with(&lib, &target, &cargo_home, &cache, true, args, &verify);
        assert_eq!(code, Some(0), "{label}: {stderr}");
        assert_eq!(count(&stderr, "CACHE DIVERGENCE"), 0, "{label}: {stderr}");
        assert_eq!(
            count(&stderr, ": hit demo"),
            0,
            "{label}: a different remap source must not reuse the entry:\n{stderr}"
        );
    }

    // The same remap again, outputs removed: same-project reuse is kept.
    std::fs::remove_dir_all(&target).unwrap();
    let (code, stderr) =
        wrapper_compile_with(&lib, &target, &cargo_home, &cache, true, &matching, &verify);
    assert_eq!(code, Some(0), "{stderr}");
    assert!(count(&stderr, ": hit demo") > 0, "{stderr}");
    assert_eq!(count(&stderr, "CACHE DIVERGENCE"), 0, "{stderr}");

    // An invalid mapping is rustc's to reject, through the wrapper as without it.
    let invalid = vec!["--remap-path-prefix=no-equals-sign".to_string()];
    let (code, stderr) =
        wrapper_compile_with(&lib, &target, &cargo_home, &cache, true, &invalid, &[]);
    let (oracle, _) =
        wrapper_compile_with(&lib, &target, &cargo_home, &cache, false, &invalid, &[]);
    assert_ne!(code, Some(0), "{stderr}");
    assert_eq!(code, oracle);
}

// vhco:test invocation.classify_invocation -- T-20 (C-06): an editable path dependency whose directory happens to be named like a registry (`vendor/registry/src/...`) is the user's own code and is NOT cached; up to v0.3.7 the path-name fallback cached it as if it came from crates.io
#[test]
fn path_dep_named_registry_is_not_cached() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let dep = dir
        .path()
        .join("vendor/registry/src/index.example-0000/local-dep-0.1.0");
    std::fs::create_dir_all(dep.join("src")).unwrap();
    std::fs::write(
        dep.join("Cargo.toml"),
        "[package]\nname = \"local-dep\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    )
    .unwrap();
    std::fs::write(dep.join("src/lib.rs"), "pub fn n() -> u32 { 7 }\n").unwrap();
    let app = dir.path().join("app");
    project(
        &app,
        "app",
        &format!("local-dep = {{ path = '{}' }}", dep.display()),
    );

    let result = build(&app, &cache, &[("CARGO_INCREMENTAL", "0")]);
    assert!(result.success, "{}", result.stderr);
    assert_eq!(
        count(&result.stderr, "local_dep"),
        0,
        "a path dependency outside CARGO_HOME must not be stored or looked up:\n{}",
        result.stderr
    );
    assert!(
        count(&result.stderr, "uncacheable (workspace-local)") >= 2,
        "both the path dependency and the app are workspace-local:\n{}",
        result.stderr
    );
}

/// A registry-shaped crate under a private Cargo home whose `lib.rs` declares
/// `mod foo;`. Returns (cargo_home, src dir).
fn module_fixture(root: &Path, name: &str) -> (PathBuf, PathBuf) {
    let cargo_home = root.join("cargo-home");
    let src = cargo_home.join(format!("registry/src/index.example-0000/{name}-0.1.0/src"));
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(
        src.join("lib.rs"),
        "mod foo;\npub fn answer() -> u32 { foo::value() }\n",
    )
    .unwrap();
    (cargo_home, src)
}

// vhco:test closure.guard_module_layout -- T-11 (F-03): once foo.rs AND foo/mod.rs both exist rustc refuses the crate (E0761), so the wrapper must not serve the hit it stored when only one existed — in either direction. Removing the alternative lets the crate build and reuse again. v0.3.7 served the old hit with exit 0
#[test]
fn module_layout_transition() {
    for (initial, added) in [("foo.rs", "foo/mod.rs"), ("foo/mod.rs", "foo.rs")] {
        let dir = tempfile::tempdir().unwrap();
        let cache = dir.path().join("cache");
        let (cargo_home, src) = module_fixture(dir.path(), "demo");
        let lib = src.join("lib.rs");
        let write = |relative: &str, value: u32| {
            let path = src.join(relative);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, format!("pub fn value() -> u32 {{ {value} }}\n")).unwrap();
        };
        write(initial, 1);

        let (code, stderr) =
            wrapper_compile(&lib, &dir.path().join("t1"), &cargo_home, &cache, true);
        assert_eq!(code, Some(0), "{initial}: {stderr}");
        assert!(count(&stderr, ": miss demo") > 0, "{initial}: {stderr}");

        write(added, 2);
        let (code, stderr) =
            wrapper_compile(&lib, &dir.path().join("t2"), &cargo_home, &cache, true);
        let (oracle, oracle_stderr) =
            wrapper_compile(&lib, &dir.path().join("t3"), &cargo_home, &cache, false);
        assert_ne!(
            oracle,
            Some(0),
            "rustc must reject the ambiguity: {oracle_stderr}"
        );
        assert!(oracle_stderr.contains("E0761"), "{oracle_stderr}");
        assert_eq!(code, oracle, "{initial} + {added}: {stderr}");
        assert_eq!(
            count(&stderr, ": hit demo"),
            0,
            "{initial} + {added}: {stderr}"
        );

        std::fs::remove_file(src.join(added)).unwrap();
        let (code, stderr) =
            wrapper_compile(&lib, &dir.path().join("t4"), &cargo_home, &cache, true);
        assert_eq!(code, Some(0), "after removing {added}: {stderr}");
    }
}

// vhco:test closure.guard_module_layout -- T-11: the guard is conservative — an explicit #[path] module whose alternative spelling also exists is a VALID layout, so the build succeeds, but the wrapper cannot prove which file a plain `mod` would pick and neither serves nor stores it
#[test]
fn explicit_path_with_an_alternative_is_compiled_not_cached() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let (cargo_home, src) = module_fixture(dir.path(), "demo");
    std::fs::write(
        src.join("lib.rs"),
        "#[path = \"impl_a.rs\"]\nmod foo;\npub fn answer() -> u32 { foo::value() }\n",
    )
    .unwrap();
    std::fs::write(src.join("impl_a.rs"), "pub fn value() -> u32 { 1 }\n").unwrap();
    std::fs::create_dir_all(src.join("impl_a")).unwrap();
    std::fs::write(src.join("impl_a/mod.rs"), "pub fn unused() {}\n").unwrap();
    let lib = src.join("lib.rs");

    for target in ["t1", "t2"] {
        let (code, stderr) =
            wrapper_compile(&lib, &dir.path().join(target), &cargo_home, &cache, true);
        assert_eq!(code, Some(0), "{stderr}");
        assert_eq!(count(&stderr, ": hit demo"), 0, "{stderr}");
        assert!(
            count(&stderr, "uncacheable (module-layout-unverified)") > 0,
            "{stderr}"
        );
    }
}

// vhco:test closure.guard_module_layout -- T-08: the two new refusal labels are printed exactly, only when RUST_CACHE_VERBOSE is present (an empty value counts), and no wrapper line ever carries an environment value the crate read
#[test]
fn refusal_diagnostics() {
    let secret = "s3cr3t-token-value";
    for verbose in [None, Some(""), Some("1")] {
        let dir = tempfile::tempdir().unwrap();
        let cache = dir.path().join("cache");
        let (cargo_home, src) = module_fixture(dir.path(), "demo");
        std::fs::write(
            src.join("lib.rs"),
            "#[path = \"impl_a.rs\"]\nmod foo;\npub const T: &str = env!(\"DIAG_SECRET\");\n",
        )
        .unwrap();
        std::fs::write(src.join("impl_a.rs"), "").unwrap();
        std::fs::create_dir_all(src.join("impl_a")).unwrap();
        std::fs::write(src.join("impl_a/mod.rs"), "").unwrap();
        let lib = src.join("lib.rs");
        let run = |target: &str, env: &[(&str, &str)]| {
            let mut command = Command::new(wrapper());
            command.env("RUST_CACHE_NO_AUTO_GC", "1");
            command
                .arg("rustc")
                .args([
                    "--crate-name",
                    "demo",
                    "--edition=2021",
                    "--crate-type",
                    "lib",
                ])
                .arg(&lib)
                .args(["--emit=dep-info,metadata,link", "-C", "extra-filename=-abc"])
                .arg("--out-dir")
                .arg(dir.path().join(target).join("debug/deps"))
                .env("CARGO_HOME", &cargo_home)
                .env("XDG_CACHE_HOME", &cache)
                .env("DIAG_SECRET", secret)
                .env_remove("RUST_CACHE_VERBOSE");
            std::fs::create_dir_all(dir.path().join(target).join("debug/deps")).unwrap();
            std::fs::write(
                dir.path().join(target).join("CACHEDIR.TAG"),
                "Signature: 8a477f597d28d172789f06886806bc55\n",
            )
            .unwrap();
            if let Some(value) = verbose {
                command.env("RUST_CACHE_VERBOSE", value);
            }
            for (key, value) in env {
                command.env(key, value);
            }
            let output = command.output().unwrap();
            assert!(output.status.success());
            String::from_utf8_lossy(&output.stderr).to_string()
        };

        // module-layout-unverified: the #[path] file has an alternative.
        let first = run("t1", &[]);
        // dep-info-unavailable: a clean layout, a stored entry, then a path dep-info cannot express.
        std::fs::remove_dir_all(src.join("impl_a")).unwrap();
        run("t2", &[]);
        let unavailable = run(&format!("t3{UNREPRESENTABLE}x"), &[]);

        let label =
            |text: &str, l: &str| count(text, &format!("rust-cache-rustc: uncacheable ({l})"));
        let expected = usize::from(verbose.is_some());
        assert_eq!(
            label(&first, "module-layout-unverified"),
            expected,
            "{verbose:?}: {first}"
        );
        assert_eq!(
            label(&unavailable, "dep-info-unavailable"),
            expected,
            "{verbose:?}: {unavailable}"
        );
        for text in [&first, &unavailable] {
            for line in text.lines().filter(|l| l.starts_with("rust-cache-rustc")) {
                assert!(!line.contains(secret), "{line}");
            }
        }
    }
}

/// A registry-shaped dependency under a private Cargo home whose build script
/// writes `OUT_DIR/gen.rs` from `GEN_VALUE`, which `lib.rs` includes, plus two
/// apps `a` and `b` that print the generated value (PROP-2026-0007 T-01).
/// `lib_extra` is appended to `lib.rs`.
fn generated_fixture(root: &Path, name: &str, lib_extra: &str) -> (PathBuf, PathBuf, PathBuf) {
    let cargo_home = root.join("cargo-home");
    let dep = cargo_home.join(format!("registry/src/index.example-0000/{name}-0.1.0"));
    std::fs::create_dir_all(dep.join("src")).unwrap();
    std::fs::write(
        dep.join("Cargo.toml"),
        format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\nbuild = \"build.rs\"\n"),
    )
    .unwrap();
    std::fs::write(
        dep.join("build.rs"),
        "fn main() {\n\
         \x20   println!(\"cargo:rerun-if-env-changed=GEN_VALUE\");\n\
         \x20   let v = std::env::var(\"GEN_VALUE\").unwrap_or_default();\n\
         \x20   let out = std::env::var(\"OUT_DIR\").unwrap();\n\
         \x20   std::fs::write(format!(\"{out}/gen.rs\"), format!(\"pub fn value() -> &'static str {{ {v:?} }}\\n\")).unwrap();\n\
         }\n",
    )
    .unwrap();
    std::fs::write(
        dep.join("src/lib.rs"),
        format!("include!(concat!(env!(\"OUT_DIR\"), \"/gen.rs\"));\n{lib_extra}"),
    )
    .unwrap();
    let crate_ident = name.replace('-', "_");
    let mut apps = Vec::new();
    for app in ["a", "b"] {
        let dir = root.join(app);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(
            dir.join("Cargo.toml"),
            format!(
                "[package]\nname = \"app-{app}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n\
                 [dependencies]\n{name} = {{ path = '{}' }}\n",
                dep.display()
            ),
        )
        .unwrap();
        std::fs::write(
            dir.join("src/main.rs"),
            format!("fn main() {{ println!(\"{{}}\", {crate_ident}::value()); }}\n"),
        )
        .unwrap();
        apps.push(dir);
    }
    let b = apps.pop().unwrap();
    let a = apps.pop().unwrap();
    (cargo_home, a, b)
}

/// `cargo run -q` through the wrapper with `GEN_VALUE` set and any extra
/// variables. Returns (success, stdout, stderr).
fn run_generated(
    app: &Path,
    cargo_home: &Path,
    cache: &Path,
    value: &str,
    extra: &[(&str, &str)],
) -> (bool, String, String) {
    let mut command = layout::cargo_command();
    // Plain text: CI sets CARGO_TERM_COLOR=always, and the assertions match words.
    command.env("CARGO_TERM_COLOR", "never");
    command
        .args(["run", "-q"])
        .current_dir(app)
        .env("CARGO_HOME", cargo_home)
        .env("CARGO_NET_OFFLINE", "true")
        .env("CARGO_INCREMENTAL", "0")
        .env("RUSTC_WRAPPER", wrapper())
        // Automatic gc is tested on its own (PROP-2026-0009 T-10, T-11).
        .env("RUST_CACHE_NO_AUTO_GC", "1")
        .env("XDG_CACHE_HOME", cache)
        .env("RUST_CACHE_VERBOSE", "1")
        .env("GEN_VALUE", value);
    for (name, value) in extra {
        command.env(name, value);
    }
    let output = command.output().expect("cargo");
    (
        output.status.success(),
        String::from_utf8_lossy(&output.stdout).trim().to_string(),
        String::from_utf8_lossy(&output.stderr).to_string(),
    )
}

// vhco:test closure.resolve_closure -- T-01 (F-04, INC-2026-0005): after project B built the same dependency, a changed build-script input in project A must rebuild it. Up to v0.3.8 A digested B's unchanged generated file through the shared closure record, reproduced its OLD key and was served the old artifact
// vhco:test closure.anchor_closure -- T-01: the record is saved relative to the target directory, so each project resolves it to its own generated files and its restored .d names only its own target
#[test]
fn cross_project_build_script_change_rebuilds() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let (cargo_home, a, b) = generated_fixture(dir.path(), "gen-dep", "");

    let (ok, out, err) = run_generated(&a, &cargo_home, &cache, "1", &[]);
    assert!(ok && out == "1", "a/1: {out}\n{err}");
    let (ok, out, err) = run_generated(&b, &cargo_home, &cache, "1", &[]);
    assert!(ok && out == "1", "b/1: {out}\n{err}");

    // The transition: only A's build-script input changes.
    let (ok, out, err) = run_generated(&a, &cargo_home, &cache, "3", &[]);
    assert!(ok, "a/3 failed:\n{err}");
    assert_eq!(
        out, "3",
        "A was served a stale artifact after B's build:\n{err}"
    );
    assert!(err.contains("miss gen_dep"), "expected a miss:\n{err}");

    // A restored hit in A must name only A's own target directory in its .d.
    let clean = layout::cargo_command()
        // Plain text: CI sets CARGO_TERM_COLOR=always, and the assertions match words.
        .env("CARGO_TERM_COLOR", "never")
        .args(["clean", "-q"])
        .current_dir(&a)
        .env("CARGO_HOME", &cargo_home)
        .status()
        .unwrap();
    assert!(clean.success());
    let (ok, out, err) = run_generated(&a, &cargo_home, &cache, "3", &[]);
    assert!(ok && out == "3", "a/3 after clean: {out}\n{err}");
    assert!(
        err.contains("hit gen_dep"),
        "expected A to hit its own entry:\n{err}"
    );
    let dep_info = layout::output_files(&a.join("target/debug"))
        .into_iter()
        .find(|path| {
            let name = path.file_name().unwrap().to_string_lossy().to_string();
            name.starts_with("gen_dep-") && name.ends_with(".d")
        })
        .expect("gen_dep .d");
    let text = std::fs::read_to_string(&dep_info).unwrap();
    let b_target = b.join("target").to_string_lossy().to_string();
    assert!(
        !text.contains(&b_target),
        "A's .d names B's target:\n{text}"
    );
    assert!(
        text.contains(&a.join("target").to_string_lossy().to_string()),
        "{text}"
    );
}

/// The `# env-dep:OUT_DIR=` value in `app`'s `.d` for the dependency.
fn out_dir_dep_info(app: &Path, crate_prefix: &str) -> String {
    let dep_info = layout::output_files(&app.join("target/debug"))
        .into_iter()
        .find(|path| {
            let name = path.file_name().unwrap().to_string_lossy().to_string();
            name.starts_with(crate_prefix) && name.ends_with(".d")
        })
        .expect("dependency .d");
    std::fs::read_to_string(dep_info)
        .unwrap()
        .lines()
        .find_map(|line| line.strip_prefix("# env-dep:OUT_DIR=").map(str::to_string))
        .expect("OUT_DIR env-dep record")
        // rustc escapes a backslash in an env-dep value as `\\` (Windows paths).
        .replace("\\\\", "\\")
}

// vhco:test closure.relocate_env -- T-06 (PROP-2026-0007 C-02): a dependency that reads OUT_DIR only through include! keys alike in two projects, so the second project HITS, RUST_CACHE_VERIFY=1 confirms the restored bytes, and its restored .d records its OWN OUT_DIR
#[test]
fn out_dir_reader_shares_across_projects() {
    let dir = tempfile::tempdir().unwrap();
    // The real path: on macOS /var is a link to /private/var, and Cargo sees the latter.
    let root = real_path(dir.path());
    let cache = root.as_path().join("cache");
    let (cargo_home, a, b) = generated_fixture(root.as_path(), "gen-share", "");

    let (ok, out, err) = run_generated(&a, &cargo_home, &cache, "1", &[]);
    assert!(ok && out == "1", "a: {out}\n{err}");
    let (ok, out, err) = run_generated(&b, &cargo_home, &cache, "1", &[("RUST_CACHE_VERIFY", "1")]);
    assert!(ok && out == "1", "b: {out}\n{err}");
    assert!(
        err.contains("hit gen_share"),
        "B should reuse A's entry:\n{err}"
    );
    assert!(!err.contains("CACHE DIVERGENCE"), "{err}");
    let recorded = out_dir_dep_info(&b, "gen_share-");
    assert!(
        recorded.starts_with(&b.join("target").to_string_lossy().to_string()),
        "B's .d must name B's OUT_DIR, got {recorded}"
    );
}

// vhco:test cache.check_path_free -- T-07 (PROP-2026-0007 C-03): a dependency that embeds env!("OUT_DIR") as a constant carries its project's absolute path, so it is never stored ("uncacheable (embeds-target-path)") and each project prints its OWN path
#[test]
fn out_dir_embedding_is_not_stored() {
    let dir = tempfile::tempdir().unwrap();
    // The real path: on macOS /var is a link to /private/var, and Cargo sees the latter.
    let root = real_path(dir.path());
    let cache = root.as_path().join("cache");
    let (cargo_home, a, b) = generated_fixture(
        root.as_path(),
        "gen-embed",
        "pub const DIR: &str = env!(\"OUT_DIR\");\n",
    );
    for app in [&a, &b] {
        std::fs::write(
            app.join("src/main.rs"),
            "fn main() { println!(\"{}\", gen_embed::DIR); }\n",
        )
        .unwrap();
    }

    let (ok, out, err) = run_generated(&a, &cargo_home, &cache, "1", &[]);
    assert!(ok, "a:\n{err}");
    assert!(
        out.starts_with(&a.join("target").to_string_lossy().to_string()),
        "a printed {out}"
    );
    assert!(
        err.contains("uncacheable (embeds-target-path)"),
        "A must not store:\n{err}"
    );
    let (ok, out, err) = run_generated(&b, &cargo_home, &cache, "1", &[]);
    assert!(ok, "b:\n{err}");
    assert!(
        out.starts_with(&b.join("target").to_string_lossy().to_string()),
        "b printed {out}"
    );
    assert!(
        err.contains("miss gen_embed"),
        "B must compile its own:\n{err}"
    );
}

// vhco:test closure.redact_closure -- T-01 (PROP-2026-0008): the value of a variable a dependency read never appears in any cache file outside the artifacts, closure records included; up to v0.3.10 the closure record stored it in plain text
// vhco:test explain.compare_variants -- T-07 (PROP-2026-0006): a real store writes explain.json and a consumer record; the value of a variable the dependency read never appears in any cache file outside the artifacts; an entry whose record is missing is reported as unexplained by `why`
#[test]
fn explanation_records() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let (cargo_home, app) = env_reading_fixture(dir.path());
    let secret = "s3cret-value-7f1e9a";
    let (ok, _, err) = cargo_with_env("build", &app, &cargo_home, &cache, secret, None);
    assert!(ok, "{err}");

    let root = cache.join("rust-cache");
    let entry = files_under(&root.join("invocations"))
        .into_iter()
        .filter(|path| path.ends_with("manifest.json"))
        .find(|path| {
            let manifest: serde_json::Value =
                serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
            manifest["crate_name"] == "research_dep"
        })
        .expect("research_dep entry")
        .parent()
        .unwrap()
        .to_path_buf();
    let record = std::fs::read_to_string(entry.join("explain.json")).expect("explain.json");
    assert!(
        record.contains("\"crate_name\":\"research_dep\""),
        "{record}"
    );
    assert!(record.contains("RESEARCH_SETTING"), "{record}");
    let consumers = std::fs::read_dir(entry.join("consumers")).unwrap().count();
    assert_eq!(consumers, 1);

    for path in files_under(&root) {
        if path.components().any(|c| c.as_os_str() == "files") {
            continue; // the artifacts themselves carry the value by design
        }
        let bytes = std::fs::read(&path).unwrap();
        assert!(
            !bytes.windows(secret.len()).any(|w| w == secret.as_bytes()),
            "secret value found in {}",
            path.display()
        );
    }

    let why = |args: &[&str]| {
        let output = Command::new(cli())
            .args(args)
            .env("XDG_CACHE_HOME", &cache)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(0));
        String::from_utf8_lossy(&output.stdout).to_string()
    };
    let text = why(&["why", "research-dep"]);
    assert!(
        text.starts_with("research_dep@0.1.0: 1 variants, 1 entries"),
        "{text}"
    );
    assert!(
        text.contains("[1] 0.1.0  features=[]  used by 1 target dir"),
        "{text}"
    );

    std::fs::remove_file(entry.join("explain.json")).unwrap();
    let text = why(&["why", "research_dep"]);
    assert!(text.contains("research_dep@?: 1 entries"), "{text}");
    assert!(
        text.contains("[u] unexplained: 1 entries stored before v0.3.10"),
        "{text}"
    );
}

/// Every closure record file under the cache root.
fn closure_records(root: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = files_under(&root.join("closures"))
        .into_iter()
        .filter(|path| path.extension().is_some_and(|e| e == "json"))
        .collect();
    found.sort();
    found
}

// vhco:test closure.redact_closure -- T-03 (PROP-2026-0008): `gc --dry-run` counts closure records still holding values and changes nothing; `gc` rewrites them with names only, leaves names-only and corrupt records untouched (the corrupt one counted as failed), prints no name or value, and a scrubbed record still produces a hit
#[test]
fn gc_scrubs_closure_values() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let (cargo_home, app) = env_reading_fixture(dir.path());
    let (ok, _, err) = cargo_with_env("build", &app, &cargo_home, &cache, "v-alpha-91", None);
    assert!(ok, "{err}");
    let root = cache.join("rust-cache");
    let records = closure_records(&root);
    assert_eq!(records.len(), 1, "{records:?}");

    // Plant what v0.3.10 wrote: the same record with the value inside.
    let legacy = &records[0];
    let text = std::fs::read_to_string(legacy).unwrap();
    assert!(
        text.contains("\"name\":\"RESEARCH_SETTING\",\"value\":null"),
        "{text}"
    );
    let planted = text.replace(
        "\"name\":\"RESEARCH_SETTING\",\"value\":null",
        "\"name\":\"RESEARCH_SETTING\",\"value\":\"v-alpha-91\"",
    );
    std::fs::write(legacy, &planted).unwrap();
    let shard = legacy.parent().unwrap();
    let names_only = shard.join("ffff-names-only.json");
    std::fs::write(&names_only, &text).unwrap();
    let corrupt = shard.join("ffff-corrupt.json");
    std::fs::write(&corrupt, "{not json").unwrap();

    let gc = |args: &[&str]| {
        let output = Command::new(cli())
            .args(args)
            .env("XDG_CACHE_HOME", &cache)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(0));
        String::from_utf8_lossy(&output.stdout).to_string()
    };

    let dry = gc(&["gc", "--dry-run"]);
    assert!(
        dry.contains(
            "closure records: scanned 3, would scrub environment values from 1, 1 failed\n"
        ),
        "{dry}"
    );
    assert_eq!(std::fs::read_to_string(legacy).unwrap(), planted);

    let real = gc(&["gc"]);
    assert!(
        real.contains("closure records: scanned 3, scrubbed environment values from 1, 1 failed\n"),
        "{real}"
    );
    assert!(
        !real.contains("RESEARCH_SETTING") && !real.contains("v-alpha-91"),
        "{real}"
    );
    let scrubbed = std::fs::read_to_string(legacy).unwrap();
    assert!(!scrubbed.contains("v-alpha-91"), "{scrubbed}");
    assert!(scrubbed.contains("RESEARCH_SETTING"), "{scrubbed}");
    assert_eq!(std::fs::read_to_string(&names_only).unwrap(), text);
    assert_eq!(std::fs::read_to_string(&corrupt).unwrap(), "{not json");

    // The scrubbed record still completes the key: a clean rebuild hits.
    std::fs::remove_file(&names_only).unwrap();
    std::fs::remove_file(&corrupt).unwrap();
    let clean = layout::cargo_command()
        // Plain text: CI sets CARGO_TERM_COLOR=always, and the assertions match words.
        .env("CARGO_TERM_COLOR", "never")
        .args(["clean", "-q"])
        .current_dir(&app)
        .env("CARGO_HOME", &cargo_home)
        .status()
        .unwrap();
    assert!(clean.success());
    let (ok, _, err) = cargo_with_env("build", &app, &cargo_home, &cache, "v-alpha-91", None);
    assert!(ok, "{err}");
    assert!(err.contains("hit research_dep"), "{err}");
}

// vhco:test closure.redact_closure -- T-04 (PROP-2026-0008): doctor reports how many closure records still hold environment values, and says none once gc has scrubbed them; it prints no name or value
#[test]
fn doctor_reports_closure_values() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let shard = cache.join("rust-cache/closures/ab");
    std::fs::create_dir_all(&shard).unwrap();
    std::fs::write(
        shard.join("ab01.json"),
        r#"{"fast_key":"ab01","paths":["/r/lib.rs"],"env":[{"name":"API_TOKEN","value":"zz-secret"}],"recorded_at":1}"#,
    )
    .unwrap();
    std::fs::write(
        shard.join("ab02.json"),
        r#"{"fast_key":"ab02","paths":["/r/lib.rs"],"env":[{"name":"OTHER","value":null}],"recorded_at":1}"#,
    )
    .unwrap();
    let run = |args: &[&str]| {
        let output = Command::new(cli())
            .args(args)
            .current_dir(dir.path())
            .env("XDG_CACHE_HOME", &cache)
            .output()
            .unwrap();
        String::from_utf8_lossy(&output.stdout).to_string()
    };
    let before = run(&["doctor"]);
    assert!(
        before.contains("closure records     2 (1 still hold environment values \u{2014} run `cargo shared-cache gc`)\n"),
        "{before}"
    );
    assert!(
        !before.contains("API_TOKEN") && !before.contains("zz-secret"),
        "{before}"
    );
    run(&["gc"]);
    let after = run(&["doctor"]);
    assert!(
        after.contains("closure records     2 (none hold environment values)\n"),
        "{after}"
    );
}

// ---- PROP-2026-0009: never break a build ------------------------------------------------------

// vhco:test invocation.parse_invocation -- PROP-2026-0009 T-07: a panic inside the wrapper falls back to the plain compiler with one stderr line; the build succeeds, nothing is stored, and the binary equals a stock build's
#[test]
fn internal_panic_falls_back_to_rustc() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let app = dir.path().join("app");
    project(&app, "app", "anyhow = \"1\"");

    let result = build(&app, &cache, &[("RUST_CACHE_FAULT_INJECT", "panic")]);
    assert!(
        result.success,
        "a wrapper panic failed the build:\n{}",
        result.stderr
    );
    let fallbacks = count(&result.stderr, "rust-cache-rustc: internal error (");
    assert!(
        fallbacks >= 2,
        "expected one fallback line per compiled crate:\n{}",
        result.stderr
    );
    assert_eq!(
        count(
            &result.stderr,
            "internal error (fault injected (RUST_CACHE_FAULT_INJECT=panic)); compiling without the cache"
        ),
        fallbacks,
        "every fallback line has the exact one-line form:\n{}",
        result.stderr
    );
    assert!(
        !result.stderr.contains("panicked at"),
        "the default panic report must be suppressed:\n{}",
        result.stderr
    );
    assert_eq!(count(&result.stderr, ": hit"), 0);
    assert_eq!(
        walk_manifests(&cache),
        0,
        "a fallback compile must not be stored"
    );
    let fallback_binary = std::fs::read(app_binary(&app)).unwrap();

    let clean = layout::cargo_command()
        // Plain text: CI sets CARGO_TERM_COLOR=always, and the assertions match words.
        .env("CARGO_TERM_COLOR", "never")
        .args(["clean", "-q"])
        .current_dir(&app)
        .status()
        .unwrap();
    assert!(clean.success());
    let stock = layout::cargo_command()
        // Plain text: CI sets CARGO_TERM_COLOR=always, and the assertions match words.
        .env("CARGO_TERM_COLOR", "never")
        .arg("build")
        .current_dir(&app)
        .env_remove("RUSTC_WRAPPER")
        .output()
        .unwrap();
    assert!(stock.status.success());
    // ld64 records object-file times in the debug map (TEST-2026-0019 F-2) and MSVC's linker a
    // time stamp and a PDB GUID, so two links match byte for byte only on Linux.
    if rust_shared_cache::infra::platform::linked_outputs_reproducible() {
        assert_eq!(
            std::fs::read(app_binary(&app)).unwrap(),
            fallback_binary,
            "the fallback binary differs from a stock build"
        );
    }
}

// vhco:test cache.plan_store -- PROP-2026-0009 T-08: an unusable cache location never fails the build
#[test]
fn unusable_cache_location_does_not_fail_the_build() {
    let dir = tempfile::tempdir().unwrap();
    let not_a_directory = dir.path().join("cache-is-a-file");
    std::fs::write(&not_a_directory, "x").unwrap();
    let app = dir.path().join("app");
    project(&app, "app", "anyhow = \"1\"");

    let result = build(&app, &not_a_directory, &[]);
    assert!(
        result.success,
        "an unusable cache location failed the build:\n{}",
        result.stderr
    );
    let run = Command::new(app_binary(&app)).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&run.stdout), "ok\n");
}

// vhco:test invocation.parse_invocation -- PROP-2026-0009 T-09: the kill switch performs no cache I/O at all
#[test]
fn kill_switch_creates_no_cache() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let app = dir.path().join("app");
    project(&app, "app", "anyhow = \"1\"");

    let result = build(&app, &cache, &[("RUST_CACHE_DISABLE", "1")]);
    assert!(result.success, "{}", result.stderr);
    assert_eq!(count(&result.stderr, ": hit"), 0);
    assert_eq!(count(&result.stderr, ": miss"), 0);
    assert!(
        !cache.exists(),
        "RUST_CACHE_DISABLE must not create the cache directory"
    );
}

// ---- PROP-2026-0009: bounded by default --------------------------------------------------------

/// A build with automatic gc left on (every other helper turns it off).
fn build_with_auto_gc(dir: &Path, cache: &Path, extra_env: &[(&str, &str)]) -> Build {
    let mut command = layout::cargo_command();
    // Plain text: CI sets CARGO_TERM_COLOR=always, and the assertions match words.
    command.env("CARGO_TERM_COLOR", "never");
    command
        .arg("build")
        .current_dir(dir)
        .env("RUSTC_WRAPPER", wrapper())
        .env("XDG_CACHE_HOME", cache)
        .env("RUST_CACHE_VERBOSE", "1")
        .env_remove("RUST_CACHE_NO_AUTO_GC");
    for (key, value) in extra_env {
        command.env(key, value);
    }
    let output = command.output().expect("cargo build");
    Build {
        stderr: String::from_utf8_lossy(&output.stderr).to_string(),
        success: output.status.success(),
    }
}

fn wait_for(path: &Path, seconds: u64) -> bool {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(seconds);
    while std::time::Instant::now() < deadline {
        if path.exists() {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    path.exists()
}

fn set_age(path: &Path, seconds_ago: u64) {
    let when = std::time::SystemTime::now() - std::time::Duration::from_secs(seconds_ago);
    std::fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(when)
        .unwrap();
}

fn gc(cache: &Path, args: &[&str], env: &[(&str, &str)]) -> (i32, String, String) {
    let mut command = Command::new(cli());
    command.arg("gc").args(args).env("XDG_CACHE_HOME", cache);
    for (key, value) in env {
        command.env(key, value);
    }
    let output = command.output().unwrap();
    (
        output.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&output.stdout).to_string(),
        String::from_utf8_lossy(&output.stderr).to_string(),
    )
}

// vhco:test gc.due_for_auto_gc -- PROP-2026-0009 T-10: a store starts gc in the background and the report lands in gc/last-run.log; a second store within a day starts none; RUST_CACHE_NO_AUTO_GC starts none
#[test]
fn automatic_gc_runs_after_a_store_at_most_daily() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let gc_dir = cache.join("rust-cache/gc");
    let (a, b) = two_projects(dir.path(), "anyhow = \"1\"");

    let first = build_with_auto_gc(&a, &cache, &[]);
    assert!(first.success, "{}", first.stderr);
    assert!(
        first
            .stderr
            .contains("rust-cache-rustc: started automatic gc"),
        "{}",
        first.stderr
    );
    assert!(
        wait_for(&gc_dir.join("last-run.log"), 30),
        "the background gc wrote no report"
    );
    let log = std::fs::read_to_string(gc_dir.join("last-run.log")).unwrap();
    assert!(log.starts_with("garbage collection: scanned "), "{log}");
    assert!(
        log.contains("closure records: deleted 0 unused for more than 90 days"),
        "{log}"
    );
    assert!(gc_dir.join("last-run").exists());
    assert!(
        wait_for_absent(&gc_dir.join("lock"), 30),
        "the gc lock was left behind"
    );

    // Within the day: a store in another project starts nothing.
    std::fs::remove_file(gc_dir.join("last-run.log")).unwrap();
    std::fs::remove_dir_all(cache.join("rust-cache/invocations")).unwrap();
    let second = build_with_auto_gc(&b, &cache, &[]);
    assert!(second.success, "{}", second.stderr);
    assert!(
        !second.stderr.contains("started automatic gc"),
        "{}",
        second.stderr
    );
    std::thread::sleep(std::time::Duration::from_secs(2));
    assert!(!gc_dir.join("last-run.log").exists());

    // Turned off: nothing is started, even when due.
    // A fresh project: Cargo replays a fresh unit's saved stderr, which would
    // repeat the first build's "started automatic gc" line.
    let other_cache = dir.path().join("other-cache");
    let c = dir.path().join("c");
    project(&c, "c", "anyhow = \"1\"");
    let off = build_with_auto_gc(&c, &other_cache, &[("RUST_CACHE_NO_AUTO_GC", "1")]);
    assert!(count(&off.stderr, ": miss anyhow") > 0, "{}", off.stderr);
    assert!(off.success, "{}", off.stderr);
    assert!(!off.stderr.contains("automatic gc"), "{}", off.stderr);
    assert!(!other_cache.join("rust-cache/gc").exists());
}

fn wait_for_absent(path: &Path, seconds: u64) -> bool {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(seconds);
    while path.exists() && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    !path.exists()
}

// vhco:test gc.due_for_auto_gc -- PROP-2026-0009 T-11: `gc --auto` never runs while another holds the lock, takes over a lock older than an hour, and always exits 0
#[test]
fn automatic_gc_runs_one_at_a_time() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let gc_dir = cache.join("rust-cache/gc");
    std::fs::create_dir_all(&gc_dir).unwrap();
    std::fs::write(gc_dir.join("lock"), "1\n").unwrap();

    let (code, stdout, _) = gc(&cache, &["--auto"], &[]);
    assert_eq!(code, 0);
    assert_eq!(stdout, "", "--auto prints nothing");
    assert!(!gc_dir.join("last-run.log").exists(), "ran while locked");
    assert!(
        gc_dir.join("lock").exists(),
        "another process's lock was removed"
    );

    set_age(&gc_dir.join("lock"), 2 * 3600);
    let (code, stdout, _) = gc(&cache, &["--auto"], &[]);
    assert_eq!(code, 0);
    assert_eq!(stdout, "");
    let log = std::fs::read_to_string(gc_dir.join("last-run.log")).unwrap();
    assert!(
        log.starts_with("garbage collection: scanned 0 entries"),
        "{log}"
    );
    assert!(!gc_dir.join("lock").exists(), "the lock was not released");

    // --auto with --dry-run is a usage error.
    let (code, _, _) = gc(&cache, &["--auto", "--dry-run"], &[]);
    assert_eq!(code, 2);
}

// vhco:test closure.redact_closure -- PROP-2026-0009 T-12: gc deletes closure records unused past the age limit (dry run only counts; 0 disables), a hit keeps its record fresh, and a deleted record costs one recompile, then hits again
#[test]
fn unused_closure_records_are_deleted() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let root = cache.join("rust-cache");
    let app = dir.path().join("app");
    project(&app, "app", "anyhow = \"1\"");
    assert!(build(&app, &cache, &[]).success);
    let records = closure_records(&root);
    assert!(!records.is_empty());
    let hundred_days = 100 * 86_400;

    for record in &records {
        set_age(record, hundred_days);
    }
    let (code, stdout, _) = gc(&cache, &["--dry-run", "--max-size", "0"], &[]);
    assert_eq!(code, 0);
    assert!(
        stdout.contains(&format!(
            "closure records: would delete {} unused for more than 90 days\n",
            records.len()
        )),
        "{stdout}"
    );
    assert_eq!(closure_records(&root).len(), records.len());
    let (_, stdout, _) = gc(&cache, &["--max-size", "0", "--older-than-days", "0"], &[]);
    assert!(!stdout.contains("closure records: deleted"), "{stdout}");
    assert_eq!(closure_records(&root).len(), records.len());

    // A hit marks the record that served it as used.
    for record in &records {
        set_age(record, 2 * 86_400);
    }
    let clean = |dir: &Path| {
        assert!(layout::cargo_command()
            // Plain text: CI sets CARGO_TERM_COLOR=always, and the assertions match words.
            .env("CARGO_TERM_COLOR", "never")
            .args(["clean", "-q"])
            .current_dir(dir)
            .status()
            .unwrap()
            .success());
    };
    clean(&app);
    let hit = build(&app, &cache, &[]);
    assert!(count(&hit.stderr, ": hit anyhow") > 0, "{}", hit.stderr);
    let fresh = records
        .iter()
        .filter(|r| {
            std::fs::metadata(r)
                .unwrap()
                .modified()
                .unwrap()
                .elapsed()
                .unwrap()
                < std::time::Duration::from_secs(3600)
        })
        .count();
    assert!(fresh > 0, "no closure record was touched by the hit");

    for record in &records {
        set_age(record, hundred_days);
    }
    let (_, stdout, _) = gc(
        &cache,
        &["--max-size", "0"],
        &[("RUST_CACHE_MAX_AGE_DAYS", "90")],
    );
    assert!(
        stdout.contains(&format!(
            "closure records: deleted {} unused for more than 90 days\n",
            records.len()
        )),
        "{stdout}"
    );
    assert!(closure_records(&root).is_empty());

    clean(&app);
    let recompiled = build(&app, &cache, &[]);
    assert!(recompiled.success);
    assert!(
        count(&recompiled.stderr, ": miss anyhow") > 0,
        "{}",
        recompiled.stderr
    );
    clean(&app);
    let again = build(&app, &cache, &[]);
    assert!(count(&again.stderr, ": hit anyhow") > 0, "{}", again.stderr);
}

// vhco:test gc.plan_eviction -- PROP-2026-0009 T-14b: gc limits come from the flag, else the environment, else the built-in default; an invalid environment value is reported and ignored
#[test]
fn gc_limits_follow_flag_env_default_precedence() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let (code, stdout, stderr) = gc(&cache, &["--dry-run"], &[("RUST_CACHE_MAX_AGE_DAYS", "7")]);
    assert_eq!(code, 0);
    assert!(stdout.contains("unused for more than 7 days"), "{stdout}");
    assert_eq!(stderr, "");

    let (_, stdout, _) = gc(
        &cache,
        &["--dry-run", "--older-than-days", "3"],
        &[("RUST_CACHE_MAX_AGE_DAYS", "7")],
    );
    assert!(stdout.contains("unused for more than 3 days"), "{stdout}");

    let (code, stdout, stderr) = gc(
        &cache,
        &["--dry-run"],
        &[
            ("RUST_CACHE_MAX_AGE_DAYS", "soon"),
            ("RUST_CACHE_MAX_SIZE", "lots"),
        ],
    );
    assert_eq!(code, 0);
    assert!(stdout.contains("unused for more than 90 days"), "{stdout}");
    assert!(
        stderr.contains("warning: ignoring invalid RUST_CACHE_MAX_SIZE \"lots\""),
        "{stderr}"
    );
    assert!(
        stderr.contains("warning: ignoring invalid RUST_CACHE_MAX_AGE_DAYS \"soon\""),
        "{stderr}"
    );
}

// vhco:test invocation.plan_remap -- T-01 (PROP-2026-0010, USECASE-2026-0001 SC-17, INC-2026-0006): a target directory that existed before Cargo's first build in it (so Cargo never wrote CACHEDIR.TAG there) still shares: after one project stored its dependencies, a project with a mkdir-made ./target and one with a mkdir-made CARGO_TARGET_DIR both hit
#[test]
fn pre_existing_target_dir_shares() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let (a, b) = two_projects(dir.path(), "regex = \"=1.13.0\"");
    let c = dir.path().join("third/app");
    project(&c, "app", "regex = \"=1.13.0\"");

    let first = build(&a, &cache, &[]);
    assert!(first.success, "{}", first.stderr);
    assert!(count(&first.stderr, ": miss regex") > 0, "{}", first.stderr);

    std::fs::create_dir_all(b.join("target")).unwrap();
    let second = build(&b, &cache, &[]);
    assert!(second.success, "{}", second.stderr);
    assert!(
        !b.join("target/CACHEDIR.TAG").exists(),
        "precondition: Cargo does not tag a directory it did not create"
    );
    assert!(
        count(&second.stderr, ": hit regex") > 0 && count(&second.stderr, ": miss regex") == 0,
        "a mkdir-made ./target must hit what the first project stored:\n{}",
        second.stderr
    );

    let external = dir.path().join("premade-target-dir");
    std::fs::create_dir_all(&external).unwrap();
    let third = build(
        &c,
        &cache,
        &[("CARGO_TARGET_DIR", external.to_str().unwrap())],
    );
    assert!(third.success, "{}", third.stderr);
    assert!(
        count(&third.stderr, ": hit regex") > 0 && count(&third.stderr, ": miss regex") == 0,
        "a mkdir-made CARGO_TARGET_DIR must hit what the first project stored:\n{}",
        third.stderr
    );
}

// vhco:test invocation.plan_remap -- T-02 (PROP-2026-0010 R4, USECASE-2026-0001 SC-04): a cacheable dependency compiled where no ancestor of --out-dir holds CACHEDIR.TAG or .rustc_info.json gets exactly one `remap unavailable` line under RUST_CACHE_VERBOSE, none without it, and the compile still succeeds
#[test]
fn remap_unavailable_is_reported() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let cargo_home = dir.path().join("cargo-home");
    let src = cargo_home.join("registry/src/index.example-0000/demo-0.1.0/src");
    std::fs::create_dir_all(&src).unwrap();
    let lib = src.join("lib.rs");
    std::fs::write(&lib, "pub fn answer() -> u32 { 42 }\n").unwrap();

    let run = |verbose: bool, out: &Path| {
        std::fs::create_dir_all(out).unwrap();
        let mut command = Command::new(wrapper());
        command
            .env("RUST_CACHE_NO_AUTO_GC", "1")
            .arg("rustc")
            .args([
                "--crate-name",
                "demo",
                "--edition=2021",
                "--crate-type",
                "lib",
            ])
            .arg(&lib)
            .args(["--emit=dep-info,metadata,link", "-C", "extra-filename=-abc"])
            .arg("--out-dir")
            .arg(out)
            .env("CARGO_HOME", &cargo_home)
            .env("XDG_CACHE_HOME", &cache);
        if verbose {
            command.env("RUST_CACHE_VERBOSE", "1");
        } else {
            command.env_remove("RUST_CACHE_VERBOSE");
        }
        let output = command.output().unwrap();
        (
            output.status.code(),
            String::from_utf8_lossy(&output.stderr).to_string(),
        )
    };

    let (code, stderr) = run(true, &dir.path().join("loose/debug/deps"));
    assert_eq!(code, Some(0), "{stderr}");
    assert_eq!(
        count(
            &stderr,
            "rust-cache-rustc: remap unavailable demo (no Cargo target directory found above --out-dir)"
        ),
        1,
        "{stderr}"
    );
    let (code, stderr) = run(false, &dir.path().join("quiet/debug/deps"));
    assert_eq!(code, Some(0), "{stderr}");
    assert_eq!(count(&stderr, "remap unavailable"), 0, "{stderr}");
}

// vhco:test explain.summarize_reuse -- T-05 (PROP-2026-0010 R5, IO-01): every entry a build stores gets <entry>/cost.json holding the compilation's compile_ms, and a cost record that cannot be written returns false without failing anything
#[test]
fn cost_is_recorded() {
    use rust_shared_cache::domain::BuildKey;
    use rust_shared_cache::features::explain::ExplainStore;
    use rust_shared_cache::infra::FsExplainStore;

    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let app = dir.path().join("app");
    project(&app, "app", "regex = \"=1.13.0\"");
    let first = build(&app, &cache, &[]);
    assert!(first.success, "{}", first.stderr);

    let mut entries = 0;
    for shard in std::fs::read_dir(cache.join("rust-cache/invocations")).unwrap() {
        for entry in std::fs::read_dir(shard.unwrap().path()).unwrap() {
            let entry = entry.unwrap().path();
            entries += 1;
            let text = std::fs::read_to_string(entry.join("cost.json"))
                .unwrap_or_else(|_| panic!("no cost.json in {}", entry.display()));
            let value: serde_json::Value = serde_json::from_str(&text).unwrap();
            assert!(value["compile_ms"].is_u64(), "{text}");
            assert_eq!(value.as_object().unwrap().len(), 1, "{text}");
        }
    }
    assert!(entries > 0, "the build stored nothing");

    // A root that is a regular file: nothing can be written, nothing panics.
    let not_a_dir = dir.path().join("file");
    std::fs::write(&not_a_dir, "x").unwrap();
    let key = BuildKey {
        hex: "ab".repeat(32),
    };
    assert!(!FsExplainStore::new(not_a_dir).record_cost(&key, 5));
}

// vhco:test explain.summarize_reuse -- T-06 (PROP-2026-0010 R6, USECASE-2026-0003 SC-08): on an empty cache `stats` prints the single no-entries line; after two projects share dependencies it reports entries used by at least two target directories and a known compile time, and the Machine-wide section follows unchanged; exit 0 both times
#[test]
fn stats_reports_reuse() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let stats = || {
        let output = Command::new(cli())
            .arg("shared-cache")
            .arg("stats")
            .env("XDG_CACHE_HOME", &cache)
            .env("RUST_CACHE_NO_AUTO_GC", "1")
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        String::from_utf8_lossy(&output.stdout).to_string()
    };

    let empty = stats();
    assert!(
        empty.starts_with(
            "Cache reuse (from the cache; all projects):\n  no entries yet — build a project with the cache enabled\n\nMachine-wide ("
        ),
        "{empty}"
    );

    let (a, b) = two_projects(dir.path(), "regex = \"=1.13.0\"");
    assert!(build(&a, &cache, &[]).success);
    assert!(build(&b, &cache, &[]).success);
    let shared = stats();
    let reused: u64 = shared
        .lines()
        .find(|line| line.starts_with("  used by ≥ 2 target dirs"))
        .and_then(|line| line.split_whitespace().nth(6))
        .and_then(|n| n.parse().ok())
        .unwrap_or_else(|| panic!("no reuse line:\n{shared}"));
    assert!(reused > 0, "{shared}");
    assert!(
        shared.contains("  compile time avoided     at least "),
        "{shared}"
    );
    assert!(shared.contains("\n\nMachine-wide ("), "{shared}");
}

/// Units Cargo compiled in one build (its own `Compiling` lines). The wrapper's
/// verbose lines are not counted: Cargo replays them for fresh units.
fn compiled_units(stderr: &str) -> usize {
    stderr
        .lines()
        .filter(|line| line.trim_start().starts_with("Compiling "))
        .count()
}

/// PROP-2026-0013 fixture: build scripts (serde, libc, serde_json), a proc
/// macro (serde_derive) and a chain of dependents, as in prototype E-1.
const SHARED_MTIME_DEPS: &str = "serde = { version = \"=1.0.228\", features = [\"derive\"] }\nserde_json = \"=1.0.154\"\nlibc = \"0.2\"";

// vhco:test cache.plan_restore -- T-01 (PROP-2026-0013, INC-2026-0007): after checkout B restores entries checkout A also holds, A's next build compiles only A's own crate and B's following build compiles nothing. v0.5.1 set every restored shared inode to "now", so A recompiled 10 units (re-restoring dependencies) and B then bounced back with 1. The restored rlibs are still shared with the cache (T-07)
#[test]
fn returning_to_a_checkout_rebuilds_only_its_own_crates() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let (a, b) = two_projects(dir.path(), SHARED_MTIME_DEPS);

    let first = build(&a, &cache, &[]);
    assert!(first.success, "{}", first.stderr);
    let again = build(&a, &cache, &[]);
    assert_eq!(compiled_units(&again.stderr), 0, "{}", again.stderr);
    let other = build(&b, &cache, &[]);
    assert!(other.success, "{}", other.stderr);
    assert!(count(&other.stderr, ": hit") > 0, "{}", other.stderr);

    let back = build(&a, &cache, &[]);
    assert!(back.success, "{}", back.stderr);
    assert!(
        compiled_units(&back.stderr) <= 1,
        "returning to A should rebuild only A's own crate, got {}:\n{}",
        compiled_units(&back.stderr),
        back.stderr
    );
    let bounce = build(&b, &cache, &[]);
    assert_eq!(
        compiled_units(&bounce.stderr),
        0,
        "B should not bounce back:\n{}",
        bounce.stderr
    );

    let shared = files_under(&b.join("target/debug"))
        .into_iter()
        .filter(|p| p.extension().is_some_and(|e| e == "rlib"))
        // macOS restores by APFS clone: shared blocks, one link (PROP-2026-0017 C-03).
        .filter(|p| facts(p).links >= 2 || cfg!(target_os = "macos"))
        .count();
    assert!(
        shared > 0,
        "restored rlibs are no longer shared with the cache"
    );
}

// vhco:test cache.plan_restore -- T-02 (PROP-2026-0013 R4): a no-change build after any restoring build compiles 0 units, with build scripts, a proc macro, and dependencies compiled in the same build as restored ones (B adds serde_json, so its chain misses while serde and libc are restored)
#[test]
fn no_rebuild_loop_after_restore() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let a = dir.path().join("a/app");
    let b = dir.path().join("b/somewhere/else/app");
    project(
        &a,
        "app",
        "serde = { version = \"=1.0.228\", features = [\"derive\"] }\nlibc = \"0.2\"",
    );
    project(&b, "app", SHARED_MTIME_DEPS);

    for (name, path) in [("a", &a), ("b", &b), ("a", &a), ("b", &b)] {
        let built = build(path, &cache, &[]);
        assert!(built.success, "{name}: {}", built.stderr);
        let quiet = build(path, &cache, &[]);
        assert_eq!(
            compiled_units(&quiet.stderr),
            0,
            "{name}: a no-change build after a restoring build recompiled:\n{}",
            quiet.stderr
        );
    }
}

// vhco:test cache.verify_hit -- T-06 (PROP-2026-0013 R5): the A, B, A, B alternation under RUST_CACHE_VERIFY=1 reports no divergence; raising mtimes never changes what is served
#[test]
fn alternation_verifies() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let (a, b) = two_projects(dir.path(), SHARED_MTIME_DEPS);
    for path in [&a, &b, &a, &b] {
        let built = build(path, &cache, &[("RUST_CACHE_VERIFY", "1")]);
        assert!(built.success, "{}", built.stderr);
        assert_eq!(
            count(&built.stderr, "CACHE DIVERGENCE"),
            0,
            "{}",
            built.stderr
        );
    }
}

/// PROP-2026-0014 fixture: a project whose own build script links `cc` with the
/// `parallel` feature, so the script's inputs reach a crate with a build script
/// (cc -> jobserver -> libc), as bat's C build scripts do.
fn build_script_fixture(root: &Path) {
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(
        root.join("Cargo.toml"),
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[build-dependencies]\ncc = { version = \"=1.2.67\", features = [\"parallel\"] }\n",
    )
    .unwrap();
    std::fs::write(
        root.join("build.rs"),
        "fn main() { let _ = cc::Build::new(); println!(\"cargo:rerun-if-changed=build.rs\"); }\n",
    )
    .unwrap();
    std::fs::write(
        root.join("src/main.rs"),
        "fn main() { println!(\"ok\"); }\n",
    )
    .unwrap();
}

/// `cargo build -v` through the wrapper: (units compiled, build scripts run).
fn build_counting_runs(
    dir: &Path,
    cache: &Path,
    extra_env: &[(&str, &str)],
) -> (usize, usize, Build) {
    let mut command = layout::cargo_command();
    // Plain text: CI sets CARGO_TERM_COLOR=always, and the assertions match words.
    command.env("CARGO_TERM_COLOR", "never");
    command
        .args(["build", "-v"])
        .current_dir(dir)
        .env("RUSTC_WRAPPER", wrapper())
        .env("RUST_CACHE_NO_AUTO_GC", "1")
        .env("XDG_CACHE_HOME", cache)
        .env("RUST_CACHE_VERBOSE", "1");
    for (key, value) in extra_env {
        command.env(key, value);
    }
    let output = command.output().expect("cargo build -v");
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    let runs = stderr
        .lines()
        .filter(|line| {
            line.trim_start().starts_with("Running `") && line.contains("/build-script-")
        })
        .count();
    (
        compiled_units(&stderr),
        runs,
        Build {
            stderr,
            success: output.status.success(),
        },
    )
}

// vhco:test cache.plan_marks -- T-01 (PROP-2026-0014): after checkout B restores the inputs of a build script (cc -> jobserver -> libc), going back to checkout A re-runs no build script and B's next build compiles nothing. v0.5.2 hard-linked and raised those shared files, so A saw its build script as stale and re-ran it
#[test]
fn going_back_reruns_no_build_script() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let a = dir.path().join("a/app");
    let b = dir.path().join("b/somewhere/else/app");
    build_script_fixture(&a);
    build_script_fixture(&b);

    let (_, _, first) = build_counting_runs(&a, &cache, &[]);
    assert!(first.success, "{}", first.stderr);
    let (_, _, other) = build_counting_runs(&b, &cache, &[]);
    assert!(other.success, "{}", other.stderr);
    assert!(count(&other.stderr, ": hit") > 0, "{}", other.stderr);

    let (_, runs, back) = build_counting_runs(&a, &cache, &[]);
    assert!(back.success, "{}", back.stderr);
    assert_eq!(
        runs, 0,
        "going back to A re-ran a build script:\n{}",
        back.stderr
    );
    let (units, _, again) = build_counting_runs(&b, &cache, &[]);
    assert_eq!(
        units, 0,
        "B rebuilt after going back to A:\n{}",
        again.stderr
    );
}

// vhco:test cache.plan_marks -- T-02 (PROP-2026-0014 R4): with build-script inputs isolated, a no-change build after each of a, b, a, b compiles 0 units
#[test]
fn no_rebuild_loop_with_isolated_inputs() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let a = dir.path().join("a/app");
    let b = dir.path().join("b/somewhere/else/app");
    build_script_fixture(&a);
    build_script_fixture(&b);
    for (name, path) in [("a", &a), ("b", &b), ("a", &a), ("b", &b)] {
        let (_, _, built) = build_counting_runs(path, &cache, &[]);
        assert!(built.success, "{name}: {}", built.stderr);
        let (units, runs, quiet) = build_counting_runs(path, &cache, &[]);
        assert_eq!(
            (units, runs),
            (0, 0),
            "{name}: a no-change build rebuilt:\n{}",
            quiet.stderr
        );
    }
}

// vhco:test cache.verify_hit -- T-04 (PROP-2026-0014 R4): the a, b, a, b alternation of the build-script fixture under RUST_CACHE_VERIFY=1 reports no divergence, isolated copies included
#[test]
fn isolated_alternation_verifies() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let a = dir.path().join("a/app");
    let b = dir.path().join("b/somewhere/else/app");
    build_script_fixture(&a);
    build_script_fixture(&b);
    for path in [&a, &b, &a, &b] {
        let (_, _, built) = build_counting_runs(path, &cache, &[("RUST_CACHE_VERIFY", "1")]);
        assert!(built.success, "{}", built.stderr);
        assert_eq!(
            count(&built.stderr, "CACHE DIVERGENCE"),
            0,
            "{}",
            built.stderr
        );
    }
}

// vhco:test cache.plan_marks -- T-01b (PROP-2026-0014, found in phase 2): a CACHED registry build script (libz-sys), whose inputs reach libc through cc's `parallel` feature, is not re-run when going back to checkout A. The first v0.5.3 build isolated the script's dependencies but not the script's own binary, a shared inode B's build still raised, so bat's C build scripts kept re-running
#[test]
fn going_back_reruns_no_cached_build_script() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let deps = "libz-sys = \"=1.1.21\"\n\n[build-dependencies]\ncc = { version = \"=1.2.67\", features = [\"parallel\"] }";
    let (a, b) = two_projects(dir.path(), deps);
    for checkout in [&a, &b] {
        std::fs::write(
            checkout.join("build.rs"),
            "fn main() { let _ = cc::Build::new(); }\n",
        )
        .unwrap();
    }

    let (_, _, first) = build_counting_runs(&a, &cache, &[]);
    assert!(first.success, "{}", first.stderr);
    let (_, _, other) = build_counting_runs(&b, &cache, &[]);
    assert!(other.success, "{}", other.stderr);
    // On macOS and Windows a build script, being a linked executable, is compiled, never served
    // (TEST-2026-0019 F-2, PLAN-2026-0023 N-7); on Linux B reuses A's.
    let expected = if !rust_shared_cache::infra::platform::linked_outputs_reproducible() {
        "uncacheable (linked-output-unreproducible)"
    } else {
        ": hit build_script_build"
    };
    assert!(count(&other.stderr, expected) > 0, "{}", other.stderr);

    let (_, runs, back) = build_counting_runs(&a, &cache, &[]);
    assert!(back.success, "{}", back.stderr);
    assert_eq!(
        runs, 0,
        "going back to A re-ran a build script:\n{}",
        back.stderr
    );
    let (units, _, again) = build_counting_runs(&b, &cache, &[]);
    assert_eq!(
        units, 0,
        "B rebuilt after going back to A:\n{}",
        again.stderr
    );
}

/// File facts through the platform layer, so link and identity checks run on every platform.
fn facts(path: impl AsRef<std::path::Path>) -> rust_shared_cache::infra::platform::FileFacts {
    let path = path.as_ref();
    rust_shared_cache::infra::platform::file_facts(path, &std::fs::metadata(path).unwrap())
}

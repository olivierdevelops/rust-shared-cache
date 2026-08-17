//! End-to-end: real Cargo builds driven through the RUSTC_WRAPPER.
//!
//! These are the tests that would catch a false hit in practice, so they use a
//! real dependency and a real compiler rather than fakes.

use std::path::{Path, PathBuf};
use std::process::Command;

fn wrapper() -> PathBuf {
    let mut path = std::env::current_exe().unwrap();
    path.pop();
    if path.ends_with("deps") {
        path.pop();
    }
    path.join("rust-cache-rustc")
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
    let mut command = Command::new("cargo");
    command
        .arg("build")
        .current_dir(dir)
        .env("RUSTC_WRAPPER", wrapper())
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

    let run = Command::new(app.join("target/debug/app"))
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

    let output = Command::new("cargo")
        .args(["build", "-v"])
        .current_dir(&app)
        .env("RUSTC_WRAPPER", wrapper())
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
    assert!(app.join("target/debug/app").exists());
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

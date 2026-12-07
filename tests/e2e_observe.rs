//! End-to-end: run the built binary against a real Cargo project.
//!
//! The central claim of Milestone 1 is that the observer is **inert** — running a
//! build under it must be indistinguishable from running Cargo directly. That is
//! what `e2e_observe_changes_nothing` pins down.

use std::path::{Path, PathBuf};
use std::process::Command;

mod layout;

/// The observer, which runs `cargo build` itself: the fixture's own target dir, whatever
/// the outer environment says (PROP-2026-0019 C-04; two tests sharing one target dir race).
fn observer() -> Command {
    let mut command = Command::new(binary());
    command
        .env_remove("CARGO_TARGET_DIR")
        .env_remove("CARGO_BUILD_TARGET_DIR")
        .env_remove("CARGO_BUILD_BUILD_DIR");
    command
}

fn binary() -> PathBuf {
    // Cargo's own path to the binary: test binaries moved in newer Cargo (Rust 1.100).
    PathBuf::from(env!("CARGO_BIN_EXE_cargo-shared-cache"))
}

/// A tiny crate with a dependency-free build, so the test stays fast and offline.
fn fixture(dir: &Path) {
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(
        dir.join("Cargo.toml"),
        "[package]\nname = \"fixture\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.rs"),
        "fn main() { println!(\"fixture\"); }\n",
    )
    .unwrap();
}

/// Snapshot every file under a directory as (relative path, len, mtime).
fn snapshot(root: &Path) -> Vec<(PathBuf, u64, std::time::SystemTime)> {
    let mut entries = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(read) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in read.flatten() {
            let path = entry.path();
            let Ok(meta) = entry.metadata() else { continue };
            if meta.is_dir() {
                stack.push(path);
            } else {
                entries.push((
                    path.strip_prefix(root).unwrap().to_path_buf(),
                    meta.len(),
                    meta.modified().unwrap_or(std::time::UNIX_EPOCH),
                ));
            }
        }
    }
    entries.sort();
    entries
}

// vhco:test observe.analyze_duplication -- the observer runs a real build end to end and reports duplication
#[test]
fn e2e_observe_reports_duplication() {
    let dir = tempfile::tempdir().unwrap();
    fixture(dir.path());
    let store = dir.path().join("cache");

    let output = observer()
        .arg("observe")
        .arg("--path")
        .arg(dir.path())
        .env("XDG_CACHE_HOME", &store)
        .output()
        .expect("run observer");

    assert!(
        output.status.success(),
        "observer failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Artifact observation for"), "got: {stdout}");
    assert!(stdout.contains("duplication ratio"), "got: {stdout}");
    assert!(stdout.contains("unique content"), "got: {stdout}");
}

// vhco:test observe.collect_artifacts -- THE MILESTONE 1 INVARIANT: observing changes nothing in target/ and forwards the exit code
#[test]
fn e2e_observe_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    fixture(dir.path());
    let store = dir.path().join("cache");

    // Build once directly so target/ is already warm and complete.
    let direct = layout::cargo_command()
        // Plain text: CI sets CARGO_TERM_COLOR=always, and the assertions match words.
        .env("CARGO_TERM_COLOR", "never")
        .arg("build")
        .current_dir(dir.path())
        .output()
        .expect("cargo build");
    assert!(direct.status.success());

    let before = snapshot(&dir.path().join("target"));

    let observed = observer()
        .arg("observe")
        .arg("--path")
        .arg(dir.path())
        .env("XDG_CACHE_HOME", &store)
        .output()
        .expect("run observer");
    assert!(observed.status.success());
    assert_eq!(
        observed.status.code(),
        Some(0),
        "the build's exit code is forwarded unchanged"
    );

    let after = snapshot(&dir.path().join("target"));

    assert_eq!(
        before, after,
        "the observer must not add, remove, or rewrite a single file in target/"
    );
}

// vhco:test observe.collect_artifacts -- a failing build has its non-zero exit code forwarded rather than masked
#[test]
fn e2e_forwards_failing_exit_code() {
    let dir = tempfile::tempdir().unwrap();
    fixture(dir.path());
    std::fs::write(
        dir.path().join("src/main.rs"),
        "fn main() { this is not rust }\n",
    )
    .unwrap();
    let store = dir.path().join("cache");

    let output = observer()
        .arg("observe")
        .arg("--path")
        .arg(dir.path())
        .env("XDG_CACHE_HOME", &store)
        .output()
        .expect("run observer");

    assert!(
        !output.status.success(),
        "a broken build must not report success"
    );
}

// vhco:test observe.summarize_machine -- the stats command aggregates what observe recorded
#[test]
fn e2e_stats_reports_recorded_observations() {
    let dir = tempfile::tempdir().unwrap();
    fixture(dir.path());
    let store = dir.path().join("cache");

    observer()
        .args(["observe", "--path"])
        .arg(dir.path())
        .env("XDG_CACHE_HOME", &store)
        .output()
        .expect("observe");

    let output = observer()
        .arg("stats")
        .env("XDG_CACHE_HOME", &store)
        .output()
        .expect("stats");

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Machine-wide"), "got: {stdout}");
    assert!(stdout.contains("observed project"), "got: {stdout}");
}

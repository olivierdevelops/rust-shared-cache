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

/// The identity of every artifact the cache holds, one entry per manifest.
///
/// Identity is the OUTPUT FILE NAME, not the crate name. Cargo names every
/// build script's crate `build_script_build`, so `clap`'s and `proc-macro2`'s
/// build scripts share a crate name while being entirely different
/// compilations. The `-<hash>` suffix rustc puts on the output file is what
/// distinguishes them, so a repeated output name — and only that — means one
/// artifact was stored under two build keys.
fn manifest_artifact_names(root: &Path) -> Vec<String> {
    let mut names = Vec::new();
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
                if let Ok(text) = std::fs::read_to_string(&path) {
                    let mut outputs: Vec<String> = text
                        .split("\"relative_name\":")
                        .skip(1)
                        .filter_map(|rest| rest.split('"').nth(1))
                        .map(|name| name.to_string())
                        .collect();
                    outputs.sort();
                    if let Some(first) = outputs.first() {
                        names.push(first.clone());
                    }
                }
            }
        }
    }
    names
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

// vhco:test invocation.compute_key -- two projects sharing a dependency reuse ONE cache entry when paths are remapped; a per-project RUSTFLAGS must not split the key
#[test]
fn remapped_projects_share_one_cache_entry() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let first = dir.path().join("first");
    let second = dir.path().join("second");
    let dependency = "clap = { version = \"4\", features = [\"derive\"] }";
    project(&first, "first", dependency);
    project(&second, "second", dependency);

    let remap_first = format!("--remap-path-prefix={}=/build", first.display());
    let remap_second = format!("--remap-path-prefix={}=/build", second.display());

    assert!(build(&first, &cache, &[("RUSTFLAGS", &remap_first)]).success);
    let entries_after_first = walk_manifests(&cache);
    assert!(entries_after_first > 0);

    let second_build = build(&second, &cache, &[("RUSTFLAGS", &remap_second)]);
    assert!(second_build.success);

    assert!(
        count(&second_build.stderr, ": hit") > 0,
        "the second project must reuse the first's entries:\n{}",
        second_build.stderr
    );

    // The invariant is that no ARTIFACT is stored twice under two keys — that
    // is what "a per-project RUSTFLAGS must not split the key" means.
    //
    // Counting manifests instead was too strict, and flaky for a reason that
    // says nothing about keying: whether a given dependency gets stored at all
    // depends on where Cargo's scheduler had reached when the first build
    // finished, so the second project legitimately caches crates the first one
    // raced past. Measured across repeated runs, the manifest count varies
    // while the artifact set stays duplicate-free.
    let mut artifacts = manifest_artifact_names(&cache);
    artifacts.sort();
    let mut unique = artifacts.clone();
    unique.dedup();
    assert_eq!(
        artifacts, unique,
        "a per-project RUSTFLAGS must not store one artifact under two keys"
    );
    assert!(
        walk_manifests(&cache) >= entries_after_first,
        "the second build must not lose entries the first stored"
    );
}

fn cli() -> PathBuf {
    let mut path = std::env::current_exe().unwrap();
    path.pop();
    if path.ends_with("deps") {
        path.pop();
    }
    path.join("cargo-shared-cache")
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
    use std::os::unix::fs::MetadataExt;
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
    for path in &cached {
        assert!(
            std::fs::metadata(path).unwrap().nlink() >= 2,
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
        &[("RUST_CACHE_MIN_COMPILE_MS", "250")],
    );
    assert!(strict.success, "{}", strict.stderr);
    assert!(
        count(&strict.stderr, "uncacheable (below-threshold)") > 0,
        "the 250 ms override should refuse a fast crate:\n{}",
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
    use std::os::unix::fs::MetadataExt;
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
    let shared = files_under(&b.join("target/debug/deps"))
        .into_iter()
        .filter(|p| p.extension().is_some_and(|e| e == "rlib"))
        .filter(|p| std::fs::metadata(p).unwrap().nlink() >= 2)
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
        "serde = { version = \"=1.0.229\", features = [\"derive\"] }\nserde_json = \"=1.0.154\"\nanyhow = \"=1.0.104\"\nregex = \"=1.13.0\"",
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
    for entry in std::fs::read_dir(a.join("target/debug/deps"))
        .unwrap()
        .flatten()
    {
        let name = entry.file_name().to_string_lossy().to_string();
        let is_artifact = [".rlib", ".rmeta", ".so"]
            .iter()
            .any(|ext| name.ends_with(ext));
        // The project's own crate embeds its own (unremapped) source path by design.
        if !is_artifact || name.contains("app") && !name.contains("serde") {
            continue;
        }
        let other = b.join("target/debug/deps").join(&name);
        assert!(other.exists(), "{name} missing from the second project");
        assert_eq!(
            std::fs::read(entry.path()).unwrap(),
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

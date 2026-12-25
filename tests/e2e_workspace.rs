//! End-to-end: caching the user's own crates (PROP-2026-0012, opt-in with RUST_CACHE_WORKSPACE).
//!
//! A real Cargo workspace whose crates print warnings, built through the wrapper.

use std::path::{Path, PathBuf};

mod layout;

fn wrapper() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_rust-cache-rustc"))
}

/// A package `app` (binary) with a path dependency `corelib`; both print a warning, and `app`
/// declares a dependency it never uses (Cargo 1.100 warns about that from rustc's report).
fn workspace(root: &Path) {
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::create_dir_all(root.join("corelib/src")).unwrap();
    std::fs::write(
        root.join("Cargo.toml"),
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n\
         [dependencies]\ncorelib = { path = \"corelib\" }\nitoa = \"1\"\n",
    )
    .unwrap();
    std::fs::write(
        root.join("src/main.rs"),
        "fn main() {\n    let unused = 1;\n    println!(\"{}\", corelib::value());\n}\n",
    )
    .unwrap();
    std::fs::write(
        root.join("corelib/Cargo.toml"),
        "[package]\nname = \"corelib\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    )
    .unwrap();
    std::fs::write(
        root.join("corelib/src/lib.rs"),
        "pub fn value() -> u32 {\n    let x = 5;\n    7\n}\n",
    )
    .unwrap();
}

struct Build {
    stderr: String,
    success: bool,
}

fn cargo(dir: &Path, cache: &Path, args: &[&str], env: &[(&str, &str)]) -> Build {
    let mut command = layout::cargo_command();
    command
        .args(args)
        .current_dir(dir)
        .env("RUSTC_WRAPPER", wrapper())
        .env("RUST_CACHE_NO_AUTO_GC", "1")
        .env("XDG_CACHE_HOME", cache)
        .env("RUST_CACHE_VERBOSE", "1")
        .env_remove("RUST_CACHE_WORKSPACE")
        .env_remove("RUST_CACHE_VERIFY");
    for (key, value) in env {
        command.env(key, value);
    }
    let output = command.output().expect("cargo");
    Build {
        stderr: String::from_utf8_lossy(&output.stderr).to_string(),
        success: output.status.success(),
    }
}

const LINKED_REFUSED: &str = "uncacheable (linked-output-unreproducible)";

const ON: &[(&str, &str)] = &[("RUST_CACHE_WORKSPACE", "1"), ("CARGO_INCREMENTAL", "0")];

fn build(dir: &Path, cache: &Path, env: &[(&str, &str)]) -> Build {
    let result = cargo(dir, cache, &["build"], env);
    assert!(result.success, "{}", result.stderr);
    result
}

fn clean(dir: &Path, cache: &Path) {
    assert!(cargo(dir, cache, &["clean"], &[]).success);
}

/// What the user reads: Cargo's output without its status lines (a capitalized word
/// right-aligned in 12 columns: `   Compiling`, `    Blocking`, …) and without the wrapper's.
fn messages(stderr: &str) -> Vec<&str> {
    let is_status = |line: &str| {
        line.get(..12).is_some_and(|head| {
            let word = head.trim_start();
            head.starts_with(' ')
                && word.starts_with(|c: char| c.is_ascii_uppercase())
                && word.chars().all(|c| c.is_ascii_alphabetic())
        }) && line[12..].starts_with(' ')
    };
    stderr
        .lines()
        .filter(|line| !line.starts_with("rust-cache-rustc:") && !is_status(line))
        .collect()
}

/// Own-crate entries in the cache: the entries with a diagnostics record.
fn own_entries(cache: &Path) -> usize {
    fn walk(dir: &Path, found: &mut usize) {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, found);
            } else if path.file_name().is_some_and(|n| n == "diagnostics.jsonl") {
                *found += 1;
            }
        }
    }
    let mut found = 0;
    walk(cache, &mut found);
    found
}

fn count(stderr: &str, needle: &str) -> usize {
    stderr.lines().filter(|line| line.contains(needle)).count()
}

// vhco:test cache.resolve_policy -- PROP-2026-0012 T-02: with RUST_CACHE_WORKSPACE and a non-incremental build, a rebuild after `cargo clean` restores the own crates and prints exactly the warnings the compile printed (including Cargo's own summary lines built from them); RUST_CACHE_VERIFY finds the restored own crates identical to a compile, diagnostics included
#[test]
fn own_crates_hit_with_the_same_warnings() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let app = dir.path().join("app");
    workspace(&app);

    // where linked outputs are not reproducible (macOS, Windows) the binary is refused and
    // only the library is stored
    let linked = rust_shared_cache::infra::platform::linked_outputs_reproducible();
    let first = build(&app, &cache, ON);
    if linked {
        assert_eq!(count(&first.stderr, ": miss app"), 1, "{}", first.stderr);
    } else {
        assert_eq!(count(&first.stderr, LINKED_REFUSED), 1, "{}", first.stderr);
    }
    assert!(
        count(&first.stderr, "unused variable") >= 2,
        "{}",
        first.stderr
    );
    assert_eq!(
        own_entries(&cache),
        if linked { 2 } else { 1 },
        "app (where linked outputs are cached) and corelib each stored with a record"
    );

    clean(&app, &cache);
    let second = build(&app, &cache, ON);
    assert_eq!(
        count(&second.stderr, ": hit app"),
        usize::from(linked),
        "{}",
        second.stderr
    );
    assert_eq!(
        count(&second.stderr, ": hit corelib"),
        1,
        "{}",
        second.stderr
    );
    assert_eq!(messages(&first.stderr), messages(&second.stderr));

    clean(&app, &cache);
    let verified = build(&app, &cache, &[ON[0], ON[1], ("RUST_CACHE_VERIFY", "1")]);
    assert!(
        !verified.stderr.contains("CACHE DIVERGENCE"),
        "{}",
        verified.stderr
    );
    assert_eq!(messages(&first.stderr), messages(&verified.stderr));
}

// vhco:test cache.resolve_policy -- PROP-2026-0012 T-01: an own crate compiled with -C incremental (the dev default) stays uncacheable (incremental) even with the setting on, and no own-crate entry is stored
#[test]
fn incremental_own_crates_stay_refused() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let app = dir.path().join("app");
    workspace(&app);

    let env = [("RUST_CACHE_WORKSPACE", "1"), ("CARGO_INCREMENTAL", "1")];
    let first = build(&app, &cache, &env);
    assert!(
        count(&first.stderr, "uncacheable (incremental)") >= 2,
        "{}",
        first.stderr
    );
    assert_eq!(own_entries(&cache), 0);
}

// vhco:test cache.resolve_policy -- PROP-2026-0012 T-03: the same workspace at another path misses its own crates (same path only) while its dependencies hit; an entry whose diagnostics record is gone is a miss, and is stored again with one
#[test]
fn another_path_or_a_lost_record_misses() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let a = dir.path().join("a");
    let b = dir.path().join("b");
    workspace(&a);
    workspace(&b);

    // the binary is refused where linked outputs are not reproducible; the library shows
    // the same behaviour there
    let own = if rust_shared_cache::infra::platform::linked_outputs_reproducible() {
        "app"
    } else {
        "corelib"
    };
    build(&a, &cache, ON);
    let other = build(&b, &cache, ON);
    assert_eq!(
        count(&other.stderr, &format!(": miss {own}")),
        1,
        "{}",
        other.stderr
    );
    assert_eq!(count(&other.stderr, ": hit itoa"), 1, "{}", other.stderr);

    fn remove_records(dir: &Path) {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                remove_records(&path);
            } else if path.file_name().is_some_and(|n| n == "diagnostics.jsonl") {
                std::fs::remove_file(&path).unwrap();
            }
        }
    }
    remove_records(&cache);
    clean(&a, &cache);
    let lost = build(&a, &cache, ON);
    assert_eq!(
        count(&lost.stderr, &format!(": miss {own}")),
        1,
        "{}",
        lost.stderr
    );
    assert!(
        count(&lost.stderr, "unused variable") >= 2,
        "{}",
        lost.stderr
    );
    clean(&a, &cache);
    let again = build(&a, &cache, ON);
    assert_eq!(
        count(&again.stderr, &format!(": hit {own}")),
        1,
        "{}",
        again.stderr
    );
}

// vhco:test cache.resolve_policy -- PROP-2026-0012 T-06: without RUST_CACHE_WORKSPACE (or with 0) own crates are uncacheable (workspace-local) as before, and nothing of theirs is stored
#[test]
fn without_the_setting_nothing_changes() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let app = dir.path().join("app");
    workspace(&app);

    for env in [
        &[("CARGO_INCREMENTAL", "0")][..],
        &[("CARGO_INCREMENTAL", "0"), ("RUST_CACHE_WORKSPACE", "0")][..],
    ] {
        clean(&app, &cache);
        let result = build(&app, &cache, env);
        assert!(
            count(&result.stderr, "uncacheable (workspace-local)") >= 2,
            "{}",
            result.stderr
        );
        assert_eq!(count(&result.stderr, ": hit app"), 0);
    }
    assert_eq!(own_entries(&cache), 0);
}

// vhco:test invocation.classify_invocation -- TEST-2026-0023 T-04 regression and PROP-2026-0021 R1-R3: an own library built as rlib and cdylib gets no -C extra-filename from Cargo. In the shared deps/ of Rust 1.89-1.99 it is uncacheable (no-output-suffix), so no entry takes the other crates' files; in its own Rust 1.100+ directory it is stored with only its own files and restored after cargo clean (where linked outputs are reproducible)
#[test]
fn an_own_cdylib_is_stored_only_from_its_own_directory() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let app = dir.path().join("app");
    workspace(&app);
    std::fs::write(
        app.join("corelib/Cargo.toml"),
        "[package]\nname = \"corelib\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n\
         [lib]\ncrate-type = [\"rlib\", \"cdylib\"]\n",
    )
    .unwrap();

    let first = build(&app, &cache, ON);
    let shared_dir = app.join("target/debug/deps").is_dir();
    let linked = rust_shared_cache::infra::platform::linked_outputs_reproducible();
    let refusals = count(&first.stderr, "uncacheable (no-output-suffix)");
    if shared_dir {
        // where linked outputs are refused, that refusal comes first and names the reason
        assert_eq!(refusals, usize::from(linked), "{}", first.stderr);
        if !linked {
            assert_eq!(count(&first.stderr, LINKED_REFUSED), 2, "{}", first.stderr);
        }
        // app is a linked output, which is refused where linked outputs are not reproducible
        let expected = usize::from(linked);
        assert_eq!(
            own_entries(&cache),
            expected,
            "only app is stored, where linked outputs are"
        );
    } else {
        assert_eq!(refusals, 0, "{}", first.stderr);
        if linked {
            assert_eq!(own_entries(&cache), 2, "app and corelib are stored");
            clean(&app, &cache);
            let again = build(&app, &cache, ON);
            assert_eq!(count(&again.stderr, ": hit corelib"), 1, "{}", again.stderr);
        }
    }

    fn largest_entry(dir: &Path) -> usize {
        let mut most = 0;
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                if path.file_name().is_some_and(|n| n == "files") {
                    most = most.max(std::fs::read_dir(&path).unwrap().count());
                } else {
                    most = most.max(largest_entry(&path));
                }
            }
        }
        most
    }
    assert!(
        largest_entry(&cache) <= 4,
        "an entry holds only its own outputs"
    );
}

// vhco:test cache.outputs_named_for -- PROP-2026-0021 R3 (T-04): a file not named for the crate in an unsuffixed compile's own Rust 1.100+ directory means the directory is not the compile's alone, so nothing is stored (uncacheable (no-output-suffix)) and the build still succeeds
#[test]
fn a_foreign_file_in_a_per_compile_dir_is_not_stored() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let app = dir.path().join("app");
    workspace(&app);
    let first = build(&app, &cache, ON);
    assert!(first.success, "{}", first.stderr);
    let profile = app.join("target/debug");
    if profile.join("deps").is_dir()
        || !rust_shared_cache::infra::platform::linked_outputs_reproducible()
    {
        eprintln!("skipped: needs Rust 1.100+ per-compile directories and reproducible binaries");
        return;
    }
    let before = own_entries(&cache);
    let binary = layout::output_file(&profile, "app").expect("app's output");
    let unit_dir = binary.parent().unwrap();
    assert!(unit_dir.ends_with("out"), "{}", unit_dir.display());
    std::fs::write(unit_dir.join("stray.txt"), "not rustc's").unwrap();
    // Another source: a miss in the same per-compile directory.
    std::fs::write(
        app.join("src/main.rs"),
        "fn main() {\n    let unused = 2;\n    println!(\"{}\", corelib::value());\n}\n",
    )
    .unwrap();

    let second = build(&app, &cache, ON);
    assert!(second.success, "{}", second.stderr);
    assert_eq!(count(&second.stderr, ": miss app"), 1, "{}", second.stderr);
    assert_eq!(
        count(&second.stderr, "uncacheable (no-output-suffix)"),
        1,
        "{}",
        second.stderr
    );
    assert_eq!(own_entries(&cache), before, "nothing new is stored");
}

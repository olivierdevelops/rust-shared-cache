//! End-to-end: a build script's C compiles served from the cache (PROP-2026-0020 phase 2, opt-in
//! with RUST_CACHE_C).
//!
//! A real Cargo package whose build script compiles C with the `cc` crate, routed to the wrapper as
//! `CC="rust-cache-rustc cc"` with `CC_KNOWN_WRAPPER_CUSTOM` (until cc lists rust-cache-rustc, D-1).
//! cc forwards the compiler's stderr as `cargo:warning=`, so the wrapper's verbose lines and the
//! compiler's warnings appear in Cargo's output as `warning: cfix@0.1.0: …`.

#![cfg(unix)]

use std::path::{Path, PathBuf};

fn wrapper() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_rust-cache-rustc"))
}

/// `cfix`: a binary whose build script compiles `csrc/a.c` (including `inc2/shadow.h` through the
/// search path `inc1`, `inc2`, a `__has_include` of `opt.h`, and `gen.h` generated into OUT_DIR) and
/// `csrc/w.c` (a `#warning`).
fn fixture(root: &Path, extra_build: &str) {
    for dir in ["src", "csrc", "inc1", "inc2"] {
        std::fs::create_dir_all(root.join(dir)).unwrap();
    }
    std::fs::write(
        root.join("Cargo.toml"),
        "[package]\nname = \"cfix\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n\
         [build-dependencies]\ncc = \"1\"\n",
    )
    .unwrap();
    std::fs::write(
        root.join("build.rs"),
        format!(
            "fn main() {{\n\
             let out = std::path::PathBuf::from(std::env::var(\"OUT_DIR\").unwrap());\n\
             std::fs::create_dir_all(out.join(\"include\")).unwrap();\n\
             std::fs::write(out.join(\"include/gen.h\"), \"#define GEN 30\\n\").unwrap();\n\
             cc::Build::new().file(\"csrc/a.c\").file(\"csrc/w.c\")\
             .include(\"inc1\").include(\"inc2\").include(out.join(\"include\")).compile(\"cfix\");\n\
             {extra_build}\n\
             }}\n"
        ),
    )
    .unwrap();
    std::fs::write(
        root.join("src/main.rs"),
        "extern \"C\" { fn cfix_value() -> i32; fn cfix_warned() -> i32; }\n\
         fn main() { println!(\"{}\", unsafe { cfix_value() + cfix_warned() }); }\n",
    )
    .unwrap();
    std::fs::write(
        root.join("csrc/a.c"),
        "#include \"shadow.h\"\n#include \"gen.h\"\n\
         #if __has_include(\"opt.h\")\n#include \"opt.h\"\n#else\n#define OPT 0\n#endif\n\
         int cfix_value(void) { return SHADOW + GEN + OPT; }\n",
    )
    .unwrap();
    std::fs::write(
        root.join("csrc/w.c"),
        "#warning \"cfix says hello\"\nint cfix_warned(void) { return 0; }\n",
    )
    .unwrap();
    std::fs::write(root.join("inc2/shadow.h"), "#define SHADOW 2\n").unwrap();
}

struct Build {
    stderr: String,
    output: String,
}

fn build(dir: &Path, cache: &Path, target: &Path, env: &[(&str, &str)]) -> Build {
    let mut command = std::process::Command::new("cargo");
    command
        .args(["run", "--offline"])
        .current_dir(dir)
        .env("RUSTC_WRAPPER", wrapper())
        .env("CC", format!("{} cc", wrapper().display()))
        .env("CC_KNOWN_WRAPPER_CUSTOM", "rust-cache-rustc")
        .env("CARGO_TARGET_DIR", target)
        .env("RUST_CACHE_NO_AUTO_GC", "1")
        .env("XDG_CACHE_HOME", cache)
        .env("RUST_CACHE_VERBOSE", "1")
        .env("RUST_CACHE_C", "1")
        .env_remove("RUST_CACHE_VERIFY")
        .env_remove("RUST_CACHE_WORKSPACE");
    for (key, value) in env {
        if value.is_empty() {
            command.env_remove(key);
        } else {
            command.env(key, value);
        }
    }
    let output = command.output().expect("cargo");
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    assert!(output.status.success(), "{stderr}");
    Build {
        stderr,
        output: String::from_utf8_lossy(&output.stdout).trim().to_string(),
    }
}

fn count(stderr: &str, needle: &str) -> usize {
    stderr.lines().filter(|line| line.contains(needle)).count()
}

fn setup(extra_build: &str) -> (tempfile::TempDir, PathBuf, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let app = dir.path().join("app");
    fixture(&app, extra_build);
    (dir, cache, app)
}

// vhco:test invocation.c_direct_key -- PROP-2026-0020 T-02, T-03: a second target directory restores both objects (one of them includes a header generated into OUT_DIR), replays the compiler's #warning, the program prints the same result, and RUST_CACHE_VERIFY finds the restored objects identical to a compile
#[test]
fn another_target_directory_hits_and_replays_warnings() {
    let (dir, cache, app) = setup("");
    let first = build(&app, &cache, &dir.path().join("t1"), &[]);
    assert_eq!(count(&first.stderr, "miss c:a.c"), 1, "{}", first.stderr);
    assert_eq!(count(&first.stderr, "miss c:w.c"), 1, "{}", first.stderr);
    assert_eq!(first.output, "32");

    let second = build(&app, &cache, &dir.path().join("t2"), &[]);
    assert_eq!(count(&second.stderr, "hit c:a.c"), 1, "{}", second.stderr);
    assert_eq!(count(&second.stderr, "hit c:w.c"), 1, "{}", second.stderr);
    assert_eq!(second.output, "32");
    let warning = |stderr: &str| {
        stderr
            .lines()
            .filter(|line| line.contains("cfix says hello"))
            .map(String::from)
            .collect::<Vec<_>>()
    };
    assert!(!warning(&first.stderr).is_empty(), "{}", first.stderr);
    assert_eq!(warning(&first.stderr), warning(&second.stderr));

    let verified = build(
        &app,
        &cache,
        &dir.path().join("t3"),
        &[("RUST_CACHE_VERIFY", "1")],
    );
    assert_eq!(count(&verified.stderr, "hit c:"), 2, "{}", verified.stderr);
    assert!(
        !verified.stderr.contains("CACHE DIVERGENCE"),
        "{}",
        verified.stderr
    );
}

// vhco:test cache.match_c_variant -- PROP-2026-0020 T-09: an edited header misses and is stored as a second variant; restoring the header hits the first variant again; a header added earlier in the search path (inc1 before inc2) misses and its value is used; a file named by __has_include appearing misses and its value is used
#[test]
fn header_changes_miss() {
    let (dir, cache, app) = setup("");
    let target = |n: &str| dir.path().join(n);
    build(&app, &cache, &target("t1"), &[]);

    std::fs::write(app.join("inc2/shadow.h"), "#define SHADOW 4\n").unwrap();
    let edited = build(&app, &cache, &target("t2"), &[]);
    assert_eq!(count(&edited.stderr, "miss c:a.c"), 1, "{}", edited.stderr);
    assert_eq!(edited.output, "34");

    std::fs::write(app.join("inc2/shadow.h"), "#define SHADOW 2\n").unwrap();
    let back = build(&app, &cache, &target("t3"), &[]);
    assert_eq!(count(&back.stderr, "hit c:a.c"), 1, "{}", back.stderr);
    assert_eq!(back.output, "32");

    std::fs::write(app.join("inc1/shadow.h"), "#define SHADOW 5\n").unwrap();
    let shadowed = build(&app, &cache, &target("t4"), &[]);
    assert_eq!(
        count(&shadowed.stderr, "miss c:a.c"),
        1,
        "{}",
        shadowed.stderr
    );
    assert_eq!(shadowed.output, "35");

    std::fs::write(app.join("csrc/opt.h"), "#define OPT 100\n").unwrap();
    let optional = build(&app, &cache, &target("t5"), &[]);
    assert_eq!(
        count(&optional.stderr, "miss c:a.c"),
        1,
        "{}",
        optional.stderr
    );
    assert_eq!(optional.output, "135");
}

// vhco:test cache.plan_c_variant -- PROP-2026-0020 T-09, T-02, T-01: a source using __DATE__ is compiled and not stored (c-time-macro); an object holding the target path (a -D of OUT_DIR) is not stored (c-embeds-target-path); a flag outside the allowlist is passed to the compiler untouched (c-unknown-flag); the build still succeeds and the other compiles hit in a second target directory
#[test]
fn refused_compiles_are_compiled_and_not_stored() {
    let extra = "std::fs::write(\"csrc/t.c\", \"const char *cfix_t = __DATE__;\\n\").unwrap();\n\
                 cc::Build::new().file(\"csrc/t.c\").compile(\"cfixt\");\n\
                 std::fs::write(\"csrc/p.c\", \"const char *cfix_p = OUTP;\\n\").unwrap();\n\
                 cc::Build::new().file(\"csrc/p.c\")\
                 .define(\"OUTP\", format!(\"\\\"{}\\\"\", out.display()).as_str()).compile(\"cfixp\");\n\
                 std::fs::write(\"csrc/u.c\", \"int cfix_u;\\n\").unwrap();\n\
                 cc::Build::new().file(\"csrc/u.c\").flag(\"-fstack-usage\").compile(\"cfixu\");";
    let (dir, cache, app) = setup(extra);
    let first = build(&app, &cache, &dir.path().join("t1"), &[]);
    assert_eq!(
        count(&first.stderr, "uncacheable (c-time-macro)"),
        1,
        "{}",
        first.stderr
    );
    assert_eq!(
        count(&first.stderr, "uncacheable (c-embeds-target-path)"),
        1,
        "{}",
        first.stderr
    );
    assert_eq!(
        count(&first.stderr, "uncacheable (c-unknown-flag)"),
        1,
        "{}",
        first.stderr
    );

    let second = build(&app, &cache, &dir.path().join("t2"), &[]);
    assert_eq!(count(&second.stderr, "miss c:t.c"), 1, "{}", second.stderr);
    assert_eq!(count(&second.stderr, "miss c:p.c"), 1, "{}", second.stderr);
    assert_eq!(count(&second.stderr, "hit c:a.c"), 1, "{}", second.stderr);
    assert_eq!(second.output, "32");
}

// vhco:test invocation.classify_c_invocation -- PROP-2026-0020 T-06: without RUST_CACHE_C (or with 0) a C compile runs untouched: no c: lines, nothing stored, the program works
#[test]
fn without_the_setting_nothing_changes() {
    let (dir, cache, app) = setup("");
    for (n, value) in [("t1", ""), ("t2", "0")] {
        let result = build(
            &app,
            &cache,
            &dir.path().join(n),
            &[("RUST_CACHE_C", value)],
        );
        assert_eq!(count(&result.stderr, " c:"), 0, "{}", result.stderr);
        assert_eq!(result.output, "32");
    }
    assert!(!cache.join("rust-cache/c-manifests").exists());
}

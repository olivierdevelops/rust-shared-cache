//! PROP-2026-0020 R3: the direct key of a C compile.

use rust_shared_cache::domain::c_compile::{detokenize, tokenize, TARGET_TOKEN};
use rust_shared_cache::domain::{CCompilerIdentity, CompilerFamily, EnvEntry};
use rust_shared_cache::features::invocation::{c_direct_key, classify_c_invocation};
use std::path::Path;

fn compiler() -> CCompilerIdentity {
    CCompilerIdentity {
        path: "/usr/bin/gcc-13".into(),
        family: CompilerFamily::Gcc,
        version: "gcc 13.2".into(),
        binary_hash: "aa".into(),
    }
}

fn key(call: &str, cwd: &str, source: &str, env: &[EnvEntry], target: &str) -> String {
    let args: Vec<String> = call.split_whitespace().map(String::from).collect();
    let parsed = classify_c_invocation(&args).unwrap();
    c_direct_key(
        &parsed,
        &compiler(),
        Path::new(cwd),
        source,
        env,
        Some(Path::new(target)),
    )
    .hex
}

// vhco:test invocation.c_direct_key -- the same compile in another target directory, writing another -o, has the same key; each argument, the working directory, the source digest, a keyed variable and the compiler change it
#[test]
fn the_key_ignores_only_the_target_location_and_output() {
    let a = key(
        "-O2 -I /p1/target/o/inc -c x.c -o /p1/target/o/x.o",
        "/reg/z",
        "s1",
        &[],
        "/p1/target",
    );
    let b = key(
        "-O2 -I /p2/t/o/inc -c x.c -o /p2/t/o/y.o",
        "/reg/z",
        "s1",
        &[],
        "/p2/t",
    );
    assert_eq!(a, b);
    assert_ne!(
        a,
        key(
            "-O3 -I /p1/target/o/inc -c x.c -o x.o",
            "/reg/z",
            "s1",
            &[],
            "/p1/target"
        )
    );
    assert_ne!(
        a,
        key(
            "-O2 -I /p1/target/o/inc -c x.c -o x.o",
            "/reg/y",
            "s1",
            &[],
            "/p1/target"
        )
    );
    assert_ne!(
        a,
        key(
            "-O2 -I /p1/target/o/inc -c x.c -o x.o",
            "/reg/z",
            "s2",
            &[],
            "/p1/target"
        )
    );
    let env = [EnvEntry {
        name: "CPATH".into(),
        value: Some("/x".into()),
    }];
    assert_ne!(
        a,
        key(
            "-O2 -I /p1/target/o/inc -c x.c -o x.o",
            "/reg/z",
            "s1",
            &env,
            "/p1/target"
        )
    );
    let args: Vec<String> = "-O2 -I /p1/target/o/inc -c x.c -o x.o"
        .split_whitespace()
        .map(String::from)
        .collect();
    let parsed = classify_c_invocation(&args).unwrap();
    let other = CCompilerIdentity {
        binary_hash: "bb".into(),
        ..compiler()
    };
    assert_ne!(
        a,
        c_direct_key(
            &parsed,
            &other,
            Path::new("/reg/z"),
            "s1",
            &[],
            Some(Path::new("/p1/target"))
        )
        .hex
    );
}

// vhco:test invocation.c_direct_key -- tokenising replaces only whole occurrences of the target directory (not /w/t inside /w/tx) and round-trips
#[test]
fn tokens_replace_whole_paths_only() {
    let target = Some(Path::new("/w/t"));
    assert_eq!(
        tokenize("-I/w/t/o/inc", target),
        format!("-I{TARGET_TOKEN}/o/inc")
    );
    assert_eq!(tokenize("/w/tx/inc", target), "/w/tx/inc");
    assert_eq!(
        tokenize("-ffile-prefix-map=/w/t=/m", target),
        format!("-ffile-prefix-map={TARGET_TOKEN}=/m")
    );
    assert_eq!(
        detokenize(&tokenize("/w/t/a /w/t", target), target),
        "/w/t/a /w/t"
    );
    assert_eq!(tokenize("/w/t/a", None), "/w/t/a");
}

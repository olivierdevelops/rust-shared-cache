//! PROP-2026-0020 R2, R12: which C calls are plain compiles the cache may serve.

use rust_shared_cache::domain::UncacheableReason;
use rust_shared_cache::features::invocation::classify_c_invocation;

fn args(text: &str) -> Vec<String> {
    text.split_whitespace().map(String::from).collect()
}

// vhco:test invocation.classify_c_invocation -- the flags of the corpus's plain compiles (TEST-2026-0024) are accepted; -o is not keyed, include directories and search-affecting flags are collected, the language comes from the extension or -x
#[test]
fn corpus_shapes_are_plain_compiles() {
    let parsed = classify_c_invocation(&args(
        "-O3 -ffunction-sections -fdata-sections -fPIC -gdwarf-4 -fno-omit-frame-pointer -m64 -march=x86-64 \
         -I include -I/t/out/include -isystem /sys -Wall -Wextra -Wno-missing-braces -std=c99 -pipe -w \
         -fvisibility=hidden -funroll-loops -g3 -DNDEBUG -D X=1 -o /t/out/abc-a.o -c src/a.c",
    ))
    .unwrap();
    assert_eq!(parsed.source, "src/a.c");
    assert_eq!(parsed.output, "/t/out/abc-a.o");
    assert_eq!(parsed.language, "c");
    assert_eq!(
        parsed.include_dirs,
        vec!["include", "/t/out/include", "/sys"]
    );
    assert!(!parsed
        .keyed_args
        .iter()
        .any(|a| a.contains("abc-a.o") || a == "-o"));
    assert!(parsed.search_args.contains(&"-m64".to_string()));
    let cxx = classify_c_invocation(&args("-c x.cpp -o x.o")).unwrap();
    assert_eq!(cxx.language, "c++");
    let forced = classify_c_invocation(&args("-x c++ -c x.c -o x.o")).unwrap();
    assert_eq!(forced.language, "c++");
    assert!(classify_c_invocation(&args("-c x.c -ox.o")).is_ok());
}

// vhco:test invocation.classify_c_invocation -- every refusal has its reason: no -c, -E, -S (c-link); no or two sources (c-multiple-sources); -M* (c-dependency-file); a flag outside the allowlist, a non-C source, -x assembler (c-unknown-flag); no -o (c-link)
#[test]
fn refusals_name_their_reason() {
    use UncacheableReason::*;
    for (call, reason) in [
        ("x.o -o x", CLink),
        ("-E -c x.c -o x.o", CLink),
        ("-S -c x.c -o x.s", CLink),
        ("-c x.c", CLink),
        ("-c a.c b.c -o x.o", CMultipleSources),
        ("-c -o x.o", CMultipleSources),
        ("-MD -c x.c -o x.o", CDependencyFile),
        ("-c x.c -o x.o -MF x.d", CDependencyFile),
        ("-fstack-usage -c x.c -o x.o", CUnknownFlag),
        ("-fprofile-generate -c x.c -o x.o", CUnknownFlag),
        ("-grecord-gcc-switches -c x.c -o x.o", CUnknownFlag),
        ("-gsplit-dwarf -c x.c -o x.o", CUnknownFlag),
        ("-Wl,--as-needed -c x.c -o x.o", CUnknownFlag),
        ("-include pre.h -c x.c -o x.o", CUnknownFlag),
        ("-v -c x.c -o x.o", CUnknownFlag),
        ("@args -c x.c -o x.o", CUnknownFlag),
        ("-c x.S -o x.o", CUnknownFlag),
        ("-x assembler -c x.c -o x.o", CUnknownFlag),
        ("-c x.c -o", CUnknownFlag),
    ] {
        assert_eq!(
            classify_c_invocation(&args(call)).err(),
            Some(reason),
            "{call}"
        );
    }
}

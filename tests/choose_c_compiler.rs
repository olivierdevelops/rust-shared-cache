//! PROP-2026-0022 T-05 (pure part): the command a stand-in compiler runs.

use rust_shared_cache::features::invocation::choose_c_compiler;

fn choose(value: Option<&str>) -> Vec<String> {
    choose_c_compiler(value, false, "cc")
}

// vhco:test invocation.choose_c_compiler -- the user's CC is run, split as the cc crate splits it; unset or blank means the default
#[test]
fn the_users_compiler_or_the_default() {
    assert_eq!(choose(None), ["cc"]);
    assert_eq!(choose(Some("")), ["cc"]);
    assert_eq!(choose(Some("  ")), ["cc"]);
    assert_eq!(choose(Some("clang")), ["clang"]);
    assert_eq!(choose(Some(" gcc  -m32 ")), ["gcc", "-m32"]);
    assert_eq!(choose(Some("ccache gcc")), ["ccache", "gcc"]);
    assert_eq!(choose_c_compiler(None, false, "c++"), ["c++"]);
}

// vhco:test invocation.choose_c_compiler -- an existing file is one word, spaces included
#[test]
fn an_existing_file_is_not_split() {
    assert_eq!(
        choose_c_compiler(Some("/opt/my tools/gcc"), true, "cc"),
        ["/opt/my tools/gcc"]
    );
}

// vhco:test invocation.choose_c_compiler -- this tool's own programs are never chosen, so a stand-in cannot start itself
#[test]
fn never_itself() {
    for own in [
        "/b/rust-cache-cc",
        "rust-cache-cc",
        "rust-cache-cxx",
        "rust-cache-rustc",
        "/b/rust-cache-cc rust-cache-rustc",
    ] {
        assert_eq!(choose(Some(own)), ["cc"], "{own}");
    }
    assert_eq!(
        choose_c_compiler(Some("/b/rust-cache-cc"), true, "cc"),
        ["cc"]
    );
    assert_eq!(
        choose(Some("rust-cache-rustc clang -m32")),
        ["clang", "-m32"]
    );
    assert_eq!(choose(Some("rust-cache-ccx")), ["rust-cache-ccx"]);
}

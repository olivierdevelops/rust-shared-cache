use rust_shared_cache::domain::{OutputFile, OutputRole};
use rust_shared_cache::features::cache::outputs_named_for;

fn files(names: &[&str]) -> Vec<OutputFile> {
    names
        .iter()
        .map(|name| OutputFile {
            role: OutputRole::from_name(name),
            relative_name: (*name).to_string(),
            size: 1,
            mode: 0o644,
            digest: String::new(),
        })
        .collect()
}

// vhco:test cache.outputs_named_for -- PROP-2026-0021 R3: the files rustc names from the crate (binary, dep-info, Linux and Windows libraries, debug files) pass; one file named otherwise, or an empty crate name, refuses the store
#[test]
fn only_files_named_for_the_crate_pass() {
    for (crate_name, names) in [
        ("app", &["app", "app.d"][..]),
        ("app", &["app.exe", "app.pdb", "app.d"][..]),
        (
            "build_script_build",
            &["build_script_build", "build_script_build.d"][..],
        ),
        (
            "corelib",
            &["libcorelib.so", "libcorelib.a", "corelib.d"][..],
        ),
        (
            "corelib",
            &[
                "corelib.dll",
                "corelib.dll.lib",
                "corelib.lib",
                "corelib.pdb",
            ][..],
        ),
        ("app", &[][..]),
    ] {
        assert!(
            outputs_named_for(crate_name, &files(names)),
            "{crate_name} {names:?}"
        );
    }
    for (crate_name, names) in [
        ("app", &["app", "stray.txt"][..]),
        ("app", &["app", "libother-1234.rlib"][..]),
        ("corelib", &["libcorelib.so", "lib"][..]),
        ("", &["app"][..]),
    ] {
        assert!(
            !outputs_named_for(crate_name, &files(names)),
            "{crate_name} {names:?}"
        );
    }
}

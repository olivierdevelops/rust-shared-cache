mod support;

use rust_shared_cache::features::invocation::parse_invocation;
use support::TestRegistry;

fn argv(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

// vhco:test invocation.parse_invocation -- -vV marks a capability probe, which must never be cached
#[test]
fn probe_detected_from_version_flag() {
    let parsed = parse_invocation(&argv(&["-vV"]), &TestRegistry);
    assert!(parsed.is_probe);
}

// vhco:test invocation.parse_invocation -- any --print form marks a probe
#[test]
fn probe_detected_from_print_flag() {
    for flag in ["--print=cfg", "--print", "--print=file-names"] {
        let parsed = parse_invocation(&argv(&[flag, "x"]), &TestRegistry);
        assert!(parsed.is_probe, "{flag} should mark a probe");
    }
}

// vhco:test invocation.parse_invocation -- reading source from stdin marks a probe
#[test]
fn probe_detected_from_stdin_input() {
    let parsed = parse_invocation(&argv(&["-", "--crate-name", "x"]), &TestRegistry);
    assert!(parsed.is_probe);
}

// vhco:test invocation.parse_invocation -- the fields that identify a compilation are extracted into typed form
#[test]
fn extracts_roles() {
    let parsed = parse_invocation(
        &argv(&[
            "--crate-name",
            "serde",
            "--crate-type",
            "lib",
            "--emit",
            "dep-info,metadata,link",
            "-C",
            "metadata=abc123",
            "-C",
            "extra-filename=-def456",
            "--out-dir",
            "/p/target/debug/deps",
            "--target",
            "x86_64-unknown-linux-gnu",
            "/src/lib.rs",
        ]),
        &TestRegistry,
    );

    assert_eq!(parsed.crate_name, "serde");
    assert_eq!(parsed.crate_types, vec!["lib"]);
    assert_eq!(parsed.emit, vec!["dep-info", "metadata", "link"]);
    assert_eq!(parsed.metadata, "abc123");
    assert_eq!(parsed.extra_filename, "-def456");
    assert_eq!(parsed.out_dir.to_str().unwrap(), "/p/target/debug/deps");
    assert_eq!(parsed.target.as_deref(), Some("x86_64-unknown-linux-gnu"));
    assert_eq!(parsed.sources.len(), 1);
    assert!(parsed.unknown_flags.is_empty());
}

// vhco:test invocation.parse_invocation -- an unrecognised flag is recorded rather than ignored, so classification can refuse to cache
#[test]
fn unknown_flag_is_recorded() {
    let parsed = parse_invocation(
        &argv(&["--crate-name", "x", "-Zsome-future-flag", "/src/lib.rs"]),
        &TestRegistry,
    );
    assert_eq!(parsed.unknown_flags, vec!["-Zsome-future-flag"]);
}

// vhco:test invocation.parse_invocation -- -C incremental is detected, because incremental state is project-local and must never be cached
#[test]
fn incremental_is_detected() {
    let parsed = parse_invocation(
        &argv(&[
            "--crate-name",
            "x",
            "-C",
            "incremental=/p/target/debug/incremental",
        ]),
        &TestRegistry,
    );
    assert!(parsed.has_incremental);
}

// vhco:test invocation.parse_invocation -- --flag=value and --flag value forms parse identically
#[test]
fn inline_and_separate_values_agree() {
    let inline = parse_invocation(&argv(&["--crate-name=serde"]), &TestRegistry);
    let separate = parse_invocation(&argv(&["--crate-name", "serde"]), &TestRegistry);
    assert_eq!(inline.crate_name, separate.crate_name);
}

// vhco:test invocation.parse_invocation -- an --extern's path is captured so its contents can be digested into the key
#[test]
fn extern_paths_are_captured() {
    let parsed = parse_invocation(
        &argv(&["--extern", "serde=/p/target/debug/deps/libserde.rlib"]),
        &TestRegistry,
    );
    assert_eq!(parsed.externs.len(), 1);
    assert!(parsed.externs[0]
        .path
        .to_string_lossy()
        .ends_with("libserde.rlib"));
    // The crate NAME is retained too: it is how source refers to the dependency,
    // so two invocations that swap which file each name points at differ.
    assert_eq!(parsed.externs[0].name, "serde");
}

// vhco:test invocation.parse_invocation -- a flag value is never mistaken for a source path
#[test]
fn flag_values_are_not_treated_as_sources() {
    let parsed = parse_invocation(
        &argv(&["--out-dir", "/p/deps", "--crate-name", "x", "/src/lib.rs"]),
        &TestRegistry,
    );
    assert_eq!(parsed.sources.len(), 1, "only lib.rs is a source");
    assert!(parsed.sources[0].to_string_lossy().ends_with("lib.rs"));
}

// vhco:test invocation.parse_invocation -- PROP-2026-0019 T-01: Cargo 1.100's --force-warn is a known flag in both spellings, so the invocation stays cacheable; a look-alike is still unknown
#[test]
fn force_warn_is_known() {
    let parsed = parse_invocation(
        &argv(&[
            "--crate-name",
            "x",
            "--force-warn=unused_crate_dependencies",
            "--force-warn",
            "dead_code",
            "--json=diagnostic-rendered-ansi,artifacts,future-incompat,unused-externs-silent",
            "/src/lib.rs",
        ]),
        &TestRegistry,
    );
    assert!(
        parsed.unknown_flags.is_empty(),
        "{:?}",
        parsed.unknown_flags
    );
    let parsed = parse_invocation(
        &argv(&[
            "--crate-name",
            "x",
            "--force-warnx=dead_code",
            "/src/lib.rs",
        ]),
        &TestRegistry,
    );
    assert_eq!(parsed.unknown_flags.len(), 1, "{:?}", parsed.unknown_flags);
}

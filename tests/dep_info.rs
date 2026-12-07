//! PROP-2026-0005 C-01 — the dep-info protocol a restored hit writes for Cargo.
//!
//! T-02 renders, T-03 reads (with real rustc 1.96.0 output as the oracle) and
//! T-04 publishes. PLANT: before v0.3.8 the wrapper wrote no `# env-dep:`
//! records at all, so every environment case below had no counterpart.

use rust_shared_cache::domain::{DepInfoError, EnvEntry};
use rust_shared_cache::features::closure::{render_dep_info, DepInfoReader, DepInfoWriter};
use rust_shared_cache::infra::{FsDepInfoReader, FsDepInfoWriter};
use std::path::{Path, PathBuf};
use std::process::Command;

fn paths(list: &[&str]) -> Vec<PathBuf> {
    list.iter().map(PathBuf::from).collect()
}

fn set(name: &str, value: &str) -> EnvEntry {
    EnvEntry {
        name: name.into(),
        value: Some(value.into()),
    }
}

fn unset(name: &str) -> EnvEntry {
    EnvEntry {
        name: name.into(),
        value: None,
    }
}

// ---------------------------------------------------------------- T-02

// vhco:test closure.render_dep_info -- one rule per output (the .d included), then a bare rule per source, then the environment records Cargo compares on its next build
#[test]
fn renders_rules_sources_and_environment() {
    let text = render_dep_info(
        &paths(&["out/libdemo.rlib", "out/libdemo.rmeta", "out/demo.d"]),
        &paths(&["src/lib.rs", "src/a.rs"]),
        &[set("MODE", "alpha")],
    )
    .unwrap();
    assert_eq!(
        text,
        "out/libdemo.rlib: src/lib.rs src/a.rs\n\
         out/libdemo.rmeta: src/lib.rs src/a.rs\n\
         out/demo.d: src/lib.rs src/a.rs\n\
         \n\
         src/lib.rs:\n\
         src/a.rs:\n\
         \n\
         # env-dep:MODE=alpha\n"
    );
}

// vhco:test closure.render_dep_info -- a compilation that read no environment gets no environment section
#[test]
fn no_environment_means_no_records() {
    let text = render_dep_info(&paths(&["o.rlib"]), &paths(&["s.rs"]), &[]).unwrap();
    assert_eq!(text, "o.rlib: s.rs\n\ns.rs:\n");
}

// vhco:test closure.render_dep_info -- unset is the bare name and empty is NAME=, because option_env! gives None and Some("") for them
#[test]
fn unset_and_empty_render_differently() {
    let text = render_dep_info(
        &paths(&["o"]),
        &paths(&["s.rs"]),
        &[unset("UNSET"), set("EMPTY", "")],
    )
    .unwrap();
    assert!(
        text.ends_with("# env-dep:EMPTY=\n# env-dep:UNSET\n"),
        "{text}"
    );
}

// vhco:test closure.render_dep_info -- records are sorted by name, whatever order rustc reported them in
#[test]
fn environment_is_sorted_by_name() {
    let text = render_dep_info(
        &paths(&["o"]),
        &paths(&["s.rs"]),
        &[set("B", "2"), set("A", "1"), set("C", "3")],
    )
    .unwrap();
    assert!(
        text.ends_with("# env-dep:A=1\n# env-dep:B=2\n# env-dep:C=3\n"),
        "{text}"
    );
}

// vhco:test closure.render_dep_info -- backslash, LF and CR are escaped as rustc escapes them; '=' and trailing spaces are kept verbatim
#[test]
fn environment_text_is_escaped_like_rustc() {
    let text = render_dep_info(
        &paths(&["o"]),
        &paths(&["s.rs"]),
        &[set("X", "a\\b\nc\rd = e  ")],
    )
    .unwrap();
    assert!(
        text.ends_with("# env-dep:X=a\\\\b\\nc\\rd = e  \n"),
        "{text:?}"
    );
}

// vhco:test closure.render_dep_info -- identical duplicates collapse; one name with two values is refused, never resolved by picking one
#[test]
fn duplicate_environment_names() {
    let text = render_dep_info(
        &paths(&["o"]),
        &paths(&["s.rs"]),
        &[set("A", "1"), set("A", "1")],
    )
    .unwrap();
    assert_eq!(text.matches("env-dep:A").count(), 1);
    assert_eq!(
        render_dep_info(
            &paths(&["o"]),
            &paths(&["s.rs"]),
            &[set("A", "1"), set("A", "2")]
        ),
        Err(DepInfoError::InvalidEnvironment)
    );
    assert_eq!(
        render_dep_info(
            &paths(&["o"]),
            &paths(&["s.rs"]),
            &[set("A", "1"), unset("A")]
        ),
        Err(DepInfoError::InvalidEnvironment)
    );
}

// vhco:test closure.render_dep_info -- names that cannot round-trip (empty, containing '=' or NUL) and values containing NUL are refused
#[test]
fn invalid_environment_is_refused() {
    for bad in [
        set("", "v"),
        set("A=B", "v"),
        set("A\0", "v"),
        set("A", "v\0"),
    ] {
        assert_eq!(
            render_dep_info(
                &paths(&["o"]),
                &paths(&["s.rs"]),
                std::slice::from_ref(&bad)
            ),
            Err(DepInfoError::InvalidEnvironment),
            "{bad:?}"
        );
    }
}

// vhco:test closure.render_dep_info -- spaces in paths are escaped as '\ '; sources and outputs are deduplicated in first-occurrence order
#[test]
fn paths_escape_spaces_and_deduplicate() {
    let text = render_dep_info(
        &paths(&["out dir/o", "out dir/o"]),
        &paths(&["my src/a.rs", "b.rs", "my src/a.rs"]),
        &[],
    )
    .unwrap();
    assert_eq!(
        text,
        "out\\ dir/o: my\\ src/a.rs b.rs\n\nmy\\ src/a.rs:\nb.rs:\n"
    );
}

// vhco:test closure.render_dep_info -- every character rustc and Cargo cannot share an escape for is refused, as are empty paths and empty lists; on Windows backslash separators and the drive colon are representable (PROP-2026-0017 C-07)
#[test]
fn unrepresentable_paths_are_refused() {
    let platform_bad: &[&str] = if cfg!(windows) {
        &["a:b", "C:", "a\\"]
    } else {
        &["a:b", "a\\b"]
    };
    for bad in ["", "a\0b", "a\nb", "a\rb", "a\tb", "a#b", "a$b"]
        .iter()
        .chain(platform_bad)
    {
        let bad = *bad;
        assert_eq!(
            render_dep_info(&paths(&[bad]), &paths(&["s.rs"]), &[]),
            Err(DepInfoError::InvalidPath),
            "output {bad:?}"
        );
        assert_eq!(
            render_dep_info(&paths(&["o"]), &paths(&[bad]), &[]),
            Err(DepInfoError::InvalidPath),
            "source {bad:?}"
        );
    }
    assert_eq!(
        render_dep_info(&[], &paths(&["s.rs"]), &[]),
        Err(DepInfoError::InvalidPath)
    );
    assert_eq!(
        render_dep_info(&paths(&["o"]), &[], &[]),
        Err(DepInfoError::InvalidPath)
    );
}

// ---------------------------------------------------------------- T-03

fn read(text: &str) -> Option<rust_shared_cache::features::closure::DepInfo> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("x.d");
    std::fs::write(&path, text).unwrap();
    FsDepInfoReader.read(&path)
}

// vhco:test closure.render_dep_info -- ORACLE: real rustc 1.96.0 writes the escaped environment; the reader decodes exactly the values rustc was given, trailing spaces and an empty value included
#[test]
fn reader_decodes_real_rustc_output() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("lib.rs"),
        "pub const A: &str = env!(\"DEPINFO_A\");\n\
         pub const B: Option<&str> = option_env!(\"DEPINFO_B\");\n\
         pub const C: Option<&str> = option_env!(\"DEPINFO_C\");\n",
    )
    .unwrap();
    let tricky = "a\\b\nc\rd = e  ";
    let status = Command::new("rustc")
        .args([
            "--crate-type",
            "lib",
            "--crate-name",
            "oracle",
            "--emit=dep-info,metadata",
        ])
        .arg("--out-dir")
        .arg(dir.path())
        .arg(dir.path().join("lib.rs"))
        .env("DEPINFO_A", tricky)
        .env("DEPINFO_B", "")
        .env_remove("DEPINFO_C")
        .status()
        .unwrap();
    assert!(status.success());
    let info = FsDepInfoReader
        .read(&dir.path().join("oracle.d"))
        .expect("rustc's own dep-info must parse");
    let mut env = info.env.clone();
    env.sort_by(|a, b| a.name.cmp(&b.name));
    assert_eq!(
        env,
        vec![
            set("DEPINFO_A", tricky),
            set("DEPINFO_B", ""),
            unset("DEPINFO_C")
        ]
    );
    assert_eq!(info.paths, vec![dir.path().join("lib.rs")]);
}

// vhco:test closure.render_dep_info -- what the renderer writes, the reader reads back unchanged
#[test]
fn render_then_read_round_trips() {
    let env = vec![set("A", "x\\y\nz "), set("B", ""), unset("C")];
    let text = render_dep_info(&paths(&["o"]), &paths(&["my src/a.rs"]), &env).unwrap();
    let info = read(&text).unwrap();
    assert_eq!(info.env, env);
    assert_eq!(info.paths, paths(&["my src/a.rs"]));
}

// vhco:test closure.render_dep_info -- an escape rustc never writes, a dangling backslash, an empty name or conflicting values make the WHOLE record unusable rather than partly read
#[test]
fn corrupt_environment_records_are_refused_whole() {
    for bad in [
        "s.rs:\n\n# env-dep:A=x\\ty\n",
        "s.rs:\n\n# env-dep:A=x\\\n",
        "s.rs:\n\n# env-dep:=x\n",
        "s.rs:\n\n# env-dep:A=1\n# env-dep:A=2\n",
    ] {
        assert!(read(bad).is_none(), "{bad:?}");
    }
    // Identical repeats are harmless.
    assert_eq!(
        read("s.rs:\n\n# env-dep:A=1\n# env-dep:A=1\n")
            .unwrap()
            .env
            .len(),
        1
    );
}

// vhco:test closure.render_dep_info -- trailing spaces in a value are significant and survive reading
#[test]
fn reader_keeps_trailing_spaces() {
    assert_eq!(
        read("# env-dep:A=v  \n").unwrap().env,
        vec![set("A", "v  ")]
    );
}

// ---------------------------------------------------------------- T-04

fn leftovers(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().to_string())
        .filter(|name| name.starts_with(".rust-cache-depinfo-"))
        .collect()
}

// vhco:test closure.render_dep_info -- the writer replaces an existing file with the complete new text and leaves no scratch file behind
#[test]
fn writer_replaces_atomically_and_cleans_up() {
    let dir = tempfile::tempdir().unwrap();
    let destination = dir.path().join("demo.d");
    std::fs::write(&destination, "old").unwrap();
    FsDepInfoWriter.write(&destination, "new text\n").unwrap();
    assert_eq!(std::fs::read_to_string(&destination).unwrap(), "new text\n");
    assert!(leftovers(dir.path()).is_empty());
}

// vhco:test closure.render_dep_info -- a symlink at the destination is replaced as a directory entry; the file it pointed at is untouched
#[cfg(unix)]
#[test]
fn writer_replaces_a_destination_symlink_not_its_target() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("elsewhere.txt");
    std::fs::write(&target, "precious").unwrap();
    let destination = dir.path().join("demo.d");
    std::os::unix::fs::symlink(&target, &destination).unwrap();
    FsDepInfoWriter.write(&destination, "new").unwrap();
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "precious");
    assert!(!std::fs::symlink_metadata(&destination)
        .unwrap()
        .file_type()
        .is_symlink());
    assert_eq!(std::fs::read_to_string(&destination).unwrap(), "new");
}

// vhco:test closure.render_dep_info -- a missing parent is an error; the writer never creates directories
#[test]
fn writer_does_not_create_directories() {
    let dir = tempfile::tempdir().unwrap();
    let destination = dir.path().join("absent/demo.d");
    assert!(FsDepInfoWriter.write(&destination, "x").is_err());
    assert!(!dir.path().join("absent").exists());
}

// vhco:test closure.render_dep_info -- a rename that fails (the destination is a directory) returns an error and removes only the scratch file this write created
#[test]
fn writer_failure_removes_its_own_scratch() {
    let dir = tempfile::tempdir().unwrap();
    let destination = dir.path().join("demo.d");
    std::fs::create_dir(&destination).unwrap();
    std::fs::write(destination.join("keep"), "inside").unwrap();
    assert!(FsDepInfoWriter.write(&destination, "x").is_err());
    assert!(leftovers(dir.path()).is_empty());
    assert_eq!(
        std::fs::read_to_string(destination.join("keep")).unwrap(),
        "inside"
    );
}

// vhco:test closure.render_dep_info -- concurrent writes to independent destinations in one directory each publish their own complete text
#[test]
fn concurrent_writers_do_not_interfere() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    let handles: Vec<_> = (0..16)
        .map(|n| {
            let root = root.clone();
            std::thread::spawn(move || {
                for round in 0..20 {
                    let text = format!("writer {n} round {round}\n").repeat(200);
                    FsDepInfoWriter
                        .write(&root.join(format!("{n}.d")), &text)
                        .unwrap();
                }
            })
        })
        .collect();
    for handle in handles {
        handle.join().unwrap();
    }
    for n in 0..16 {
        assert_eq!(
            std::fs::read_to_string(root.join(format!("{n}.d"))).unwrap(),
            format!("writer {n} round 19\n").repeat(200)
        );
    }
    assert!(leftovers(&root).is_empty());
}

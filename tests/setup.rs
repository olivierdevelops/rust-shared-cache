//! PROP-2026-0009 T-01..T-06: `cargo shared-cache enable` / `disable` edit only
//! `build.rustc-wrapper` in `$CARGO_HOME/config.toml`, and refuse anything unsafe.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

mod layout;

fn bin_dir() -> PathBuf {
    // Cargo's own path to the binary: test binaries moved in newer Cargo (Rust 1.100).
    PathBuf::from(env!("CARGO_BIN_EXE_cargo-shared-cache"))
        .parent()
        .unwrap()
        .to_path_buf()
}

fn cli() -> PathBuf {
    bin_dir().join("cargo-shared-cache")
}

fn wrapper() -> String {
    bin_dir()
        .join(format!("rust-cache-rustc{}", std::env::consts::EXE_SUFFIX))
        .to_string_lossy()
        .to_string()
}

/// The wrapper as the config holds it: a TOML basic string, or a literal string when the path has
/// backslashes (Windows), as toml_edit writes it.
fn wrapper_toml() -> String {
    let path = wrapper();
    if path.contains('\\') {
        format!("'{path}'")
    } else {
        format!("\"{path}\"")
    }
}

struct Run {
    code: i32,
    stdout: String,
    stderr: String,
}

fn run(cargo_home: &Path, args: &[&str], env: &[(&str, &str)]) -> Run {
    let mut command = Command::new(cli());
    command
        .arg("shared-cache")
        .args(args)
        .env("CARGO_HOME", cargo_home)
        .env("XDG_CACHE_HOME", cargo_home.join("xdg-cache"))
        .env_remove("RUSTC_WRAPPER")
        .env_remove("CARGO_BUILD_RUSTC_WRAPPER");
    for (key, value) in env {
        command.env(key, value);
    }
    let output: Output = command.output().unwrap();
    Run {
        code: output.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&output.stdout).to_string(),
        stderr: String::from_utf8_lossy(&output.stderr).to_string(),
    }
}

fn config(home: &Path) -> PathBuf {
    home.join("config.toml")
}

// vhco:test setup.plan_enable -- T-01: enable with no config creates it, and a following cargo build runs through the wrapper with no RUSTC_WRAPPER in the environment
#[cfg(unix)]
#[test]
fn enable_creates_config_and_cargo_uses_the_wrapper() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("cargo-home");
    std::fs::create_dir_all(&home).unwrap();
    // Reuse the machine's downloaded crates so the build needs no network.
    let real_home = std::env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap()).join(".cargo"));
    std::os::unix::fs::symlink(real_home.join("registry"), home.join("registry")).unwrap();

    let result = run(&home, &["enable"], &[]);
    assert_eq!(result.code, 0, "{}", result.stderr);
    let path = config(&home);
    assert_eq!(
        result.stdout,
        format!(
            "enabled: build.rustc-wrapper = \"{}\" in {}\nundo with: cargo shared-cache disable\n",
            wrapper(),
            path.display()
        )
    );
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("[build]"), "{text}");
    assert!(
        text.contains(&format!("rustc-wrapper = {}", wrapper_toml())),
        "{text}"
    );
    assert!(!home.join("config.toml.rust-shared-cache.bak").exists());

    let app = dir.path().join("app");
    std::fs::create_dir_all(app.join("src")).unwrap();
    std::fs::write(
        app.join("Cargo.toml"),
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\nanyhow = \"1\"\n",
    )
    .unwrap();
    std::fs::write(app.join("src/main.rs"), "fn main() {}\n").unwrap();
    let build = layout::cargo_command()
        // Plain text: CI sets CARGO_TERM_COLOR=always, and the assertions match words.
        .env("CARGO_TERM_COLOR", "never")
        .arg("build")
        .current_dir(&app)
        .env("CARGO_HOME", &home)
        .env("CARGO_NET_OFFLINE", "true")
        .env("XDG_CACHE_HOME", dir.path().join("cache"))
        .env("RUST_CACHE_VERBOSE", "1")
        .env("RUST_CACHE_NO_AUTO_GC", "1")
        .env_remove("RUSTC_WRAPPER")
        .env_remove("CARGO_BUILD_RUSTC_WRAPPER")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&build.stderr);
    assert!(build.status.success(), "{stderr}");
    assert!(
        stderr.contains("rust-cache-rustc: miss anyhow"),
        "cargo did not run the wrapper configured by enable:\n{stderr}"
    );
}

const EXISTING: &str =
    "# my settings\n[net]\nretry = 5 # keep\n\n[build]\njobs = 4\n\n[alias]\nb = \"build\"\n";

// vhco:test setup.plan_enable -- T-02: enable keeps every other byte, backs the file up, and a second run writes nothing
#[test]
fn enable_preserves_config_and_is_idempotent() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    std::fs::write(config(home), EXISTING).unwrap();

    let first = run(home, &["enable"], &[]);
    assert_eq!(first.code, 0, "{}", first.stderr);
    let text = std::fs::read_to_string(config(home)).unwrap();
    let expected = EXISTING.replace(
        "jobs = 4\n",
        &format!("jobs = 4\nrustc-wrapper = {}\n", wrapper_toml()),
    );
    assert_eq!(text, expected, "only the one key may change");
    assert_eq!(
        std::fs::read_to_string(home.join("config.toml.rust-shared-cache.bak")).unwrap(),
        EXISTING
    );

    let modified = std::fs::metadata(config(home)).unwrap().modified().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(20));
    let second = run(home, &["enable"], &[]);
    assert_eq!(second.code, 0);
    assert_eq!(
        second.stdout,
        format!("already enabled in {}\n", config(home).display())
    );
    assert_eq!(
        std::fs::metadata(config(home)).unwrap().modified().unwrap(),
        modified,
        "an idempotent enable must not rewrite the file"
    );
}

// vhco:test setup.plan_enable -- T-03: another wrapper is never replaced without --force; with --force it is, and the old value is printed
#[test]
fn enable_refuses_a_foreign_wrapper_without_force() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let original = "[build]\nrustc-wrapper = \"sccache\"\n";
    std::fs::write(config(home), original).unwrap();

    let refused = run(home, &["enable"], &[]);
    assert_eq!(refused.code, 1);
    assert_eq!(
        refused.stderr,
        format!(
            "error: build.rustc-wrapper is already set to \"sccache\" in {}; rerun with --force to replace it\n",
            config(home).display()
        )
    );
    assert_eq!(std::fs::read_to_string(config(home)).unwrap(), original);

    let forced = run(home, &["enable", "--force"], &[]);
    assert_eq!(forced.code, 0, "{}", forced.stderr);
    assert!(
        forced
            .stdout
            .contains("replaced previous value \"sccache\"\n"),
        "{}",
        forced.stdout
    );
    assert_eq!(
        std::fs::read_to_string(config(home)).unwrap(),
        format!("[build]\nrustc-wrapper = {}\n", wrapper_toml())
    );

    // An older install of this tool is replaced without --force.
    std::fs::write(
        config(home),
        "[build]\nrustc-wrapper = \"/old/bin/rust-cache-rustc\"\n",
    )
    .unwrap();
    let upgraded = run(home, &["enable"], &[]);
    assert_eq!(upgraded.code, 0, "{}", upgraded.stderr);
    assert!(upgraded
        .stdout
        .contains("replaced previous value \"/old/bin/rust-cache-rustc\""));
}

// vhco:test setup.plan_disable -- T-04: disable removes only this tool's key (and an emptied [build]), refuses a foreign one, and is a no-op when unset
#[test]
fn disable_removes_only_this_tools_setting() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();

    let absent = run(home, &["disable"], &[]);
    assert_eq!(absent.code, 0);
    assert_eq!(
        absent.stdout,
        format!("not enabled in {}\n", config(home).display())
    );
    assert!(!config(home).exists(), "disable must not create a config");

    std::fs::write(config(home), EXISTING).unwrap();
    assert_eq!(run(home, &["enable"], &[]).code, 0);
    let removed = run(home, &["disable"], &[]);
    assert_eq!(removed.code, 0, "{}", removed.stderr);
    assert!(removed.stdout.starts_with(&format!(
        "disabled: removed build.rustc-wrapper from {}\n",
        config(home).display()
    )));
    assert!(removed.stdout.contains("was kept; remove it with: rm -rf "));
    assert_eq!(std::fs::read_to_string(config(home)).unwrap(), EXISTING);

    std::fs::write(config(home), "[net]\nretry = 1\n").unwrap();
    assert_eq!(run(home, &["enable"], &[]).code, 0);
    assert_eq!(run(home, &["disable"], &[]).code, 0);
    assert_eq!(
        std::fs::read_to_string(config(home)).unwrap(),
        "[net]\nretry = 1\n",
        "an emptied [build] table is removed"
    );

    let foreign = "[build]\nrustc-wrapper = \"sccache\"\n";
    std::fs::write(config(home), foreign).unwrap();
    let refused = run(home, &["disable"], &[]);
    assert_eq!(refused.code, 1);
    assert_eq!(
        refused.stderr,
        "error: build.rustc-wrapper is \"sccache\", not rust-shared-cache; left unchanged\n"
    );
    assert_eq!(std::fs::read_to_string(config(home)).unwrap(), foreign);
}

// vhco:test setup.plan_enable -- T-05: an unparsable config, or a non-table build, is refused and left byte-identical
#[test]
fn unparsable_config_is_left_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    for broken in ["[build\njobs = ", "build = 3\n"] {
        std::fs::write(config(home), broken).unwrap();
        for command in ["enable", "disable"] {
            let result = run(home, &[command], &[]);
            assert_eq!(result.code, 1, "{command} on {broken:?}: {}", result.stdout);
            assert!(
                result.stderr.starts_with(&format!(
                    "error: could not parse {}: ",
                    config(home).display()
                )),
                "{}",
                result.stderr
            );
            assert!(result.stderr.trim_end().ends_with("; nothing was changed"));
            assert_eq!(std::fs::read_to_string(config(home)).unwrap(), broken);
        }
    }
}

// vhco:test setup.plan_enable -- T-06: an environment override is named in a warning, and enable still succeeds
#[test]
fn environment_override_is_reported() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let result = run(home, &["enable"], &[("RUSTC_WRAPPER", "sccache")]);
    assert_eq!(result.code, 0, "{}", result.stderr);
    assert_eq!(
        result.stderr,
        "warning: RUSTC_WRAPPER is set in this shell (sccache) and overrides the config file\n"
    );
}

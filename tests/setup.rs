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
    for name in ["CC", "CXX", "HOST_CC", "HOST_CXX", "RUST_CACHE_C"] {
        command.env_remove(name);
    }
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

// ---- PROP-2026-0022 T-01: `enable --c`, `disable --c` ----

#[cfg(unix)]
mod c_routing {
    use super::*;

    fn stand_in(name: &str) -> String {
        bin_dir().join(name).to_string_lossy().to_string()
    }

    fn read(home: &Path) -> String {
        std::fs::read_to_string(config(home)).unwrap()
    }

    fn env_table() -> String {
        format!(
            "[env]\nHOST_CC = \"{}\"\nHOST_CXX = \"{}\"\nRUST_CACHE_C = \"1\"\n",
            stand_in("rust-cache-cc"),
            stand_in("rust-cache-cxx")
        )
    }

    // vhco:test setup.plan_c_route -- enable --c writes the wrapper and the three entries in one write with one backup, and a second run writes nothing
    #[test]
    fn enable_c_writes_everything_once() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        std::fs::write(config(home), EXISTING).unwrap();
        let first = run(home, &["enable", "--c"], &[]);
        assert_eq!(first.code, 0, "{}", first.stderr);
        assert_eq!(first.stderr, "");
        let path = config(home).display().to_string();
        assert_eq!(
            first.stdout,
            format!(
                "enabled: build.rustc-wrapper = \"{}\" in {path}\n\
                 enabled: C caching, with env.HOST_CC, env.HOST_CXX and env.RUST_CACHE_C in the same file\n\
                 undo with: cargo shared-cache disable\n",
                wrapper()
            )
        );
        let text = read(home);
        assert!(text.contains(&env_table()), "{text}");
        assert!(text.contains("# my settings\n[net]\nretry = 5 # keep\n"));
        // One write: the backup is the file as it was, not a half-edited one.
        assert_eq!(
            std::fs::read_to_string(home.join("config.toml.rust-shared-cache.bak")).unwrap(),
            EXISTING
        );
        let second = run(home, &["enable", "--c"], &[]);
        assert_eq!(second.code, 0);
        assert_eq!(
            second.stdout,
            format!("already enabled in {path}\nC caching already enabled in {path}\n")
        );
        assert_eq!(read(home), text);
        assert_eq!(
            std::fs::read_to_string(home.join("config.toml.rust-shared-cache.bak")).unwrap(),
            EXISTING,
            "nothing was written the second time"
        );
    }

    // vhco:test setup.plan_c_route -- a foreign entry is refused with nothing written, the wrapper included; --force replaces it
    #[test]
    fn a_foreign_entry_is_refused() {
        for (key, value, line) in [
            ("HOST_CC", "clang", "HOST_CC = \"clang\""),
            (
                "HOST_CXX",
                "clang++",
                "HOST_CXX = { value = \"clang++\", force = true }",
            ),
            ("RUST_CACHE_C", "0", "RUST_CACHE_C = \"0\""),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let home = dir.path();
            let original = format!("[env]\n{line}\n");
            std::fs::write(config(home), &original).unwrap();
            let refused = run(home, &["enable", "--c"], &[]);
            assert_eq!(refused.code, 1);
            assert_eq!(refused.stdout, "");
            assert_eq!(
                refused.stderr,
                format!(
                    "error: env.{key} is already set to \"{value}\" in {}; rerun with --force to replace it\n",
                    config(home).display()
                )
            );
            assert_eq!(read(home), original);
            // Plain `enable` leaves it alone.
            assert_eq!(run(home, &["enable"], &[]).code, 0);
            assert!(read(home).contains(line), "{}", read(home));
            let forced = run(home, &["enable", "--c", "--force"], &[]);
            assert_eq!(forced.code, 0, "{}", forced.stderr);
            for part in env_table().lines() {
                assert!(read(home).contains(part), "{part}\n{}", read(home));
            }
        }
    }

    // vhco:test setup.plan_c_route -- plain enable never turns C on, but moves an entry of an older install and keeps the user's own next to it
    #[test]
    fn plain_enable_only_moves_own_entries() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        assert_eq!(run(home, &["enable"], &[]).code, 0);
        assert!(!read(home).contains("[env]"));

        std::fs::write(
            config(home),
            "[env]\nHOST_CC = \"/old/bin/rust-cache-cc\"\nHOST_CXX = \"clang++\"\n",
        )
        .unwrap();
        let moved = run(home, &["enable"], &[]);
        assert_eq!(moved.code, 0, "{}", moved.stderr);
        let text = read(home);
        assert!(
            text.contains(&format!("HOST_CC = \"{}\"", stand_in("rust-cache-cc"))),
            "{text}"
        );
        assert!(text.contains("HOST_CXX = \"clang++\""), "{text}");
        assert!(!text.contains("RUST_CACHE_C"), "{text}");
    }

    // vhco:test setup.plan_c_unroute -- disable --c removes only the C entries, disable removes everything of ours, and foreign values stay
    #[test]
    fn disable_removes_own_entries() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        std::fs::write(config(home), EXISTING).unwrap();
        assert_eq!(run(home, &["enable", "--c"], &[]).code, 0);
        let path = config(home).display().to_string();
        let off = run(home, &["disable", "--c"], &[]);
        assert_eq!(off.code, 0, "{}", off.stderr);
        assert_eq!(
            off.stdout,
            format!("disabled: C caching; removed env.HOST_CC, env.HOST_CXX and env.RUST_CACHE_C from {path}\n")
        );
        assert!(read(home).contains("rustc-wrapper"));
        assert!(!read(home).contains("[env]"));
        let again = run(home, &["disable", "--c"], &[]);
        assert_eq!(again.stdout, format!("C caching not enabled in {path}\n"));

        assert_eq!(run(home, &["enable", "--c"], &[]).code, 0);
        let all = run(home, &["disable"], &[]);
        assert!(all.stdout.contains("disabled: removed build.rustc-wrapper"));
        assert!(all
            .stdout
            .contains("disabled: C caching; removed env.HOST_CC"));
        assert_eq!(read(home), EXISTING);

        // RUST_CACHE_C alone, and another compiler, are the user's.
        let own = "[env]\nHOST_CC = \"clang\"\nRUST_CACHE_C = \"1\"\n";
        std::fs::write(config(home), own).unwrap();
        assert_eq!(run(home, &["disable"], &[]).code, 0);
        assert_eq!(read(home), own);
        // A foreign wrapper does not stop `disable --c`.
        std::fs::write(
            config(home),
            format!("[build]\nrustc-wrapper = \"sccache\"\n\n{}", env_table()),
        )
        .unwrap();
        assert_eq!(run(home, &["disable"], &[]).code, 1);
        assert_eq!(run(home, &["disable", "--c"], &[]).code, 0);
        assert_eq!(read(home), "[build]\nrustc-wrapper = \"sccache\"\n");
    }

    // vhco:test setup.plan_c_route -- a non-table env is refused unchanged; a HOST_CC in the shell is named in a warning
    #[test]
    fn unusable_env_and_shell_override() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        for broken in ["env = 3\n", "[env]\nHOST_CC = 3\n"] {
            std::fs::write(config(home), broken).unwrap();
            let result = run(home, &["enable", "--c"], &[]);
            assert_eq!(result.code, 1, "{}", result.stdout);
            assert!(
                result.stderr.ends_with("; nothing was changed\n"),
                "{}",
                result.stderr
            );
            assert_eq!(read(home), broken);
        }
        std::fs::remove_file(config(home)).unwrap();
        let warned = run(home, &["enable", "--c"], &[("HOST_CC", "clang")]);
        assert_eq!(warned.code, 0);
        assert_eq!(
            warned.stderr,
            "warning: HOST_CC is set in this shell (clang) and overrides the config file\n"
        );
    }

    // vhco:test doctor.diagnose_cache -- T-07: doctor names the five states of C caching and a missing stand-in
    #[test]
    fn doctor_reports_c_caching() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        let line = |env: &[(&str, &str)]| {
            let out = run(home, &["doctor"], env).stdout;
            out.lines()
                .find_map(|l| l.strip_prefix("C caching           "))
                .unwrap_or_else(|| panic!("{out}"))
                .to_string()
        };
        assert_eq!(line(&[]), "off");
        assert_eq!(
            line(&[("RUST_CACHE_C", "1")]),
            "not routed (RUST_CACHE_C is set; run: cargo shared-cache enable --c)"
        );
        assert_eq!(
            line(&[("RUST_CACHE_C", "1"), ("CC", "rust-cache-rustc cc")]),
            "on (CC in this shell)"
        );
        assert_eq!(run(home, &["enable", "--c"], &[]).code, 0);
        assert_eq!(
            line(&[]),
            format!("on (HOST_CC in {})", config(home).display())
        );
        assert_eq!(
            line(&[("RUST_CACHE_C", "0")]),
            "routed, but RUST_CACHE_C is off"
        );
        assert_eq!(
            line(&[("HOST_CC", "clang")]),
            "not routed (RUST_CACHE_C is set; run: cargo shared-cache enable --c)"
        );

        std::fs::write(config(home), "[env]\nHOST_CC = \"/gone/rust-cache-cc\"\n").unwrap();
        let out = run(home, &["doctor"], &[]).stdout;
        assert!(
            out.contains(
                "warning: /gone/rust-cache-cc does not exist; run: cargo shared-cache enable --c"
            ),
            "{out}"
        );
    }
}

// vhco:test setup.plan_c_route -- Windows refuses --c and changes nothing
#[cfg(windows)]
#[test]
fn enable_c_is_refused_on_windows() {
    let dir = tempfile::tempdir().unwrap();
    let result = run(dir.path(), &["enable", "--c"], &[]);
    assert_eq!(result.code, 1);
    assert_eq!(
        result.stderr,
        "error: C caching is not supported on Windows\n"
    );
    assert!(!config(dir.path()).exists());
}

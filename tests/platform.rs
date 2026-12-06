//! PROP-2026-0017 phase A: the platform layer (T-02, T-03, T-06) and the strategy rule (T-07).

use rust_shared_cache::domain::{FsCapabilities, Strategy};
use rust_shared_cache::features::materialize::choose_strategy;
use rust_shared_cache::infra::platform;

// vhco:test materialize.choose_strategy -- PROP-2026-0017 T-02: file facts identify a hard-linked pair, count its links and report allocated bytes
#[test]
fn file_facts_of_a_hard_linked_pair() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a");
    let b = dir.path().join("b");
    std::fs::write(&a, vec![1u8; 64 * 1024]).unwrap();
    std::fs::hard_link(&a, &b).unwrap();
    let fa = platform::file_facts(&a, &std::fs::metadata(&a).unwrap());
    let fb = platform::file_facts(&b, &std::fs::metadata(&b).unwrap());
    assert_eq!((fa.device, fa.file_id), (fb.device, fb.file_id));
    assert_eq!(fa.links, 2);
    assert!(fa.allocated >= 64 * 1024, "{}", fa.allocated);
    assert!(fa.modified_s > 0 && fa.accessed_s > 0);
    let c = dir.path().join("c");
    std::fs::write(&c, b"x").unwrap();
    assert_ne!(
        platform::file_facts(&c, &std::fs::metadata(&c).unwrap()).file_id,
        fa.file_id
    );
}

// vhco:test roots.filter_live_roots -- PROP-2026-0017 T-03: liveness is asked of the process itself, without /proc: this process is alive, an exited child is not, pid 0 never is
#[test]
fn liveness_without_proc() {
    assert!(platform::is_alive(std::process::id()));
    // A child that has exited (a short-lived copy of this test binary listing its tests).
    let mut child = std::process::Command::new(std::env::current_exe().unwrap())
        .arg("--list")
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let pid = child.id();
    child.wait().unwrap();
    assert!(!platform::is_alive(pid));
    assert!(!platform::is_alive(0));
    assert!(!platform::hostname().is_empty());
}

// vhco:test materialize.choose_strategy -- PROP-2026-0017 T-06: the cache base honours XDG_CACHE_HOME, else the platform's cache directory under HOME
#[test]
fn cache_base_per_platform() {
    // One test owns these variables, so no other test races on them.
    let saved_xdg = std::env::var_os("XDG_CACHE_HOME");
    std::env::set_var("XDG_CACHE_HOME", "/x/cache");
    assert_eq!(platform::cache_base(), std::path::PathBuf::from("/x/cache"));
    std::env::remove_var("XDG_CACHE_HOME");
    let home = platform::home().unwrap();
    let expected = if cfg!(windows) {
        std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap())
    } else if cfg!(target_os = "macos") {
        home.join("Library/Caches")
    } else {
        home.join(".cache")
    };
    assert_eq!(platform::cache_base(), expected);
    if let Some(value) = saved_xdg {
        std::env::set_var("XDG_CACHE_HOME", value);
    }
}

// vhco:test materialize.choose_strategy -- PROP-2026-0017 T-07: a native clone (macOS clonefile) is preferred over a hard link; without it the order is unchanged
#[test]
fn native_clone_is_preferred() {
    let caps = |clonefile: bool| FsCapabilities {
        same_device: true,
        hardlink: true,
        reflink: true,
        clonefile,
    };
    assert_eq!(
        choose_strategy(&caps(true), Strategy::Auto),
        Strategy::Reflink
    );
    assert_eq!(
        choose_strategy(&caps(false), Strategy::Auto),
        Strategy::Hardlink
    );
    // An explicit request still wins.
    assert_eq!(
        choose_strategy(&caps(true), Strategy::Hardlink),
        Strategy::Hardlink
    );
    // clonefile without a working reflink never selects a clone.
    let broken = FsCapabilities {
        reflink: false,
        ..caps(true)
    };
    assert_eq!(choose_strategy(&broken, Strategy::Auto), Strategy::Hardlink);
}

// vhco:test materialize.choose_strategy -- PROP-2026-0017: the probe reports clonefile only where the platform prefers clones (never on Linux)
#[test]
fn probe_sets_clonefile_per_platform() {
    use rust_shared_cache::features::materialize::FsProbe;
    let dir = tempfile::tempdir().unwrap();
    let caps = rust_shared_cache::infra::FsCapabilityProbe
        .capabilities(&dir.path().join("cache"), &dir.path().join("target"));
    if cfg!(target_os = "linux") {
        assert!(!caps.clonefile);
    }
    if caps.clonefile {
        assert!(caps.reflink);
    }
}

// vhco:test setup.plan_enable -- PROP-2026-0017 C-10: this tool's wrapper is recognised by its file name with or without `.exe` (Windows), and nothing else is
#[test]
fn wrapper_is_recognised_with_or_without_exe() {
    use rust_shared_cache::domain::is_wrapper_path;
    assert!(is_wrapper_path("/home/u/.cargo/bin/rust-cache-rustc"));
    assert!(is_wrapper_path("/home/u/.cargo/bin/rust-cache-rustc.exe"));
    assert!(is_wrapper_path("/home/u/.cargo/bin/rust-cache-rustc.EXE"));
    assert!(!is_wrapper_path("/home/u/.cargo/bin/rust-cache-rustc.sh"));
    assert!(!is_wrapper_path("/home/u/.cargo/bin/sccache"));
    assert!(!is_wrapper_path("/home/u/.cargo/bin/rust-cache-rustc-old"));
    assert_eq!(
        platform::executable_name("cargo-shared-cache"),
        format!("cargo-shared-cache{}", std::env::consts::EXE_SUFFIX)
    );
}

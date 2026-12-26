mod support;

use rust_shared_cache::domain::{DoctorReport, FsCapabilities, GcReport, Strategy};
use rust_shared_cache::io::cli::{render_doctor, render_gc};
use std::path::PathBuf;

fn report() -> DoctorReport {
    DoctorReport {
        cache_dir: PathBuf::from("/cache"),
        capabilities: FsCapabilities {
            same_device: true,
            hardlink: true,
            reflink: false,
            clonefile: false,
        },
        strategy: Strategy::Hardlink,
        entry_count: 812,
        total_bytes: 12_240_000_000,
        reclaimable_bytes: 3_330_000_000,
        policy: rust_shared_cache::features::cache::resolve_policy(
            &rust_shared_cache::domain::PolicyOverrides::default(),
        ),
        remap: rust_shared_cache::domain::RemapPlan::none(
            rust_shared_cache::domain::RemapStatus::Unavailable,
        ),
        warnings: vec![],
        closures: rust_shared_cache::domain::ScrubReport::default(),
        version: "0.4.0".to_string(),
        wrapper: rust_shared_cache::domain::WrapperStatus::NotEnabled,
        auto_gc: rust_shared_cache::domain::AutoGcStatus::Off,
        disabled: false,
        platform: String::new(),
        c_route: rust_shared_cache::domain::CRouteStatus::Off,
    }
}

// vhco:test doctor.diagnose_cache -- the entries line shows what the cache occupies and what only the cache holds, because the second is what gc can return
#[test]
fn doctor_entries_line_shows_both_sizes() {
    let text = render_doctor(&report());
    let line = text
        .lines()
        .find(|l| l.starts_with("entries"))
        .expect("entries line");
    assert!(line.contains("812"), "{line}");
    assert!(line.contains("apparent"), "{line}");
    assert!(line.contains("only in the cache"), "{line}");
    assert!(!text.contains("observe-only"), "stale mode line: {text}");
}

// vhco:test gc.plan_eviction -- the gc line reports bytes the cache stopped holding and bytes the disk regained as two figures
#[test]
fn gc_line_reports_apparent_and_freed_on_disk() {
    let line = render_gc(&GcReport {
        scanned: 812,
        evicted: 140,
        freed_bytes: 2_040_000_000,
        reclaimed_bytes: 1_290_000_000,
        dry_run: false,
    });
    assert!(line.contains("scanned 812 entries, removed 140"), "{line}");
    assert!(line.contains("apparent"), "{line}");
    assert!(line.contains("freed on disk"), "{line}");
    assert!(!line.contains("dry run"), "{line}");
}

// vhco:test gc.plan_eviction -- a dry run says so and says nothing was deleted
#[test]
fn gc_dry_run_line_says_nothing_was_deleted() {
    let line = render_gc(&GcReport {
        scanned: 3,
        evicted: 1,
        freed_bytes: 10,
        reclaimed_bytes: 0,
        dry_run: true,
    });
    assert!(line.contains("would remove 1"), "{line}");
    assert!(line.contains("dry run, nothing was deleted"), "{line}");
}

// vhco:test doctor.diagnose_cache -- the report states the effective store threshold and where it came from, so a user can tell a default from an override
#[test]
fn doctor_shows_the_store_policy() {
    use rust_shared_cache::domain::PolicyOverrides;
    use rust_shared_cache::features::cache::resolve_policy;

    let mut r = report();
    r.policy = resolve_policy(&PolicyOverrides::default());
    assert!(render_doctor(&r)
        .contains("store policy        min-compile-ms=0 (default), own crates: off\n"));

    r.policy = resolve_policy(&PolicyOverrides {
        workspace: true,
        ..PolicyOverrides::default()
    });
    assert!(render_doctor(&r).contains(
        "store policy        min-compile-ms=0 (default), own crates: on (RUST_CACHE_WORKSPACE)\n"
    ));

    r.policy = resolve_policy(&PolicyOverrides {
        read_only: false,
        min_compile_ms: Some("250".into()),
        linked_outputs_reproducible: true,
        workspace: false,
    });
    assert!(render_doctor(&r)
        .contains("store policy        min-compile-ms=250 (RUST_CACHE_MIN_COMPILE_MS)"));
}

// vhco:test doctor.diagnose_cache -- an override that was refused appears as a warning with its raw value, and the policy shows the default that was used instead
#[test]
fn doctor_warns_about_a_rejected_override() {
    use rust_shared_cache::domain::PolicyOverrides;
    use rust_shared_cache::features::cache::resolve_policy;
    use rust_shared_cache::features::doctor::diagnose_cache;

    let policy = resolve_policy(&PolicyOverrides {
        read_only: false,
        min_compile_ms: Some("abc".into()),
        linked_outputs_reproducible: true,
        workspace: false,
    });
    let diagnosed = diagnose_cache(
        std::path::Path::new("/cache"),
        &FsCapabilities::none(),
        Strategy::Copy,
        &[],
        &policy,
        &rust_shared_cache::domain::RemapPlan::none(
            rust_shared_cache::domain::RemapStatus::Unavailable,
        ),
    );
    let text = render_doctor(&diagnosed);
    assert!(
        text.contains("warning: ignoring RUST_CACHE_MIN_COMPILE_MS=\"abc\": expected a whole number of milliseconds from 0 to 600000"),
        "{text}"
    );
    assert!(text.contains("min-compile-ms=0 (default)"), "{text}");
}

// vhco:test doctor.diagnose_cache -- when automatic remapping is active the report names the target directory it maps and gives the exact gdb and lldb settings that map the placeholder back, because a debugger otherwise cannot find files under it
#[test]
fn doctor_shows_the_active_remap_and_debugger_settings() {
    use rust_shared_cache::domain::{RemapPlan, RemapRule, RemapStatus};
    let mut r = report();
    r.remap = RemapPlan {
        status: RemapStatus::Injected,
        rules: vec![RemapRule {
            from: "/home/you/p/app-b/target".into(),
            to: RemapPlan::TARGET_DESTINATION.into(),
        }],
    };
    let text = render_doctor(&r);
    assert!(text.contains("auto-remap          on — /home/you/p/app-b/target => /__rust_cache_target__ (dependency crates only)"), "{text}");
    assert!(
        text.contains("gdb: set substitute-path /__rust_cache_target__ /home/you/p/app-b/target"),
        "{text}"
    );
    assert!(
        text.contains(
            "lldb: settings set target.source-map /__rust_cache_target__ /home/you/p/app-b/target"
        ),
        "{text}"
    );
}

// vhco:test doctor.diagnose_cache -- the opt-out and an unknown target directory are each stated, with no debugger lines
#[test]
fn doctor_states_why_remap_is_not_active() {
    use rust_shared_cache::domain::{RemapPlan, RemapStatus};
    let mut r = report();
    r.remap = RemapPlan::none(RemapStatus::Disabled);
    let off = render_doctor(&r);
    assert!(
        off.contains("auto-remap          off (RUST_CACHE_NO_AUTO_REMAP is set)"),
        "{off}"
    );
    assert!(!off.contains("debugger"), "{off}");

    r.remap = RemapPlan::none(RemapStatus::Unavailable);
    let unavailable = render_doctor(&r);
    assert!(unavailable.contains("auto-remap          unavailable (no Cargo target directory found under the working directory)"), "{unavailable}");
    assert!(!unavailable.contains("debugger"), "{unavailable}");
}

// vhco:test doctor.diagnose_cache -- PROP-2026-0009 T-13: version, wrapper and auto-gc lines come first, in every variant, and the kill switch is shown
#[test]
fn doctor_reports_version_wrapper_and_auto_gc() {
    use rust_shared_cache::domain::{AutoGcStatus, WrapperStatus};
    let text = render_doctor(&report());
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[0], "version             rust-shared-cache 0.4.0");
    assert_eq!(
        lines[1],
        "wrapper             not enabled \u{2014} run `cargo shared-cache enable`"
    );
    assert_eq!(lines[2], "C caching           off");
    assert_eq!(
        lines[3],
        "auto gc             off (RUST_CACHE_NO_AUTO_GC is set)"
    );
    assert!(lines[4].starts_with("cache directory"), "{text}");
    assert!(!text.contains("DISABLED"));

    let cases = [
        (
            WrapperStatus::EnabledInFile {
                path: PathBuf::from("/h/.cargo/config.toml"),
            },
            "wrapper             enabled in /h/.cargo/config.toml",
        ),
        (
            WrapperStatus::EnabledByEnv {
                value: "/b/rust-cache-rustc".to_string(),
            },
            "wrapper             enabled by RUSTC_WRAPPER=/b/rust-cache-rustc",
        ),
        (
            WrapperStatus::Foreign {
                value: "sccache".to_string(),
                path: PathBuf::from("/h/.cargo/config.toml"),
            },
            "wrapper             another wrapper is configured: \"sccache\" in /h/.cargo/config.toml",
        ),
    ];
    for (wrapper, expected) in cases {
        let text = render_doctor(&DoctorReport {
            wrapper,
            ..report()
        });
        assert_eq!(text.lines().nth(1).unwrap(), expected);
    }

    let never = render_doctor(&DoctorReport {
        auto_gc: AutoGcStatus::NeverRun {
            max_bytes: 30_000_000_000,
            days: 90,
        },
        ..report()
    });
    assert_eq!(
        never.lines().nth(3).unwrap(),
        "auto gc             never run, limits 27.9 GiB / 90 days"
    );
    let last = render_doctor(&DoctorReport {
        // 2026-11-14 08:05 UTC
        auto_gc: AutoGcStatus::LastRun {
            at: 1_794_643_500,
            max_bytes: 0,
            days: 0,
        },
        ..report()
    });
    assert_eq!(
        last.lines().nth(3).unwrap(),
        "auto gc             last run 2026-11-14 08:05 UTC, limits no size limit / no age limit"
    );

    let disabled = render_doctor(&DoctorReport {
        disabled: true,
        ..report()
    });
    assert_eq!(
        disabled.lines().nth(4).unwrap(),
        "cache               DISABLED (RUST_CACHE_DISABLE is set) \u{2014} builds bypass the cache"
    );
}

// vhco:test doctor.diagnose_cache -- PROP-2026-0018 T-09: the access-times line says whether trim can see use, and the probe answers on Linux
#[test]
fn access_times_line() {
    use rust_shared_cache::io::cli::render_access_times;
    assert_eq!(
        render_access_times(Some(true)),
        "access times        updated\n"
    );
    let cause = if cfg!(windows) {
        "not updated (NTFS last-access updates off)"
    } else {
        "not updated (noatime)"
    };
    assert!(render_access_times(Some(false)).contains(cause));
    assert_eq!(render_access_times(None), "access times        unknown\n");
    // Linux reads the mount flags, Windows the NTFS setting (PLAN-2026-0023 N-10).
    #[cfg(any(target_os = "linux", windows))]
    {
        let dir = tempfile::tempdir().unwrap();
        assert!(rust_shared_cache::infra::access_times_maintained(dir.path()).is_some());
    }
}

// vhco:test doctor.diagnose_cache -- PROP-2026-0018: doctor's extra lines land after the line they belong to, or at the end
#[test]
fn lines_are_inserted_after_their_neighbour() {
    use rust_shared_cache::io::cli::insert_line_after;
    let text = "a 1\nauto gc x\nb 2\n";
    assert_eq!(
        insert_line_after(text, "auto gc ", "auto trim y\n"),
        "a 1\nauto gc x\nauto trim y\nb 2\n"
    );
    assert_eq!(
        insert_line_after(text, "zz", "end\n"),
        "a 1\nauto gc x\nb 2\nend\n"
    );
}

// vhco:test doctor.diagnose_cache -- PROP-2026-0018 T-07: `doctor | head -1` ends quietly instead of panicking on the closed pipe
#[cfg(unix)]
#[test]
fn doctor_in_a_closed_pipe() {
    use std::io::{BufRead, BufReader};
    use std::process::{Command, Stdio};
    let cache = tempfile::tempdir().unwrap();
    // Cargo's own path to the binary (its directory differs between Cargo versions).
    let mut child = Command::new(env!("CARGO_BIN_EXE_cargo-shared-cache"))
        .arg("doctor")
        .env("XDG_CACHE_HOME", cache.path())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut first = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut first)
        .unwrap();
    // The reader is gone: every later write hits a closed pipe.
    let output = child.wait_with_output().unwrap();
    assert!(first.starts_with("version "), "{first}");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!stderr.contains("panicked"), "{stderr}");
}

// vhco:test doctor.diagnose_cache -- PROP-2026-0022 T-07: the C caching line names each of its five states
#[test]
fn c_caching_line() {
    use rust_shared_cache::domain::CRouteStatus;
    let cases = [
        (
            CRouteStatus::OnInFile {
                path: PathBuf::from("/h/.cargo/config.toml"),
            },
            "on (HOST_CC in /h/.cargo/config.toml)",
        ),
        (
            CRouteStatus::OnByEnv {
                variable: "CC".to_string(),
            },
            "on (CC in this shell)",
        ),
        (CRouteStatus::Off, "off"),
        (
            CRouteStatus::NotRouted,
            "not routed (RUST_CACHE_C is set; run: cargo shared-cache enable --c)",
        ),
        (
            CRouteStatus::RoutedButOff,
            "routed, but RUST_CACHE_C is off",
        ),
    ];
    for (c_route, expected) in cases {
        let text = render_doctor(&DoctorReport {
            c_route,
            ..report()
        });
        assert_eq!(
            text.lines().nth(2).unwrap(),
            format!("C caching           {expected}")
        );
    }
}

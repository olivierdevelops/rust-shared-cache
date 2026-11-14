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
    assert!(render_doctor(&r).contains("store policy        min-compile-ms=0 (default)"));

    r.policy = resolve_policy(&PolicyOverrides {
        read_only: false,
        min_compile_ms: Some("250".into()),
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

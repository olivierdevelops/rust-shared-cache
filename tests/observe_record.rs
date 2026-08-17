mod support;

use rust_shared_cache::domain::{ContentFingerprint, ContentHash, DuplicationReport};
use rust_shared_cache::features::observe::{record_observation, summarize_machine};
use rust_shared_cache::infra::ObservationDb;
use support::{FakeStore, FixedClock};

fn report(total: u64, unique: u64) -> DuplicationReport {
    DuplicationReport {
        total_files: 2,
        unique_files: 1,
        total_bytes: total,
        unique_bytes: unique,
        duplication_ratio: if total == 0 {
            0.0
        } else {
            (total - unique) as f64 / total as f64
        },
        by_kind: vec![],
        by_package: vec![],
        skipped_missing: 0,
        contents: vec![],
    }
}

/// A report whose distinct content is spelled out, so cross-project dedup is visible.
fn report_with(total: u64, hashes: &[(&str, u64)]) -> DuplicationReport {
    let mut r = report(total, hashes.iter().map(|(_, s)| *s).sum());
    r.contents = hashes
        .iter()
        .map(|(h, s)| ContentFingerprint {
            hash: ContentHash::new(*h),
            size: *s,
        })
        .collect();
    r
}

// vhco:test observe.record_observation -- the report is stamped with the clock's time and the project identity, then stored
#[test]
fn record_persists_with_timestamp_and_project() {
    let store = FakeStore::default();
    let clock = FixedClock(1_700_000_000);

    let id = record_observation("my-app", &report(1000, 400), &store, &clock).unwrap();

    assert_eq!(id.value, 1);
    let rows = store.rows.lock().unwrap();
    assert_eq!(rows[0].project, "my-app");
    assert_eq!(rows[0].observed_at, 1_700_000_000);
    assert_eq!(rows[0].report.total_bytes, 1000);
}

// vhco:test observe.record_observation -- a failing store surfaces an error rather than panicking, because the store is an index and must never be fatal
#[test]
fn record_reports_store_failure() {
    let store = FakeStore {
        fail: true,
        ..Default::default()
    };
    let result = record_observation("my-app", &report(1, 1), &store, &FixedClock(0));
    assert!(result.is_err());
}

// vhco:test observe.summarize_machine -- content identical across two projects is counted ONCE; this is experiment E4's headline number
#[test]
fn summarize_dedupes_across_projects() {
    let store = FakeStore::default();
    // Both projects hold the same 300-byte serde rlib, plus 100 bytes of their own.
    record_observation(
        "app-a",
        &report_with(400, &[("serde-rlib", 300), ("a-own", 100)]),
        &store,
        &FixedClock(10),
    )
    .unwrap();
    record_observation(
        "app-b",
        &report_with(400, &[("serde-rlib", 300), ("b-own", 100)]),
        &store,
        &FixedClock(20),
    )
    .unwrap();

    let summary = summarize_machine(&store).unwrap();

    assert_eq!(summary.total_bytes, 800, "what the two targets hold today");
    assert_eq!(
        summary.unique_bytes, 500,
        "serde counted once (300) plus each project's own 100"
    );
    assert_eq!(summary.potential_saving_bytes, 300);
    assert!((summary.duplication_ratio - 0.375).abs() < 1e-9);
}

// vhco:test observe.summarize_machine -- observations recorded before fingerprints existed fall back to per-project unique bytes rather than reporting an impossible saving
#[test]
fn summarize_falls_back_without_fingerprints() {
    let store = FakeStore::default();
    record_observation("app-a", &report(1000, 400), &store, &FixedClock(10)).unwrap();

    let summary = summarize_machine(&store).unwrap();

    assert_eq!(
        summary.unique_bytes, 400,
        "legacy rows keep their own figure"
    );
}

// vhco:test observe.summarize_machine -- totals are summed across every observed project
#[test]
fn summarize_aggregates_across_projects() {
    let store = FakeStore::default();
    record_observation("app-a", &report(1000, 400), &store, &FixedClock(10)).unwrap();
    record_observation("app-b", &report(500, 500), &store, &FixedClock(20)).unwrap();

    let summary = summarize_machine(&store).unwrap();

    assert_eq!(summary.project_count, 2);
    assert_eq!(summary.total_bytes, 1500);
    assert_eq!(summary.unique_bytes, 900);
    assert_eq!(summary.potential_saving_bytes, 600);
}

// vhco:test observe.summarize_machine -- re-observing one project replaces its earlier figure instead of double-counting it
#[test]
fn summarize_keeps_only_newest_per_project() {
    let store = FakeStore::default();
    record_observation("app-a", &report(1000, 400), &store, &FixedClock(10)).unwrap();
    record_observation("app-a", &report(2000, 800), &store, &FixedClock(20)).unwrap();

    let summary = summarize_machine(&store).unwrap();

    assert_eq!(summary.project_count, 1, "one project, observed twice");
    assert_eq!(summary.total_bytes, 2000, "the newer observation wins");
}

// vhco:test observe.summarize_machine -- an empty store summarizes to zero rather than dividing by zero
#[test]
fn summarize_empty_store() {
    let store = FakeStore::default();
    let summary = summarize_machine(&store).unwrap();
    assert_eq!(summary.project_count, 0);
    assert_eq!(summary.duplication_ratio, 0.0);
}

// vhco:test observe.record_observation -- the real SQLite store round-trips an observation and rebuilds itself when the file is deleted
#[test]
fn sqlite_store_round_trips_and_survives_deletion() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nested").join("observations.sqlite");

    let store = ObservationDb::open(&path).unwrap();
    record_observation("app-a", &report(1000, 400), &store, &FixedClock(42)).unwrap();
    let summary = summarize_machine(&store).unwrap();
    assert_eq!(summary.total_bytes, 1000);
    drop(store);

    // The store is an index, not authority: losing it must be recoverable.
    std::fs::remove_file(&path).unwrap();
    let rebuilt = ObservationDb::open(&path).unwrap();
    let summary = summarize_machine(&rebuilt).unwrap();
    assert_eq!(summary.project_count, 0, "recreated empty, no crash");
}

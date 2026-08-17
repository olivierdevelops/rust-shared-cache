mod support;

use rust_shared_cache::domain::ArtifactKind;
use rust_shared_cache::features::observe::analyze_duplication;
use support::artifact;

// vhco:test observe.analyze_duplication -- identical content stored three times counts as one unique object and a 2/3 duplication ratio
#[test]
fn analyze_groups_identical() {
    let artifacts = vec![
        artifact(
            "serde",
            "/a/libserde.rlib",
            ArtifactKind::Rlib,
            "aaa",
            300,
            (1, 10),
        ),
        artifact(
            "serde",
            "/b/libserde.rlib",
            ArtifactKind::Rlib,
            "aaa",
            300,
            (1, 11),
        ),
        artifact(
            "serde",
            "/c/libserde.rlib",
            ArtifactKind::Rlib,
            "aaa",
            300,
            (1, 12),
        ),
    ];

    let report = analyze_duplication(&artifacts, 0);

    assert_eq!(report.total_files, 3);
    assert_eq!(report.unique_files, 1);
    assert_eq!(report.total_bytes, 900);
    assert_eq!(report.unique_bytes, 300);
    assert!((report.duplication_ratio - 2.0 / 3.0).abs() < 1e-9);
    assert_eq!(report.wasted_bytes(), 600);
    assert_eq!(
        report.contents.len(),
        1,
        "one distinct fingerprint, so another project can dedupe against it"
    );
    assert_eq!(report.contents[0].size, 300);
}

// vhco:test observe.analyze_duplication -- files sharing a (device, inode) are one physical file and must never be counted twice, or the observer inflates its own savings
#[test]
fn analyze_counts_hardlink_once() {
    // Same inode reached by three paths: one physical file, not three copies.
    let artifacts = vec![
        artifact(
            "serde",
            "/a/libserde.rlib",
            ArtifactKind::Rlib,
            "aaa",
            300,
            (1, 10),
        ),
        artifact(
            "serde",
            "/b/libserde.rlib",
            ArtifactKind::Rlib,
            "aaa",
            300,
            (1, 10),
        ),
        artifact(
            "serde",
            "/c/libserde.rlib",
            ArtifactKind::Rlib,
            "aaa",
            300,
            (1, 10),
        ),
    ];

    let report = analyze_duplication(&artifacts, 0);

    assert_eq!(
        report.total_files, 1,
        "hard links collapse to one physical file"
    );
    assert_eq!(report.total_bytes, 300, "and to one file's worth of bytes");
    assert_eq!(report.unique_bytes, 300);
    assert_eq!(
        report.duplication_ratio, 0.0,
        "already-shared content is not a saving opportunity"
    );
}

// vhco:test observe.analyze_duplication -- the same inode on different devices is genuinely different files
#[test]
fn analyze_distinguishes_devices() {
    let artifacts = vec![
        artifact(
            "serde",
            "/a/x.rlib",
            ArtifactKind::Rlib,
            "aaa",
            100,
            (1, 10),
        ),
        artifact(
            "serde",
            "/b/x.rlib",
            ArtifactKind::Rlib,
            "aaa",
            100,
            (2, 10),
        ),
    ];

    let report = analyze_duplication(&artifacts, 0);

    assert_eq!(report.total_files, 2);
    assert_eq!(report.unique_files, 1);
}

// vhco:test observe.analyze_duplication -- an unknown (0,0) identity is treated as a distinct file rather than collapsing everything
#[test]
fn analyze_treats_unknown_identity_as_distinct() {
    let artifacts = vec![
        artifact("serde", "/a/x.rlib", ArtifactKind::Rlib, "aaa", 100, (0, 0)),
        artifact("serde", "/b/x.rlib", ArtifactKind::Rlib, "aaa", 100, (0, 0)),
    ];

    let report = analyze_duplication(&artifacts, 0);

    assert_eq!(
        report.total_files, 2,
        "platforms without inode data must not collapse unrelated files"
    );
}

// vhco:test observe.analyze_duplication -- totals are broken down per artifact kind
#[test]
fn analyze_splits_by_kind() {
    let artifacts = vec![
        artifact("serde", "/a/x.rlib", ArtifactKind::Rlib, "aaa", 500, (1, 1)),
        artifact("serde", "/b/x.rlib", ArtifactKind::Rlib, "aaa", 500, (1, 2)),
        artifact(
            "serde",
            "/a/x.rmeta",
            ArtifactKind::Rmeta,
            "bbb",
            100,
            (1, 3),
        ),
    ];

    let report = analyze_duplication(&artifacts, 0);

    let rlib = report
        .by_kind
        .iter()
        .find(|k| k.kind == ArtifactKind::Rlib)
        .expect("rlib breakdown");
    assert_eq!(rlib.total_bytes, 1000);
    assert_eq!(rlib.unique_bytes, 500);
    assert_eq!(rlib.file_count, 2);

    let rmeta = report
        .by_kind
        .iter()
        .find(|k| k.kind == ArtifactKind::Rmeta)
        .expect("rmeta breakdown");
    assert_eq!(rmeta.total_bytes, 100);
    assert_eq!(rmeta.unique_bytes, 100);
}

// vhco:test observe.analyze_duplication -- packages are ranked by wasted bytes, worst first
#[test]
fn analyze_ranks_by_wasted_bytes() {
    let artifacts = vec![
        artifact("small", "/a/s.rlib", ArtifactKind::Rlib, "s1", 10, (1, 1)),
        artifact("small", "/b/s.rlib", ArtifactKind::Rlib, "s1", 10, (1, 2)),
        artifact("big", "/a/b.rlib", ArtifactKind::Rlib, "b1", 1000, (1, 3)),
        artifact("big", "/b/b.rlib", ArtifactKind::Rlib, "b1", 1000, (1, 4)),
    ];

    let report = analyze_duplication(&artifacts, 0);

    assert_eq!(report.by_package[0].package_name, "big");
    assert_eq!(report.by_package[0].wasted_bytes, 1000);
    assert_eq!(report.by_package[1].package_name, "small");
    assert_eq!(report.by_package[1].wasted_bytes, 10);
}

// vhco:test observe.analyze_duplication -- empty input produces a zero report without dividing by zero
#[test]
fn analyze_empty_input() {
    let report = analyze_duplication(&[], 0);

    assert_eq!(report.total_files, 0);
    assert_eq!(report.total_bytes, 0);
    assert_eq!(report.duplication_ratio, 0.0);
    assert!(report.by_kind.is_empty());
    assert!(report.by_package.is_empty());
}

// vhco:test observe.analyze_duplication -- all-unique content reports a zero duplication ratio
#[test]
fn analyze_all_unique() {
    let artifacts = vec![
        artifact("a", "/a/x.rlib", ArtifactKind::Rlib, "h1", 100, (1, 1)),
        artifact("b", "/b/y.rlib", ArtifactKind::Rlib, "h2", 200, (1, 2)),
    ];

    let report = analyze_duplication(&artifacts, 0);

    assert_eq!(report.duplication_ratio, 0.0);
    assert_eq!(report.total_bytes, report.unique_bytes);
    assert!(report.by_package.iter().all(|p| p.wasted_bytes == 0));
}

// vhco:test observe.analyze_duplication -- the count of skipped missing artifacts is carried into the report
#[test]
fn analyze_carries_skipped_count() {
    let report = analyze_duplication(&[], 7);
    assert_eq!(report.skipped_missing, 7);
}

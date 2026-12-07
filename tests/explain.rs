//! PROP-2026-0006 r4 Phase 1: `why` and `align` over synthetic entries
//! (T-01..T-06, T-08, T-28, T-29).

use rust_shared_cache::domain::{Consumer, EnvDigest, ExplainedEntry, Explanation, ExternDigest};
use rust_shared_cache::features::explain::compare_variants::differences;
use rust_shared_cache::features::explain::{compare_variants, plan_alignment};
use std::path::PathBuf;
use std::process::Command;

fn explanation(name: &str, features: &[&str]) -> Explanation {
    Explanation {
        schema: 1,
        crate_name: name.into(),
        package: None,
        crate_version: Some("1.0.0".into()),
        features: features.iter().map(|f| f.to_string()).collect(),
        codegen: vec!["-C opt-level=0".into()],
        edition: Some("2021".into()),
        target: None,
        compiler: "rustc 1.96.0".into(),
        externs: Vec::new(),
        env: Vec::new(),
        other: vec!["--crate-type lib".into()],
        recorded_at: 100,
    }
}

fn entry(
    key: &str,
    explanation: Option<Explanation>,
    bytes: u64,
    users: &[(&str, i64)],
) -> ExplainedEntry {
    ExplainedEntry {
        key: key.into(),
        crate_name: explanation
            .as_ref()
            .map(|e| e.crate_name.clone())
            .unwrap_or_else(|| "x".into()),
        allocated_bytes: bytes,
        explanation,
        consumers: users
            .iter()
            .map(|(dir, at)| Consumer {
                target_dir: dir.to_string(),
                last_used: *at,
            })
            .collect(),
        output_digests: vec![format!("{key:0<16}")[..16].to_string()],
        compile_ms: None,
        own_crate: false,
    }
}

/// An explanation that links `extern_name` at the digest of `producer`'s output.
fn linking(name: &str, links: &[(&str, &str)]) -> Explanation {
    let mut e = explanation(name, &[]);
    e.externs = links
        .iter()
        .map(|(n, producer)| ExternDigest {
            name: n.to_string(),
            digest: format!("{producer:0<16}")[..16].to_string(),
        })
        .collect();
    e
}

// vhco:test explain.compare_variants -- T-01: two variants differing only in features name exactly that field with the added and removed members
#[test]
fn why_names_feature_difference() {
    let entries = [
        entry(
            "a1",
            Some(explanation("serde", &["default", "std"])),
            10,
            &[("/p", 5), ("/q", 6)],
        ),
        entry(
            "b1",
            Some(explanation("serde", &["default", "derive", "std"])),
            20,
            &[("/r", 7)],
        ),
    ];
    let reports = compare_variants("serde", &entries);
    assert_eq!(reports.len(), 1);
    let report = &reports[0];
    assert_eq!(report.label, "serde@1.0.0");
    assert_eq!(report.variants.len(), 2);
    assert_eq!(report.variants[0].keys, ["a1"]);
    assert!(report.variants[0].differs.is_empty());
    let differs = &report.variants[1].differs;
    assert_eq!(differs.len(), 1, "{differs:?}");
    assert_eq!(differs[0].field, "features");
    assert_eq!(differs[0].added, ["derive"]);
    assert!(differs[0].removed.is_empty());
    assert_eq!(report.entries, 2);
    assert_eq!(report.allocated_bytes, 30);
}

// vhco:test explain.compare_variants -- T-02: each field kind that changes produces exactly one Difference, in canonical order, and unchanged fields produce none
#[test]
fn why_names_each_field() {
    let reference = explanation("c", &["a"]);
    let mut changed = reference.clone();
    changed.crate_version = Some("2.0.0".into());
    changed.codegen = vec!["-C opt-level=3".into()];
    changed.edition = Some("2024".into());
    changed.target = Some("wasm32-unknown-unknown".into());
    changed.compiler = "rustc 1.97.0".into();
    changed.externs = vec![ExternDigest {
        name: "dep".into(),
        digest: "0123456789abcdef".into(),
    }];
    changed.env = vec![EnvDigest {
        name: "OUT_DIR".into(),
        value_digest: None,
    }];
    changed.other = vec!["--crate-type rlib".into()];
    let all = differences(&reference, &changed);
    let fields: Vec<&str> = all.iter().map(|d| d.field.as_str()).collect();
    assert_eq!(
        fields,
        ["version", "codegen", "edition", "target", "compiler", "externs", "env", "other"]
    );
    assert_eq!(all[0].added, ["2.0.0"]);
    assert_eq!(all[0].removed, ["1.0.0"]);
    assert!(differences(&reference, &reference).is_empty());

    // Within one unit (same version) why reports the same changes minus version.
    changed.crate_version = reference.crate_version.clone();
    let entries = [
        entry("a", Some(reference), 1, &[("/p", 2), ("/q", 2)]),
        entry("b", Some(changed), 1, &[("/r", 1)]),
    ];
    let reports = compare_variants("c", &entries);
    let fields: Vec<&str> = reports[0].variants[1]
        .differs
        .iter()
        .map(|d| d.field.as_str())
        .collect();
    assert_eq!(
        fields,
        ["codegen", "edition", "target", "compiler", "externs", "env", "other"]
    );
}

// vhco:test explain.compare_variants -- T-03: the reference has the most consumers, then the latest use, then the smallest key; identical explanations recorded at different times form one variant
#[test]
fn reference_variant_order() {
    let mut later = explanation("o", &["x"]);
    later.recorded_at = 999;
    let entries = [
        entry("k3", Some(explanation("o", &["z"])), 1, &[("/a", 50)]),
        entry("k2", Some(explanation("o", &["y"])), 1, &[("/a", 90)]),
        entry(
            "k1",
            Some(explanation("o", &["x"])),
            1,
            &[("/a", 10), ("/b", 10)],
        ),
        entry("k0", Some(later), 1, &[]),
        entry("k4", Some(explanation("o", &["w"])), 1, &[("/a", 90)]),
    ];
    let report = &compare_variants("o", &entries)[0];
    let keys: Vec<Vec<String>> = report.variants.iter().map(|v| v.keys.clone()).collect();
    assert_eq!(
        keys,
        [
            vec!["k0".to_string(), "k1".into()],
            vec!["k2".into()],
            vec!["k4".into()],
            vec!["k3".into()]
        ]
    );
    let indices: Vec<u32> = report.variants.iter().map(|v| v.index).collect();
    assert_eq!(indices, [1, 2, 3, 4]);
    assert_eq!(report.variants[0].explanation.recorded_at, 999);
}

fn cli() -> PathBuf {
    // Cargo's own path to the binary: test binaries moved in newer Cargo (Rust 1.100).
    PathBuf::from(env!("CARGO_BIN_EXE_cargo-shared-cache"))
}

// vhco:test explain.compare_variants -- T-04: an unknown crate prints "not in the cache" and exits 0; an invalid name exits 2 with the exact error; an empty cache says so
#[test]
fn unknown_and_invalid_crate() {
    let dir = tempfile::tempdir().unwrap();
    let run = |args: &[&str]| {
        Command::new(cli())
            .args(args)
            .env("XDG_CACHE_HOME", dir.path())
            .output()
            .unwrap()
    };
    let empty = run(&["why", "serde"]);
    assert_eq!(empty.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&empty.stdout), "cache is empty\n");
    std::fs::create_dir_all(dir.path().join("rust-cache/invocations")).unwrap();
    let unknown = run(&["why", "no-such-crate"]);
    assert_eq!(unknown.status.code(), Some(0));
    assert_eq!(
        String::from_utf8_lossy(&unknown.stdout),
        "no_such_crate: not in the cache\n"
    );
    let invalid = run(&["why", "bad name!"]);
    assert_eq!(invalid.status.code(), Some(2));
    assert_eq!(
        String::from_utf8_lossy(&invalid.stderr),
        "error: invalid crate name \"bad name!\": expected 1-64 characters from [A-Za-z0-9_-]\n"
    );
    assert!(invalid.stdout.is_empty());
    assert_eq!(
        run(&["why", "serde", "--limit", "0"]).status.code(),
        Some(2)
    );
    assert_eq!(
        run(&["align", "--min-variants", "1"]).status.code(),
        Some(2)
    );
    assert_eq!(run(&["align", "--json", "--json"]).status.code(), Some(2));
}

// vhco:test explain.plan_alignment -- T-05: crates rank by bytes held in non-reference variants, then by name
#[test]
fn alignment_ranking() {
    let entries = [
        entry(
            "a1",
            Some(explanation("alpha", &["x"])),
            5,
            &[("/p", 1), ("/q", 1)],
        ),
        entry("a2", Some(explanation("alpha", &["y"])), 30, &[("/r", 1)]),
        entry(
            "b1",
            Some(explanation("beta", &["x"])),
            5,
            &[("/p", 1), ("/q", 1)],
        ),
        entry("b2", Some(explanation("beta", &["y"])), 30, &[("/r", 1)]),
        entry(
            "c1",
            Some(explanation("gamma", &["x"])),
            5,
            &[("/p", 1), ("/q", 1)],
        ),
        entry("c2", Some(explanation("gamma", &["y"])), 40, &[("/r", 1)]),
        entry("d1", Some(explanation("delta", &["x"])), 99, &[]),
    ];
    let report = plan_alignment(&entries, 2);
    let order: Vec<(&str, u64)> = report
        .crates
        .iter()
        .map(|c| (c.crate_name.as_str(), c.reclaimable_bytes))
        .collect();
    assert_eq!(
        order,
        [("gamma@1.0.0", 40), ("alpha@1.0.0", 30), ("beta@1.0.0", 30)]
    );
    assert_eq!(report.total_reclaimable_bytes, 100);
    assert_eq!(report.crates[0].fields, ["features"]);
}

// vhco:test explain.plan_alignment -- T-06: --min-variants filters crates, and an empty cache yields an empty report rendered as "nothing to align"
#[test]
fn alignment_threshold_and_empty() {
    let entries = [
        entry("a1", Some(explanation("two", &["x"])), 1, &[("/p", 1)]),
        entry("a2", Some(explanation("two", &["y"])), 1, &[]),
        entry("b1", Some(explanation("three", &["x"])), 1, &[("/p", 1)]),
        entry("b2", Some(explanation("three", &["y"])), 1, &[]),
        entry("b3", Some(explanation("three", &["z"])), 1, &[]),
    ];
    let three = plan_alignment(&entries, 3);
    let names: Vec<&str> = three.crates.iter().map(|c| c.crate_name.as_str()).collect();
    assert_eq!(names, ["three@1.0.0"]);
    let empty = plan_alignment(&[], 2);
    assert!(empty.crates.is_empty() && empty.roots.is_empty());
    assert_eq!(
        rust_shared_cache::io::cli::render_align(&empty),
        "nothing to align\n"
    );
}

// vhco:test explain.plan_alignment -- T-08: the JSON documents of why and align carry exactly the field names of TYPE-03 and TYPE-04
#[test]
fn json_schemas() {
    let entries = [
        entry("a1", Some(explanation("serde", &["x"])), 1, &[("/p", 1)]),
        entry("a2", Some(explanation("serde", &["y"])), 1, &[]),
        ExplainedEntry {
            crate_name: "serde".into(),
            ..entry("u1", None, 1, &[])
        },
    ];
    let keys = |v: &serde_json::Value| -> Vec<String> {
        let mut k: Vec<String> = v.as_object().unwrap().keys().cloned().collect();
        k.sort();
        k
    };
    let all = serde_json::to_value(compare_variants("serde", &entries)).unwrap();
    let units = all.as_array().expect("why --json is an array");
    assert_eq!(units.len(), 2, "one unit plus the unexplained report");
    let why = &units[0];
    assert_eq!(
        keys(why),
        [
            "allocated_bytes",
            "crate",
            "entries",
            "label",
            "package",
            "unexplained",
            "variants",
            "version"
        ]
    );
    assert_eq!(units[1]["label"], "serde@?");
    assert_eq!(units[1]["unexplained"]["entries"], 1);
    assert_eq!(
        keys(&why["variants"][0]),
        [
            "allocated_bytes",
            "consumers",
            "differs",
            "explanation",
            "index",
            "keys",
            "last_used"
        ]
    );
    assert_eq!(
        keys(&why["variants"][1]["differs"][0]),
        ["added", "field", "removed"]
    );
    assert_eq!(keys(&why["unexplained"]), ["allocated_bytes", "entries"]);
    assert_eq!(
        keys(&why["variants"][0]["explanation"]),
        [
            "codegen",
            "compiler",
            "crate_name",
            "crate_version",
            "edition",
            "env",
            "externs",
            "features",
            "other",
            "package",
            "recorded_at",
            "schema",
            "target"
        ]
    );
    let align = serde_json::to_value(plan_alignment(&entries, 2)).unwrap();
    assert_eq!(keys(&align), ["crates", "roots", "total_reclaimable_bytes"]);
    assert_eq!(
        keys(&align["crates"][0]),
        [
            "crate",
            "fields",
            "follows_from",
            "reclaimable_bytes",
            "variants"
        ]
    );
    assert_eq!(
        keys(&align["roots"][0]),
        [
            "attributed_bytes",
            "crate",
            "dependents",
            "differences",
            "fields"
        ]
    );
}

// vhco:test explain.plan_alignment -- T-28: a chain A (features) <- B (externs) <- C (externs) is reported as one root A with dependents B and C; C follows A, not B; A's attributed bytes are A+B+C
#[test]
fn alignment_traces_extern_chains() {
    let entries = [
        entry(
            "a_ref",
            Some(explanation("a", &["x"])),
            1,
            &[("/p", 2), ("/q", 2)],
        ),
        entry(
            "a_var",
            Some(explanation("a", &["x", "std"])),
            10,
            &[("/r", 1)],
        ),
        entry(
            "b_ref",
            Some(linking("b", &[("a", "a_ref")])),
            1,
            &[("/p", 2), ("/q", 2)],
        ),
        entry(
            "b_var",
            Some(linking("b", &[("a", "a_var")])),
            100,
            &[("/r", 1)],
        ),
        entry(
            "c_ref",
            Some(linking("c", &[("b", "b_ref")])),
            1,
            &[("/p", 2), ("/q", 2)],
        ),
        entry(
            "c_var",
            Some(linking("c", &[("b", "b_var")])),
            1000,
            &[("/r", 1)],
        ),
    ];
    let report = plan_alignment(&entries, 2);
    assert_eq!(report.roots.len(), 1, "{:?}", report.roots);
    let root = &report.roots[0];
    assert_eq!(root.crate_name, "a@1.0.0");
    assert_eq!(root.fields, ["features"]);
    assert_eq!(root.differences[0].added, ["std"]);
    assert_eq!(root.dependents, ["b@1.0.0", "c@1.0.0"]);
    assert_eq!(root.attributed_bytes, 1110);
    let follows = |name: &str| {
        report
            .crates
            .iter()
            .find(|c| c.crate_name == format!("{name}@1.0.0"))
            .unwrap()
            .follows_from
            .clone()
    };
    assert_eq!(follows("c"), ["a@1.0.0"]);
    assert_eq!(follows("b"), ["a@1.0.0"]);
    assert!(follows("a").is_empty());
    let text = rust_shared_cache::io::cli::render_align(&report);
    assert!(
        text.contains("root causes\n  a@1.0.0  features (+std)  2 dependents"),
        "{text}"
    );
    assert!(text.contains("follows a@1.0.0"), "{text}");
}

// vhco:test explain.plan_alignment -- T-29: an extern digest matching no entry makes a root with field externs; a variant following two roots appears in both; a defended cycle makes both variants roots; a match on a reference variant makes a root
#[test]
fn alignment_root_edge_cases() {
    // Unknown digest.
    let unknown = [
        entry(
            "u_ref",
            Some(linking("u", &[("gone", "zz_ref")])),
            1,
            &[("/p", 2), ("/q", 2)],
        ),
        entry(
            "u_var",
            Some(linking("u", &[("gone", "zz_var")])),
            5,
            &[("/r", 1)],
        ),
    ];
    let report = plan_alignment(&unknown, 2);
    assert_eq!(report.roots.len(), 1);
    assert_eq!(report.roots[0].crate_name, "u@1.0.0");
    assert_eq!(report.roots[0].fields, ["externs"]);

    // Two roots.
    let two = [
        entry(
            "a_ref",
            Some(explanation("a", &["x"])),
            1,
            &[("/p", 2), ("/q", 2)],
        ),
        entry("a_var", Some(explanation("a", &["y"])), 1, &[("/r", 1)]),
        entry(
            "b_ref",
            Some(explanation("b", &["x"])),
            1,
            &[("/p", 2), ("/q", 2)],
        ),
        entry("b_var", Some(explanation("b", &["y"])), 1, &[("/r", 1)]),
        entry(
            "c_ref",
            Some(linking("c", &[("a", "a_ref"), ("b", "b_ref")])),
            1,
            &[("/p", 2), ("/q", 2)],
        ),
        entry(
            "c_var",
            Some(linking("c", &[("a", "a_var"), ("b", "b_var")])),
            7,
            &[("/r", 1)],
        ),
    ];
    let report = plan_alignment(&two, 2);
    let roots: Vec<(&str, Vec<String>)> = report
        .roots
        .iter()
        .map(|r| (r.crate_name.as_str(), r.dependents.clone()))
        .collect();
    assert_eq!(
        roots,
        [
            ("a@1.0.0", vec!["c@1.0.0".to_string()]),
            ("b@1.0.0", vec!["c@1.0.0".to_string()])
        ]
    );
    let c = report
        .crates
        .iter()
        .find(|c| c.crate_name == "c@1.0.0")
        .unwrap();
    assert_eq!(c.follows_from, ["a@1.0.0", "b@1.0.0"]);

    // Cycle: x_var links y_var's output and y_var links x_var's.
    let cycle = [
        entry(
            "x_ref",
            Some(linking("x", &[("y", "y_ref")])),
            1,
            &[("/p", 2), ("/q", 2)],
        ),
        entry(
            "x_var",
            Some(linking("x", &[("y", "y_var")])),
            1,
            &[("/r", 1)],
        ),
        entry(
            "y_ref",
            Some(linking("y", &[("x", "x_ref")])),
            1,
            &[("/p", 2), ("/q", 2)],
        ),
        entry(
            "y_var",
            Some(linking("y", &[("x", "x_var")])),
            1,
            &[("/r", 1)],
        ),
    ];
    let report = plan_alignment(&cycle, 2);
    let names: Vec<&str> = report.roots.iter().map(|r| r.crate_name.as_str()).collect();
    assert_eq!(names, ["x@1.0.0", "y@1.0.0"]);

    // The changed digest belongs to the dependency's REFERENCE variant.
    let reference = [
        entry(
            "d_ref",
            Some(explanation("d", &["x"])),
            1,
            &[("/p", 2), ("/q", 2)],
        ),
        entry("d_var", Some(explanation("d", &["y"])), 1, &[("/r", 1)]),
        entry(
            "e_ref",
            Some(linking("e", &[("d", "d_var")])),
            1,
            &[("/p", 2), ("/q", 2)],
        ),
        entry(
            "e_var",
            Some(linking("e", &[("d", "d_ref")])),
            1,
            &[("/r", 1)],
        ),
    ];
    let report = plan_alignment(&reference, 2);
    let e = report
        .crates
        .iter()
        .find(|c| c.crate_name == "e@1.0.0")
        .unwrap();
    assert!(e.follows_from.is_empty());
    assert!(report.roots.iter().any(|r| r.crate_name == "e@1.0.0"));
}

// vhco:test explain.compare_variants -- T-30 (r6, R19): two versions of one package are separate units and never compare; two packages' build scripts are separate units labelled with their package; a record without a package groups by crate name
#[test]
fn units_separate_versions_and_packages() {
    let mut old = explanation("bitflags", &["default"]);
    old.crate_version = Some("1.3.2".into());
    old.package = Some("bitflags".into());
    let mut new = explanation("bitflags", &["serde"]);
    new.crate_version = Some("2.13.0".into());
    new.package = Some("bitflags".into());
    let mut new_std = new.clone();
    new_std.features = vec!["serde".into(), "std".into()];
    let mut serde_build = explanation("build_script_build", &[]);
    serde_build.package = Some("serde".into());
    serde_build.crate_version = Some("1.0.228".into());
    let mut libc_build = explanation("build_script_build", &["std"]);
    libc_build.package = Some("libc".into());
    libc_build.crate_version = Some("1.0.228".into());
    let nameless = explanation("plain", &["x"]);
    let entries = [
        entry("o1", Some(old), 1, &[("/p", 1), ("/q", 1)]),
        entry("n1", Some(new), 2, &[("/p", 1)]),
        entry("n2", Some(new_std), 3, &[]),
        entry("s1", Some(serde_build), 4, &[("/p", 1)]),
        entry("l1", Some(libc_build), 5, &[("/p", 1)]),
        entry("x1", Some(nameless), 6, &[]),
    ];

    let reports = compare_variants("bitflags", &entries);
    let labels: Vec<&str> = reports.iter().map(|r| r.label.as_str()).collect();
    assert_eq!(labels, ["bitflags@1.3.2", "bitflags@2.13.0"]);
    assert_eq!(reports[0].variants.len(), 1);
    assert_eq!(reports[1].variants.len(), 2);
    let differs = &reports[1].variants[1].differs;
    assert_eq!(differs.len(), 1, "{differs:?}");
    assert_eq!(differs[0].field, "features");
    assert_eq!(differs[0].added, ["std"]);

    let builds = compare_variants("build_script_build", &entries);
    let labels: Vec<&str> = builds.iter().map(|r| r.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "libc/build_script_build@1.0.228",
            "serde/build_script_build@1.0.228"
        ]
    );
    assert!(builds.iter().all(|r| r.variants.len() == 1));
    // A package name also selects that package's build script.
    let serde = compare_variants("serde", &entries);
    assert_eq!(serde[0].label, "serde/build_script_build@1.0.228");

    assert_eq!(compare_variants("plain", &entries)[0].label, "plain@1.0.0");

    let align = plan_alignment(&entries, 2);
    let rows: Vec<&str> = align.crates.iter().map(|c| c.crate_name.as_str()).collect();
    assert_eq!(rows, ["bitflags@2.13.0"]);
    assert_eq!(align.roots[0].fields, ["features"]);
    assert_eq!(align.roots[0].differences[0].added, ["std"]);
}

// vhco:test explain.summarize_reuse -- T-04 (PROP-2026-0010 R6, R7): exact figures over synthetic entries: the storing target dir is not a restore, restores and bytes multiply by the other target dirs, time sums only entries that recorded compile_ms, sums saturate; the rendered section has the exact CMD-01 lines, and an empty cache renders one line
#[test]
fn summarize_reuse_counts_other_target_dirs_only() {
    use rust_shared_cache::domain::ReuseSummary;
    use rust_shared_cache::features::explain::summarize_reuse;
    use rust_shared_cache::io::cli::render_reuse_summary;

    let timed = |e: ExplainedEntry, ms: u64| ExplainedEntry {
        compile_ms: Some(ms),
        ..e
    };
    let entries = [
        // stored once, never reused
        entry("a", None, 100, &[("/p/target", 1)]),
        // reused by two other target dirs, time known: 3 consumers -> 2 restores
        timed(
            entry(
                "b",
                None,
                1000,
                &[("/p/target", 1), ("/q/target", 2), ("/r/target", 3)],
            ),
            1500,
        ),
        // reused by one other, time unknown (stored before v0.5.0)
        entry("c", None, 10, &[("/p/target", 1), ("/q/target", 2)]),
        // no consumer record at all: not a restore, never below zero
        entry("d", None, 7, &[]),
    ];
    let summary = summarize_reuse(&entries);
    assert_eq!(
        summary,
        ReuseSummary {
            entries: 4,
            entry_bytes: 1117,
            reused_entries: 2,
            reused_bytes: 1010,
            restores: 3,
            restored_bytes: 2010,
            avoided_ms: 3000,
            timed_reused_entries: 1,
            own_crate_entries: 0,
            own_crate_bytes: 0,
        }
    );

    let text = render_reuse_summary(&summary);
    assert_eq!(
        text,
        "Cache reuse (from the cache; all projects):\n\
         \x20 entries                  4  (1.1 KiB)\n\
         \x20 used by ≥ 2 target dirs  2  (1010 B)\n\
         \x20 restores elsewhere       3  (at least; counted once per target directory)\n\
         \x20 restored, not compiled   2.0 KiB\n\
         \x20 compile time avoided     at least 3s  (known for 1 of 2 reused entries)\n"
    );

    let untimed = summarize_reuse(&entries[2..3]);
    assert!(render_reuse_summary(&untimed).contains(
        "  compile time avoided     unknown (recorded for entries stored by v0.5.0 or later)\n"
    ));
    let long = ReuseSummary {
        entries: 1,
        reused_entries: 1,
        timed_reused_entries: 1,
        avoided_ms: 3_723_000,
        ..Default::default()
    };
    assert!(render_reuse_summary(&long).contains("at least 1h 2m 3s"));
    // PROP-2026-0012 C-06: own-crate entries are counted apart, and the line appears only with them.
    let own = summarize_reuse(&[ExplainedEntry {
        own_crate: true,
        ..entry("o", None, 2048, &[("/p", 1)])
    }]);
    assert_eq!((own.own_crate_entries, own.own_crate_bytes), (1, 2048));
    assert!(render_reuse_summary(&own).contains("  of them own crates       1  (2.0 KiB)\n"));
    assert!(!text.contains("own crates"));
    assert_eq!(
        render_reuse_summary(&ReuseSummary::default()),
        "Cache reuse (from the cache; all projects):\n  no entries yet — build a project with the cache enabled\n"
    );

    let huge = [timed(
        entry("h", None, u64::MAX, &[("/a", 1), ("/b", 2), ("/c", 3)]),
        u64::MAX,
    )];
    let s = summarize_reuse(&huge);
    assert_eq!(
        (s.restored_bytes, s.avoided_ms),
        (u64::MAX, u64::MAX),
        "saturates"
    );
}

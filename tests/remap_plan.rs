mod support;

use rust_shared_cache::domain::{RemapInput, RemapPlan, RemapStatus};
use rust_shared_cache::features::invocation::{plan_remap, TargetDirLocator};
use rust_shared_cache::infra::FsTargetDirLocator;

fn input() -> RemapInput {
    RemapInput {
        cacheable: true,
        caller_remapped: false,
        disabled: false,
        out_dir: Some("/home/you/p/a/target/debug/deps".into()),
        target_dir: Some("/home/you/p/a/target".into()),
    }
}

// vhco:test invocation.plan_remap -- a cacheable compilation whose output directory is inside a located target directory gets exactly one rule, mapping that target directory onto the fixed destination
#[test]
fn a_cacheable_compile_in_a_target_dir_is_remapped() {
    let plan = plan_remap(&input());
    assert_eq!(plan.status, RemapStatus::Injected);
    assert_eq!(plan.rules.len(), 1);
    assert_eq!(plan.rules[0].from, "/home/you/p/a/target");
    assert_eq!(plan.rules[0].to, "/__rust_cache_target__");
    assert_eq!(
        plan.arguments(),
        vec!["--remap-path-prefix=/home/you/p/a/target=/__rust_cache_target__"]
    );
}

// vhco:test invocation.plan_remap -- the opt-out wins over everything, including a caller remap, and adds nothing
#[test]
fn the_opt_out_adds_nothing() {
    let plan = plan_remap(&RemapInput {
        disabled: true,
        caller_remapped: true,
        ..input()
    });
    assert_eq!(plan, RemapPlan::none(RemapStatus::Disabled));
    assert!(plan.arguments().is_empty());
}

// vhco:test invocation.plan_remap -- a remap the caller supplied is respected and nothing is added beside it
#[test]
fn a_caller_remap_is_left_alone() {
    let plan = plan_remap(&RemapInput {
        caller_remapped: true,
        ..input()
    });
    assert_eq!(plan, RemapPlan::none(RemapStatus::CallerSupplied));
}

// vhco:test invocation.plan_remap -- a compilation that is not cached (a workspace crate, a probe) keeps the user's real paths
#[test]
fn an_uncacheable_compile_is_not_touched() {
    let plan = plan_remap(&RemapInput {
        cacheable: false,
        ..input()
    });
    assert_eq!(plan, RemapPlan::none(RemapStatus::NotApplicable));
}

// vhco:test invocation.plan_remap -- when the target directory is unknown, or does not actually contain the output directory, nothing is added, because a remap covering the wrong prefix is worse than none
#[test]
fn an_unestablished_target_dir_means_no_remap() {
    for broken in [
        RemapInput {
            out_dir: None,
            ..input()
        },
        RemapInput {
            target_dir: None,
            ..input()
        },
        RemapInput {
            target_dir: Some("/somewhere/else/target".into()),
            ..input()
        },
        // a string prefix that is not a path prefix
        RemapInput {
            target_dir: Some("/home/you/p/a/targ".into()),
            ..input()
        },
    ] {
        assert_eq!(
            plan_remap(&broken),
            RemapPlan::none(RemapStatus::Unavailable),
            "{broken:?}"
        );
    }
}

// vhco:test invocation.plan_remap -- the destination is the same for every project, so identical dependencies key identically
#[test]
fn two_projects_get_the_same_destination() {
    let b = plan_remap(&RemapInput {
        out_dir: Some("/other/place/b/target/debug/deps".into()),
        target_dir: Some("/other/place/b/target".into()),
        ..input()
    });
    assert_eq!(b.rules[0].to, plan_remap(&input()).rules[0].to);
    assert_ne!(b.rules[0].from, plan_remap(&input()).rules[0].from);
}

// vhco:test invocation.plan_remap -- the locator finds the nearest ancestor holding CACHEDIR.TAG, so a custom or shared target directory is found without being told, and nothing is found where Cargo never wrote one
#[test]
fn the_locator_finds_the_cachedir_tag() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("build-output");
    let deps = target.join("debug/deps");
    std::fs::create_dir_all(&deps).unwrap();
    assert_eq!(FsTargetDirLocator.locate(&deps), None, "no tag yet");
    std::fs::write(
        target.join("CACHEDIR.TAG"),
        "Signature: 8a477f597d28d172789f06886806bc55\n",
    )
    .unwrap();
    assert_eq!(FsTargetDirLocator.locate(&deps), Some(target.clone()));
    assert_eq!(FsTargetDirLocator.locate(&target), Some(target));
}

// vhco:test invocation.plan_remap -- T-03 (PROP-2026-0010 R1..R3): with no CACHEDIR.TAG above --out-dir the locator falls back to the nearest ancestor holding Cargo's .rustc_info.json; CACHEDIR.TAG wins wherever it is; a tagged triple directory is found before an untagged target root; nothing is found with neither marker
#[test]
fn the_locator_falls_back_to_rustc_info() {
    let tag = |dir: &std::path::Path| {
        std::fs::write(
            dir.join("CACHEDIR.TAG"),
            "Signature: 8a477f597d28d172789f06886806bc55\n",
        )
        .unwrap()
    };
    let info = |dir: &std::path::Path| std::fs::write(dir.join(".rustc_info.json"), "{}").unwrap();

    // info only: a target directory Cargo did not create
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("target");
    let deps = target.join("debug/deps");
    std::fs::create_dir_all(&deps).unwrap();
    info(&target);
    assert_eq!(FsTargetDirLocator.locate(&deps), Some(target.clone()));

    // both, at different depths: CACHEDIR.TAG wins even when it is further up
    let outer = dir.path().to_path_buf();
    tag(&outer);
    assert_eq!(FsTargetDirLocator.locate(&deps), Some(outer));

    // --target layout: Cargo tagged <target>/<triple>; the untagged root holds .rustc_info.json
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("target");
    let triple = target.join("x86_64-unknown-linux-gnu");
    let deps = triple.join("debug/deps");
    std::fs::create_dir_all(&deps).unwrap();
    info(&target);
    tag(&triple);
    assert_eq!(FsTargetDirLocator.locate(&deps), Some(triple));

    // a directory named .rustc_info.json is not a marker; neither marker → None
    let dir = tempfile::tempdir().unwrap();
    let deps = dir.path().join("t/debug/deps");
    std::fs::create_dir_all(&deps).unwrap();
    std::fs::create_dir_all(dir.path().join("t/.rustc_info.json")).unwrap();
    assert_eq!(FsTargetDirLocator.locate(&deps), None);
}

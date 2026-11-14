use crate::domain::ObserveError;
use crate::features::observe;
use crate::infra::{
    Blake3Hasher, BundleStoreFs, CargoRunner, FsArtifactLister, ObservationDb, SystemClock,
};
use crate::io::cli::{render_machine_summary, render_report, Cli, Command};
use std::path::{Path, PathBuf};

// vhco:surface cli kind cli calls observe.collect_artifacts, observe.hash_artifacts, observe.analyze_duplication, observe.record_observation, observe.summarize_machine, gc.mark_reachable, gc.plan_eviction, doctor.diagnose_cache, explain.compare_variants, explain.plan_alignment
// vhco:about The Cargo subcommand. Composition happens here and only here: adapters are built and passed into the pure use cases as ports.

// vhco:trigger cli observe/collect_artifacts = cargo shared-cache observe
// vhco:trigger cli observe/hash_artifacts = cargo shared-cache observe
// vhco:trigger cli observe/analyze_duplication = cargo shared-cache observe
// vhco:trigger cli observe/record_observation = cargo shared-cache observe
// vhco:trigger cli observe/summarize_machine = cargo shared-cache stats
// vhco:trigger cli gc/mark_reachable = cargo shared-cache gc
// vhco:trigger cli gc/plan_eviction = cargo shared-cache gc --max-size 20GB
// vhco:trigger cli doctor/diagnose_cache = cargo shared-cache doctor
// vhco:trigger cli explain/compare_variants = cargo shared-cache why serde
// vhco:trigger cli explain/plan_alignment = cargo shared-cache align
pub fn run(cli: Cli) -> Result<i32, ObserveError> {
    match cli.command {
        Command::Observe { path, cargo_args } => observe_project(Path::new(&path), &cargo_args),
        Command::Stats => {
            let store =
                ObservationDb::open(&ObservationDb::default_path()).map_err(ObserveError::Store)?;
            let summary = observe::summarize_machine(&store).map_err(ObserveError::Store)?;
            print!("{}", render_machine_summary(&summary));
            Ok(0)
        }
        Command::Doctor => {
            run_doctor();
            Ok(0)
        }
        Command::Gc {
            dry_run,
            max_size,
            older_than_days,
        } => run_gc(dry_run, &max_size, older_than_days),
        Command::Why {
            crate_name,
            json,
            limit,
        } => Ok(run_why(&crate_name, json, limit)),
        Command::Align { json, min_variants } => Ok(run_align(json, min_variants)),
    }
}

/// `why <crate>` (PROP-2026-0006 CMD-01): exit 2 on an invalid name, else 0.
fn run_why(crate_name: &str, json: bool, limit: u32) -> i32 {
    use crate::features::explain::{compare_variants, ExplainStore};
    let valid = !crate_name.is_empty()
        && crate_name.len() <= 64
        && crate_name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if !valid {
        eprintln!(
            "error: invalid crate name \"{crate_name}\": expected 1-64 characters from [A-Za-z0-9_-]"
        );
        return 2;
    }
    let name = crate_name.replace('-', "_");
    let root = BundleStoreFs::default_root();
    let entries = crate::infra::FsExplainStore::new(root.clone()).load_all();
    let reports = compare_variants(&name, &entries);
    if json {
        println!("{}", serde_json::to_string(&reports).unwrap_or_default());
    } else if !root.join("invocations").is_dir() {
        println!("cache is empty");
    } else {
        print!("{}", crate::io::cli::render_why(&name, &reports, limit));
    }
    0
}

/// `align` (PROP-2026-0006 CMD-02): advice only, always exit 0.
fn run_align(json: bool, min_variants: u32) -> i32 {
    use crate::features::explain::{plan_alignment, ExplainStore};
    let root = BundleStoreFs::default_root();
    let entries = crate::infra::FsExplainStore::new(root.clone()).load_all();
    let report = plan_alignment(&entries, min_variants);
    if json {
        println!("{}", serde_json::to_string(&report).unwrap_or_default());
    } else if !root.join("invocations").is_dir() {
        println!("cache is empty");
    } else {
        print!("{}", crate::io::cli::render_align(&report));
    }
    0
}

/// Observe one project: run the real build, hash what it produced, report duplication.
fn observe_project(path: &Path, cargo_args: &[String]) -> Result<i32, ObserveError> {
    // Composition root: build every adapter, then hand them to pure use cases.
    let runner = CargoRunner;
    let lister = FsArtifactLister;
    let hasher = Blake3Hasher;
    let clock = SystemClock;

    let (messages, exit_code) = runner.run(path, cargo_args)?;

    // The observer is inert: a failing build is still reported faithfully and its
    // exit code forwarded, rather than being masked by our own analysis.
    if exit_code != 0 {
        return Ok(exit_code);
    }

    let collected = observe::collect_artifacts(&messages, &lister);
    let hashed = observe::hash_artifacts(&collected.artifacts, &hasher);
    let report = observe::analyze_duplication(&hashed, collected.skipped_missing);

    let project = project_name(path);
    print!("\n{}", render_report(&project, &report));

    match ObservationDb::open(&ObservationDb::default_path()) {
        Ok(store) => {
            observe::record_observation(&project, &report, &store, &clock)
                .map_err(ObserveError::Store)?;
            if let Ok(summary) = observe::summarize_machine(&store) {
                if summary.project_count > 1 {
                    print!("{}", render_machine_summary(&summary));
                }
            }
        }
        // Losing the store must never fail a build — it is an index, not authority.
        Err(error) => eprintln!("shared-cache: observation store unavailable: {error}"),
    }

    Ok(exit_code)
}

fn project_name(path: &Path) -> String {
    std::fs::canonicalize(path)
        .unwrap_or_else(|_| PathBuf::from(path))
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "unknown".to_string())
}

/// Bring the cache under its size and age limits.
fn run_gc(dry_run: bool, max_size: &str, older_than_days: i64) -> Result<i32, ObserveError> {
    use crate::features::gc::{mark_reachable, plan_eviction, EntryEnumerator};
    use crate::features::roots::{filter_live_roots, ProcessLiveness, RootRegistry};
    use crate::infra::{FsEntryStore, FsRootRegistry, ProcLiveness};

    let max_bytes = crate::io::cli::parse_size(max_size)
        .ok_or_else(|| ObserveError::Io(format!("could not parse size: {max_size}")))?;
    let store = FsEntryStore::new(BundleStoreFs::default_root());
    let entries = store.entries();

    // Spare every entry a running build has declared it is reading.
    //
    // Until v0.3.2 this passed an empty pin set, with a comment claiming "a
    // build holds its own per-key lock, which is what keeps a live restore
    // safe". That was false: the wrapper took its lock only on the store path
    // after a miss, never on the restore path, so this could delete an entry
    // between a build's manifest load and its restore.
    //
    // A root left by a process that has since exited is ignored, so a crashed
    // build cannot pin an entry forever — the failure mode a reference count
    // would have had.
    let registry = FsRootRegistry::new(&BundleStoreFs::default_root());
    let live = ProcLiveness.live_pids();
    let pinned: Vec<crate::domain::BuildKey> =
        filter_live_roots(&RootRegistry::list(&registry), &live)
            .into_iter()
            .map(crate::domain::BuildKey::new)
            .collect();
    let reachable = mark_reachable(&entries, &pinned);
    let now = SystemClock.now_unix_public();
    let plan = plan_eviction(
        &entries,
        &reachable,
        &pinned,
        max_bytes,
        older_than_days.saturating_mul(86_400),
        now,
        dry_run,
    );

    let mut evicted = 0usize;
    if !plan.dry_run {
        for key in &plan.evict {
            if store.remove(key) {
                evicted += 1;
            }
        }
    } else {
        evicted = plan.evict.len();
    }

    print!(
        "{}",
        crate::io::cli::render_gc(&crate::domain::GcReport {
            scanned: entries.len(),
            evicted,
            freed_bytes: plan.freed_bytes,
            reclaimed_bytes: plan.reclaimed_bytes,
            dry_run: plan.dry_run,
        })
    );
    // Closure records written by v0.3.4–v0.3.10 hold plaintext environment
    // values; rewrite them with names only (PROP-2026-0008 C-02).
    let scrub = crate::features::closure::ClosureScrubber::scrub(
        &crate::infra::FsClosureStore::new(BundleStoreFs::default_root()),
        plan.dry_run,
    );
    print!("{}", crate::io::cli::render_scrub(&scrub, plan.dry_run));
    Ok(0)
}

/// The remap decision for the working directory's own target directory, which
/// is what `doctor` can know without a compilation in front of it.
fn doctor_remap_plan() -> crate::domain::RemapPlan {
    use crate::features::invocation::TargetDirLocator;
    let out_dir = std::env::current_dir()
        .unwrap_or_default()
        .join("target/debug/deps");
    let target = crate::infra::FsTargetDirLocator.locate(&out_dir);
    crate::features::invocation::plan_remap(&crate::domain::RemapInput {
        cacheable: true,
        caller_remapped: false,
        disabled: std::env::var_os("RUST_CACHE_NO_AUTO_REMAP").is_some(),
        out_dir: out_dir.to_str().map(String::from),
        target_dir: target.and_then(|dir| dir.to_str().map(String::from)),
    })
}

fn run_doctor() {
    use crate::features::doctor::diagnose_cache;
    use crate::features::gc::EntryEnumerator;
    use crate::features::materialize::{choose_strategy, FsProbe};
    use crate::infra::{FsCapabilityProbe, FsEntryStore};

    // Probe against the current project's target directory, since that is the
    // pairing that decides whether links are possible in practice.
    let root = BundleStoreFs::default_root();
    let target = std::env::current_dir()
        .unwrap_or_default()
        .join("target/debug/deps");
    let capabilities = FsCapabilityProbe.capabilities(&root, &target);
    let strategy = choose_strategy(&capabilities, crate::domain::Strategy::Auto);
    let entries = FsEntryStore::new(root.clone()).entries();
    print!(
        "{}",
        crate::io::cli::render_doctor(&crate::domain::DoctorReport {
            // Counted only, never rewritten, by doctor (PROP-2026-0008 C-03).
            closures: crate::features::closure::ClosureScrubber::scrub(
                &crate::infra::FsClosureStore::new(root.clone()),
                true,
            ),
            ..diagnose_cache(
                &root,
                &capabilities,
                strategy,
                &entries,
                &crate::features::cache::resolve_policy(&super::setup_wrapper::policy_overrides()),
                &doctor_remap_plan(),
            )
        })
    );

    let db_path = ObservationDb::default_path();
    println!("observation store   {}", db_path.display());
    match ObservationDb::open(&db_path) {
        Ok(store) => match observe::summarize_machine(&store) {
            Ok(summary) => println!(
                "store               ok ({} project(s) observed)",
                summary.project_count
            ),
            Err(error) => println!("store               degraded: {error}"),
        },
        Err(error) => println!("store               unavailable: {error}"),
    }
    println!(
        "cargo               {}",
        std::env::var("CARGO").unwrap_or_else(|_| "cargo (from PATH)".to_string())
    );
}

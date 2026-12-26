use crate::domain::ObserveError;
use crate::features::observe;
use crate::infra::{
    Blake3Hasher, BundleStoreFs, CargoRunner, FsArtifactLister, ObservationDb, SystemClock,
};
use crate::io::cli::{render_machine_summary, render_report, Cli, Command};
use std::path::{Path, PathBuf};

// vhco:surface cli kind cli calls cache.resolve_policy, observe.collect_artifacts, observe.hash_artifacts, observe.analyze_duplication, observe.record_observation, observe.summarize_machine, gc.mark_reachable, gc.plan_eviction, invocation.plan_remap, doctor.diagnose_cache, explain.compare_variants, explain.plan_alignment, explain.summarize_reuse, setup.plan_enable, setup.plan_disable, setup.plan_c_route, setup.plan_c_unroute, trim.plan_trim, trim.select_trim_targets
// vhco:about The Cargo subcommand. Composition happens here and only here: adapters are built and passed into the pure use cases as ports.

// vhco:trigger cli observe/collect_artifacts = cargo shared-cache observe
// vhco:trigger cli observe/hash_artifacts = cargo shared-cache observe
// vhco:trigger cli observe/analyze_duplication = cargo shared-cache observe
// vhco:trigger cli observe/record_observation = cargo shared-cache observe
// vhco:trigger cli observe/summarize_machine = cargo shared-cache stats
// vhco:trigger cli gc/mark_reachable = cargo shared-cache gc
// vhco:trigger cli gc/plan_eviction = cargo shared-cache gc --max-size 20GB
// vhco:trigger cli setup/plan_enable = cargo shared-cache enable
// vhco:trigger cli setup/plan_disable = cargo shared-cache disable
// vhco:trigger cli setup/plan_c_route = cargo shared-cache enable --c
// vhco:trigger cli setup/plan_c_unroute = cargo shared-cache disable --c
// vhco:trigger cli doctor/diagnose_cache = cargo shared-cache doctor
// vhco:trigger cli explain/compare_variants = cargo shared-cache why serde
// vhco:trigger cli explain/plan_alignment = cargo shared-cache align
// vhco:trigger cli explain/summarize_reuse = cargo shared-cache stats
// vhco:trigger cli trim/plan_trim = cargo shared-cache trim
// vhco:trigger cli trim/select_trim_targets = cargo shared-cache trim
pub fn run(cli: Cli) -> Result<i32, ObserveError> {
    match cli.command {
        Command::Observe { path, cargo_args } => observe_project(Path::new(&path), &cargo_args),
        Command::Stats => {
            // Read from the cache itself first (PROP-2026-0010 C-04), so the
            // figure is there even when the observation store fails below.
            let explain = crate::infra::FsExplainStore::new(BundleStoreFs::default_root());
            let entries = crate::features::explain::ExplainStore::load_all(&explain);
            let reuse = crate::features::explain::summarize_reuse(&entries);
            print!("{}", crate::io::cli::render_reuse_summary(&reuse));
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
            auto,
        } => run_gc(dry_run, max_size.as_deref(), older_than_days, auto),
        Command::Enable { force, c } => Ok(run_enable(force, c)),
        Command::Disable { c } => Ok(run_disable(c)),
        Command::Why {
            crate_name,
            json,
            limit,
        } => Ok(run_why(&crate_name, json, limit)),
        Command::Align { json, min_variants } => Ok(run_align(json, min_variants)),
        Command::Trim {
            paths,
            older_than_days,
            dry_run,
            json,
        } => Ok(run_trim(&paths, older_than_days, dry_run, json)),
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
/// Built-in gc limits, used when neither a flag nor the environment sets one.
const DEFAULT_MAX_SIZE: &str = "30GB";
const DEFAULT_MAX_AGE_DAYS: i64 = 90;

/// gc limits with PROP-2026-0009 precedence: flag > environment (IO-08, IO-09)
/// > built-in. An invalid environment value is reported and ignored.
pub(crate) fn gc_limits(
    max_size: Option<&str>,
    older_than_days: Option<i64>,
    warnings: &mut Vec<String>,
) -> Result<(u64, i64), ObserveError> {
    let size_text = match max_size {
        Some(flag) => flag.to_string(),
        None => match std::env::var("RUST_CACHE_MAX_SIZE") {
            Ok(value) if crate::io::cli::parse_size(&value).is_some() => value,
            Ok(value) => {
                warnings.push(format!(
                    "warning: ignoring invalid RUST_CACHE_MAX_SIZE \"{value}\""
                ));
                DEFAULT_MAX_SIZE.to_string()
            }
            Err(_) => DEFAULT_MAX_SIZE.to_string(),
        },
    };
    let max_bytes = crate::io::cli::parse_size(&size_text)
        .ok_or_else(|| ObserveError::Io(format!("could not parse size: {size_text}")))?;
    let days = match older_than_days {
        Some(flag) => flag,
        None => match std::env::var("RUST_CACHE_MAX_AGE_DAYS") {
            Ok(value) => match value.trim().parse::<i64>() {
                Ok(days) if days >= 0 => days,
                _ => {
                    warnings.push(format!(
                        "warning: ignoring invalid RUST_CACHE_MAX_AGE_DAYS \"{value}\""
                    ));
                    DEFAULT_MAX_AGE_DAYS
                }
            },
            Err(_) => DEFAULT_MAX_AGE_DAYS,
        },
    };
    Ok((max_bytes, days))
}

fn run_gc(
    dry_run: bool,
    max_size: Option<&str>,
    older_than_days: Option<i64>,
    auto: bool,
) -> Result<i32, ObserveError> {
    use crate::features::gc::AutoGcState;
    if !auto {
        let mut warnings = Vec::new();
        let (max_bytes, days) = gc_limits(max_size, older_than_days, &mut warnings)?;
        for warning in warnings {
            eprintln!("{warning}");
        }
        print!("{}", gc_once(dry_run, max_bytes, days));
        return Ok(0);
    }

    // `gc --auto` (PROP-2026-0009 CMD-03): one at a time, everything to IO-06,
    // exit 0 whatever happens.
    let state = crate::infra::FsAutoGcState::new(BundleStoreFs::default_root());
    let now = SystemClock.now_unix_public();
    if !state.try_lock(now) {
        return Ok(0);
    }
    let mut warnings = Vec::new();
    let log = match gc_limits(max_size, older_than_days, &mut warnings) {
        Ok((max_bytes, days)) => {
            let mut text = warnings.join("\n");
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str(&gc_once(false, max_bytes, days));
            // PROP-2026-0016 C-03: then trim every recorded target directory.
            if !env_set("RUST_CACHE_NO_AUTO_TRIM") {
                let mut trim_warnings = Vec::new();
                let days = trim_days(None, &mut trim_warnings).unwrap_or(DEFAULT_TRIM_DAYS);
                for warning in trim_warnings {
                    text.push_str(&warning);
                    text.push('\n');
                }
                if let Ok(report) = trim_once(&[], days, false) {
                    text.push_str(&crate::io::cli::render_trim(&report, home().as_deref()));
                }
            }
            text
        }
        Err(error) => format!("error: {error}\n"),
    };
    state.write_log(&log);
    state.unlock();
    Ok(0)
}

/// One gc pass: evict, scrub closure values, delete unused closure records.
/// Returns the report lines.
fn gc_once(dry_run: bool, max_bytes: u64, older_than_days: i64) -> String {
    use crate::features::closure::ClosureScrubber;
    use crate::features::gc::{mark_reachable, plan_eviction, EntryEnumerator};
    use crate::features::roots::{filter_live_roots, ProcessLiveness, RootRegistry};
    use crate::infra::{FsEntryStore, FsRootRegistry, ProcLiveness};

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
    // PROP-2026-0017 C-04: each root's owner is asked directly; no /proc listing.
    let roots = RootRegistry::list(&registry);
    let live: Vec<u32> = roots
        .iter()
        .map(|root| root.pid)
        .filter(|&pid| ProcLiveness.is_alive(pid))
        .collect();
    let pinned: Vec<crate::domain::BuildKey> = filter_live_roots(&roots, &live)
        .into_iter()
        .map(crate::domain::BuildKey::new)
        .collect();
    let reachable = mark_reachable(&entries, &pinned);
    let now = SystemClock.now_unix_public();
    let older_than_secs = older_than_days.saturating_mul(86_400);
    let plan = plan_eviction(
        &entries,
        &reachable,
        &pinned,
        max_bytes,
        older_than_secs,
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

    // Digest index records whose entry is gone (PROP-2026-0014 C-04).
    BundleStoreFs::new(BundleStoreFs::default_root()).prune_digest_index(plan.dry_run);

    let mut out = crate::io::cli::render_gc(&crate::domain::GcReport {
        scanned: entries.len(),
        evicted,
        freed_bytes: plan.freed_bytes,
        reclaimed_bytes: plan.reclaimed_bytes,
        dry_run: plan.dry_run,
    });
    // Closure records written by v0.3.4–v0.3.10 hold plaintext environment
    // values; rewrite them with names only (PROP-2026-0008 C-02).
    let closures = crate::infra::FsClosureStore::new(BundleStoreFs::default_root());
    let scrub = ClosureScrubber::scrub(&closures, plan.dry_run);
    out.push_str(&crate::io::cli::render_scrub(&scrub, plan.dry_run));
    // Records no build has used within the age limit (PROP-2026-0009 C-05).
    if older_than_days > 0 {
        let deleted = ClosureScrubber::delete_unused(&closures, older_than_secs, now, plan.dry_run);
        out.push_str(&crate::io::cli::render_closure_deletion(
            &deleted,
            older_than_days,
            plan.dry_run,
        ));
        // C manifests no build has used within the same limit (PROP-2026-0020 C-08,
        // PLAN-2026-0026 N-3); a variant whose entry gc removed costs only a missed lookup.
        let c_deleted = crate::infra::FsCManifestStore::new(BundleStoreFs::default_root())
            .delete_unused(older_than_secs, now, plan.dry_run);
        if c_deleted > 0 {
            out.push_str(&format!(
                "C manifests {}: {c_deleted} (unused for {older_than_days} days)\n",
                if plan.dry_run { "to delete" } else { "deleted" }
            ));
        }
    }
    out
}

/// `trim` (PROP-2026-0016 CMD-01): exit 2 on invalid input, 1 when a removal
/// failed, else 0.
fn run_trim(paths: &[String], older_than_days: Option<i64>, dry_run: bool, json: bool) -> i32 {
    let mut warnings = Vec::new();
    let days = match trim_days(older_than_days, &mut warnings) {
        Ok(days) => days,
        Err(error) => {
            eprintln!("{error}");
            return 2;
        }
    };
    for warning in warnings {
        eprintln!("{warning}");
    }
    let report = match trim_once(paths, days, dry_run) {
        Ok(report) => report,
        Err(invalid) => {
            for path in invalid {
                eprintln!(
                    "error: {path} is not a Cargo target directory and has no target/ that is"
                );
            }
            return 2;
        }
    };
    if json {
        println!("{}", serde_json::to_string(&report).unwrap_or_default());
    } else {
        print!(
            "{}",
            crate::io::cli::render_trim(&report, home().as_deref())
        );
    }
    if report
        .targets
        .iter()
        .any(|target| !target.failed.is_empty())
    {
        1
    } else {
        0
    }
}

const DEFAULT_TRIM_DAYS: u32 = 2;

/// N for trim: the flag, else RUST_CACHE_TRIM_AFTER_DAYS, else 2 (PROP-2026-0016 IO-03).
fn trim_days(flag: Option<i64>, warnings: &mut Vec<String>) -> Result<u32, String> {
    let in_range = |days: i64| (2..=3650).contains(&days);
    if let Some(days) = flag {
        return if in_range(days) {
            Ok(days as u32)
        } else {
            Err("error: --older-than-days must be between 2 and 3650".to_string())
        };
    }
    match std::env::var("RUST_CACHE_TRIM_AFTER_DAYS") {
        Ok(value) if !value.is_empty() => match value.trim().parse::<i64>() {
            Ok(days) if in_range(days) => Ok(days as u32),
            _ => {
                warnings.push(format!(
                    "warning: ignoring invalid RUST_CACHE_TRIM_AFTER_DAYS \"{value}\""
                ));
                Ok(DEFAULT_TRIM_DAYS)
            }
        },
        _ => Ok(DEFAULT_TRIM_DAYS),
    }
}

/// One trim over the given paths, or every recorded target directory. `Err` holds
/// the requested paths that are not target directories; nothing is removed then.
fn trim_once(
    paths: &[String],
    days: u32,
    dry_run: bool,
) -> Result<crate::domain::TrimReport, Vec<String>> {
    use crate::features::trim::{plan_trim, select_trim_targets, TargetDirScanner, TargetRegistry};
    use crate::infra::{FsTargetDirScanner, FsTargetRegistry};
    let root = BundleStoreFs::default_root();
    let scanner = FsTargetDirScanner::new(&root);
    let registry = FsTargetRegistry::new(&root);
    let candidates = |list: &[String]| -> Vec<crate::domain::TargetCandidate> {
        list.iter().map(|path| scanner.candidate(path)).collect()
    };
    let requested = candidates(paths);
    let recorded = if paths.is_empty() {
        candidates(&registry.list())
    } else {
        Vec::new()
    };
    let selection = select_trim_targets(&requested, &recorded);
    if !selection.invalid.is_empty() {
        return Err(selection.invalid);
    }
    let mut forgotten = 0u32;
    if !dry_run {
        for path in &selection.forget {
            if registry.forget(path) {
                forgotten += 1;
            }
        }
    }
    let now = SystemClock.now_unix_public();
    let older_than_secs = i64::from(days) * 86_400;
    let mut targets = Vec::new();
    for target in &selection.targets {
        let snapshot = scanner.snapshot(target);
        let plan = plan_trim(&snapshot, now, older_than_secs);
        let failed = if dry_run {
            Vec::new()
        } else {
            scanner.remove(&plan)
        };
        scanner.release(target);
        targets.push(crate::io::cli::trim_target_report(&plan, failed));
    }
    Ok(crate::domain::TrimReport {
        dry_run,
        older_than_days: days,
        freed_bytes: targets.iter().map(|target| target.freed_bytes).sum(),
        targets,
        forgotten,
    })
}

/// `doctor`'s `auto trim` line (PROP-2026-0016 CMD-03).
fn trim_status_line() -> String {
    use crate::features::trim::TargetRegistry;
    let off = if env_set("RUST_CACHE_NO_AUTO_GC") {
        Some("RUST_CACHE_NO_AUTO_GC")
    } else if env_set("RUST_CACHE_NO_AUTO_TRIM") {
        Some("RUST_CACHE_NO_AUTO_TRIM")
    } else {
        None
    };
    let days = trim_days(None, &mut Vec::new()).unwrap_or(DEFAULT_TRIM_DAYS);
    let recorded = crate::infra::FsTargetRegistry::new(&BundleStoreFs::default_root())
        .list()
        .len();
    crate::io::cli::render_trim_status(off, days, recorded)
}

fn env_set(name: &str) -> bool {
    std::env::var_os(name).is_some_and(|value| !value.is_empty())
}

fn home() -> Option<String> {
    crate::infra::platform::home().and_then(|home| home.to_str().map(String::from))
}

/// The wrapper binary installed beside this executable.
fn installed_wrapper() -> Option<PathBuf> {
    let path =
        std::env::current_exe()
            .ok()?
            .parent()?
            .join(crate::infra::platform::executable_name(
                crate::domain::WRAPPER_FILE_NAME,
            ));
    let metadata = std::fs::metadata(&path).ok()?;
    crate::infra::platform::is_executable(&metadata).then_some(path)
}

/// IO-01 precedence note: Cargo lets these override the config file.
fn warn_env_overrides(names: &[&str]) {
    for name in names {
        if let Some(value) = std::env::var_os(name).filter(|v| !v.is_empty()) {
            eprintln!(
                "warning: {name} is set in this shell ({}) and overrides the config file",
                value.to_string_lossy()
            );
        }
    }
}

fn config_error(path: &Path, error: &crate::domain::ConfigError, verb: &str) -> i32 {
    use crate::domain::ConfigError;
    match error {
        ConfigError::Io(message) => {
            eprintln!("error: could not {verb} {}: {message}", path.display())
        }
        other => eprintln!(
            "error: could not parse {}: {}; nothing was changed",
            path.display(),
            other.message()
        ),
    }
    1
}

/// The stand-in compilers next to this program, or the error `enable --c` prints
/// (PROP-2026-0022 CMD-01).
fn installed_stand_ins() -> Result<(PathBuf, PathBuf), String> {
    let dir = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
        .unwrap_or_default();
    let find = |name: &str| {
        let path = dir.join(crate::infra::platform::executable_name(name));
        std::fs::metadata(&path)
            .is_ok_and(|metadata| crate::infra::platform::is_executable(&metadata))
            .then_some(path)
            .ok_or_else(|| {
                format!(
                    "{name} not found next to {}; reinstall rust-shared-cache",
                    dir.display()
                )
            })
    };
    let pair = (
        find(crate::domain::C_STAND_IN)?,
        find(crate::domain::CXX_STAND_IN)?,
    );
    // The cc crate splits a compiler command at spaces.
    if dir.to_string_lossy().contains(char::is_whitespace) {
        return Err(format!(
            "C caching needs an install path without spaces: {}",
            dir.display()
        ));
    }
    Ok(pair)
}

/// `enable` (PROP-2026-0009 CMD-01), with `--c` (PROP-2026-0022 CMD-01).
fn run_enable(force: bool, c: bool) -> i32 {
    use crate::domain::{CRouteDecision, ConfigEdit, EnableDecision};
    use crate::features::setup::{plan_c_route, plan_enable, CargoConfig};
    let fail = |message: String| {
        eprintln!("error: {message}");
        1
    };
    if c && cfg!(windows) {
        return fail("C caching is not supported on Windows".to_string());
    }
    warn_env_overrides(&["RUSTC_WRAPPER", "CARGO_BUILD_RUSTC_WRAPPER"]);
    if c {
        warn_env_overrides(&["HOST_CC", "HOST_CXX"]);
    }
    let Some(wrapper) = installed_wrapper() else {
        let dir = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(Path::to_path_buf))
            .unwrap_or_default();
        return fail(format!(
            "rust-cache-rustc not found next to {}; install both binaries with `cargo install rust-shared-cache`",
            dir.display()
        ));
    };
    // Without --c the stand-ins matter only for an entry to move, so their absence is no error.
    let stand_ins = match installed_stand_ins() {
        Ok(pair) => Some(pair),
        Err(message) if c => return fail(message),
        Err(_) => None,
    };
    let config = crate::infra::TomlCargoConfig::locate();
    let current = match config.read() {
        Ok(current) => current,
        Err(error) => return config_error(config.path(), &error, "read"),
    };
    let decision = plan_enable(current.as_deref(), &wrapper, force);
    let mut edit = ConfigEdit::default();
    match &decision {
        EnableDecision::Conflict { previous } => {
            return fail(format!(
                "build.rustc-wrapper is already set to \"{previous}\" in {}; rerun with --force to replace it",
                config.path().display()
            ));
        }
        EnableDecision::Set { wrapper } | EnableDecision::Replace { wrapper, .. } => {
            edit.wrapper = Some(Some(wrapper.clone()));
        }
        EnableDecision::AlreadyEnabled => {}
    }
    if let Some((cc, cxx)) = &stand_ins {
        let route = match config.read_c_route() {
            Ok(route) => route,
            // Plain `enable` does not depend on `[env]`.
            Err(_) if !c => crate::domain::CRoute::default(),
            Err(error) => return config_error(config.path(), &error, "read"),
        };
        match plan_c_route(&route, cc, cxx, c, force) {
            CRouteDecision::Unchanged => {}
            CRouteDecision::Set { entries } => {
                edit.env = entries.into_iter().map(|(k, v)| (k, Some(v))).collect();
            }
            CRouteDecision::Conflict { key, previous } => {
                return fail(format!(
                    "env.{key} is already set to \"{previous}\" in {}; rerun with --force to replace it",
                    config.path().display()
                ));
            }
        }
    }
    if !edit.is_empty() {
        if let Err(error) = config.apply(&edit) {
            return config_error(config.path(), &error, "write");
        }
    }
    let text = crate::io::cli::render_enable(&decision, config.path());
    let routed = !edit.env.is_empty();
    if c || routed {
        print!(
            "{}",
            crate::io::cli::render_c_routed(&text, routed, config.path())
        );
    } else {
        print!("{text}");
    }
    0
}

/// `disable` (PROP-2026-0009 CMD-02); with `--c` only the C routing (PROP-2026-0022 CMD-02).
fn run_disable(only_c: bool) -> i32 {
    use crate::domain::{ConfigEdit, DisableDecision};
    use crate::features::setup::{plan_c_unroute, plan_disable, CargoConfig};
    warn_env_overrides(&["RUSTC_WRAPPER", "CARGO_BUILD_RUSTC_WRAPPER"]);
    let config = crate::infra::TomlCargoConfig::locate();
    let current = match config.read() {
        Ok(current) => current,
        Err(error) => return config_error(config.path(), &error, "read"),
    };
    let decision = plan_disable(current.as_deref());
    let mut edit = ConfigEdit::default();
    if !only_c {
        match &decision {
            DisableDecision::Foreign { value } => {
                eprintln!(
                    "error: build.rustc-wrapper is \"{value}\", not rust-shared-cache; left unchanged"
                );
                return 1;
            }
            DisableDecision::Remove => edit.wrapper = Some(None),
            DisableDecision::NotEnabled => {}
        }
    }
    let keys = match config.read_c_route() {
        Ok(route) => plan_c_unroute(&route),
        Err(error) => return config_error(config.path(), &error, "read"),
    };
    edit.env = keys.iter().map(|key| (key.clone(), None)).collect();
    if !edit.is_empty() {
        if let Err(error) = config.apply(&edit) {
            return config_error(config.path(), &error, "write");
        }
    }
    if !only_c {
        print!(
            "{}",
            crate::io::cli::render_disable(
                &decision,
                config.path(),
                &BundleStoreFs::default_root()
            )
        );
    }
    if only_c || !keys.is_empty() {
        print!(
            "{}",
            crate::io::cli::render_c_unrouted(&keys, config.path())
        );
    }
    0
}

/// `doctor`'s C caching line, and the stand-ins the config names that do not exist
/// (PROP-2026-0022 CMD-03). As for the cc crate, a HOST_CC in the shell wins over the file, and
/// both win over CC.
fn c_route_status() -> (crate::domain::CRouteStatus, Vec<String>) {
    use crate::domain::{is_own_program, is_stand_in, CRouteStatus};
    use crate::features::setup::CargoConfig;
    let shell = |name: &str| std::env::var(name).ok().filter(|v| !v.trim().is_empty());
    let config = crate::infra::TomlCargoConfig::locate();
    let file = config.read_c_route().unwrap_or_default();
    let enabled = std::env::var("RUST_CACHE_C")
        .ok()
        .or(file.enabled)
        .is_some_and(|value| !value.is_empty() && value != "0");
    let missing = [&file.host_cc, &file.host_cxx]
        .into_iter()
        .flatten()
        .filter(|command| is_stand_in(command))
        .filter(|command| Path::new(command).is_absolute() && !Path::new(command).is_file())
        .map(|command| format!("{command} does not exist; run: cargo shared-cache enable --c"))
        .collect();
    let by_env = |variable: &str| CRouteStatus::OnByEnv {
        variable: variable.to_string(),
    };
    let route = if let Some(value) = shell("HOST_CC") {
        is_own_program(&value).then(|| by_env("HOST_CC"))
    } else if let Some(value) = file.host_cc {
        is_own_program(&value).then(|| CRouteStatus::OnInFile {
            path: config.path().to_path_buf(),
        })
    } else {
        shell("CC")
            .filter(|value| is_own_program(value))
            .map(|_| by_env("CC"))
    };
    let status = match (route, enabled) {
        (Some(status), true) => status,
        (Some(_), false) => CRouteStatus::RoutedButOff,
        (None, true) => CRouteStatus::NotRouted,
        (None, false) => CRouteStatus::Off,
    };
    (status, missing)
}

/// `doctor`'s wrapper line: the environment wins over the file, as in Cargo.
fn wrapper_status() -> crate::domain::WrapperStatus {
    use crate::domain::WrapperStatus;
    use crate::features::setup::CargoConfig;
    let ours = |value: &str| crate::domain::is_wrapper_path(value);
    for name in ["RUSTC_WRAPPER", "CARGO_BUILD_RUSTC_WRAPPER"] {
        if let Some(value) = std::env::var(name).ok().filter(|v| !v.is_empty()) {
            return if ours(&value) {
                WrapperStatus::EnabledByEnv { value }
            } else {
                WrapperStatus::Foreign {
                    value,
                    path: PathBuf::from(format!("the environment ({name})")),
                }
            };
        }
    }
    let config = crate::infra::TomlCargoConfig::locate();
    match config.read() {
        Ok(Some(value)) if ours(&value) => WrapperStatus::EnabledInFile {
            path: config.path().to_path_buf(),
        },
        Ok(Some(value)) => WrapperStatus::Foreign {
            value,
            path: config.path().to_path_buf(),
        },
        _ => WrapperStatus::NotEnabled,
    }
}

/// `doctor`'s auto gc line.
fn auto_gc_status() -> crate::domain::AutoGcStatus {
    use crate::domain::AutoGcStatus;
    use crate::features::gc::AutoGcState;
    if std::env::var_os("RUST_CACHE_NO_AUTO_GC").is_some_and(|v| !v.is_empty()) {
        return AutoGcStatus::Off;
    }
    let mut ignored = Vec::new();
    let (max_bytes, days) = gc_limits(None, None, &mut ignored).unwrap_or((30_000_000_000, 90));
    match crate::infra::FsAutoGcState::new(BundleStoreFs::default_root()).last_run() {
        Some(at) => AutoGcStatus::LastRun {
            at,
            max_bytes,
            days,
        },
        None => AutoGcStatus::NeverRun { max_bytes, days },
    }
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
    let mut diagnosis = diagnose_cache(
        &root,
        &capabilities,
        strategy,
        &entries,
        &crate::features::cache::resolve_policy(&super::setup_wrapper::policy_overrides()),
        &doctor_remap_plan(),
    );
    let (c_route, missing) = c_route_status();
    diagnosis.warnings.extend(missing);
    let doctor = crate::io::cli::render_doctor(&crate::domain::DoctorReport {
        // Counted only, never rewritten, by doctor (PROP-2026-0008 C-03).
        closures: crate::features::closure::ClosureScrubber::scrub(
            &crate::infra::FsClosureStore::new(root.clone()),
            true,
        ),
        version: env!("CARGO_PKG_VERSION").to_string(),
        wrapper: wrapper_status(),
        auto_gc: auto_gc_status(),
        platform: crate::infra::platform::description(),
        disabled: std::env::var_os("RUST_CACHE_DISABLE").is_some(),
        c_route,
        ..diagnosis
    });
    // The trim line goes right after the auto gc line (PROP-2026-0016 CMD-03).
    // PROP-2026-0018 C-05: whether trim can see use, for the filesystem of this
    // project's target directory (else the cache's).
    let probe_dir = std::env::current_dir()
        .map(|dir| dir.join("target"))
        .ok()
        .filter(|dir| dir.is_dir())
        .unwrap_or_else(BundleStoreFs::default_root);
    let access =
        crate::io::cli::render_access_times(crate::infra::access_times_maintained(&probe_dir));
    let doctor = crate::io::cli::insert_line_after(&doctor, "auto gc ", &trim_status_line());
    print!(
        "{}",
        crate::io::cli::insert_line_after(&doctor, "filesystem ", &access)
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

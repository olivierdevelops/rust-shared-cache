use crate::domain::{BuildKey, ClosureDecision, Strategy, UncacheableReason};
use crate::features::closure::{ClosureStore, DepInfoReader, DepInfoWriter};
use crate::features::explain::ExplainStore;
use crate::features::materialize::{choose_strategy, FsProbe};
use crate::features::roots::RootRegistry;
use crate::features::{cache, closure, invocation, lock, roots};
use crate::infra::{
    input_times, Blake3SourceDigester, BundleStoreFs, CompilerProbe, FileLockManager, FsByteSearch,
    FsCapabilityProbe, FsClosureStore, FsCompilerMemo, FsDepInfoReader, FsDepInfoWriter,
    FsExplainStore, FsOutputScanner, FsPathProbe, FsRootRegistry, FsTargetDirLocator, RealRustc,
    RustcFlagRegistry,
};
use crate::io::wrapper::WrapperInvocation;
use std::path::{Path, PathBuf};
use std::time::Instant;

// vhco:surface wrapper kind cli calls cache.check_integrity, cache.check_path_free, cache.decide_cacheability, cache.plan_marks, cache.plan_restore, cache.plan_store, cache.resolve_policy, closure.anchor_closure, closure.guard_module_layout, closure.redact_closure, closure.relocate_env, closure.render_dep_info, closure.resolve_closure, gc.due_for_auto_gc, invocation.classify_invocation, invocation.compute_key, invocation.normalize_arguments, invocation.parse_invocation, invocation.plan_remap, lock.acquire_key_lock, invocation.classify_c_invocation, invocation.c_direct_key, invocation.choose_c_compiler, cache.match_c_variant, cache.plan_c_variant
// vhco:about The RUSTC_WRAPPER composition root. Adapters are built here and handed to the pure use cases as ports.

// vhco:trigger wrapper cache/check_integrity = RUSTC_WRAPPER=rust-cache-rustc cargo build
// vhco:trigger wrapper cache/check_path_free = RUSTC_WRAPPER=rust-cache-rustc cargo build
// vhco:trigger wrapper cache/decide_cacheability = RUSTC_WRAPPER=rust-cache-rustc cargo build
// vhco:trigger wrapper cache/plan_restore = RUSTC_WRAPPER=rust-cache-rustc cargo build
// vhco:trigger wrapper cache/plan_marks = RUSTC_WRAPPER=rust-cache-rustc cargo build
// vhco:trigger wrapper cache/plan_store = RUSTC_WRAPPER=rust-cache-rustc cargo build
// vhco:trigger wrapper cache/resolve_policy = RUSTC_WRAPPER=rust-cache-rustc cargo build
// vhco:trigger wrapper closure/anchor_closure = RUSTC_WRAPPER=rust-cache-rustc cargo build
// vhco:trigger wrapper closure/guard_module_layout = RUSTC_WRAPPER=rust-cache-rustc cargo build
// vhco:trigger wrapper closure/redact_closure = RUSTC_WRAPPER=rust-cache-rustc cargo build
// vhco:trigger wrapper closure/relocate_env = RUSTC_WRAPPER=rust-cache-rustc cargo build
// vhco:trigger wrapper closure/render_dep_info = RUSTC_WRAPPER=rust-cache-rustc cargo build
// vhco:trigger wrapper closure/resolve_closure = RUSTC_WRAPPER=rust-cache-rustc cargo build
// vhco:trigger wrapper gc/due_for_auto_gc = RUSTC_WRAPPER=rust-cache-rustc cargo build
// vhco:trigger wrapper invocation/classify_invocation = RUSTC_WRAPPER=rust-cache-rustc cargo build
// vhco:trigger wrapper invocation/compute_key = RUSTC_WRAPPER=rust-cache-rustc cargo build
// vhco:trigger wrapper invocation/normalize_arguments = RUSTC_WRAPPER=rust-cache-rustc cargo build
// vhco:trigger wrapper invocation/parse_invocation = RUSTC_WRAPPER=rust-cache-rustc cargo build
// vhco:trigger wrapper invocation/plan_remap = RUSTC_WRAPPER=rust-cache-rustc cargo build
// vhco:trigger wrapper lock/acquire_key_lock = RUSTC_WRAPPER=rust-cache-rustc cargo build
// vhco:trigger wrapper invocation/classify_c_invocation = RUST_CACHE_C=1 cargo build (cc routes C through rust-cache-rustc)
// vhco:trigger wrapper invocation/c_direct_key = RUST_CACHE_C=1 cargo build (cc routes C through rust-cache-rustc)
// vhco:trigger wrapper invocation/choose_c_compiler = cargo build after cargo shared-cache enable --c (cc starts rust-cache-cc)
// vhco:trigger wrapper cache/match_c_variant = RUST_CACHE_C=1 cargo build (cc routes C through rust-cache-rustc)
// vhco:trigger wrapper cache/plan_c_variant = RUST_CACHE_C=1 cargo build (cc routes C through rust-cache-rustc)

pub fn run_wrapper(argv: &[String]) -> i32 {
    let Some(call) = WrapperInvocation::from_argv(argv) else {
        eprintln!("rust-cache-rustc: expected a rustc path");
        return 1;
    };
    let rustc = PathBuf::from(&call.rustc);

    // Caching disabled entirely: behave exactly like the bare compiler.
    if std::env::var_os("RUST_CACHE_DISABLE").is_some() {
        return passthrough(&rustc, &call.args);
    }

    // A build script's C or C++ compile, routed here by the cc crate (PROP-2026-0020 R1). With
    // RUST_CACHE_C off it runs untouched, before any parsing (R8).
    let c_compile = super::c_compile::is_c_candidate(&call.args);
    if c_compile && !super::c_compile::c_enabled() {
        return passthrough(&rustc, &call.args);
    }

    let original_args = call.args.clone();
    guarded(&rustc, &original_args, || {
        if c_compile {
            super::c_compile::run(&call.rustc, &call.args)
        } else {
            cached_build(call, rustc.clone())
        }
    })
}

/// PROP-2026-0009 C-03: the cache must never turn a build into a failure. A panic anywhere in the
/// cache's own code is reported in one line, and the plain compiler runs with the given arguments.
pub(super) fn guarded(compiler: &Path, args: &[String], cached: impl FnOnce() -> i32) -> i32 {
    std::panic::set_hook(Box::new(|_| {}));
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(cached));
    let _ = std::panic::take_hook();
    match outcome {
        Ok(code) => code,
        Err(payload) => {
            eprintln!(
                "rust-cache-rustc: internal error ({}); compiling without the cache",
                panic_summary(payload.as_ref())
            );
            passthrough(compiler, args)
        }
    }
}

/// The first line of a panic message, at most 200 characters.
fn panic_summary(payload: &(dyn std::any::Any + Send)) -> String {
    let text = payload
        .downcast_ref::<&str>()
        .map(|s| s.to_string())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "unknown panic".to_string());
    text.lines()
        .next()
        .unwrap_or_default()
        .chars()
        .take(200)
        .collect()
}

fn cached_build(mut call: WrapperInvocation, rustc: PathBuf) -> i32 {
    // IO-07: a test hook that exercises the fallback above. It can only make
    // the wrapper fall back to the plain compiler.
    if std::env::var("RUST_CACHE_FAULT_INJECT").as_deref() == Ok("panic") {
        panic!("fault injected (RUST_CACHE_FAULT_INJECT=panic)");
    }

    let registry = RustcFlagRegistry::new();
    let mut parsed = invocation::parse_invocation(&call.args, &registry);

    let resolution = cache::resolve_policy(&policy_overrides());
    for rejected in &resolution.rejected {
        if std::env::var_os("RUST_CACHE_VERBOSE").is_some() {
            eprintln!("rust-cache-rustc: {}", rejected.message());
        }
    }
    let policy = resolution.policy;
    // The Cargo home Cargo reports (it exports CARGO_HOME to rustc even when the
    // caller never set it). Absent means empty: nothing is then a dependency.
    // No HOME-based guess: a wrong guess would cache the user's own code.
    let cargo_home = std::env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    // Cargo names the package of every compile it runs; a per-compile output
    // directory is recognised only when its name matches (PROP-2026-0021 C-01).
    let package = std::env::var("CARGO_PKG_NAME").ok();
    let decision =
        invocation::classify_invocation(&parsed, &policy, &cargo_home, package.as_deref());

    // A build script's inputs, and everything below them, are marked here,
    // whether or not the script itself is cacheable (a workspace crate's build
    // script never is). A later hit of a marked entry gets its own copy where
    // it needs a newer time (PROP-2026-0014 C-02).
    if parsed.crate_name.starts_with("build_script_") && !policy.read_only {
        mark_build_script_inputs(&parsed);
    }

    if !decision.cacheable {
        record_skip(decision.reason);
        return passthrough(&rustc, &call.args);
    }

    // Automatic path remapping. rustc embeds the Cargo target directory into some
    // artifacts, so two projects compiling the same dependency would otherwise
    // produce different bytes and never share a cache entry. Mapping that one
    // prefix onto a fixed destination makes them identical. The extended argument
    // list is what is keyed, compiled, stored and verified, so every later step
    // sees the same compilation.
    let remap = plan_remap_for(&call.args, &parsed);
    if remap.status == crate::domain::RemapStatus::Injected {
        call.args.extend(remap.arguments());
        parsed = invocation::parse_invocation(&call.args, &registry);
    }
    // PROP-2026-0010 C-02 (R4): without a located target directory the key holds
    // this project's absolute path, so nothing is shared. Say so, once per crate.
    if remap.status == crate::domain::RemapStatus::Unavailable {
        report_remap_unavailable(&parsed.crate_name);
    }

    let digester = Blake3SourceDigester;
    // Only a rule the wrapper injected itself may take the output directory out
    // of the key; normalize_arguments re-checks that it really is ours.
    let owned_remap = match remap.status {
        crate::domain::RemapStatus::Injected => remap.rules.first(),
        _ => None,
    };
    // The target directory the owned remap names. Closure members inside it
    // belong to THIS project and are saved and resolved relative to it
    // (PROP-2026-0007 C-01): the fast key is project-independent, so a record
    // holding absolute paths would make one project digest another's files.
    let target_dir: Option<&Path> = owned_remap.map(|rule| Path::new(rule.from.as_str()));
    let normalized = invocation::normalize_arguments(
        &parsed,
        &call.args,
        &digester,
        &registry,
        owned_remap,
        decision.own_crate,
    );
    // Identifying the compiler costs ~16.8 ms — measured, and 96% of it is the
    // `rustc -vV` process spawn rather than hashing the 646 KB binary. The
    // wrapper is a fresh process per crate, so that was paid once per crate on
    // every build, hits included. The memo is bound to the binary's
    // (mtime, size): a rustup update invalidates it.
    let memo = FsCompilerMemo::new(BundleStoreFs::default_root());
    let use_memo = std::env::var_os("RUST_CACHE_NO_COMPILER_MEMO").is_none();
    let compiler = match use_memo.then(|| memo.load(&rustc)).flatten() {
        Some(identity) => identity,
        None => {
            let identity = CompilerProbe.identify(&rustc);
            if use_memo {
                memo.save(&rustc, &identity);
            }
            identity
        }
    };

    // PHASE 1 — the fast key: everything except the files the compilation reads.
    // An own crate is keyed on the directory it is compiled in (the workspace root). Cargo
    // names its sources relative to it, and the compiled code records it (debug info, panic
    // paths), so the same sources at another path are another compilation: same path only
    // (PROP-2026-0012 R5, PLAN-2026-0025 N-4).
    let mut key_inputs = env_digests();
    if decision.own_crate {
        match std::env::current_dir() {
            Ok(dir) => key_inputs.push(crate::domain::InputDigest {
                role: "workspace-dir".to_string(),
                hash: crate::domain::ContentHash::new(
                    blake3::hash(dir.as_os_str().as_encoded_bytes())
                        .to_hex()
                        .to_string(),
                ),
            }),
            Err(_) => {
                record_skip(Some(UncacheableReason::ClosureUnavailable));
                return passthrough(&rustc, &call.args);
            }
        }
    }
    let fast_key = invocation::compute_key(&normalized, &compiler, &key_inputs);

    // PHASE 2 — fold in the source closure.
    //
    // Cargo names only the crate root on the command line, but a crate compiles
    // every file its `mod` declarations reach. Keying on the root alone — which
    // is what v0.3.1 did — means editing a module leaves the key unchanged and
    // the cache serves an artifact built from the OLD module.
    //
    // The closure cannot be known before compiling, so it is remembered from the
    // last compile of this fast key and re-validated here. A stale record can
    // only produce a false MISS: the files it lists still digest to something,
    // but the resulting full key has no manifest, so we recompile and re-record.
    let closure_store = FsClosureStore::new(BundleStoreFs::default_root());
    let recorded = ClosureStore::load(&closure_store, &fast_key.hex)
        .and_then(|record| closure::resolve_closure(record, target_dir));
    let plan = closure::plan_closure_lookup(recorded, &digester);

    // The current values of the variables rustc reported, read ONCE: the same
    // values key the lookup and go into a restored hit's dep-info, so Cargo is
    // told exactly the environment the restored artifact was compiled under.
    let current_env = match &plan {
        ClosureDecision::DigestThese(_, env) => current_values_of(env),
        ClosureDecision::CompileAndRecord => Vec::new(),
    };
    let key = match &plan {
        ClosureDecision::DigestThese(paths, _) => {
            // The record says WHICH variables this compilation reads; the values
            // must be re-read from the CURRENT environment, exactly as the source
            // paths are re-digested rather than trusted from the record.
            //
            // Folding the recorded values instead would key every build on what
            // the *last* build read, so changing MY_SETTING would look up under
            // the old value and hit — which is the defect being closed, merely
            // relocated. Caught end-to-end: the value was recorded correctly and
            // `beta` still hit.
            let mut folded = current_env.clone();
            // Declared extras cover values that reach a compilation by a route
            // rustc cannot see — a proc macro calling std::env::var at expansion.
            folded.extend(extra_env_entries());
            // Values naming this project's target directory (OUT_DIR) are keyed
            // relative to it, as the store path keyed them (PROP-2026-0007 C-02).
            let folded = closure::relocate_env(&folded, target_dir).entries;
            closure::fold_full_key(&fast_key.hex, paths, &folded, &digester)
        }
        // No usable record: we cannot complete the key, so this is a miss by
        // construction. Use a key that cannot collide with any complete one, so
        // the lookup below misses and the compile path records the closure.
        ClosureDecision::CompileAndRecord => BuildKey::new(format!("{}-unclosed", fast_key.hex)),
    };
    let closure_known = matches!(plan, ClosureDecision::DigestThese(..));

    // A remembered closure lists what the compilation READ, not what it would
    // REJECT: adding foo/mod.rs beside foo.rs changes no digested input, but
    // rustc now refuses the crate (E0761). Before serving anything from this
    // closure, prove every alternative module spelling is still absent; if not,
    // compile for real and store nothing (PROP-2026-0005 C-03).
    if let ClosureDecision::DigestThese(paths, _) = &plan {
        if !closure::guard_module_layout(paths, &FsPathProbe).reusable {
            record_skip(Some(UncacheableReason::ModuleLayoutUnverified));
            return passthrough(&rustc, &call.args);
        }
    }
    // The recorded sources, for reconstructing this project's `.d` on a hit.
    let restored_closure: &[PathBuf] = match &plan {
        ClosureDecision::DigestThese(paths, _) => paths,
        ClosureDecision::CompileAndRecord => &[],
    };

    // Choose how restored files are placed. Probing costs two syscalls and a
    // scratch file, and it is the difference between one physical copy serving
    // every project and one copy per project.
    let root = BundleStoreFs::default_root();
    let requested = std::env::var("RUST_CACHE_MATERIALIZE")
        .ok()
        .and_then(|value| Strategy::parse(&value))
        .unwrap_or(Strategy::Auto);
    let capabilities = FsCapabilityProbe.capabilities(&root, &parsed.out_dir);
    let strategy = choose_strategy(&capabilities, requested);
    let store = BundleStoreFs::with_strategy(root, strategy);

    // Try a hit first. An unknown closure never has a manifest, so this is
    // skipped rather than probed.
    if closure_known {
        // An own crate's hit replays what its compile printed; without that record it is a
        // miss (PROP-2026-0012 R4). Dependencies have none and need none.
        let replay = if decision.own_crate {
            cache::ports::BundleStore::load_diagnostics(&store, &key)
        } else {
            Some(Vec::new())
        };
        if let Some(manifest) = replay
            .is_some()
            .then(|| cache::ports::BundleStore::load_manifest(&store, &key))
            .flatten()
            .filter(|manifest| integrity_holds(&store, &key, manifest, &parsed.crate_name))
        {
            // A .d file is never cached (it names the producing project's
            // paths), so this project's own copy is rendered from the manifest,
            // the recorded closure and the current environment — and published
            // BEFORE any artifact is restored. If it cannot be written, Cargo
            // could not be told what the compilation read, so the hit is
            // declined and the compiler runs (PROP-2026-0005 C-01).
            let dep_info_ready = !emits_dep_info(&parsed) || {
                let (outputs, destination) = dep_info_targets(&parsed, &manifest);
                prepare_hit_dep_info(
                    &outputs,
                    restored_closure,
                    &current_env,
                    &destination,
                    &FsDepInfoWriter,
                )
            };
            if !dep_info_ready {
                record_skip(Some(UncacheableReason::DepInfoUnavailable));
            } else {
                // How new the restored files must be for Cargo to accept them in
                // THIS target directory, read at the edge (PROP-2026-0013 C-03).
                let extern_paths: Vec<PathBuf> =
                    parsed.externs.iter().map(|e| e.path.clone()).collect();
                let out_dir_env = std::env::var_os("OUT_DIR").map(PathBuf::from);
                let input_mtimes =
                    input_times::input_mtimes_ns(&extern_paths, out_dir_env.as_deref());
                // A build script's own binary feeds its run just as its
                // dependencies do, so it is isolated too; a cached registry
                // build script is otherwise a shared inode B's build raises.
                // Where linked outputs are compiled in each target directory
                // (Windows), every raise is isolated: a raised shared rlib made
                // the other checkouts' own proc macros look stale (W-1).
                let feeds_build_script =
                    parsed.crate_name.starts_with("build_script_") || store.is_marked(&key);
                let plan = cache::plan_restore(
                    &manifest,
                    &parsed.out_dir,
                    &input_mtimes,
                    feeds_build_script,
                    !crate::infra::platform::linked_outputs_reproducible(),
                );

                // Declare that we are reading this entry BEFORE reading it.
                // Collection reads these declarations and spares what a live
                // build is using; up to v0.3.2 it pinned nothing, so `gc` could
                // remove an entry between the manifest load above and the
                // restore below. A root is not a lock — the collector never
                // blocks us, it declines to sweep.
                let roots = FsRootRegistry::new(&BundleStoreFs::default_root());
                let root =
                    roots::plan_root_registration(std::process::id(), &key.hex, now_unix_ns());
                RootRegistry::register(&roots, &root);
                let restored = cache::ports::BundleStore::restore(&store, &plan).is_ok();
                RootRegistry::unregister(&roots, &root);

                // An incomplete entry falls through to a real compile: a damaged
                // cache entry is a miss, never a failure.
                if restored {
                    // After the restore, so a restore that fails and compiles instead does not
                    // print the messages twice (PLAN-2026-0025 N-2).
                    replay_diagnostics(replay.as_deref().unwrap_or_default());
                    report("hit", &parsed.crate_name);
                    // Entries stored before v0.5.3 have no digest index records;
                    // add them on first use so build scripts can find them.
                    store.index_outputs(&manifest);
                    // Which projects use this entry, for `why`/`align`; at most
                    // one small write per hour per project (PROP-2026-0006 C-02).
                    touch_consumer(&key, &parsed, target_dir);
                    // Keep the closure record that served this hit out of
                    // gc's age pass (PROP-2026-0009 C-05).
                    ClosureStore::touch(&closure_store, &fast_key.hex, now_unix_secs());
                    if std::env::var_os("RUST_CACHE_VERIFY").is_some() {
                        return verify_against_real_compile(
                            &rustc,
                            &call,
                            &parsed,
                            &key,
                            &remap,
                            replay.as_deref().filter(|_| decision.own_crate),
                        );
                    }
                    return 0;
                }
            }
        }
    }

    // Miss: compile for real, then consider storing the result.
    let started = Instant::now();
    // An own crate's messages are shown live and recorded, to be replayed by its hits.
    let (code, diagnostics) = if decision.own_crate {
        match RealRustc.run_captured(&rustc, &call.args, true) {
            Ok(result) => result,
            Err(error) => {
                eprintln!("rust-cache-rustc: could not execute rustc: {error}");
                return 1;
            }
        }
    } else {
        (passthrough(&rustc, &call.args), None)
    };
    let elapsed_ms = started.elapsed().as_millis() as u64;
    if code != 0 {
        return code;
    }

    report("miss", &parsed.crate_name);
    if decision.own_crate && diagnostics.is_none() {
        record_skip(Some(UncacheableReason::DiagnosticsUnrecorded));
        return code;
    }
    let store_decision = cache::decide_cacheability(&decision, elapsed_ms, &policy);
    if !store_decision.store {
        record_skip(store_decision.reason);
        return code;
    }

    // The compile just told us, through its own dependency-info output, exactly
    // which files it read. Record that closure and re-key on it, so this entry
    // is stored under a key that covers every module — and so the NEXT build of
    // this fast key can complete its key before compiling.
    //
    // Without a closure the entry is not stored at all: storing it under the
    // `-unclosed` key would create an entry no future build can address, since
    // any build that does know its closure computes a different key.
    let Some(recorded) = record_closure(&parsed, &fast_key.hex, &closure_store, target_dir) else {
        record_skip(Some(UncacheableReason::ClosureUnavailable));
        return code;
    };
    // The same guard before storing: an entry recorded while an alternative
    // module file exists could later be served for a layout rustc rejects.
    // The closure record is kept as a prediction; it is guarded again on use.
    if !closure::guard_module_layout(&recorded.paths, &FsPathProbe).reusable {
        record_skip(Some(UncacheableReason::ModuleLayoutUnverified));
        return code;
    }
    let mut folded_env = recorded.env.clone().unwrap_or_default();
    folded_env.extend(extra_env_entries());
    // Keyed relative to the target directory, so another project computes the
    // same key; that is sound only if the outputs do not embed the absolute
    // path, which is proven below before anything is stored.
    let folded_env = closure::relocate_env(&folded_env, target_dir);
    let key = closure::fold_full_key(
        &fast_key.hex,
        &recorded.paths,
        &folded_env.entries,
        &digester,
    );

    let locks = FileLockManager::new(&BundleStoreFs::default_root());
    let token = lock::acquire_key_lock(&key, 50, &locks);
    if !token.acquired {
        // Another process is writing this entry; ours simply is not stored.
        return code;
    }

    let scanner = FsOutputScanner;
    let produced =
        cache::ports::OutputScanner::scan(&scanner, &parsed.out_dir, &parsed.extra_filename);
    // Unsuffixed, the scan took the whole directory. It is a per-compile one
    // (classify checked), and it may hold only this crate's files; anything
    // else means it is not this compile's alone (PROP-2026-0021 C-02).
    if parsed.extra_filename.is_empty() && !cache::outputs_named_for(&parsed.crate_name, &produced)
    {
        locks.release_token(&token.key);
        record_skip(Some(UncacheableReason::NoOutputSuffix));
        return code;
    }
    let mut plan = cache::plan_store(&key, &parsed, &produced);
    plan.diagnostics = diagnostics;
    // An `env!("OUT_DIR")` literal survives --remap-path-prefix. If a relocated
    // value went into the key, an entry containing the absolute target path
    // would hand this project's path to another: store nothing instead
    // (PROP-2026-0007 C-03). Only the files the plan stores are searched; the
    // .d (which names absolute paths) is never stored.
    if let (true, Some(target)) = (folded_env.relocated, target_dir) {
        let files: Vec<PathBuf> = plan
            .files
            .iter()
            .map(|file| plan.source_dir.join(&file.relative_name))
            .collect();
        let verdict = cache::check_path_free(&files, target, &FsByteSearch);
        if verdict != crate::domain::PathFreeVerdict::PathFree {
            locks.release_token(&token.key);
            record_skip(Some(UncacheableReason::EmbedsTargetPath));
            return code;
        }
    }
    match cache::ports::BundleStore::store(&store, &plan) {
        Err(error) => eprintln!("rust-cache-rustc: could not store entry: {error}"),
        Ok(()) => {
            // The key's readable ingredients beside the entry, so `why` can
            // say what made two entries of one crate differ (PROP-2026-0006
            // C-01). Bookkeeping only: a failure leaves the entry unexplained.
            let record = explanation_for(&parsed, &normalized, &compiler, &folded_env.entries);
            let explain = FsExplainStore::new(BundleStoreFs::default_root());
            ExplainStore::save_explanation(&explain, &key, &record);
            touch_consumer(&key, &parsed, target_dir);
            // How long this compilation took, so `stats` can say what later
            // restores saved (PROP-2026-0010 C-03). A failure is ignored.
            ExplainStore::record_cost(&explain, &key, elapsed_ms);
        }
    }
    locks.release_token(&token.key);
    maybe_start_auto_gc();

    code
}

/// Decide whether to add a remap to this cacheable compilation, gathering its
/// inputs at the edge: the output directory, the Cargo target directory that
/// contains it, whether the caller already remapped, and the opt-out.
fn plan_remap_for(
    args: &[String],
    parsed: &crate::domain::ParsedInvocation,
) -> crate::domain::RemapPlan {
    use crate::features::invocation::TargetDirLocator;
    let out_dir = parsed
        .out_dir
        .to_str()
        .filter(|_| parsed.out_dir.is_absolute())
        .map(String::from);
    let target_dir = out_dir
        .as_ref()
        .and_then(|_| FsTargetDirLocator.locate(&parsed.out_dir))
        .and_then(|dir| dir.to_str().map(String::from));
    // PROP-2026-0016 C-02: remember the target directory for trim; a stat once
    // recorded. Never fails a build.
    if let Some(dir) = &target_dir {
        use crate::features::trim::TargetRegistry;
        crate::infra::FsTargetRegistry::new(&BundleStoreFs::default_root()).record(dir);
    }
    invocation::plan_remap(&crate::domain::RemapInput {
        cacheable: true,
        caller_remapped: args
            .iter()
            .any(|arg| arg.starts_with("--remap-path-prefix")),
        disabled: std::env::var_os("RUST_CACHE_NO_AUTO_REMAP").is_some(),
        out_dir,
        target_dir,
    })
}

/// The policy inputs the environment supplies, read once at the edge.
pub fn policy_overrides() -> crate::domain::PolicyOverrides {
    crate::domain::PolicyOverrides {
        read_only: std::env::var_os("RUST_CACHE_READ_ONLY").is_some(),
        min_compile_ms: std::env::var("RUST_CACHE_MIN_COMPILE_MS").ok(),
        linked_outputs_reproducible: crate::infra::platform::linked_outputs_reproducible(),
        workspace: std::env::var("RUST_CACHE_WORKSPACE")
            .is_ok_and(|value| !value.is_empty() && value != "0"),
    }
}

/// Re-hash every file of an entry and compare with the digests recorded when it
/// was stored. On a mismatch the entry is discarded and the caller proceeds as
/// for a miss: a changed file is never restored, and never fails the build.
pub(crate) fn integrity_holds(
    store: &BundleStoreFs,
    key: &BuildKey,
    manifest: &crate::domain::Manifest,
    crate_name: &str,
) -> bool {
    let names: Vec<String> = manifest
        .outputs
        .iter()
        .map(|output| output.relative_name.clone())
        .collect();
    let actual = cache::ports::BundleStore::digest_outputs(store, key, &names);
    let verdict = cache::check_integrity(&manifest.outputs, &actual);
    if verdict.intact {
        return true;
    }
    // Always printed, not only under RUST_CACHE_VERBOSE: this is a damaged
    // cache entry, which a user needs to hear about once.
    eprintln!(
        "rust-cache-rustc: rejected {crate_name} (integrity-mismatch: {})",
        verdict.first_mismatch.unwrap_or_default()
    );
    cache::ports::BundleStore::discard(store, key);
    false
}

/// Wall-clock seconds.
fn now_unix_secs() -> i64 {
    now_unix_ns() / 1_000_000_000
}

/// After a store: start `cargo-shared-cache gc --auto` in the background when
/// it is due (PROP-2026-0009 C-04, IO-11). Never waits, never fails a build.
pub(crate) fn maybe_start_auto_gc() {
    use crate::features::gc::{due_for_auto_gc, AutoGcState};
    let verbose = std::env::var_os("RUST_CACHE_VERBOSE").is_some();
    let skip = |reason: &str| {
        if verbose {
            eprintln!("rust-cache-rustc: automatic gc skipped ({reason})");
        }
    };
    let state = crate::infra::FsAutoGcState::new(BundleStoreFs::default_root());
    let now = now_unix_secs();
    let disabled = std::env::var_os("RUST_CACHE_NO_AUTO_GC").is_some_and(|v| !v.is_empty());
    if !due_for_auto_gc(state.last_run(), now, disabled) {
        return;
    }
    let Some(cli) = std::env::current_exe()
        .ok()
        .and_then(|exe| {
            exe.parent().map(|dir| {
                dir.join(crate::infra::platform::executable_name(
                    "cargo-shared-cache",
                ))
            })
        })
        .filter(|path| path.is_file())
    else {
        skip("cargo-shared-cache not found next to the wrapper");
        return;
    };
    // The stamp is written before the spawn, so concurrent stores start at
    // most a few gcs, and `gc --auto`'s lock lets only one of them run.
    if !state.mark_started(now) {
        skip("could not write the gc stamp");
        return;
    }
    let mut command = std::process::Command::new(cli);
    command
        .args(["gc", "--auto"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    let spawned = crate::infra::platform::detach(&mut command).spawn();
    match spawned {
        Ok(_) if verbose => eprintln!("rust-cache-rustc: started automatic gc"),
        Ok(_) => {}
        Err(error) => skip(&error.to_string()),
    }
}

/// Wall-clock nanoseconds, for stamping locks and GC roots.
pub(crate) fn now_unix_ns() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as i64)
        .unwrap_or(0)
}

/// Record which files the compilation just performed actually read.
///
/// rustc resolves every `mod` declaration and reports the result in its
/// dependency-info output, so we read its answer rather than reimplementing
/// module resolution — a reimplementation would drift from the compiler at
/// every edition change.
///
/// Returns `None` when no closure can be established. The caller then declines
/// to store, which is the conservative direction: a missing entry costs one
/// recompile, whereas an entry keyed on the crate root alone can be served for
/// a compilation whose modules have since changed.
fn record_closure(
    parsed: &crate::domain::ParsedInvocation,
    fast_key: &str,
    store: &FsClosureStore,
    target_dir: Option<&Path>,
) -> Option<crate::domain::SourceClosure> {
    // Cargo asks for dep-info on essentially every real compilation, so this is
    // the normal path. When it did not, we have no closure and say so rather
    // than guessing.
    if !parsed.emit.iter().any(|emit| emit == "dep-info") {
        return None;
    }

    let dep_info = parsed
        .out_dir
        .join(format!("{}{}.d", parsed.crate_name, parsed.extra_filename));
    let info = FsDepInfoReader.read(&dep_info)?;
    if info.paths.is_empty() {
        return None;
    }

    let closure = crate::domain::SourceClosure {
        fast_key: fast_key.to_string(),
        paths: info.paths,
        // Present-but-empty is a legitimate "this compilation read no
        // environment"; absent means we never asked, which is what makes a
        // pre-v0.3.4 record stale rather than usable.
        env: Some(info.env),
        recorded_at: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0),
    };
    // Saved relative to the target directory so every project resolves it to
    // its own generated files; the absolute form is returned for keying this
    // compilation. A member that cannot be anchored unambiguously means no
    // record and no entry (PROP-2026-0007 R3).
    let anchored = closure::anchor_closure(closure.clone(), target_dir).ok()?;
    // Names only: lookups re-read every value, and a value saved here would be
    // a plaintext copy of whatever the crate read, secrets included
    // (PROP-2026-0008 C-01).
    let anchored = closure::redact_closure(anchored);
    // A failed save costs the next build a recompile; it is never a correctness
    // problem, so it does not fail the build.
    ClosureStore::save(store, &anchored);
    Some(closure)
}

/// Re-read the CURRENT value of each variable a recorded closure names.
///
/// The closure record is a prediction of *which* variables matter, in the same
/// way its path list predicts which files matter. Both are re-evaluated against
/// the world as it is now: paths are re-digested, and variables are re-read.
/// Trusting the recorded values would key every build on what the previous one
/// saw, so a changed value would look up under the old one and hit.
///
/// A variable that was set when recorded and is unset now folds as unset, and
/// vice versa — which is the distinction `EnvEntry::value: Option` exists for.
fn current_values_of(recorded: &[crate::domain::EnvEntry]) -> Vec<crate::domain::EnvEntry> {
    recorded
        .iter()
        .map(|entry| crate::domain::EnvEntry {
            name: entry.name.clone(),
            value: std::env::var(&entry.name).ok(),
        })
        .collect()
}

/// Variables the user declared, for values that reach a compilation by a route
/// rustc does not report.
///
/// The known case is a proc macro calling `std::env::var` while expanding: that
/// read happens in the macro's own process, so it never appears as an
/// `env-dep`. Declaring such a variable folds it into every key.
fn extra_env_entries() -> Vec<crate::domain::EnvEntry> {
    let Ok(declared) = std::env::var("RUST_CACHE_EXTRA_ENV_KEYS") else {
        return Vec::new();
    };
    declared
        .split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(|name| crate::domain::EnvEntry {
            name: name.to_string(),
            value: std::env::var(name).ok(),
        })
        .collect()
}

/// Whether this invocation asked rustc for a dep-info file.
fn emits_dep_info(parsed: &crate::domain::ParsedInvocation) -> bool {
    parsed.emit.iter().any(|emit| emit == "dep-info")
}

/// The targets of a restored hit's dep-info: every manifest output in this
/// project's output directory, then the `.d` file itself (rustc names it as a
/// target too), and the `.d` path as the destination.
fn dep_info_targets(
    parsed: &crate::domain::ParsedInvocation,
    manifest: &crate::domain::Manifest,
) -> (Vec<PathBuf>, PathBuf) {
    let destination = parsed.out_dir.join(format!(
        "{}{}.d",
        manifest.crate_name, parsed.extra_filename
    ));
    let mut outputs: Vec<PathBuf> = manifest
        .outputs
        .iter()
        .map(|output| parsed.out_dir.join(&output.relative_name))
        .collect();
    outputs.push(destination.clone());
    (outputs, destination)
}

/// Render a restored hit's dep-info and publish it. True only when both
/// succeed; the writer is never called with text that failed to render.
///
/// The sources come from the recorded CLOSURE, not `parsed.sources` (the crate
/// root alone), and the environment is the current value of every variable
/// rustc reported — the values this hit's key was computed from.
fn prepare_hit_dep_info(
    outputs: &[PathBuf],
    sources: &[PathBuf],
    env: &[crate::domain::EnvEntry],
    destination: &Path,
    writer: &dyn DepInfoWriter,
) -> bool {
    let Ok(text) = closure::render_dep_info(outputs, sources, env) else {
        return false;
    };
    writer.write(destination, &text).is_ok()
}

/// Run the real compiler, forwarding everything unchanged.
pub(crate) fn passthrough(rustc: &Path, args: &[String]) -> i32 {
    match RealRustc.run(rustc, args) {
        Ok(code) => code,
        Err(error) => {
            eprintln!("rust-cache-rustc: could not execute rustc: {error}");
            1
        }
    }
}

/// `--verify-cache-hit`: recompile into a scratch directory and byte-compare.
/// This is the only empirical proof that the key captured every input.
fn verify_against_real_compile(
    rustc: &Path,
    call: &WrapperInvocation,
    parsed: &crate::domain::ParsedInvocation,
    key: &BuildKey,
    remap: &crate::domain::RemapPlan,
    replayed: Option<&[String]>,
) -> i32 {
    // Named per process: two builds may verify the same entry at the same time.
    let scratch = std::env::temp_dir().join(format!(
        "rust-cache-verify-{}-{}",
        key.short(),
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&scratch);
    if std::fs::create_dir_all(&scratch).is_err() {
        return 0;
    }

    let mut args = call.args.clone();
    redirect_out_dir(&mut args, &scratch);
    // The restored artifacts embed the REMAPPED output directory. The scratch
    // compile writes elsewhere, so it must embed that same remapped path or every
    // verified hit would report a false divergence.
    if let Some(rule) = remap.rules.first() {
        if let Ok(rest) = parsed.out_dir.strip_prefix(&rule.from) {
            let mapped = std::path::Path::new(&rule.to).join(rest);
            args.push(format!(
                "--remap-path-prefix={}={}",
                scratch.display(),
                mapped.display()
            ));
        }
    }
    // An own crate's second compile prints nothing (its messages were just replayed); what it
    // would have printed must equal the record, or the key missed something (PROP-2026-0012).
    let (code, printed) = match replayed {
        Some(_) => RealRustc
            .run_captured(rustc, &args, false)
            .unwrap_or((1, None)),
        None => (passthrough(rustc, &args), None),
    };
    if code != 0 {
        let _ = std::fs::remove_dir_all(&scratch);
        return 0;
    }
    if let (Some(recorded), Some(printed)) = (replayed, &printed) {
        if recorded != printed.as_slice() {
            let _ = std::fs::remove_dir_all(&scratch);
            eprintln!(
                "rust-cache-rustc: CACHE DIVERGENCE for {} ({}): diagnostics differ from the record",
                parsed.crate_name,
                key.short()
            );
            return 101;
        }
    }

    let scanner = FsOutputScanner;
    let mut restored =
        cache::ports::OutputScanner::scan(&scanner, &parsed.out_dir, &parsed.extra_filename);
    let mut recompiled =
        cache::ports::OutputScanner::scan(&scanner, &scratch, &parsed.extra_filename);
    // Unsuffixed, both scans took whole directories. Compare the crate's files
    // only, as the store kept only those (PROP-2026-0021 R4): a stray file in
    // this project's directory is not a divergence of the entry.
    if parsed.extra_filename.is_empty() {
        let crate_name = parsed.crate_name.as_str();
        let own = |file: &crate::domain::OutputFile| {
            cache::outputs_named_for(crate_name, std::slice::from_ref(file))
        };
        restored.retain(own);
        recompiled.retain(own);
    }
    let restored_bytes = read_all(&parsed.out_dir, &restored);
    let recompiled_bytes = read_all(&scratch, &recompiled);

    let verdict = cache::verify_hit(&restored, &restored_bytes, &recompiled, &recompiled_bytes);
    let _ = std::fs::remove_dir_all(&scratch);

    if !verdict.identical {
        eprintln!(
            "rust-cache-rustc: CACHE DIVERGENCE for {} ({}): {}",
            parsed.crate_name,
            key.short(),
            verdict.first_divergence.unwrap_or_default()
        );
        // A divergence means the key is incomplete. Fail loudly: this is a
        // correctness alarm, never a warning to be logged and ignored.
        return 101;
    }
    0
}

/// Write an own crate's recorded stderr lines, in order, each ending in a newline. Cargo reads
/// them as it reads a compile's (PROP-2026-0012 CMD-02).
fn replay_diagnostics(lines: &[String]) {
    use std::io::Write;
    if lines.is_empty() {
        return;
    }
    let mut out = std::io::stderr().lock();
    for line in lines {
        let _ = writeln!(out, "{line}");
    }
    let _ = out.flush();
}

fn redirect_out_dir(args: &mut [String], scratch: &Path) {
    let mut index = 0;
    while index < args.len() {
        if args[index] == "--out-dir" && index + 1 < args.len() {
            args[index + 1] = scratch.to_string_lossy().to_string();
            return;
        }
        if let Some(rest) = args[index].strip_prefix("--out-dir=") {
            let _ = rest;
            args[index] = format!("--out-dir={}", scratch.display());
            return;
        }
        index += 1;
    }
}

fn read_all(dir: &Path, files: &[crate::domain::OutputFile]) -> Vec<Vec<u8>> {
    files
        .iter()
        .map(|file| std::fs::read(dir.join(&file.relative_name)).unwrap_or_default())
        .collect()
}

/// Environment inputs that affect compilation and must enter the key.
fn env_digests() -> Vec<crate::domain::InputDigest> {
    // Deliberately NOT here: CARGO_PKG_NAME and CARGO_PKG_VERSION. Cargo sets
    // those to the package being built, so including them would key every
    // dependency to its consumer and destroy cross-project reuse — the whole
    // point of the cache. The crate's own identity is already covered by its
    // source digest and by -C metadata in the token stream.
    const KEYS: &[&str] = &["RUSTFLAGS", "CARGO_ENCODED_RUSTFLAGS", "RUSTC_BOOTSTRAP"];
    KEYS.iter()
        .filter_map(|name| {
            let value = std::env::var(name).ok()?;
            let normalized = normalize_env_value(&value);
            Some(crate::domain::InputDigest {
                role: (*name).to_string(),
                hash: crate::domain::ContentHash::new(
                    blake3::hash(normalized.as_bytes()).to_hex().to_string(),
                ),
            })
        })
        .collect()
}

/// The form in which a keyed environment value is digested: exactly as set.
fn normalize_env_value(value: &str) -> String {
    // Identity since v0.3.8 (PROP-2026-0005 C-02). Up to v0.3.7 this rewrote
    // every `--remap-path-prefix=FROM=TO` to its destination, so two RUSTFLAGS
    // differing only in a remap's source side digested alike — the environment
    // half of F-02. A caller's remap is keyed exactly as written; the wrapper's
    // own injected remap never appears in the environment.
    value.to_string()
}

/// Report a hit or miss when the caller asked for verbose output.
pub(crate) fn report(kind: &str, crate_name: &str) {
    if std::env::var_os("RUST_CACHE_VERBOSE").is_some() {
        eprintln!("rust-cache-rustc: {kind} {crate_name}");
    }
}

fn report_remap_unavailable(crate_name: &str) {
    if std::env::var_os("RUST_CACHE_VERBOSE").is_some() {
        eprintln!(
            "rust-cache-rustc: remap unavailable {crate_name} (no Cargo target directory found above --out-dir)"
        );
    }
}

pub(crate) fn record_skip(reason: Option<UncacheableReason>) {
    if std::env::var_os("RUST_CACHE_VERBOSE").is_some() {
        if let Some(reason) = reason {
            eprintln!("rust-cache-rustc: uncacheable ({})", reason.label());
        }
    }
}

impl FileLockManager {
    fn release_token(&self, key: &str) {
        crate::features::lock::LockManager::release(self, key);
    }
}

/// Record that this project's target directory used `key` (IO-02). The target
/// directory is the one the owned remap names, else the one `CACHEDIR.TAG`
/// locates, else the output directory itself.
fn touch_consumer(
    key: &BuildKey,
    parsed: &crate::domain::ParsedInvocation,
    target_dir: Option<&Path>,
) {
    use crate::features::invocation::TargetDirLocator;
    let located = match target_dir {
        Some(dir) => Some(dir.to_path_buf()),
        None => FsTargetDirLocator.locate(&parsed.out_dir),
    };
    let consumer = located.unwrap_or_else(|| parsed.out_dir.clone());
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let explain = FsExplainStore::new(BundleStoreFs::default_root());
    ExplainStore::touch_consumer(&explain, key, &consumer, now);
}

/// Mark the cache entries a build script links, directly or through their
/// recorded dependencies (PROP-2026-0014 C-02). Bookkeeping only: nothing here
/// can fail the build.
fn mark_build_script_inputs(parsed: &crate::domain::ParsedInvocation) {
    use crate::features::invocation::SourceDigester;
    let roots: Vec<String> = parsed
        .externs
        .iter()
        .filter_map(|e| Blake3SourceDigester.digest(&e.path))
        .map(|hash| hash.hex.chars().take(16).collect())
        .collect();
    if roots.is_empty() {
        return;
    }
    let store = BundleStoreFs::new(BundleStoreFs::default_root());
    let edges = store.edges_below(&roots);
    for key in cache::plan_marks(&roots, &edges) {
        store.mark(&key);
    }
}

/// The readable ingredients of a key (PROP-2026-0006 TYPE-01): the normalized
/// tokens split into features, codegen, edition, target and the rest; the
/// compiler; extern names with their content-digest prefixes; and the folded
/// environment as keyed (names with value digests, never values).
fn explanation_for(
    parsed: &crate::domain::ParsedInvocation,
    normalized: &crate::domain::NormalizedInvocation,
    compiler: &crate::domain::CompilerIdentity,
    env: &[crate::domain::EnvEntry],
) -> crate::domain::Explanation {
    use crate::domain::{EnvDigest, Explanation, ExternDigest};
    let mut features = Vec::new();
    let mut codegen = Vec::new();
    let mut edition = None;
    let mut target = None;
    let mut other = Vec::new();
    for token in &normalized.tokens {
        let cfg = token
            .strip_prefix("--cfg ")
            .or_else(|| token.strip_prefix("--cfg="));
        if let Some(feature) = cfg.and_then(|cfg| cfg.strip_prefix("feature=")) {
            let feature = feature.trim_matches('"');
            if feature.len() <= 128 {
                features.push(feature.to_string());
            }
            continue;
        }
        if let Some(rest) = token.strip_prefix("-C") {
            let option = rest.trim_start();
            if !["metadata=", "extra-filename=", "incremental="]
                .iter()
                .any(|skip| option.starts_with(skip))
            {
                codegen.push(token.clone());
            }
            continue;
        }
        if let Some(value) = flag_value(token, "--edition") {
            edition = Some(value);
            continue;
        }
        if let Some(value) = flag_value(token, "--target") {
            target = Some(value);
            continue;
        }
        other.push(token.clone());
    }
    features.sort();
    features.dedup();
    let mut externs: Vec<ExternDigest> = normalized
        .inputs
        .iter()
        .filter_map(|input| {
            let name = input.role.strip_prefix("extern:")?;
            Some(ExternDigest {
                name: name.to_string(),
                digest: input.hash.hex.chars().take(16).collect(),
            })
        })
        .collect();
    externs.sort();
    let env = env
        .iter()
        .map(|entry| EnvDigest {
            name: entry.name.clone(),
            value_digest: entry
                .value
                .as_ref()
                .map(|value| blake3::hash(value.as_bytes()).to_hex()[..16].to_string()),
        })
        .collect();
    Explanation {
        schema: Explanation::SCHEMA,
        crate_name: parsed.crate_name.clone(),
        package: std::env::var("CARGO_PKG_NAME")
            .ok()
            .filter(|package| !package.is_empty() && package.len() <= 64),
        crate_version: std::env::var("CARGO_PKG_VERSION")
            .ok()
            .filter(|version| version.len() <= 64),
        features,
        codegen,
        edition,
        target,
        compiler: compiler.version.chars().take(256).collect(),
        externs,
        env,
        other,
        recorded_at: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0),
    }
}

/// The value of `--flag=value` or `--flag value`.
fn flag_value(token: &str, flag: &str) -> Option<String> {
    let rest = token.strip_prefix(flag)?;
    rest.strip_prefix('=')
        .or_else(|| rest.strip_prefix(' '))
        .map(str::to_string)
}

#[cfg(test)]
mod tests {
    //! T-12 (PROP-2026-0005): a dep-info that cannot be prepared can never be
    //! reported as a hit, and text that failed to render never reaches disk.
    use super::prepare_hit_dep_info;
    use crate::domain::EnvEntry;
    use crate::features::closure::DepInfoWriter;
    use std::cell::RefCell;
    use std::path::{Path, PathBuf};

    struct RecordingWriter {
        result: Result<(), String>,
        calls: RefCell<Vec<String>>,
    }

    impl DepInfoWriter for RecordingWriter {
        fn write(&self, _destination: &Path, text: &str) -> Result<(), String> {
            self.calls.borrow_mut().push(text.to_string());
            self.result.clone()
        }
    }

    fn writer(result: Result<(), String>) -> RecordingWriter {
        RecordingWriter {
            result,
            calls: RefCell::new(Vec::new()),
        }
    }

    fn env() -> Vec<EnvEntry> {
        vec![EnvEntry {
            name: "MODE".into(),
            value: Some("alpha".into()),
        }]
    }

    // vhco:test invocation.normalize_arguments -- T-05: RUSTFLAGS-carried remaps are digested exactly as written, so two RUSTFLAGS differing only in a remap's source side no longer digest alike
    #[test]
    fn env_remaps_are_kept_verbatim() {
        use super::normalize_env_value;
        for value in [
            "--remap-path-prefix=/a=/build -C debuginfo=2",
            "--remap-path-prefix=/a=/build\u{1f}-Cdebuginfo=2",
        ] {
            assert_eq!(normalize_env_value(value), value);
        }
        assert_ne!(
            normalize_env_value("--remap-path-prefix=/a=/build"),
            normalize_env_value("--remap-path-prefix=/b=/build")
        );
    }

    // vhco:test closure.render_dep_info -- T-12: a successful render is written exactly once, environment records included
    #[test]
    fn success_writes_once() {
        let writer = writer(Ok(()));
        let ready = prepare_hit_dep_info(
            &[PathBuf::from("o/x.d")],
            &[PathBuf::from("s.rs")],
            &env(),
            Path::new("o/x.d"),
            &writer,
        );
        assert!(ready);
        let calls = writer.calls.borrow();
        assert_eq!(calls.len(), 1);
        assert!(calls[0].contains("# env-dep:MODE=alpha"));
    }

    // vhco:test closure.render_dep_info -- T-12: a writer error makes the helper report false, so the wrapper compiles instead of claiming a hit
    #[test]
    fn writer_error_is_not_ready() {
        let writer = writer(Err("denied".into()));
        assert!(!prepare_hit_dep_info(
            &[PathBuf::from("o/x.d")],
            &[PathBuf::from("s.rs")],
            &env(),
            Path::new("o/x.d"),
            &writer,
        ));
        assert_eq!(writer.calls.borrow().len(), 1);
    }

    // vhco:test closure.render_dep_info -- T-12: input the renderer refuses never reaches the writer
    #[test]
    fn invalid_render_never_calls_the_writer() {
        let writer = writer(Ok(()));
        assert!(!prepare_hit_dep_info(
            &[PathBuf::from("o:unsupported/x.d")],
            &[PathBuf::from("s.rs")],
            &env(),
            Path::new("o:unsupported/x.d"),
            &writer,
        ));
        assert!(writer.calls.borrow().is_empty());
    }
}

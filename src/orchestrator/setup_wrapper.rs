use crate::domain::{BuildKey, ClosureDecision, Strategy, UncacheableReason};
use crate::features::closure::{ClosureStore, DepInfoReader};
use crate::features::materialize::{choose_strategy, FsProbe};
use crate::features::roots::RootRegistry;
use crate::features::{cache, closure, invocation, lock, roots};
use crate::infra::{
    Blake3SourceDigester, BundleStoreFs, CompilerProbe, FileLockManager, FsCapabilityProbe,
    FsClosureStore, FsCompilerMemo, FsDepInfoReader, FsOutputScanner, FsRootRegistry,
    FsTargetDirLocator, RealRustc, RustcFlagRegistry,
};
use crate::io::wrapper::WrapperInvocation;
use std::path::{Path, PathBuf};
use std::time::Instant;

// vhco:surface wrapper kind cli calls invocation.parse_invocation, invocation.classify_invocation, invocation.normalize_arguments, invocation.compute_key, cache.plan_store, cache.plan_restore, cache.decide_cacheability, lock.acquire_key_lock
// vhco:about The RUSTC_WRAPPER composition root. Adapters are built here and handed to the pure use cases as ports.

// vhco:trigger wrapper invocation/parse_invocation = RUSTC_WRAPPER=rust-cache-rustc cargo build
// vhco:trigger wrapper invocation/classify_invocation = RUSTC_WRAPPER=rust-cache-rustc cargo build
// vhco:trigger wrapper invocation/normalize_arguments = RUSTC_WRAPPER=rust-cache-rustc cargo build
// vhco:trigger wrapper invocation/compute_key = RUSTC_WRAPPER=rust-cache-rustc cargo build
// vhco:trigger wrapper cache/plan_restore = RUSTC_WRAPPER=rust-cache-rustc cargo build
// vhco:trigger wrapper cache/plan_store = RUSTC_WRAPPER=rust-cache-rustc cargo build
// vhco:trigger wrapper cache/decide_cacheability = RUSTC_WRAPPER=rust-cache-rustc cargo build
// vhco:trigger wrapper lock/acquire_key_lock = RUSTC_WRAPPER=rust-cache-rustc cargo build
pub fn run_wrapper(argv: &[String]) -> i32 {
    let Some(mut call) = WrapperInvocation::from_argv(argv) else {
        eprintln!("rust-cache-rustc: expected a rustc path");
        return 1;
    };
    let rustc = PathBuf::from(&call.rustc);

    // Caching disabled entirely: behave exactly like the bare compiler.
    if std::env::var_os("RUST_CACHE_DISABLE").is_some() {
        return passthrough(&rustc, &call.args);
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
    let cargo_home = std::env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    let decision = invocation::classify_invocation(&parsed, &policy, &cargo_home);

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

    let digester = Blake3SourceDigester;
    let normalized = invocation::normalize_arguments(&parsed, &call.args, &digester, &registry);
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
    let fast_key = invocation::compute_key(&normalized, &compiler, &env_digests());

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
    let recorded = ClosureStore::load(&closure_store, &fast_key.hex);
    let plan = closure::plan_closure_lookup(recorded, &digester);

    let key = match &plan {
        ClosureDecision::DigestThese(paths, env) => {
            // The record says WHICH variables this compilation reads; the values
            // must be re-read from the CURRENT environment, exactly as the source
            // paths are re-digested rather than trusted from the record.
            //
            // Folding the recorded values instead would key every build on what
            // the *last* build read, so changing MY_SETTING would look up under
            // the old value and hit — which is the defect being closed, merely
            // relocated. Caught end-to-end: the value was recorded correctly and
            // `beta` still hit.
            let mut folded = current_values_of(env);
            // Declared extras cover values that reach a compilation by a route
            // rustc cannot see — a proc macro calling std::env::var at expansion.
            folded.extend(extra_env_entries());
            closure::fold_full_key(&fast_key.hex, paths, &folded, &digester)
        }
        // No usable record: we cannot complete the key, so this is a miss by
        // construction. Use a key that cannot collide with any complete one, so
        // the lookup below misses and the compile path records the closure.
        ClosureDecision::CompileAndRecord => BuildKey::new(format!("{}-unclosed", fast_key.hex)),
    };
    let closure_known = matches!(plan, ClosureDecision::DigestThese(..));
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
        if let Some(manifest) = cache::ports::BundleStore::load_manifest(&store, &key)
            .filter(|manifest| integrity_holds(&store, &key, manifest, &parsed.crate_name))
        {
            let plan = cache::plan_restore(&manifest, &parsed.out_dir);

            // Declare that we are reading this entry BEFORE reading it.
            // Collection reads these declarations and spares what a live build
            // is using; up to v0.3.2 it pinned nothing, so `gc` could remove an
            // entry between the manifest load above and the restore below. A
            // root is not a lock — the collector never blocks us, it declines
            // to sweep.
            let roots = FsRootRegistry::new(&BundleStoreFs::default_root());
            let root = roots::plan_root_registration(std::process::id(), &key.hex, now_unix_ns());
            RootRegistry::register(&roots, &root);
            let restored = cache::ports::BundleStore::restore(&store, &plan).is_ok();
            RootRegistry::unregister(&roots, &root);

            // An incomplete entry falls through to a real compile: a damaged cache
            // entry is a miss, never a failure.
            if restored {
                // A .d file is never cached (it names the producing project's
                // absolute paths), so write this project's own copy from the
                // manifest and the invocation's sources. Cargo needs it present
                // for the emit set to be satisfied.
                write_dep_info(&parsed, &manifest, restored_closure);
                report("hit", &parsed.crate_name);
                if std::env::var_os("RUST_CACHE_VERIFY").is_some() {
                    return verify_against_real_compile(&rustc, &call, &parsed, &key, &remap);
                }
                return 0;
            }
        }
    }

    // Miss: compile for real, then consider storing the result.
    let started = Instant::now();
    let code = passthrough(&rustc, &call.args);
    let elapsed_ms = started.elapsed().as_millis() as u64;
    if code != 0 {
        return code;
    }

    report("miss", &parsed.crate_name);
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
    let Some(recorded) = record_closure(&parsed, &fast_key.hex, &closure_store) else {
        record_skip(Some(UncacheableReason::ClosureUnavailable));
        return code;
    };
    let mut folded_env = recorded.env.clone().unwrap_or_default();
    folded_env.extend(extra_env_entries());
    let key = closure::fold_full_key(&fast_key.hex, &recorded.paths, &folded_env, &digester);

    let locks = FileLockManager::new(&BundleStoreFs::default_root());
    let token = lock::acquire_key_lock(&key, 50, &locks);
    if !token.acquired {
        // Another process is writing this entry; ours simply is not stored.
        return code;
    }

    let scanner = FsOutputScanner;
    let produced =
        cache::ports::OutputScanner::scan(&scanner, &parsed.out_dir, &parsed.extra_filename);
    let plan = cache::plan_store(&key, &parsed, &produced);
    if let Err(error) = cache::ports::BundleStore::store(&store, &plan) {
        eprintln!("rust-cache-rustc: could not store entry: {error}");
    }
    locks.release_token(&token.key);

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
    }
}

/// Re-hash every file of an entry and compare with the digests recorded when it
/// was stored. On a mismatch the entry is discarded and the caller proceeds as
/// for a miss: a changed file is never restored, and never fails the build.
fn integrity_holds(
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

/// Wall-clock nanoseconds, for stamping locks and GC roots.
fn now_unix_ns() -> i64 {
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
    // A failed save costs the next build a recompile; it is never a correctness
    // problem, so it does not fail the build.
    ClosureStore::save(store, &closure);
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

/// Recreate the `--emit=dep-info` file for a restored unit.
///
/// The format is `make`-style: each output path, then a colon, then the source
/// files it depends on. Both halves are known here — outputs from the manifest,
/// sources from the recorded closure — so the file can be written correctly for
/// THIS project rather than restored from the one that produced the cache entry.
///
/// The sources come from the CLOSURE, not from `parsed.sources`. The latter is
/// the crate root alone, so a reconstructed `.d` named one file where rustc had
/// named the whole module tree. Measured, closures do not currently erode from
/// this — a hit does not re-record — but writing a `.d` that disagrees with
/// what the compilation actually read is a trap waiting for the first path that
/// does re-record from it.
fn write_dep_info(
    parsed: &crate::domain::ParsedInvocation,
    manifest: &crate::domain::Manifest,
    closure: &[PathBuf],
) {
    if !parsed.emit.iter().any(|emit| emit == "dep-info") {
        return;
    }
    let sources: Vec<String> = if closure.is_empty() {
        parsed
            .sources
            .iter()
            .map(|path| path.to_string_lossy().to_string())
            .collect()
    } else {
        closure
            .iter()
            .map(|path| path.to_string_lossy().to_string())
            .collect()
    };
    if sources.is_empty() {
        return;
    }

    let mut text = String::new();
    for output in &manifest.outputs {
        let path = parsed.out_dir.join(&output.relative_name);
        text.push_str(&format!("{}: {}\n", path.display(), sources.join(" ")));
    }
    // rustc also names the dep-info file itself as a target.
    let dep_name = format!("{}{}.d", manifest.crate_name, parsed.extra_filename);
    let dep_path = parsed.out_dir.join(&dep_name);
    text.push_str(&format!("{}: {}\n", dep_path.display(), sources.join(" ")));
    text.push('\n');
    for source in &sources {
        text.push_str(&format!("{source}:\n"));
    }

    let _ = std::fs::write(&dep_path, text);
}

/// Run the real compiler, forwarding everything unchanged.
fn passthrough(rustc: &Path, args: &[String]) -> i32 {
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
) -> i32 {
    let scratch = std::env::temp_dir().join(format!("rust-cache-verify-{}", key.short()));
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
    if passthrough(rustc, &args) != 0 {
        let _ = std::fs::remove_dir_all(&scratch);
        return 0;
    }

    let scanner = FsOutputScanner;
    let restored =
        cache::ports::OutputScanner::scan(&scanner, &parsed.out_dir, &parsed.extra_filename);
    let recompiled = cache::ports::OutputScanner::scan(&scanner, &scratch, &parsed.extra_filename);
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

/// Apply the same remap normalization to environment values as to the argument
/// stream.
///
/// `RUSTFLAGS` typically carries `--remap-path-prefix=<this project>=/build`,
/// whose left-hand side is necessarily project-specific. Hashing it verbatim
/// gives every project a different key for an identical compilation — defeating
/// the sharing the flag exists to enable. Only the destination is kept, exactly
/// as `normalize_arguments` does for the same flag on the command line.
fn normalize_env_value(value: &str) -> String {
    // CARGO_ENCODED_RUSTFLAGS separates flags with 0x1f rather than spaces.
    let separator = if value.contains('\u{1f}') {
        '\u{1f}'
    } else {
        ' '
    };
    value
        .split(separator)
        .map(|token| match token.strip_prefix("--remap-path-prefix=") {
            Some(mapping) => match mapping.rsplit_once('=') {
                Some((_from, to)) => format!("--remap-path-prefix-to={to}"),
                None => token.to_string(),
            },
            None => token.to_string(),
        })
        .collect::<Vec<_>>()
        .join(&separator.to_string())
}

/// Report a hit or miss when the caller asked for verbose output.
fn report(kind: &str, crate_name: &str) {
    if std::env::var_os("RUST_CACHE_VERBOSE").is_some() {
        eprintln!("rust-cache-rustc: {kind} {crate_name}");
    }
}

fn record_skip(reason: Option<UncacheableReason>) {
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

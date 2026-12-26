//! The wrapper surface's C path (PROP-2026-0020 phase 2, PLAN-2026-0026): a build script's C or C++
//! compile, routed by the `cc` crate as `rust-cache-rustc <compiler> <args>`, served in direct mode.
//! Called from `setup_wrapper::run_wrapper`, inside its panic fallback.

use super::setup_wrapper::{
    guarded, integrity_holds, maybe_start_auto_gc, now_unix_ns, passthrough, policy_overrides,
    record_skip, report,
};
use crate::domain::c_compile::{tokenize, TARGET_MAP_DESTINATION};
use crate::domain::{
    BuildKey, CProbe, CVariant, EnvEntry, OutputFile, OutputRole, PathFreeVerdict, Placement,
    RestorePlan, StorePlan, Strategy, UncacheableReason,
};
use crate::features::cache::FileProbe;
use crate::features::invocation::TargetDirLocator;
use crate::features::roots::RootRegistry;
use crate::features::{cache, invocation, lock, roots};
use crate::infra::c_compiler::read_dependency_list;
use crate::infra::{
    BundleStoreFs, CCompilerTool, FileLockManager, FsByteSearch, FsCManifestStore, FsFileProbe,
    FsRootRegistry, FsTargetDirLocator, RealRustc,
};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Compiler variables keyed by value (PROP-2026-0020 R3, PLAN-2026-0026 decision 3).
const KEYED_ENV: &[&str] = &[
    "CPATH",
    "C_INCLUDE_PATH",
    "CPLUS_INCLUDE_PATH",
    "OBJC_INCLUDE_PATH",
    "SOURCE_DATE_EPOCH",
    "COMPILER_PATH",
    "GCC_EXEC_PREFIX",
    "GCC_COLORS",
    "GCC_URLS",
    "CCC_OVERRIDE_OPTIONS",
    "LANG",
    "LC_ALL",
    "LC_MESSAGES",
];

/// Whether `RUST_CACHE_C` asks for the C path: set, not empty, not `0` (R8).
pub fn c_enabled() -> bool {
    std::env::var("RUST_CACHE_C").is_ok_and(|value| !value.is_empty() && value != "0")
}

/// A call with `-c` and without `--crate-name`: rustc has no `-c` flag, and every rustc compile
/// names its crate, so this is a compiler other than rustc asked to compile (R1).
pub fn is_c_candidate(args: &[String]) -> bool {
    args.iter().any(|arg| arg == "-c")
        && !args
            .iter()
            .any(|arg| arg == "--crate-name" || arg.starts_with("--crate-name="))
}

/// One call of a stand-in compiler (PROP-2026-0022 API-02): choose the user's compiler from
/// `variable`, serve a compile from the cache when C caching is on, and run anything else directly.
/// Returns the compiler's exit status, or 127 when it cannot be started.
pub fn run_c_stand_in(args: &[OsString], variable: &str, default: &str) -> i32 {
    let value = std::env::var(variable).ok();
    let is_program = value
        .as_deref()
        .is_some_and(|v| Path::new(v.trim()).is_file());
    let mut command = invocation::choose_c_compiler(value.as_deref(), is_program, default);
    let compiler = command.remove(0);

    // An argument that is not UTF-8 cannot be keyed; the compiler still gets it unchanged.
    let text: Option<Vec<String>> = args
        .iter()
        .map(|arg| arg.to_str().map(String::from))
        .collect();
    if let Some(text) = text {
        let all: Vec<String> = command.iter().cloned().chain(text).collect();
        let cached = is_c_candidate(&all)
            && c_enabled()
            && std::env::var_os("RUST_CACHE_DISABLE").is_none()
            && CCompilerTool::new(BundleStoreFs::default_root())
                .resolve(&compiler)
                .is_some();
        if cached {
            return guarded(Path::new(&compiler), &all, || run(&compiler, &all));
        }
    }
    match std::process::Command::new(&compiler)
        .args(&command)
        .args(args)
        .status()
    {
        Ok(status) => status.code().unwrap_or(1),
        Err(error) => {
            let name = if variable == "CXX" {
                crate::domain::CXX_STAND_IN
            } else {
                crate::domain::C_STAND_IN
            };
            eprintln!("{name}: could not run {compiler}: {error}");
            127
        }
    }
}

/// Serve, or compile and store, one C compile. Returns the exit status to report.
pub fn run(compiler: &str, args: &[String]) -> i32 {
    let compiler_path = PathBuf::from(compiler);
    let root = BundleStoreFs::default_root();
    let tool = CCompilerTool::new(root.clone());

    // Identity first: an unknown compiler's arguments mean nothing to the classifier.
    let Some((resolved, identity)) = tool
        .resolve(compiler)
        .and_then(|resolved| tool.identify(&resolved).map(|id| (resolved, id)))
    else {
        record_skip(Some(UncacheableReason::CUnknownCompiler));
        return passthrough(&compiler_path, args);
    };
    let mut parsed = match invocation::classify_c_invocation(args) {
        Ok(parsed) => parsed,
        Err(reason) => {
            record_skip(Some(reason));
            return passthrough(&compiler_path, args);
        }
    };
    let env = match keyed_env() {
        Ok(env) => env,
        Err(reason) => {
            record_skip(Some(reason));
            return passthrough(&compiler_path, args);
        }
    };
    let Ok(cwd) = std::env::current_dir() else {
        record_skip(Some(UncacheableReason::CDepsUnavailable));
        return passthrough(&compiler_path, args);
    };
    let name = format!(
        "c:{}",
        Path::new(&parsed.source)
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default()
    );
    let output = cwd.join(&parsed.output);
    // The target directory, located from the object's directory as for rustc's --out-dir. Without
    // one nothing is tokenised: the key then holds this project's paths and is shared with no one.
    let target = output
        .parent()
        .and_then(|dir| FsTargetDirLocator.locate(dir));

    // R6: a working directory or include directory under the target puts the target's path into
    // the object's debug info; map it to a fixed name, as the rustc path adds --remap-path-prefix.
    let mut run_args = args.to_vec();
    if let Some(target) = &target {
        let under =
            |dir: &Path| crate::domain::c_compile::normalize_lexically(dir).starts_with(target);
        if under(&cwd) || parsed.include_dirs.iter().any(|dir| under(&cwd.join(dir))) {
            let map = format!(
                "-ffile-prefix-map={}={TARGET_MAP_DESTINATION}",
                target.display()
            );
            parsed.keyed_args.push(map.clone());
            run_args.push(map);
        }
    }

    let probe = FsFileProbe;
    let Some(source_digest) = probe.digest(&cwd.join(&parsed.source)) else {
        record_skip(Some(UncacheableReason::CDepsUnavailable));
        return passthrough(&compiler_path, &run_args);
    };
    let direct = invocation::c_direct_key(
        &parsed,
        &identity,
        &cwd,
        &source_digest,
        &env,
        target.as_deref(),
    );

    // N-1: objects are reflinked or copied, never hard-linked: gcc and GNU as truncate an existing
    // output in place, which would rewrite a hard-linked object inside the cache.
    let store = BundleStoreFs::with_strategy(root.clone(), Strategy::Reflink);
    let manifests = FsCManifestStore::new(root.clone());

    // Lookup: the first variant whose files and probes are as recorded, with an intact entry.
    if let Some(manifest) = manifests.load(&direct) {
        for variant in &manifest.variants {
            if !cache::match_c_variant(variant, target.as_deref(), &probe) {
                continue;
            }
            if let Some(code) = serve(&store, variant, &output, &name) {
                manifests.touch(&direct);
                if std::env::var_os("RUST_CACHE_VERIFY").is_some() {
                    return verify(
                        &compiler_path,
                        &run_args,
                        &parsed.output,
                        &output,
                        &name,
                        &variant.entry,
                    );
                }
                return code;
            }
        }
    }

    // Miss: compile with the compiler's own list of what it read (-MD into a scratch file).
    let scratch = std::env::temp_dir().join(format!(
        "rust-cache-c-{}-{}.d",
        std::process::id(),
        now_unix_ns()
    ));
    let mut miss_args = run_args.clone();
    miss_args.extend([
        "-MD".to_string(),
        "-MF".to_string(),
        scratch.to_string_lossy().to_string(),
    ]);
    let started_ns = now_unix_ns() as i128;
    let started = Instant::now();
    let (code, stderr) = match RealRustc.run_captured(&compiler_path, &miss_args, true) {
        Ok(result) => result,
        Err(error) => {
            let _ = std::fs::remove_file(&scratch);
            eprintln!("rust-cache-rustc: could not execute {compiler}: {error}");
            return 1;
        }
    };
    let elapsed_ms = started.elapsed().as_millis() as u64;
    let deps = read_dependency_list(&scratch, &cwd);
    let _ = std::fs::remove_file(&scratch);
    if code != 0 {
        return code;
    }
    report("miss", &name);

    let policy = cache::resolve_policy(&policy_overrides()).policy;
    if policy.read_only {
        return code;
    }
    if elapsed_ms < policy.minimum_compile_time_ms {
        record_skip(Some(UncacheableReason::BelowThreshold));
        return code;
    }
    let Some(stderr) = stderr else {
        record_skip(Some(UncacheableReason::DiagnosticsUnrecorded));
        return code;
    };
    match record_variant(
        &tool,
        &resolved,
        &identity,
        &parsed,
        deps,
        started_ns,
        target.as_deref(),
        &direct,
        &output,
    ) {
        Ok(variant) => {
            store_variant(&store, &manifests, &direct, variant, &output, &name, stderr);
            maybe_start_auto_gc();
        }
        Err(reason) => record_skip(Some(reason)),
    }
    code
}

/// The keyed compiler variables, or the refusal an unknown or dependency-writing one causes.
fn keyed_env() -> Result<Vec<EnvEntry>, UncacheableReason> {
    for (name, _) in std::env::vars_os() {
        let name = name.to_string_lossy();
        if name == "DEPENDENCIES_OUTPUT" || name == "SUNPRO_DEPENDENCIES" {
            return Err(UncacheableReason::CDependencyFile);
        }
        if ["GCC_", "CLANG_", "CCC_"]
            .iter()
            .any(|p| name.starts_with(p))
            && !KEYED_ENV.contains(&name.as_ref())
        {
            return Err(UncacheableReason::CCompilerEnvironment);
        }
    }
    Ok(KEYED_ENV
        .iter()
        .map(|name| EnvEntry {
            name: (*name).to_string(),
            value: std::env::var(name).ok(),
        })
        .collect())
}

/// Restore a matched variant's object at `output` and replay its stderr. `None` when the entry is
/// gone, damaged or cannot be placed: the next variant, or a compile, follows.
fn serve(store: &BundleStoreFs, variant: &CVariant, output: &Path, name: &str) -> Option<i32> {
    let key = &variant.entry;
    let manifest = cache::ports::BundleStore::load_manifest(store, key)?;
    let stderr = cache::ports::BundleStore::load_diagnostics(store, key)?;
    let object = manifest.outputs.first()?;
    if !integrity_holds(store, key, &manifest, name) {
        return None;
    }
    let plan = RestorePlan {
        build_key: key.clone(),
        placements: vec![Placement {
            relative_name: object.relative_name.clone(),
            destination: output.to_path_buf(),
            mode: object.mode,
        }],
        not_before_ns: None,
        isolate: false,
    };
    // Declared before reading, so gc spares the entry while it is copied.
    let registry = FsRootRegistry::new(&BundleStoreFs::default_root());
    let root = roots::plan_root_registration(std::process::id(), &key.hex, now_unix_ns());
    RootRegistry::register(&registry, &root);
    let restored = cache::ports::BundleStore::restore(store, &plan).is_ok();
    RootRegistry::unregister(&registry, &root);
    if !restored {
        return None;
    }
    report("hit", name);
    replay(&stderr);
    Some(0)
}

/// After a miss: what the compile read, scanned; the compiler's search path; the variant plan with
/// its probes read now; the object proven free of the target path.
#[allow(clippy::too_many_arguments)]
fn record_variant(
    tool: &CCompilerTool,
    resolved: &Path,
    identity: &crate::domain::CCompilerIdentity,
    parsed: &crate::domain::ParsedCCompile,
    deps: Option<Vec<PathBuf>>,
    started_ns: i128,
    target: Option<&Path>,
    direct: &BuildKey,
    output: &Path,
) -> Result<CVariant, UncacheableReason> {
    let probe = FsFileProbe;
    let deps = deps.ok_or(UncacheableReason::CDepsUnavailable)?;
    let scanned = deps
        .iter()
        .map(|path| probe.scan(path))
        .collect::<Option<Vec<_>>>()
        .ok_or(UncacheableReason::CDepsUnavailable)?;
    let search = tool
        .search_path(resolved, identity, &parsed.search_args, &parsed.language)
        .ok_or(UncacheableReason::CDepsUnavailable)?;
    let plan = cache::plan_c_variant(&scanned, &search, started_ns, target)?;
    let probes: Vec<CProbe> = plan
        .probe_paths
        .iter()
        .map(|path| CProbe {
            path: tokenize(&path.to_string_lossy(), target),
            state: probe.state(path),
        })
        .collect();
    // R5: an object holding the target directory's path would hand it to another project.
    if let Some(target) = target {
        if cache::check_path_free(&[output.to_path_buf()], target, &FsByteSearch)
            != PathFreeVerdict::PathFree
        {
            return Err(UncacheableReason::CEmbedsTargetPath);
        }
    }
    let entry = CVariant::entry_key(direct, &plan.files, &probes);
    Ok(CVariant {
        files: plan.files,
        probes,
        entry,
    })
}

/// Store the object and its stderr as an entry, then add the variant to the direct key's manifest,
/// both under the direct key's lock. A failure stores nothing more and never fails the build.
fn store_variant(
    store: &BundleStoreFs,
    manifests: &FsCManifestStore,
    direct: &BuildKey,
    variant: CVariant,
    output: &Path,
    name: &str,
    stderr: Vec<String>,
) {
    let (Some(dir), Some(file_name)) = (output.parent(), output.file_name()) else {
        return;
    };
    let Ok(meta) = std::fs::metadata(output) else {
        return;
    };
    let locks = FileLockManager::new(&BundleStoreFs::default_root());
    let token = lock::acquire_key_lock(direct, 50, &locks);
    if !token.acquired {
        return;
    }
    let relative_name = file_name.to_string_lossy().to_string();
    let plan = StorePlan {
        build_key: variant.entry.clone(),
        crate_name: name.to_string(),
        files: vec![OutputFile {
            role: OutputRole::from_name(&relative_name),
            relative_name,
            size: meta.len(),
            mode: crate::infra::platform::mode_of(&meta),
            digest: String::new(),
        }],
        source_dir: dir.to_path_buf(),
        diagnostics: Some(stderr),
    };
    let stored = match cache::ports::BundleStore::store(store, &plan) {
        Ok(()) => true,
        Err(error) => {
            eprintln!("rust-cache-rustc: could not store entry: {error}");
            false
        }
    };
    if stored && !manifests.append(direct, variant) {
        eprintln!("rust-cache-rustc: could not record {name}'s variant");
    }
    crate::features::lock::LockManager::release(&locks, &token.key);
}

/// The compile's stderr as it was stored, one line each.
fn replay(lines: &[String]) {
    use std::io::Write;
    let mut out = std::io::stderr().lock();
    for line in lines {
        let _ = writeln!(out, "{line}");
    }
    let _ = out.flush();
}

/// R7: compile the hit again into a scratch object and compare it byte for byte with the restored
/// one. A compile that fails proves nothing and is not reported.
fn verify(
    compiler: &Path,
    run_args: &[String],
    output_arg: &str,
    output: &Path,
    name: &str,
    entry: &BuildKey,
) -> i32 {
    let scratch = std::env::temp_dir().join(format!(
        "rust-cache-verify-c-{}-{}.o",
        std::process::id(),
        now_unix_ns()
    ));
    let scratch_text = scratch.to_string_lossy().to_string();
    let mut args = Vec::with_capacity(run_args.len());
    let mut replace_next = false;
    for arg in run_args {
        if replace_next {
            args.push(scratch_text.clone());
            replace_next = false;
        } else if arg == "-o" {
            args.push(arg.clone());
            replace_next = true;
        } else if arg.strip_prefix("-o") == Some(output_arg) {
            args.push(format!("-o{scratch_text}"));
        } else {
            args.push(arg.clone());
        }
    }
    let compiled = std::process::Command::new(compiler)
        .args(&args)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success());
    let identical = std::fs::read(&scratch).ok() == std::fs::read(output).ok();
    let _ = std::fs::remove_file(&scratch);
    if compiled && !identical {
        eprintln!(
            "rust-cache-rustc: CACHE DIVERGENCE for {name} ({}): object differs",
            entry.short()
        );
        return 101;
    }
    0
}

use crate::domain::c_compile::{normalize_lexically, tokenize};
use crate::domain::{CReadFile, CSearchPath, CVariantPlan, ScannedFile, UncacheableReason};
use std::collections::{BTreeSet, HashSet};
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

// vhco:usecase cache.plan_c_variant(read: Vec<ScannedFile>, search: CSearchPath, started_ns: i128, target: Option<PathBuf>) -> Result<CVariantPlan,UncacheableReason>
// vhco:label Plan what a C compile's variant records
// vhco:about After a miss, from the files the compile read (its own -MD list, scanned) and the compiler's search path: refuse what direct mode cannot re-check (R12), else the files with their digests and the paths whose presence could change what the compile reads (R11). The probe states are read at the edge.
// vhco:example read=["src/a.c","/usr/include/stdio.h"] search="-I include" => "Ok(CVariantPlan)"
pub fn plan_c_variant(
    read: &[ScannedFile],
    search: &CSearchPath,
    started_ns: i128,
    target: Option<&Path>,
) -> Result<CVariantPlan, UncacheableReason> {
    // vhco:todo refuse-time-macro -- a file read names __DATE__, __TIME__ or __TIMESTAMP__: the object depends on the clock, so it is not stored (R12)
    if read.iter().any(|file| file.time_macro) {
        return Err(UncacheableReason::CTimeMacro);
    }
    // vhco:todo refuse-dynamic-probe -- a __has_include whose operand is not a literal cannot be re-checked: not stored (R11)
    if read.iter().any(|file| file.dynamic_probe) {
        return Err(UncacheableReason::CDynamicIncludeProbe);
    }
    // vhco:todo refuse-changed-input -- a file whose mtime is at or after the compile's start may have changed while it ran, so its digest may not be what the compile read: not stored (R12, ccache's rule)
    if read.iter().any(|file| file.mtime_ns >= started_ns) {
        return Err(UncacheableReason::CInputChanged);
    }

    // vhco:todo record-files -- every file read, its path tokenised, with its digest
    let files: Vec<CReadFile> = read
        .iter()
        .map(|file| CReadFile {
            path: tokenize(&file.path.to_string_lossy(), target),
            digest: file.digest.clone(),
        })
        .collect();

    let dirs: Vec<PathBuf> = search
        .ordered()
        .into_iter()
        .map(normalize_lexically)
        .collect();
    let read_paths: BTreeSet<PathBuf> = read
        .iter()
        .map(|file| normalize_lexically(&file.path))
        .collect();
    // vhco:step Quote includes look in the including file's directory first; which file included which is not known, so every directory of a file read counts.
    let includer_dirs: BTreeSet<PathBuf> = read_paths
        .iter()
        .filter_map(|path| path.parent().map(Path::to_path_buf))
        .collect();

    // A hash set of raw path strings, sorted once at the end by their bytes: comparing `Path`s
    // component by component on every insert into a sorted set cost about 10 ms per miss on
    // libgit2's compiles (TEST-2026-0025). The order only has to be deterministic.
    let mut probes: HashSet<OsString> = HashSet::new();
    for path in &read_paths {
        // vhco:todo probe-shadowing -- a header found in search directory k under relative path r would be shadowed by r appearing in any earlier search directory, or in an includer's directory: probe each of those (R11 (1))
        let Some((k, relative)) = dirs
            .iter()
            .enumerate()
            .find_map(|(k, dir)| path.strip_prefix(dir).ok().map(|r| (k, r)))
        else {
            continue;
        };
        for earlier in &dirs[..k] {
            probes.insert(earlier.join(relative).into_os_string());
        }
        for dir in &includer_dirs {
            probes.insert(dir.join(relative).into_os_string());
        }
    }
    // vhco:todo probe-has-include -- each literal name a __has_include asks about: probe it in every search directory and every includer's directory, since its answer chose what was read (R11 (2))
    for name in read.iter().flat_map(|file| file.probed_names.iter()) {
        for dir in dirs.iter().chain(includer_dirs.iter()) {
            probes.insert(normalize_lexically(&dir.join(name)).into_os_string());
        }
    }
    // vhco:step A probe of a file that was itself read adds nothing: its digest is already checked.
    let read_set: HashSet<&OsStr> = read_paths.iter().map(|path| path.as_os_str()).collect();
    let mut probe_paths: Vec<OsString> = probes
        .into_iter()
        .filter(|path| !read_set.contains(path.as_os_str()))
        .collect();
    probe_paths.sort_unstable_by(|a, b| a.as_encoded_bytes().cmp(b.as_encoded_bytes()));
    let probe_paths = probe_paths.into_iter().map(PathBuf::from).collect();
    Ok(CVariantPlan { files, probe_paths })
}

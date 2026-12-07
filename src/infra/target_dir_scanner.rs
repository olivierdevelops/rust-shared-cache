use crate::domain::{
    AgedEntry, ProfileSnapshot, TargetCandidate, TargetSnapshot, TrimFailure, TrimPlan, UnitRecord,
};
use crate::features::trim::TargetDirScanner;
use crate::infra::platform;
use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Directories inside a target dir that are never searched for profile directories.
const NOT_PROFILES: &[&str] = &[
    ".fingerprint",
    "deps",
    "build",
    "incremental",
    "examples",
    "tmp",
    "doc",
    ".git",
];
/// Files in a fingerprint directory that are not kind files.
const NOT_KINDS: &[&str] = &["invoked.timestamp", "output", "stderr", "root-output"];

// vhco:infra FsTargetDirScanner -- reads and trims a Cargo target directory under its build locks
// vhco:file walk the target directory (profile directories at depth ≤ 3, fingerprints, deps, build, examples, incremental, tmp; Cargo 1.100's build/<crate>/<hash>/ units) without following symlinks; flock each <profile>/.cargo-lock; delete the planned paths
// vhco:about A profile's build lock is taken with flock(LOCK_EX | LOCK_NB) before it is read and held until release, so Cargo cannot start in it meanwhile and a busy profile is never touched. Last use of a unit is the latest access or modification time of its fingerprint files, because a fresh build reads them (relatime refreshes daily). Bytes are allocated bytes of single-link files only (PROP-2026-0016 R2, R5, R9). Both Cargo layouts are read: `.fingerprint/<pkg>-<hash>` with `deps/` (up to Rust 1.99) and `build/<crate>/<hash>/` holding `fingerprint/` (from Rust 1.100), in one profile if both are present (PROP-2026-0019 C-03).
pub struct FsTargetDirScanner {
    cache_root: PathBuf,
    locks: Mutex<HashMap<String, Vec<File>>>,
}

impl FsTargetDirScanner {
    pub fn new(cache_root: &Path) -> Self {
        Self {
            cache_root: cache_root.to_path_buf(),
            locks: Mutex::new(HashMap::new()),
        }
    }

    /// Resolves a requested or recorded path: the directory itself when it is a Cargo
    /// target directory, else its `target/` when that is one (R5).
    pub fn candidate(&self, path: &str) -> TargetCandidate {
        let given = Path::new(path);
        let given = if given.is_absolute() {
            given.to_path_buf()
        } else {
            std::env::current_dir().unwrap_or_default().join(given)
        };
        for dir in [given.clone(), given.join("target")] {
            if let Some(resolved) = self.validate(&dir) {
                return TargetCandidate {
                    path: resolved,
                    valid: true,
                };
            }
        }
        TargetCandidate {
            path: path.to_string(),
            valid: false,
        }
    }

    fn validate(&self, dir: &Path) -> Option<String> {
        let metadata = fs::symlink_metadata(dir).ok()?;
        if !metadata.is_dir() {
            return None;
        }
        // invariant cargo-owned (PROP-2026-0018 R1, INC-2026-0008) -- the standard CACHEDIR.TAG
        // signature is not Cargo's: uv and virtualenv write it into every venv. Only Cargo's own
        // marks count: the .rustc_info.json it writes into every target directory it uses, or a
        // profile directory holding .fingerprint/ or (Cargo 1.100) build/<crate>/<hash>/fingerprint/.
        if !dir.join(".rustc_info.json").is_file() && profile_dirs(dir).is_empty() {
            return None;
        }
        let resolved = fs::canonicalize(dir).ok()?;
        let cache = fs::canonicalize(&self.cache_root).unwrap_or(self.cache_root.clone());
        if resolved.starts_with(&cache) {
            return None;
        }
        resolved.to_str().map(String::from)
    }

    /// Takes `<profile>/.cargo-lock` without waiting. `None` when Cargo holds it.
    /// A profile with no lock file has nobody to exclude: free, nothing held.
    fn try_lock(profile: &Path) -> Option<Option<File>> {
        let Ok(file) = File::open(profile.join(".cargo-lock")) else {
            return Some(None);
        };
        // std's lock is Cargo's own mechanism on every platform (flock on Unix, LockFileEx on
        // Windows), so Cargo and trim exclude each other (PROP-2026-0017 C-02).
        match file.try_lock() {
            Ok(()) => Some(Some(file)),
            Err(_) => None,
        }
    }
}

impl TargetDirScanner for FsTargetDirScanner {
    fn snapshot(&self, target_dir: &str) -> TargetSnapshot {
        let root = Path::new(target_dir);
        let mut held = Vec::new();
        let mut profiles = Vec::new();
        for dir in profile_dirs(root) {
            let dir_text = dir.to_string_lossy().into_owned();
            match Self::try_lock(&dir) {
                None => profiles.push(ProfileSnapshot {
                    dir: dir_text,
                    locked: true,
                    ..ProfileSnapshot::default()
                }),
                Some(lock) => {
                    held.extend(lock);
                    profiles.push(ProfileSnapshot {
                        units: units(&dir),
                        incremental: incremental(&dir),
                        dir: dir_text,
                        locked: false,
                    });
                }
            }
        }
        if let Ok(mut locks) = self.locks.lock() {
            locks.insert(target_dir.to_string(), held);
        }
        let tmp_locked = profiles.iter().any(|profile| profile.locked);
        let tmp = if tmp_locked {
            Vec::new()
        } else {
            sorted_entries(&root.join("tmp"))
                .into_iter()
                .map(|path| {
                    let (newest, bytes) = tree_stats(&path);
                    AgedEntry {
                        group: file_name(&path),
                        path: path.to_string_lossy().into_owned(),
                        newest,
                        bytes,
                    }
                })
                .collect()
        };
        TargetSnapshot {
            target_dir: target_dir.to_string(),
            profiles,
            tmp,
            tmp_locked,
        }
    }

    fn remove(&self, plan: &TrimPlan) -> Vec<TrimFailure> {
        let root = Path::new(&plan.target_dir);
        let mut failed = Vec::new();
        for action in &plan.actions {
            let path = Path::new(&action.path);
            // invariant inside-the-target (R5) -- never act on a path outside the validated target directory, whatever the plan says
            if !path.starts_with(root) || path == root {
                failed.push(TrimFailure {
                    path: action.path.clone(),
                    error: "outside the target directory".to_string(),
                });
                continue;
            }
            let result = match fs::symlink_metadata(path) {
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(error) => Err(error),
                // remove_dir_all does not follow symlinks; a symlink is removed as a file.
                Ok(metadata) if metadata.is_dir() => fs::remove_dir_all(path),
                Ok(_) => fs::remove_file(path),
            };
            if let Err(error) = result {
                failed.push(TrimFailure {
                    path: action.path.clone(),
                    error: error.to_string(),
                });
            }
        }
        failed
    }

    fn release(&self, target_dir: &str) {
        if let Ok(mut locks) = self.locks.lock() {
            // Dropping the files releases the flocks.
            locks.remove(target_dir);
        }
    }
}

/// Directories at depth ≤ 3 that hold `.fingerprint/` or a Cargo 1.100 unit
/// (`build/<crate>/<hash>/fingerprint/`), without following symlinks. A nested
/// directory that is a target directory of its own (it holds `.rustc_info.json` or a
/// `CACHEDIR.TAG`) is not entered: it is trimmed on its own, so its bytes count once
/// (PROP-2026-0018 R2, INC-2026-0008).
fn profile_dirs(root: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut stack = vec![(root.to_path_buf(), 0u32)];
    while let Some((dir, depth)) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        let mut is_profile = false;
        let mut children = Vec::new();
        for entry in entries.flatten() {
            if !entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false) {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            if name == ".fingerprint" || (name == "build" && has_new_layout_unit(&entry.path())) {
                is_profile = true;
            } else if !NOT_PROFILES.contains(&name.as_str()) && !is_own_target(&entry.path()) {
                children.push(entry.path());
            }
        }
        if is_profile {
            found.push(dir);
        } else if depth < 3 {
            stack.extend(children.into_iter().map(|child| (child, depth + 1)));
        }
    }
    found.sort();
    found
}

/// `build/<crate>/<hash>/fingerprint/` exists for some crate: a Cargo 1.100 profile.
fn has_new_layout_unit(build: &Path) -> bool {
    sorted_entries(build)
        .iter()
        .filter(|crate_dir| is_real_dir(crate_dir))
        .any(|crate_dir| !new_layout_unit_dirs(crate_dir).is_empty())
}

/// The `<hash>/` directories of one `build/<crate>/` that hold `fingerprint/`. Hash
/// directories without one are left alone.
fn new_layout_unit_dirs(crate_dir: &Path) -> Vec<PathBuf> {
    sorted_entries(crate_dir)
        .into_iter()
        .filter(|unit| is_hash(&file_name(unit)) && is_real_dir(unit))
        .filter(|unit| is_real_dir(&unit.join("fingerprint")))
        .collect()
}

/// A directory, not a symlink to one.
fn is_real_dir(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .map(|metadata| metadata.is_dir())
        .unwrap_or(false)
}

/// A directory below a target directory that Cargo (or another tool) marked as a cache root
/// of its own.
fn is_own_target(dir: &Path) -> bool {
    dir.join(".rustc_info.json").is_file() || dir.join("CACHEDIR.TAG").is_file()
}

/// Every unit of a profile, from its fingerprint directories.
fn units(profile: &Path) -> Vec<UnitRecord> {
    let mut by_hash: HashMap<String, Vec<PathBuf>> = HashMap::new();
    for sub in ["deps", "examples"] {
        for path in sorted_entries(&profile.join(sub)) {
            if let Some(hash) = output_hash(&file_name(&path)) {
                by_hash.entry(hash).or_default().push(path);
            }
        }
    }
    let mut units = Vec::new();
    for fingerprint in sorted_entries(&profile.join(".fingerprint")) {
        let is_dir = fs::symlink_metadata(&fingerprint)
            .map(|metadata| metadata.is_dir())
            .unwrap_or(false);
        let name = file_name(&fingerprint);
        let Some((package, hash)) = name.rsplit_once('-').filter(|(_, hash)| is_hash(hash)) else {
            continue;
        };
        if !is_dir {
            continue;
        }
        let (kinds, last_use) = read_fingerprint(&fingerprint);
        let mut paths = vec![fingerprint.clone()];
        let build = profile.join("build").join(&name);
        if fs::symlink_metadata(&build)
            .map(|metadata| metadata.is_dir())
            .unwrap_or(false)
        {
            paths.push(build);
        }
        paths.extend(by_hash.get(hash).cloned().unwrap_or_default());
        let bytes = paths.iter().map(|path| tree_stats(path).1).sum();
        units.push(UnitRecord {
            package: package.to_string(),
            kinds,
            hash: hash.to_string(),
            last_use,
            paths: paths
                .iter()
                .map(|path| path.to_string_lossy().into_owned())
                .collect(),
            bytes,
        });
    }
    units.extend(new_layout_units(profile));
    units
}

/// Cargo 1.100's units: one directory `build/<crate>/<hash>/` per unit, holding
/// `fingerprint/`, `out/` and, for a build-script run, `run/`. The fingerprint comes first
/// in `paths`, so a partial removal leaves Cargo rebuilding the unit (PROP-2026-0019 C-03).
fn new_layout_units(profile: &Path) -> Vec<UnitRecord> {
    let mut units = Vec::new();
    for crate_dir in sorted_entries(&profile.join("build")) {
        if !is_real_dir(&crate_dir) {
            continue;
        }
        for unit in new_layout_unit_dirs(&crate_dir) {
            let fingerprint = unit.join("fingerprint");
            let (kinds, last_use) = read_fingerprint(&fingerprint);
            units.push(UnitRecord {
                package: file_name(&crate_dir),
                kinds,
                hash: file_name(&unit),
                last_use,
                paths: vec![
                    fingerprint.to_string_lossy().into_owned(),
                    unit.to_string_lossy().into_owned(),
                ],
                bytes: tree_stats(&unit).1,
            });
        }
    }
    units
}

/// A fingerprint directory's kind files (sorted) and last use: the latest access or
/// modification time of the directory and its files.
fn read_fingerprint(fingerprint: &Path) -> (Vec<String>, i64) {
    let mut kinds = Vec::new();
    let mut last_use = fs::symlink_metadata(fingerprint)
        .map(|metadata| platform::file_facts(fingerprint, &metadata).modified_s)
        .unwrap_or(0);
    for file in sorted_entries(fingerprint) {
        let file_name = file_name(&file);
        if let Ok(metadata) = fs::symlink_metadata(&file) {
            let facts = platform::file_facts(&file, &metadata);
            last_use = last_use.max(facts.accessed_s).max(facts.modified_s);
        }
        let is_kind = !file_name.ends_with(".json")
            && !file_name.starts_with("dep-")
            // Cached compiler messages (`output-lib-x`); Cargo 1.100 writes one for every unit.
            && !file_name.starts_with("output-")
            && !NOT_KINDS.contains(&file_name.as_str());
        if is_kind {
            kinds.push(file_name);
        }
    }
    kinds.sort();
    (kinds, last_use)
}

/// Incremental directories, grouped by crate name; newest = latest session.
fn incremental(profile: &Path) -> Vec<AgedEntry> {
    let mut out = Vec::new();
    for dir in sorted_entries(&profile.join("incremental")) {
        let Ok(metadata) = fs::symlink_metadata(&dir) else {
            continue;
        };
        if !metadata.is_dir() {
            continue;
        }
        let name = file_name(&dir);
        let group = name
            .rsplit_once('-')
            .map(|(crate_name, _)| crate_name.to_string())
            .unwrap_or(name.clone());
        let newest = sorted_entries(&dir)
            .iter()
            .filter_map(|session| {
                fs::symlink_metadata(session)
                    .ok()
                    .map(|meta| platform::file_facts(session, &meta).modified_s)
            })
            .fold(platform::file_facts(&dir, &metadata).modified_s, i64::max);
        out.push(AgedEntry {
            group,
            path: dir.to_string_lossy().into_owned(),
            newest,
            bytes: tree_stats(&dir).1,
        });
    }
    out
}

/// The 16-hex hash in an output name: `-<hash>` followed by `.` or the end.
fn output_hash(name: &str) -> Option<String> {
    name.match_indices('-').find_map(|(index, _)| {
        let rest = &name[index + 1..];
        let hash = rest.get(..16)?;
        let after = rest.as_bytes().get(16);
        (is_hash(hash) && matches!(after, None | Some(b'.'))).then(|| hash.to_string())
    })
}

fn is_hash(text: &str) -> bool {
    text.len() == 16
        && text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// Newest modification time and single-link allocated bytes under a path, without
/// following symlinks.
fn tree_stats(path: &Path) -> (i64, u64) {
    let Ok(metadata) = fs::symlink_metadata(path) else {
        return (0, 0);
    };
    let facts = platform::file_facts(path, &metadata);
    let mut newest = facts.modified_s;
    let mut bytes = 0u64;
    if metadata.is_dir() {
        for child in sorted_entries(path) {
            let (time, size) = tree_stats(&child);
            newest = newest.max(time);
            bytes = bytes.saturating_add(size);
        }
    } else if facts.links == 1 {
        bytes = facts.allocated;
    }
    (newest, bytes)
}

fn sorted_entries(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut paths: BTreeMap<String, PathBuf> = BTreeMap::new();
    for entry in entries.flatten() {
        paths.insert(
            entry.file_name().to_string_lossy().into_owned(),
            entry.path(),
        );
    }
    paths.into_values().collect()
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

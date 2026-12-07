#![allow(dead_code)] // each test binary uses a subset

//! Cargo's build-directory layout, for tests that look inside a target directory.
//! Up to Rust 1.99 a profile holds `.fingerprint/<pkg>-<hash>/` and `deps/`; from Rust
//! 1.100 each unit is `build/<crate>/<hash>/` with `fingerprint/` and `out/`
//! (PROP-2026-0019 C-04). The helpers accept either, so the suite runs on every toolchain.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn children(dir: &Path) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = fs::read_dir(dir)
        .map(|entries| entries.flatten().map(|entry| entry.path()).collect())
        .unwrap_or_default();
    paths.sort();
    paths
}

fn is_hash(text: &str) -> bool {
    text.len() == 16
        && text
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

/// Directories rustc writes a profile's unit outputs into (`--out-dir`): `deps/`, and
/// every `build/<crate>/<hash>/out/` of the new layout.
pub fn output_dirs(profile: &Path) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if profile.join("deps").is_dir() {
        dirs.push(profile.join("deps"));
    }
    for crate_dir in children(&profile.join("build")) {
        for unit in children(&crate_dir) {
            let name = unit.file_name().unwrap().to_string_lossy().into_owned();
            if is_hash(&name) && unit.join("out").is_dir() && unit.join("fingerprint").is_dir() {
                dirs.push(unit.join("out"));
            }
        }
    }
    dirs
}

/// Every file directly in an output directory of the profile.
pub fn output_files(profile: &Path) -> Vec<PathBuf> {
    output_dirs(profile)
        .iter()
        .flat_map(|dir| children(dir))
        .filter(|path| path.is_file())
        .collect()
}

/// A unit's output files, by output file name (`libanyhow-<hash>.rlib`).
pub fn output_file(profile: &Path, name: &str) -> Option<PathBuf> {
    output_files(profile)
        .into_iter()
        .find(|path| path.file_name().is_some_and(|n| n == name))
}

/// The output directory holding a crate's library outputs (`lib<crate>-*.rlib`), for
/// tests that write next to them.
pub fn output_dir_of(profile: &Path, crate_name: &str) -> Option<PathBuf> {
    output_files(profile)
        .into_iter()
        .find(|path| {
            path.file_name().is_some_and(|n| {
                let n = n.to_string_lossy();
                n.starts_with(&format!("lib{crate_name}-")) && n.ends_with(".rlib")
            })
        })
        .and_then(|path| path.parent().map(Path::to_path_buf))
}

/// Fingerprint directories of a profile, relative to it: `.fingerprint/<pkg>-<hash>`
/// or `build/<crate>/<hash>/fingerprint`.
pub fn fingerprints(profile: &Path) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    for dir in children(&profile.join(".fingerprint")) {
        if dir.is_dir() {
            found.insert(format!(
                ".fingerprint/{}",
                dir.file_name().unwrap().to_string_lossy()
            ));
        }
    }
    for crate_dir in children(&profile.join("build")) {
        for unit in children(&crate_dir) {
            let name = unit.file_name().unwrap().to_string_lossy().into_owned();
            if is_hash(&name) && unit.join("fingerprint").is_dir() {
                found.insert(format!(
                    "build/{}/{name}/fingerprint",
                    crate_dir.file_name().unwrap().to_string_lossy()
                ));
            }
        }
    }
    found
}

/// The package of a `fingerprints` entry.
pub fn package_of(fingerprint: &str) -> String {
    match fingerprint.strip_prefix(".fingerprint/") {
        Some(name) => name.rsplit_once('-').unwrap().0.to_string(),
        None => fingerprint.split('/').nth(1).unwrap().to_string(),
    }
}

/// The unit hash of a `fingerprints` entry.
pub fn hash_of(fingerprint: &str) -> String {
    match fingerprint.strip_prefix(".fingerprint/") {
        Some(name) => name.rsplit_once('-').unwrap().1.to_string(),
        None => fingerprint.split('/').nth(2).unwrap().to_string(),
    }
}

/// Paths of the profile that still belong to the unit with this hash: files in `deps/`
/// named `-<hash>`, or the new layout's `build/*/<hash>/`.
pub fn unit_leftovers(profile: &Path, hash: &str) -> usize {
    let in_deps = children(&profile.join("deps"))
        .iter()
        .filter(|path| {
            path.file_name()
                .unwrap()
                .to_string_lossy()
                .contains(&format!("-{hash}"))
        })
        .count();
    let in_build = children(&profile.join("build"))
        .iter()
        .filter(|crate_dir| crate_dir.join(hash).exists())
        .count();
    in_deps + in_build
}

/// `cargo` for a fixture: plain text (CI sets CARGO_TERM_COLOR=always and the assertions
/// match words), and the fixture's own target dir whatever the outer environment says.
pub fn cargo_command() -> Command {
    let mut command = Command::new("cargo");
    command
        .env("CARGO_TERM_COLOR", "never")
        .env_remove("CARGO_TARGET_DIR")
        .env_remove("CARGO_BUILD_TARGET_DIR")
        .env_remove("CARGO_BUILD_BUILD_DIR");
    command
}

/// Set a file's or directory's times. Windows refuses this through a read-only `File::open`
/// ("Access is denied") and needs `FILE_WRITE_ATTRIBUTES`, plus `FILE_FLAG_BACKUP_SEMANTICS` for a
/// directory; the product does the same in `infra::platform::set_modified`.
pub fn set_times(path: &Path, times: fs::FileTimes) {
    #[cfg(windows)]
    let file = {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_WRITE_ATTRIBUTES: u32 = 0x0100;
        const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
        fs::OpenOptions::new()
            .access_mode(FILE_WRITE_ATTRIBUTES)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
            .open(path)
    };
    #[cfg(not(windows))]
    let file = fs::File::open(path);
    file.and_then(|f| f.set_times(times))
        .unwrap_or_else(|e| panic!("set times of {}: {e}", path.display()));
}

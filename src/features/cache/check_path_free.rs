use crate::domain::PathFreeVerdict;
use crate::features::cache::ports::ByteSearch;
use std::path::{Path, PathBuf};

// vhco:usecase cache.check_path_free(files: Vec<PathBuf>, needle: PathBuf) -> PathFreeVerdict needs ByteSearch
// vhco:label Prove stored files do not embed the target path
// vhco:about Keying OUT_DIR relative to the target directory is sound only if the artifact does not contain the absolute path: --remap-path-prefix rewrites debug info and source maps, but not a string an `env!` produced. Any file containing the path, or one that cannot be searched, refuses the store.
// vhco:example files=["/p/target/debug/deps/libs-1.rlib"] needle="/p/target" => "PathFree"
pub fn check_path_free(
    files: &[PathBuf],
    needle: &Path,
    search: &dyn ByteSearch,
) -> PathFreeVerdict {
    // vhco:todo refuse-unusable-needle -- an empty or non-UTF-8 needle proves nothing: Unverifiable for the first file, or PathFree when there are no files
    let needle = needle.to_str().filter(|text| !text.is_empty());
    let Some(needle) = needle else {
        return match files.first() {
            Some(first) => PathFreeVerdict::Unverifiable(first.clone()),
            None => PathFreeVerdict::PathFree,
        };
    };

    // vhco:todo search-each-file -- search every file in input order for the needle bytes; the first match is Embeds(file) and the first search error is Unverifiable(file); only when no file matches is the verdict PathFree (PROP-2026-0007 C-03)
    for file in files {
        // vhco:step search search.contains -- one streaming pass per file
        match search.contains(file, needle.as_bytes()) {
            Ok(false) => {}
            // vhco:error embeds-target-path -- a file contains the absolute target path => PathFreeVerdict::Embeds returns
            Ok(true) => return PathFreeVerdict::Embeds(file.clone()),
            // vhco:error unsearchable-file -- a file could not be read => PathFreeVerdict::Unverifiable returns
            Err(_) => return PathFreeVerdict::Unverifiable(file.clone()),
        }
    }
    PathFreeVerdict::PathFree
}

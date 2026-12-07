//! PROP-2026-0007: closure members and environment values relative to the
//! owned target directory, and the embedded-path guard (T-02..T-05).

use rust_shared_cache::domain::{AnchorError, SourceClosure};
use rust_shared_cache::features::closure::{anchor_closure, resolve_closure};
use std::path::{Path, PathBuf};

const TOKEN: &str = "/__rust_cache_target__";

fn closure(paths: &[&str]) -> SourceClosure {
    SourceClosure {
        fast_key: "fk".into(),
        paths: paths.iter().map(PathBuf::from).collect(),
        env: Some(Vec::new()),
        recorded_at: 7,
    }
}

fn paths(closure: &SourceClosure) -> Vec<String> {
    closure
        .paths
        .iter()
        .map(|path| path.to_string_lossy().to_string())
        .collect()
}

/// Paths compared by component: the use cases join with the platform separator, so on Windows
/// "/b/target\\debug/x" is the same path as "/b/target/debug/x".
fn as_paths<S: AsRef<str>>(items: impl IntoIterator<Item = S>) -> Vec<PathBuf> {
    items
        .into_iter()
        .map(|s| PathBuf::from(s.as_ref()))
        .collect()
}

// vhco:test closure.anchor_closure -- T-02 a/b: members under the target become token-relative, members outside (registry sources) are kept, order and other fields kept
#[test]
fn closure_members_under_target_are_anchored() {
    let recorded = closure(&[
        "/home/u/.cargo/registry/src/x/lib.rs",
        "/p/target/debug/build/x-1/out/gen.rs",
        "/p/target",
    ]);
    let anchored = anchor_closure(recorded.clone(), Some(Path::new("/p/target"))).unwrap();
    assert_eq!(
        as_paths(paths(&anchored)),
        as_paths([
            "/home/u/.cargo/registry/src/x/lib.rs",
            "/__rust_cache_target__/debug/build/x-1/out/gen.rs",
            TOKEN,
        ])
    );
    assert_eq!(anchored.fast_key, "fk");
    assert_eq!(anchored.env, recorded.env);
    assert_eq!(anchored.recorded_at, 7);
}

// vhco:test closure.anchor_closure -- T-02 c: the prefix is matched by whole components, so /p/target2 is not inside /p/target; without a target the closure is unchanged
#[test]
fn closure_prefix_is_matched_by_component() {
    let recorded = closure(&["/p/target2/debug/x.rs", "/p/targetx"]);
    let anchored = anchor_closure(recorded.clone(), Some(Path::new("/p/target"))).unwrap();
    assert_eq!(anchored, recorded);
    assert_eq!(anchor_closure(recorded.clone(), None).unwrap(), recorded);
}

// vhco:test closure.resolve_closure -- T-02 d: token members resolve to the CURRENT project's target, others are kept, order kept; a round trip through another project lands in that project
#[test]
fn closure_tokens_resolve_to_the_current_target() {
    let anchored = anchor_closure(
        closure(&[
            "/r/lib.rs",
            "/a/target/debug/build/x-1/out/gen.rs",
            "/a/target",
        ]),
        Some(Path::new("/a/target")),
    )
    .unwrap();
    let resolved = resolve_closure(anchored, Some(Path::new("/b/target"))).unwrap();
    assert_eq!(
        as_paths(paths(&resolved)),
        as_paths([
            "/r/lib.rs",
            "/b/target/debug/build/x-1/out/gen.rs",
            "/b/target"
        ])
    );
}

// vhco:test closure.resolve_closure -- T-02 e: a token member with no owned target cannot be resolved and the record is treated as stale; a record without tokens resolves unchanged
#[test]
fn closure_token_without_target_is_stale() {
    assert!(resolve_closure(closure(&["/r/lib.rs", "/__rust_cache_target__/x"]), None).is_none());
    let plain = closure(&["/r/lib.rs"]);
    assert_eq!(resolve_closure(plain.clone(), None).unwrap(), plain);
}

// vhco:test closure.anchor_closure -- T-02 f: a member that already starts with the token is ambiguous and refuses the record
#[test]
fn closure_ambiguous_member_is_refused() {
    let recorded = closure(&["/r/lib.rs", "/__rust_cache_target__/debug/x.rs"]);
    assert_eq!(
        anchor_closure(recorded, Some(Path::new("/p/target"))),
        Err(AnchorError::AmbiguousMember(PathBuf::from(
            "/__rust_cache_target__/debug/x.rs"
        )))
    );
}

use rust_shared_cache::domain::{EnvEntry, PathFreeVerdict};
use rust_shared_cache::features::cache::{check_path_free, ByteSearch};
use rust_shared_cache::features::closure::relocate_env;
use rust_shared_cache::infra::FsByteSearch;

fn entry(name: &str, value: Option<&str>) -> EnvEntry {
    EnvEntry {
        name: name.into(),
        value: value.map(str::to_string),
    }
}

// vhco:test closure.relocate_env -- T-03: the target itself and values under it are relocated; a sibling sharing a string prefix, an unset value and other values are not; order and length kept
#[test]
fn relocate_env_replaces_only_target_paths() {
    let env = [
        entry("OUT_DIR", Some("/p/target/debug/build/s-1/out")),
        entry("SIBLING", Some("/p/target2/x")),
        entry("UNSET", None),
        entry("TARGET", Some("/p/target")),
        entry("OTHER", Some("hello")),
    ];
    let relocated = relocate_env(&env, Some(Path::new("/p/target")));
    assert!(relocated.relocated);
    assert_eq!(
        relocated.entries,
        [
            entry(
                "OUT_DIR",
                Some("/__rust_cache_target__/debug/build/s-1/out")
            ),
            entry("SIBLING", Some("/p/target2/x")),
            entry("UNSET", None),
            entry("TARGET", Some(TOKEN)),
            entry("OTHER", Some("hello")),
        ]
    );
}

// vhco:test closure.relocate_env -- T-03: without an owned target, or when nothing names it, entries are unchanged and relocated is false
#[test]
fn relocate_env_is_identity_without_target_paths() {
    let env = [entry("OUT_DIR", Some("/p/target/x")), entry("U", None)];
    let none = relocate_env(&env, None);
    assert!(!none.relocated);
    assert_eq!(none.entries, env);
    let other = relocate_env(&env, Some(Path::new("/q/target")));
    assert!(!other.relocated);
    assert_eq!(other.entries, env);
}

/// A fake search: files named in `hits` contain the needle, `errors` fail.
struct FakeSearch {
    hits: Vec<PathBuf>,
    errors: Vec<PathBuf>,
}

impl ByteSearch for FakeSearch {
    fn contains(&self, file: &Path, _needle: &[u8]) -> Result<bool, String> {
        if self.errors.iter().any(|e| e == file) {
            return Err("unreadable".into());
        }
        Ok(self.hits.iter().any(|h| h == file))
    }
}

// vhco:test cache.check_path_free -- T-04: no match is PathFree; the first matching file is Embeds; a search error is Unverifiable; an empty list is PathFree; an empty needle is Unverifiable
#[test]
fn path_free_verdicts() {
    let files = [PathBuf::from("/o/a.rlib"), PathBuf::from("/o/b.rmeta")];
    let needle = Path::new("/p/target");
    let clean = FakeSearch {
        hits: vec![],
        errors: vec![],
    };
    assert_eq!(
        check_path_free(&files, needle, &clean),
        PathFreeVerdict::PathFree
    );
    let second = FakeSearch {
        hits: vec![files[1].clone()],
        errors: vec![],
    };
    assert_eq!(
        check_path_free(&files, needle, &second),
        PathFreeVerdict::Embeds(files[1].clone())
    );
    let broken = FakeSearch {
        hits: vec![],
        errors: vec![files[0].clone()],
    };
    assert_eq!(
        check_path_free(&files, needle, &broken),
        PathFreeVerdict::Unverifiable(files[0].clone())
    );
    assert_eq!(
        check_path_free(&[], needle, &clean),
        PathFreeVerdict::PathFree
    );
    assert_eq!(
        check_path_free(&files, Path::new(""), &clean),
        PathFreeVerdict::Unverifiable(files[0].clone())
    );
}

// vhco:test cache.check_path_free -- T-05: FsByteSearch finds the needle at the start, at the end and across a 1 MiB chunk boundary, not when absent; a missing file and an empty or over-long needle are errors
#[test]
fn byte_search_streams_across_chunks() {
    let dir = tempfile::tempdir().unwrap();
    let needle = b"/p/target";
    let write = |name: &str, bytes: Vec<u8>| {
        let path = dir.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    };
    let mut start = needle.to_vec();
    start.extend(vec![0u8; 3 << 20]);
    let mut end = vec![0u8; 3 << 20];
    end.extend_from_slice(needle);
    let mut across = vec![0u8; (1 << 20) - 4];
    across.extend_from_slice(needle);
    across.extend(vec![0u8; 100]);
    let absent = vec![7u8; 3 << 20];
    let search = FsByteSearch;
    assert_eq!(search.contains(&write("start", start), needle), Ok(true));
    assert_eq!(search.contains(&write("end", end), needle), Ok(true));
    assert_eq!(search.contains(&write("across", across), needle), Ok(true));
    let absent = write("absent", absent);
    assert_eq!(search.contains(&absent, needle), Ok(false));
    assert!(search
        .contains(&dir.path().join("missing"), needle)
        .is_err());
    assert!(search.contains(&absent, b"").is_err());
    assert!(search.contains(&absent, &[b'x'; 4097]).is_err());
}

use rust_shared_cache::features::closure::redact_closure;

// vhco:test closure.redact_closure -- T-02 (PROP-2026-0008): every value becomes null while names, order, paths, fast key and timestamp are kept; a record without an env section stays without one
#[test]
fn redact_keeps_names_and_drops_values() {
    let mut recorded = closure(&["/r/lib.rs", "/__rust_cache_target__/x"]);
    recorded.env = Some(vec![
        entry("API_TOKEN", Some("s3cret")),
        entry("UNSET", None),
        entry("EMPTY", Some("")),
    ]);
    let redacted = redact_closure(recorded.clone());
    assert_eq!(
        redacted.env,
        Some(vec![
            entry("API_TOKEN", None),
            entry("UNSET", None),
            entry("EMPTY", None),
        ])
    );
    assert_eq!(redacted.paths, recorded.paths);
    assert_eq!(redacted.fast_key, recorded.fast_key);
    assert_eq!(redacted.recorded_at, recorded.recorded_at);
    let without = SourceClosure {
        env: None,
        ..recorded
    };
    assert_eq!(redact_closure(without.clone()), without);
}

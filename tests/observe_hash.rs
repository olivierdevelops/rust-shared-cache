mod support;

use rust_shared_cache::domain::{ArtifactKind, ArtifactRef, FileIdentity};
use rust_shared_cache::features::observe::hash_artifacts;
use rust_shared_cache::features::observe::ContentHasher;
use rust_shared_cache::infra::Blake3Hasher;
use std::collections::HashMap;
use std::io::Write;
use std::path::PathBuf;
use support::FakeHasher;

fn reference(path: &str) -> ArtifactRef {
    ArtifactRef {
        package_name: "serde".into(),
        package_version: "1.0.228".into(),
        path: PathBuf::from(path),
        kind: ArtifactKind::Rlib,
        profile: "dev".into(),
    }
}

// vhco:test observe.hash_artifacts -- each artifact gains a hash, byte size, and physical identity
#[test]
fn hash_records_hash_size_and_identity() {
    let mut files = HashMap::new();
    files.insert(
        PathBuf::from("/t/a.rlib"),
        (
            "abc".to_string(),
            4096u64,
            FileIdentity {
                device: 1,
                inode: 2,
            },
        ),
    );
    let hasher = FakeHasher { files };

    let hashed = hash_artifacts(&[reference("/t/a.rlib")], &hasher);

    assert_eq!(hashed.len(), 1);
    assert_eq!(hashed[0].hash.hex, "abc");
    assert_eq!(hashed[0].size, 4096);
    assert_eq!(hashed[0].identity.inode, 2);
}

// vhco:test observe.hash_artifacts -- a file that vanishes between listing and hashing is dropped rather than failing the run
#[test]
fn hash_skips_unreadable_file() {
    let hasher = FakeHasher {
        files: HashMap::new(),
    };
    let hashed = hash_artifacts(&[reference("/t/gone.rlib")], &hasher);
    assert!(hashed.is_empty());
}

// vhco:test observe.hash_artifacts -- the real BLAKE3 adapter is deterministic and content-sensitive
#[test]
fn hash_is_deterministic_and_content_sensitive() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a.bin");
    let b = dir.path().join("b.bin");
    let c = dir.path().join("c.bin");
    std::fs::write(&a, b"hello world").unwrap();
    std::fs::write(&b, b"hello world").unwrap();
    std::fs::write(&c, b"hello worlD").unwrap();

    let hasher = Blake3Hasher;
    let ha = hasher.hash_file(&a).unwrap();
    let hb = hasher.hash_file(&b).unwrap();
    let hc = hasher.hash_file(&c).unwrap();

    assert_eq!(ha.hash, hb.hash, "identical bytes hash identically");
    assert_ne!(ha.hash, hc.hash, "one differing byte changes the hash");
    assert_eq!(ha.size, 11);
}

// vhco:test observe.hash_artifacts -- a file larger than the streaming chunk size hashes correctly without being held whole in memory
#[test]
fn hash_streams_large_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("big.bin");
    // 5 MiB — several times the 1 MiB streaming chunk.
    let chunk = vec![0xABu8; 1024 * 1024];
    let mut file = std::fs::File::create(&path).unwrap();
    for _ in 0..5 {
        file.write_all(&chunk).unwrap();
    }
    file.sync_all().unwrap();

    let hashed = Blake3Hasher.hash_file(&path).unwrap();

    assert_eq!(hashed.size, 5 * 1024 * 1024);
    let mut expected = blake3::Hasher::new();
    for _ in 0..5 {
        expected.update(&chunk);
    }
    assert_eq!(hashed.hash.hex, expected.finalize().to_hex().to_string());
}

// vhco:test observe.hash_artifacts -- a hard link reports the same (device, inode) as its target, which is what lets the analysis collapse them
#[test]
fn hash_reports_shared_identity_for_hardlink() {
    let dir = tempfile::tempdir().unwrap();
    let original = dir.path().join("orig.bin");
    let link = dir.path().join("link.bin");
    std::fs::write(&original, b"shared content").unwrap();
    std::fs::hard_link(&original, &link).unwrap();

    let hasher = Blake3Hasher;
    let a = hasher.hash_file(&original).unwrap();
    let b = hasher.hash_file(&link).unwrap();

    assert_eq!(
        a.identity, b.identity,
        "a hard link is the same physical file"
    );
}

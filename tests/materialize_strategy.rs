mod support;

use rust_shared_cache::domain::{FsCapabilities, Strategy};
use rust_shared_cache::features::materialize::{choose_strategy, materialize_file, FsLinker};
use rust_shared_cache::infra::FsMaterializer;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

fn caps(same_device: bool, hardlink: bool, reflink: bool) -> FsCapabilities {
    FsCapabilities {
        same_device,
        hardlink,
        reflink,
        clonefile: false,
    }
}

/// Records which operations were attempted, and fails the ones told to fail.
struct ScriptedLinker {
    allow_hardlink: bool,
    allow_reflink: bool,
    attempts: AtomicUsize,
}

impl ScriptedLinker {
    fn new(allow_hardlink: bool, allow_reflink: bool) -> Self {
        ScriptedLinker {
            allow_hardlink,
            allow_reflink,
            attempts: AtomicUsize::new(0),
        }
    }
}

impl FsLinker for ScriptedLinker {
    fn hardlink(&self, _s: &Path, _d: &Path) -> bool {
        self.attempts.fetch_add(1, Ordering::SeqCst);
        self.allow_hardlink
    }
    fn reflink(&self, _s: &Path, _d: &Path) -> bool {
        self.attempts.fetch_add(1, Ordering::SeqCst);
        self.allow_reflink
    }
    fn copy(&self, _s: &Path, _d: &Path) -> bool {
        self.attempts.fetch_add(1, Ordering::SeqCst);
        true
    }
}

// vhco:test materialize.choose_strategy -- a hard link is preferred when cache and target share a device, since it consumes no extra blocks
#[test]
fn auto_prefers_hardlink_on_one_device() {
    assert_eq!(
        choose_strategy(&caps(true, true, false), Strategy::Auto),
        Strategy::Hardlink
    );
}

// vhco:test materialize.choose_strategy -- a reflink is chosen when hard links are impossible but copy-on-write is available
#[test]
fn auto_prefers_reflink_when_hardlink_unavailable() {
    assert_eq!(
        choose_strategy(&caps(false, false, true), Strategy::Auto),
        Strategy::Reflink
    );
}

// vhco:test materialize.choose_strategy -- copy is the fallback so materialization can never fail for want of a filesystem feature
#[test]
fn auto_falls_back_to_copy() {
    assert_eq!(
        choose_strategy(&caps(false, false, false), Strategy::Auto),
        Strategy::Copy
    );
}

// vhco:test materialize.choose_strategy -- an explicit request is honoured when the filesystem can support it
#[test]
fn explicit_request_is_honoured() {
    assert_eq!(
        choose_strategy(&caps(true, true, true), Strategy::Reflink),
        Strategy::Reflink
    );
    assert_eq!(
        choose_strategy(&caps(true, true, true), Strategy::Copy),
        Strategy::Copy
    );
}

// vhco:test materialize.choose_strategy -- a request the filesystem cannot satisfy degrades rather than failing the build
#[test]
fn impossible_request_degrades() {
    assert_eq!(
        choose_strategy(&caps(true, true, false), Strategy::Reflink),
        Strategy::Hardlink,
        "reflink is unsupported here, so fall back rather than refuse"
    );
}

// vhco:test materialize.materialize_file -- the strategy that actually succeeded is reported, not the one requested
#[test]
fn reports_the_strategy_that_worked() {
    let linker = ScriptedLinker::new(true, false);
    let used = materialize_file(
        Strategy::Hardlink,
        Path::new("/src"),
        Path::new("/dst"),
        &linker,
    );
    assert_eq!(used, Some(Strategy::Hardlink));
}

// vhco:test materialize.materialize_file -- a runtime link failure degrades to copy; a cross-device link must never break a compile
#[test]
fn runtime_failure_degrades_to_copy() {
    let linker = ScriptedLinker::new(false, false);
    let used = materialize_file(
        Strategy::Hardlink,
        Path::new("/src"),
        Path::new("/dst"),
        &linker,
    );
    assert_eq!(used, Some(Strategy::Copy));
    assert!(
        linker.attempts.load(Ordering::SeqCst) >= 2,
        "chain was walked"
    );
}

// vhco:test materialize.materialize_file -- a real hard link shares the source's inode, which is what makes one physical copy serve many projects
#[test]
fn real_hardlink_shares_the_inode() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("object");
    let destination = dir.path().join("placed");
    std::fs::write(&source, b"artifact").unwrap();

    let used = materialize_file(Strategy::Hardlink, &source, &destination, &FsMaterializer);
    assert_eq!(used, Some(Strategy::Hardlink));
    assert_eq!(facts(&source).file_id, facts(&destination).file_id);
}

// vhco:test materialize.materialize_file -- every strategy produces identical bytes; they differ only in how blocks are shared
#[test]
fn all_strategies_produce_identical_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("object");
    std::fs::write(&source, b"the same bytes either way").unwrap();

    for strategy in [Strategy::Hardlink, Strategy::Copy] {
        let destination = dir.path().join(format!("out-{}", strategy.label()));
        materialize_file(strategy, &source, &destination, &FsMaterializer).unwrap();
        assert_eq!(
            std::fs::read(&destination).unwrap(),
            b"the same bytes either way"
        );
    }
}

// vhco:test materialize.materialize_file -- materializing over an existing file replaces it, since link and clone both refuse to overwrite
#[test]
fn existing_destination_is_replaced() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("object");
    let destination = dir.path().join("placed");
    std::fs::write(&source, b"new").unwrap();
    std::fs::write(&destination, b"stale").unwrap();

    materialize_file(Strategy::Hardlink, &source, &destination, &FsMaterializer).unwrap();
    assert_eq!(std::fs::read(&destination).unwrap(), b"new");
}

// vhco:test materialize.choose_strategy -- concurrent capability probes against the same cache and project must all report that hard links work. Cargo runs one wrapper process per crate in parallel, and probes that shared scratch file names made one process's probe delete another's, so a filesystem that supports links intermittently reported that it did not and the wrapper silently copied instead
#[test]
fn concurrent_probes_all_see_hardlinks() {
    use rust_shared_cache::features::materialize::FsProbe;
    use rust_shared_cache::infra::FsCapabilityProbe;

    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let target = dir.path().join("target/debug/deps");
    std::fs::create_dir_all(&cache).unwrap();
    std::fs::create_dir_all(&target).unwrap();

    let failures = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..16 {
            scope.spawn(|| {
                for _ in 0..200 {
                    if !FsCapabilityProbe.capabilities(&cache, &target).hardlink {
                        failures.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    }
                }
            });
        }
    });
    assert_eq!(
        failures.load(std::sync::atomic::Ordering::Relaxed),
        0,
        "some probes wrongly reported that hard links do not work"
    );
    // The probe must not leave scratch files behind.
    let leftovers = |p: &std::path::Path| std::fs::read_dir(p).unwrap().count();
    assert_eq!(leftovers(&cache), 0);
    assert_eq!(leftovers(&target), 0);
}

/// File facts through the platform layer, so link and identity checks run on every platform.
fn facts(path: impl AsRef<std::path::Path>) -> rust_shared_cache::infra::platform::FileFacts {
    let path = path.as_ref();
    rust_shared_cache::infra::platform::file_facts(path, &std::fs::metadata(path).unwrap())
}

use crate::features::closure::DepInfoWriter;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

// vhco:infra FsDepInfoWriter -- publishes dep-info text through a create-new scratch file renamed over the destination
// vhco:about Cargo may read a `.d` file at any moment a build runs. Writing it in place would let a crash or a concurrent reader see half a file; a fresh scratch file in the same directory renamed over the destination is replaced as one directory entry, so readers see the old text or the new text, never a mixture.
// vhco:file write `<out_dir>/.rust-cache-depinfo-<pid>-<counter>.tmp`, then rename it to `<out_dir>/<crate><extra>.d`
pub struct FsDepInfoWriter;

/// Scratch names already tried by this process. It only ever increases, so two
/// writes in one process never pick the same name, and the pid separates
/// processes.
static COUNTER: AtomicU64 = AtomicU64::new(0);

/// At most this many distinct scratch names are tried per write. A name is
/// only taken if something else created it, which a healthy target directory
/// never does; failing after a bounded number of collisions is cheaper than
/// looping on a directory someone is filling.
const MAX_ATTEMPTS: usize = 16;

impl DepInfoWriter for FsDepInfoWriter {
    fn write(&self, destination: &Path, text: &str) -> Result<(), String> {
        let parent = destination
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .ok_or_else(|| "dep-info destination has no parent directory".to_string())?;

        let (scratch, mut file) = create_scratch(parent)?;
        let written = file
            .write_all(text.as_bytes())
            .and_then(|()| file.flush())
            .map_err(|error| format!("write dep-info scratch: {error}"));
        drop(file);
        let published = written.and_then(|()| {
            std::fs::rename(&scratch, destination)
                .map_err(|error| format!("rename dep-info scratch: {error}"))
        });
        if published.is_err() {
            // Only the scratch file this call created is removed; a collision
            // file belongs to someone else and is never touched.
            let _ = std::fs::remove_file(&scratch);
        }
        published
    }
}

/// Create a new scratch file next to the destination, never reusing a name.
fn create_scratch(parent: &Path) -> Result<(PathBuf, std::fs::File), String> {
    let pid = std::process::id();
    for _ in 0..MAX_ATTEMPTS {
        let counter = next_counter()?;
        let scratch = parent.join(format!(".rust-cache-depinfo-{pid}-{counter}.tmp"));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&scratch)
        {
            Ok(file) => return Ok((scratch, file)),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(format!("create dep-info scratch: {error}")),
        }
    }
    Err(format!(
        "no free dep-info scratch name after {MAX_ATTEMPTS} attempts"
    ))
}

/// The next scratch counter. It never wraps: an exhausted counter is an error,
/// not a reuse of a name another write may still hold.
fn next_counter() -> Result<u64, String> {
    COUNTER
        .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_add(1))
        .map_err(|_| "dep-info scratch counter exhausted".to_string())
}

#[cfg(test)]
mod tests {
    //! These tests move the process-wide counter, so they share one lock.
    //! Run as `cargo test dep_info_writer -- --test-threads=1` for the
    //! proposal's serial form; the lock makes them safe either way.
    use super::{FsDepInfoWriter, COUNTER, MAX_ATTEMPTS};
    use crate::features::closure::DepInfoWriter;
    use std::sync::atomic::Ordering;
    use std::sync::Mutex;

    static SERIAL: Mutex<()> = Mutex::new(());

    // vhco:test closure.render_dep_info -- T-04: sixteen precreated collision names exhaust the bounded attempts; the write fails, and every collision file is left exactly as it was
    #[test]
    fn collisions_are_bounded_and_left_untouched() {
        let _guard = SERIAL.lock().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let pid = std::process::id();
        let start = COUNTER.load(Ordering::SeqCst);
        let collisions: Vec<_> = (0..MAX_ATTEMPTS as u64)
            .map(|n| {
                dir.path()
                    .join(format!(".rust-cache-depinfo-{pid}-{}.tmp", start + n))
            })
            .collect();
        for path in &collisions {
            std::fs::write(path, "someone else's").unwrap();
        }
        let destination = dir.path().join("demo.d");
        assert!(FsDepInfoWriter.write(&destination, "new").is_err());
        assert!(!destination.exists());
        for path in &collisions {
            assert_eq!(std::fs::read_to_string(path).unwrap(), "someone else's");
        }
    }

    // vhco:test closure.render_dep_info -- T-04: an exhausted counter is an error and never wraps to reuse a name
    #[test]
    fn counter_overflow_is_an_error() {
        let _guard = SERIAL.lock().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let saved = COUNTER.swap(u64::MAX, Ordering::SeqCst);
        let result = FsDepInfoWriter.write(&dir.path().join("demo.d"), "text");
        COUNTER.store(saved, Ordering::SeqCst);
        assert!(result.is_err());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }
}

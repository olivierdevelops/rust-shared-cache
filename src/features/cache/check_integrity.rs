use crate::domain::{IntegrityVerdict, OutputFile};

// vhco:usecase cache.check_integrity(expected: Vec<OutputFile>, actual: Vec<(String, Option<String>)>) -> IntegrityVerdict
// vhco:label Check a cache entry against its recorded digests
// vhco:about Decides whether every file of an entry still matches the digest recorded when it was stored. `actual` holds (file name, digest now) for the files that were hashed; None means the file was missing or unreadable.
pub fn check_integrity(
    expected: &[OutputFile],
    actual: &[(String, Option<String>)],
) -> IntegrityVerdict {
    // vhco:todo digests-must-match -- a file whose current digest differs from the one recorded at store time was changed after storing (a tool rewrote a hard-linked artifact in place, or the entry was damaged), so the entry must not be restored
    // vhco:todo missing-is-mismatch -- an expected file that is absent or unreadable fails the check exactly as a changed one does, because a restore missing a file would hand Cargo an incomplete output set
    for file in expected {
        let current = actual
            .iter()
            .find(|(name, _)| name == &file.relative_name)
            .and_then(|(_, digest)| digest.as_deref());
        if current != Some(file.digest.as_str()) || file.digest.is_empty() {
            return mismatch(&file.relative_name);
        }
    }

    // vhco:todo unexpected-is-mismatch -- a hashed file the manifest does not name means the two lists disagree about what the entry is, which is never safe to restore
    for (name, _) in actual {
        if !expected.iter().any(|file| &file.relative_name == name) {
            return mismatch(name);
        }
    }

    // vhco:todo report-first-failure -- name the first failing file in manifest order, so the message a user sees points at something concrete
    IntegrityVerdict {
        intact: true,
        first_mismatch: None,
    }
}

fn mismatch(name: &str) -> IntegrityVerdict {
    IntegrityVerdict {
        intact: false,
        first_mismatch: Some(name.to_string()),
    }
}

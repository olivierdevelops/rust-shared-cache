use crate::features::cache::ByteSearch;
use std::io::Read;
use std::path::Path;

/// Read size per chunk.
const CHUNK: usize = 1 << 20;
/// Longest needle accepted; target-directory paths are far shorter.
const MAX_NEEDLE: usize = 4096;

// vhco:infra FsByteSearch -- streams a file in 1 MiB chunks, carrying the last needle-length-minus-one bytes over so a match across a chunk boundary is found
// vhco:about Memory stays bounded however large the artifact (rlibs reach ~100 MB), and only files about to be stored after a relocated key are searched.
// vhco:file read each output file the wrapper is about to store; nothing is written
pub struct FsByteSearch;

impl ByteSearch for FsByteSearch {
    fn contains(&self, file: &Path, needle: &[u8]) -> Result<bool, String> {
        if needle.is_empty() || needle.len() > MAX_NEEDLE {
            return Err("needle length".to_string());
        }
        let mut reader = std::fs::File::open(file).map_err(|error| error.to_string())?;
        let keep = needle.len() - 1;
        let mut window: Vec<u8> = Vec::with_capacity(CHUNK + keep);
        let mut chunk = vec![0u8; CHUNK];
        loop {
            let read = reader.read(&mut chunk).map_err(|error| error.to_string())?;
            if read == 0 {
                return Ok(false);
            }
            window.extend_from_slice(&chunk[..read]);
            if window
                .windows(needle.len())
                .any(|candidate| candidate == needle)
            {
                return Ok(true);
            }
            let tail = window.len().saturating_sub(keep);
            window.drain(..tail);
        }
    }
}

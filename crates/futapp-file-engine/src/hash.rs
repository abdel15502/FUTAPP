//! Hashing utilities: streaming SHA-256 with early-exit size pre-checks.

use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

use sha2::{Digest, Sha256};

use futapp_core::error::AppResult;

const BUFFER_SIZE: usize = 1024 * 1024; // 1 MiB

/// Computes the full SHA-256 hex digest of a file (streaming, bounded memory).
pub fn sha256_file(path: &Path) -> AppResult<String> {
    let f = File::open(path)?;
    let mut reader = BufReader::with_capacity(BUFFER_SIZE, f);
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; BUFFER_SIZE];
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

/// A cheaper hash used to group duplicate candidates before full SHA-256.
/// Combines file size with a partial hash of the first and last MiB.
pub fn quick_hash(path: &Path) -> AppResult<String> {
    use std::io::{Seek, SeekFrom};
    let f = File::open(path)?;
    let mut reader = BufReader::with_capacity(BUFFER_SIZE, f);
    let size = reader.get_ref().metadata()?.len();
    let mut hasher = Sha256::new();
    hasher.update(size.to_le_bytes());

    let mut buf = vec![0u8; BUFFER_SIZE];
    let n = reader.read(&mut buf)?;
    hasher.update(&buf[..n]);

    if size > (BUFFER_SIZE as u64) * 2 {
        reader
            .get_ref()
            .seek(SeekFrom::End(-(BUFFER_SIZE as i64)))?;
        let n2 = reader.read(&mut buf)?;
        hasher.update(&buf[..n2]);
    } else {
        // Small file: hash the whole middle.
        reader.get_ref().seek(SeekFrom::Start(n as u64))?;
        loop {
            let n = reader.read(&mut buf)?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
        }
    }
    Ok(format!("{:x}", hasher.finalize()))
}

/// Groups file paths by (size, quick_hash) — candidates for exact duplicate check.
pub fn quick_hash_candidates(
    paths: &[std::path::PathBuf],
) -> Vec<(u64, String, Vec<std::path::PathBuf>)> {
    use std::collections::HashMap;
    let mut map: HashMap<(u64, String), Vec<std::path::PathBuf>> = HashMap::new();
    for p in paths {
        let Ok(md) = std::fs::metadata(p) else {
            continue;
        };
        if !md.is_file() {
            continue;
        }
        let size = md.len();
        if size == 0 {
            continue;
        }
        if let Ok(h) = quick_hash(p) {
            map.entry((size, h)).or_default().push(p.clone());
        }
    }
    map.into_iter()
        .filter(|(_, v)| v.len() > 1)
        .map(|((size, h), v)| (size, h, v))
        .collect()
}

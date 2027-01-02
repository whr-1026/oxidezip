//! Single-pass multi-algorithm file hash calculator (`CRC32`, `SHA-256`, `BLAKE3`).

use crate::error::Result;
use crate::options::{CancelToken, ProgressCallback, ProgressEvent};
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::Read;
use std::path::Path;

/// Computed cryptographic and checksum digests for a file.
#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct FileHashes {
    pub file_size: u64,
    pub crc32: String,
    pub sha256: String,
    pub blake3: String,
}

fn bytes_to_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = vec![0u8; bytes.len() * 2];
    for (i, &b) in bytes.iter().enumerate() {
        out[i * 2] = HEX[(b >> 4) as usize];
        out[i * 2 + 1] = HEX[(b & 0x0f) as usize];
    }
    // SAFETY: HEX contains only ASCII bytes.
    String::from_utf8(out).unwrap_or_default()
}

/// Stream `path` once in 64 KiB chunks to compute `CRC32`, `SHA-256`, and `BLAKE3`.
pub fn compute_file_hashes(
    path: &Path,
    progress: Option<ProgressCallback>,
    cancel: &CancelToken,
) -> Result<FileHashes> {
    let mut file = File::open(path)?;
    let total = file.metadata()?.len();
    let label = path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();

    let mut crc = crc32fast::Hasher::new();
    let mut sha = Sha256::new();
    let mut b3 = blake3::Hasher::new();

    let mut buf = vec![0u8; 256 * 1024];
    let mut done = 0u64;
    loop {
        cancel.check()?;
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        let chunk = &buf[..n];
        crc.update(chunk);
        sha.update(chunk);
        b3.update(chunk);
        done += n as u64;
        if let Some(ref cb) = progress {
            cb(ProgressEvent {
                current_file: label.clone(),
                entries_done: 0,
                entries_total: 1,
                bytes_processed: done,
                bytes_total: total,
            });
        }
    }

    let crc32 = format!("{:08x}", crc.finalize());
    let sha256 = bytes_to_hex(&sha.finalize());
    let blake3 = b3.finalize().to_hex().to_string();

    Ok(FileHashes {
        file_size: done,
        crc32,
        sha256,
        blake3,
    })
}

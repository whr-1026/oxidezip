//! Split volume creation and sequential reassembly (`.001`, `.002`, ...).

use crate::error::{OxideError, Result};
use crate::options::CancelToken;
use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};

/// Minimum allowed split volume size (64 KiB).
pub const MIN_VOLUME_SIZE: u64 = 64 * 1024;

/// Split `source` into sequential `.001`, `.002`, ... volume files.
pub fn split_file(source: &Path, volume_size: u64, remove_original: bool) -> Result<Vec<PathBuf>> {
    if volume_size < MIN_VOLUME_SIZE {
        return Err(OxideError::Archive(format!(
            "Split volume size must be at least {} bytes",
            MIN_VOLUME_SIZE
        )));
    }
    let meta = fs::metadata(source)?;
    if meta.len() <= volume_size {
        return Ok(vec![source.to_path_buf()]);
    }

    let base_str = source.to_string_lossy().into_owned();
    let mut reader = BufReader::with_capacity(64 * 1024, File::open(source)?);
    let mut buf = vec![0u8; 64 * 1024];
    let mut parts = Vec::new();
    let mut part_idx: u32 = 1;

    loop {
        let mut written_this_part = 0u64;
        let part_path = PathBuf::from(format!("{base_str}.{part_idx:03}"));
        let mut writer: Option<BufWriter<File>> = None;

        while written_this_part < volume_size {
            let max_read = (volume_size - written_this_part).min(buf.len() as u64) as usize;
            let n = reader.read(&mut buf[..max_read])?;
            if n == 0 {
                break;
            }
            if writer.is_none() {
                writer = Some(BufWriter::with_capacity(
                    64 * 1024,
                    File::create(&part_path)?,
                ));
            }
            if let Some(ref mut w) = writer {
                w.write_all(&buf[..n])?;
            }
            written_this_part += n as u64;
        }

        if let Some(mut w) = writer {
            w.flush()?;
            parts.push(part_path);
            part_idx += 1;
        } else {
            break;
        }
    }

    drop(reader);
    if remove_original && parts.len() > 1 {
        let _ = fs::remove_file(source);
    }
    Ok(parts)
}

/// Detect whether `path` is part of a numeric split volume set (e.g. `foo.zip.001`).
/// Returns the ordered list of consecutive existing volumes starting at `.001`.
pub fn detect_volume_set(path: &Path) -> Option<Vec<PathBuf>> {
    let ext = path.extension()?.to_str()?;
    if ext.len() != 3 || !ext.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let name = path.to_string_lossy();
    let base = name.strip_suffix(&format!(".{ext}"))?;
    let mut parts = Vec::new();
    for idx in 1..=999u32 {
        let candidate = PathBuf::from(format!("{base}.{idx:03}"));
        if candidate.is_file() {
            parts.push(candidate);
        } else {
            break;
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts)
    }
}

/// Strip the trailing `.001` numeric suffix to obtain the original archive filename.
pub fn volume_base_path(any_volume: &Path) -> Option<PathBuf> {
    let ext = any_volume.extension()?.to_str()?;
    if ext.len() != 3 || !ext.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let name = any_volume.to_string_lossy();
    name.strip_suffix(&format!(".{ext}")).map(PathBuf::from)
}

/// Join all consecutive volumes in the set containing `any_volume` into `output`.
pub fn join_volumes(any_volume: &Path, output: &Path, cancel: &CancelToken) -> Result<u64> {
    let Some(parts) = detect_volume_set(any_volume) else {
        return Err(OxideError::Archive(format!(
            "No split volume sequence found for {}",
            any_volume.display()
        )));
    };
    if let Some(parent) = output.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }

    let mut out = BufWriter::with_capacity(64 * 1024, File::create(output)?);
    let mut buf = vec![0u8; 64 * 1024];
    let mut total = 0u64;
    for part in parts {
        let mut r = BufReader::with_capacity(64 * 1024, File::open(&part)?);
        loop {
            cancel.check()?;
            let n = r.read(&mut buf)?;
            if n == 0 {
                break;
            }
            out.write_all(&buf[..n])?;
            total += n as u64;
        }
    }
    out.flush()?;
    Ok(total)
}

/// If `path` is a `.001`-style split volume, join it into a temp file with the original extension
/// so it can be inspected/extracted transparently.
pub fn resolve_volume_to_temp(path: &Path, cancel: &CancelToken) -> Result<Option<PathBuf>> {
    let Some(base) = volume_base_path(path) else {
        return Ok(None);
    };
    let file_name = base
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "joined.zip".to_string());
    let temp_dir = std::env::temp_dir().join(format!(
        "oxidezip_vol_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    fs::create_dir_all(&temp_dir)?;
    let joined = temp_dir.join(file_name);
    join_volumes(path, &joined, cancel)?;
    Ok(Some(joined))
}

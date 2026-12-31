//! # oxidezip-core
//!
//! Core compression, decompression, inspection, security hardening, and pure-Rust
//! parallel `.oxz` engine powering the OxideZip desktop client and CLI.

pub mod bench;
pub mod codec;
pub mod error;
pub mod format;
pub mod formats;
pub mod hash;
pub mod ops;
pub mod options;
pub mod security;
pub mod smart_extract;
pub mod volume;
pub mod walk;

pub use bench::{run_benchmark, BenchResult};
pub use error::{OxideError, Result};
pub use format::ArchiveFormat;
pub use hash::{compute_file_hashes, FileHashes};
pub use ops::{add_entries, convert_archive, delete_entries, extract_entries};
pub use options::{
    effective_threads, format_bytes, format_unix_timestamp, ArchiveEntry, ArchiveInfo, CancelToken,
    CompressOptions, ExtractOptions, OperationSummary, OverwritePolicy, ProgressCallback,
    ProgressEvent, TestResult, ZipMethod, DEFAULT_MAX_ENTRIES, DEFAULT_MAX_EXTRACT_SIZE,
};
pub use security::{default_extract_dir, fallback_user_dir, strip_verbatim_prefix};
use security::{
    normalize_entry_path, resolve_overwrite_path, resolve_safe_destination, sanitize_archive_path,
};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Instant;
pub use volume::{
    detect_volume_set, join_volumes, resolve_volume_to_temp, split_file, volume_base_path,
    MIN_VOLUME_SIZE,
};

/// Detect the archive format of an existing file using magic bytes and extension fallback.
pub fn detect_format(path: &Path) -> Result<ArchiveFormat> {
    ArchiveFormat::detect(path)
        .ok_or_else(|| OxideError::UnsupportedFormat(path.display().to_string()))
}

/// Compress one or more input files/directories into `output`.
pub fn compress(
    inputs: &[PathBuf],
    output: &Path,
    options: &CompressOptions,
    progress: Option<ProgressCallback>,
    cancel: &CancelToken,
) -> Result<OperationSummary> {
    if inputs.is_empty() {
        return Err(OxideError::Archive("No input files provided".to_string()));
    }
    let format = options
        .format
        .or_else(|| ArchiveFormat::from_path(output))
        .ok_or_else(|| OxideError::UnsupportedFormat(output.display().to_string()))?;

    let mut summary = match format {
        ArchiveFormat::Zip => formats::zip_fmt::compress(inputs, output, options, progress, cancel),
        ArchiveFormat::SevenZ => {
            formats::sevenz_fmt::compress(inputs, output, options, progress, cancel)
        }
        ArchiveFormat::Oxz => formats::oxz::compress(inputs, output, options, progress, cancel),
        ArchiveFormat::Tar
        | ArchiveFormat::TarGz
        | ArchiveFormat::TarZst
        | ArchiveFormat::TarXz
        | ArchiveFormat::TarBz2 => {
            formats::tar_fmt::compress(format, inputs, output, options, progress, cancel)
        }
        ArchiveFormat::Gz | ArchiveFormat::Zst | ArchiveFormat::Xz | ArchiveFormat::Bz2 => {
            formats::single_fmt::compress(format, inputs, output, options, progress, cancel)
        }
    }?;

    if let Some(vol_size) = options.volume_size {
        if vol_size > 0 && summary.bytes_out > vol_size {
            let parts = split_file(output, vol_size, true)?;
            if let Some(first) = parts.first() {
                summary.output_path = first.display().to_string();
            }
        }
    }

    Ok(summary)
}

/// List all entries inside an archive without extracting them to disk.
pub fn list(archive: &Path, password: Option<&str>) -> Result<Vec<ArchiveEntry>> {
    let format = detect_format(archive)?;
    match format {
        ArchiveFormat::Zip => formats::zip_fmt::list(archive),
        ArchiveFormat::SevenZ => formats::sevenz_fmt::list(archive, password),
        ArchiveFormat::Oxz => formats::oxz::list(archive),
        ArchiveFormat::Tar
        | ArchiveFormat::TarGz
        | ArchiveFormat::TarZst
        | ArchiveFormat::TarXz
        | ArchiveFormat::TarBz2 => formats::tar_fmt::list(format, archive),
        ArchiveFormat::Gz | ArchiveFormat::Zst | ArchiveFormat::Xz | ArchiveFormat::Bz2 => {
            formats::single_fmt::list(format, archive)
        }
    }
}

/// Compute high-level summary metadata for an archive.
pub fn archive_info(archive: &Path, password: Option<&str>) -> Result<ArchiveInfo> {
    let format = detect_format(archive)?;
    let file_size = fs::metadata(archive)?.len();
    let entries = list(archive, password)?;
    let dir_count = entries.iter().filter(|e| e.is_dir).count();
    let file_count = entries.len().saturating_sub(dir_count);
    let total_size: u64 = entries.iter().filter(|e| !e.is_dir).map(|e| e.size).sum();
    let total_compressed_size: u64 = entries
        .iter()
        .filter(|e| !e.is_dir)
        .map(|e| e.compressed_size)
        .sum();
    let encrypted = entries.iter().any(|e| e.encrypted);
    let overall_ratio_pct = if total_size == 0 {
        0.0
    } else {
        (1.0 - (file_size as f64 / total_size as f64)) * 100.0
    };

    Ok(ArchiveInfo {
        format,
        format_name: format.display_name().to_string(),
        file_size,
        entry_count: entries.len(),
        file_count,
        dir_count,
        total_size,
        total_compressed_size,
        encrypted,
        overall_ratio_pct,
    })
}

/// Safely extract all entries from an archive into `dest`.
/// When `dest` is empty, automatically extracts into [`default_extract_dir(archive)`].
pub fn extract(
    archive: &Path,
    dest: &Path,
    options: &ExtractOptions,
    progress: Option<ProgressCallback>,
    cancel: &CancelToken,
) -> Result<OperationSummary> {
    let format = detect_format(archive)?;
    let fallback_dest;
    let effective_dest = if dest.as_os_str().is_empty() {
        fallback_dest = default_extract_dir(archive);
        fallback_dest.as_path()
    } else {
        dest
    };
    match format {
        ArchiveFormat::Zip => {
            formats::zip_fmt::extract(archive, effective_dest, options, progress, cancel)
        }
        ArchiveFormat::SevenZ => {
            formats::sevenz_fmt::extract(archive, effective_dest, options, progress, cancel)
        }
        ArchiveFormat::Oxz => {
            formats::oxz::extract(archive, effective_dest, options, progress, cancel)
        }
        ArchiveFormat::Tar
        | ArchiveFormat::TarGz
        | ArchiveFormat::TarZst
        | ArchiveFormat::TarXz
        | ArchiveFormat::TarBz2 => {
            formats::tar_fmt::extract(format, archive, effective_dest, options, progress, cancel)
        }
        ArchiveFormat::Gz | ArchiveFormat::Zst | ArchiveFormat::Xz | ArchiveFormat::Bz2 => {
            formats::single_fmt::extract(format, archive, effective_dest, options, progress, cancel)
        }
    }
}

/// Extract a single file entry from an archive directly into `dest_dir`.
pub fn extract_single_entry(
    archive: &Path,
    entry_path: &str,
    dest_dir: &Path,
    options: &ExtractOptions,
) -> Result<OperationSummary> {
    let start = Instant::now();
    let format = detect_format(archive)?;
    let max_bytes = options.max_total_size.min(512 * 1024 * 1024) as usize;
    let bytes = read_entry_bytes(archive, entry_path, options.password.as_deref(), max_bytes)?;

    let norm = normalize_entry_path(entry_path);
    let safe_rel = sanitize_archive_path(&norm)?;
    let file_name = safe_rel
        .file_name()
        .ok_or_else(|| OxideError::EntryNotFound(entry_path.to_string()))?;
    fs::create_dir_all(dest_dir)?;
    let target = resolve_safe_destination(dest_dir, Path::new(file_name))?;
    let Some(final_path) = resolve_overwrite_path(&target, options.overwrite)? else {
        return Ok(OperationSummary {
            format,
            entries_processed: 0,
            bytes_in: bytes.len() as u64,
            bytes_out: 0,
            elapsed_ms: start.elapsed().as_millis(),
            output_path: target.display().to_string(),
        });
    };

    let mut out = File::create(&final_path)?;
    out.write_all(&bytes)?;
    out.flush()?;

    Ok(OperationSummary {
        format,
        entries_processed: 1,
        bytes_in: bytes.len() as u64,
        bytes_out: bytes.len() as u64,
        elapsed_ms: start.elapsed().as_millis(),
        output_path: final_path.display().to_string(),
    })
}

/// Verify integrity of every entry inside an archive without writing extracted files to disk.
pub fn test_archive(
    archive: &Path,
    password: Option<&str>,
    progress: Option<ProgressCallback>,
    cancel: &CancelToken,
) -> Result<TestResult> {
    let format = detect_format(archive)?;
    match format {
        ArchiveFormat::Zip => formats::zip_fmt::test_archive(archive, password, progress, cancel),
        ArchiveFormat::SevenZ => {
            formats::sevenz_fmt::test_archive(archive, password, progress, cancel)
        }
        ArchiveFormat::Oxz => formats::oxz::test_archive(archive, progress, cancel),
        ArchiveFormat::Tar
        | ArchiveFormat::TarGz
        | ArchiveFormat::TarZst
        | ArchiveFormat::TarXz
        | ArchiveFormat::TarBz2 => formats::tar_fmt::test_archive(format, archive, cancel),
        ArchiveFormat::Gz | ArchiveFormat::Zst | ArchiveFormat::Xz | ArchiveFormat::Bz2 => {
            formats::single_fmt::test_archive(format, archive, cancel)
        }
    }
}

/// Read up to `max_bytes` of a single entry directly into memory for instant preview / `cat`.
pub fn read_entry_bytes(
    archive: &Path,
    entry_path: &str,
    password: Option<&str>,
    max_bytes: usize,
) -> Result<Vec<u8>> {
    let format = detect_format(archive)?;
    match format {
        ArchiveFormat::Zip => {
            formats::zip_fmt::read_entry_bytes(archive, entry_path, password, max_bytes)
        }
        ArchiveFormat::SevenZ => {
            formats::sevenz_fmt::read_entry_bytes(archive, entry_path, password, max_bytes)
        }
        ArchiveFormat::Oxz => formats::oxz::read_entry_bytes(archive, entry_path, max_bytes),
        ArchiveFormat::Tar
        | ArchiveFormat::TarGz
        | ArchiveFormat::TarZst
        | ArchiveFormat::TarXz
        | ArchiveFormat::TarBz2 => {
            formats::tar_fmt::read_entry_bytes(format, archive, entry_path, max_bytes)
        }
        ArchiveFormat::Gz | ArchiveFormat::Zst | ArchiveFormat::Xz | ArchiveFormat::Bz2 => {
            formats::single_fmt::read_entry_bytes(format, archive, entry_path, max_bytes)
        }
    }
}

//! ZIP archive handling with AES-256 encryption, smart UTF-8/GBK filename decoding,
//! and strict Zip Slip / Zip Bomb protection.

use crate::error::{OxideError, Result};
use crate::format::ArchiveFormat;
use crate::options::{
    clamp_level, map_zstd_level, ArchiveEntry, CancelToken, CompressOptions, ExtractOptions,
    OperationSummary, ProgressCallback, ProgressEvent, TestResult, ZipMethod,
};
use crate::security::{
    copy_limited, normalize_entry_path, resolve_overwrite_path, resolve_safe_destination,
    sanitize_archive_path, strip_leading_components, BudgetTracker,
};
use crate::smart_extract::determine_extract_root;
use crate::walk::collect_inputs;
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;
use zip::result::ZipError;
use zip::write::SimpleFileOptions;
use zip::{AesMode, CompressionMethod, DateTime, ZipArchive, ZipWriter};

/// Decode ZIP entry name bytes: prefer strict UTF-8, otherwise fall back to GBK/CP936
/// so legacy Windows Chinese ZIP archives display cleanly without mojibake.
/// Uses the OS built-in `MultiByteToWideChar(936)` on Windows to avoid embedding large lookup tables.
pub fn decode_zip_filename(raw: &[u8]) -> String {
    if let Ok(s) = std::str::from_utf8(raw) {
        return s.to_string();
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::Globalization::MultiByteToWideChar;
        const CP_GBK: u32 = 936;
        if let Ok(len_i32) = i32::try_from(raw.len()) {
            // SAFETY: query required UTF-16 buffer length without writing.
            let needed = unsafe {
                MultiByteToWideChar(CP_GBK, 0, raw.as_ptr(), len_i32, std::ptr::null_mut(), 0)
            };
            if needed > 0 {
                let mut wide = vec![0u16; needed as usize];
                // SAFETY: `wide` has exact capacity `needed` returned by Windows.
                let written = unsafe {
                    MultiByteToWideChar(CP_GBK, 0, raw.as_ptr(), len_i32, wide.as_mut_ptr(), needed)
                };
                if written > 0 {
                    return String::from_utf16_lossy(&wide[..written as usize]);
                }
            }
        }
        String::from_utf8_lossy(raw).into_owned()
    }
    #[cfg(not(windows))]
    {
        let (decoded, _, _) = encoding_rs::GBK.decode(raw);
        decoded.into_owned()
    }
}

fn map_zip_error(err: ZipError) -> OxideError {
    match err {
        ZipError::InvalidPassword => OxideError::InvalidPassword,
        ZipError::UnsupportedArchive(msg) if msg.to_ascii_lowercase().contains("password") => {
            OxideError::PasswordRequired
        }
        ZipError::Io(e) => OxideError::Io(e),
        ZipError::FileNotFound => OxideError::EntryNotFound("entry not found".to_string()),
        other => OxideError::Archive(other.to_string()),
    }
}

/// Howard Hinnant's civil calendar conversion (days since 1970-01-01 -> Y-M-D).
fn days_to_ymd(z: i64) -> (i32, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = y + if m <= 2 { 1 } else { 0 };
    (y as i32, m as u32, d as u32)
}

/// Howard Hinnant's civil calendar conversion (Y-M-D -> days since 1970-01-01).
fn ymd_to_days(y: i32, m: u32, d: u32) -> i64 {
    let y = y as i64 - if m <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let m = m as u64;
    let d = d as u64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe as i64 - 719_468
}

fn zip_datetime_to_unix(dt: Option<DateTime>) -> Option<i64> {
    let dt = dt?;
    let days = ymd_to_days(dt.year() as i32, dt.month() as u32, dt.day() as u32);
    let secs = (dt.hour() as i64) * 3600 + (dt.minute() as i64) * 60 + (dt.second() as i64);
    Some(days * 86_400 + secs)
}

fn unix_to_zip_datetime(unix: Option<i64>) -> Option<DateTime> {
    let ts = unix?;
    let days = ts.div_euclid(86_400);
    let sod = ts.rem_euclid(86_400);
    let (year, month, day) = days_to_ymd(days);
    let hour = (sod / 3600) as u8;
    let minute = ((sod % 3600) / 60) as u8;
    let second = (sod % 60) as u8;
    DateTime::from_date_and_time(
        year.clamp(1980, 2107) as u16,
        month as u8,
        day as u8,
        hour,
        minute,
        second,
    )
    .ok()
}

fn build_file_options<'a>(
    options: &'a CompressOptions,
    modified: Option<i64>,
    size: u64,
) -> zip::write::FileOptions<'a, 'a, ()> {
    let lvl = clamp_level(options.level);
    let (method, level_opt): (CompressionMethod, Option<i64>) = if lvl == 0 {
        (CompressionMethod::Stored, None)
    } else {
        match options.zip_method {
            ZipMethod::Stored => (CompressionMethod::Stored, None),
            ZipMethod::Deflated => (CompressionMethod::Deflated, Some(lvl as i64)),
            ZipMethod::Bzip2 => (CompressionMethod::Bzip2, Some(lvl.max(1) as i64)),
            ZipMethod::Zstd => (CompressionMethod::Zstd, Some(map_zstd_level(lvl) as i64)),
        }
    };

    let mut fopts = SimpleFileOptions::default()
        .compression_method(method)
        .compression_level(level_opt)
        .large_file(size > 3_500_000_000);

    if let Some(dt) = unix_to_zip_datetime(modified) {
        fopts = fopts.last_modified_time(dt);
    }
    if let Some(ref pw) = options.password {
        if !pw.is_empty() {
            fopts = fopts.with_aes_encryption(AesMode::Aes256, pw.as_str());
        }
    }
    fopts
}

pub fn compress(
    inputs: &[PathBuf],
    output: &Path,
    options: &CompressOptions,
    progress: Option<ProgressCallback>,
    cancel: &CancelToken,
) -> Result<OperationSummary> {
    let start = Instant::now();
    let entries = collect_inputs(
        inputs,
        &options.exclude_patterns,
        options.preserve_root_dir,
        options.follow_symlinks,
    )?;
    let bytes_total: u64 = entries.iter().map(|e| e.size).sum();

    if let Some(parent) = output.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }

    let file = File::create(output)?;
    let mut writer = ZipWriter::new(BufWriter::with_capacity(64 * 1024, file));
    let mut buf = vec![0u8; 64 * 1024];
    let mut done_bytes = 0u64;

    for (idx, entry) in entries.iter().enumerate() {
        cancel.check()?;
        let safe_rel = sanitize_archive_path(&entry.archive_path)?;
        if safe_rel.as_os_str().is_empty() {
            continue;
        }
        let zip_name = safe_rel
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/");

        let fopts = build_file_options(options, entry.modified, entry.size);
        if entry.is_dir {
            writer
                .add_directory(format!("{zip_name}/"), fopts)
                .map_err(map_zip_error)?;
        } else {
            writer.start_file(&zip_name, fopts).map_err(map_zip_error)?;
            let mut src = BufReader::with_capacity(64 * 1024, File::open(&entry.disk_path)?);
            loop {
                cancel.check()?;
                let n = src.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                writer.write_all(&buf[..n])?;
                done_bytes += n as u64;
            }
        }

        if let Some(ref cb) = progress {
            cb(ProgressEvent {
                current_file: zip_name,
                entries_done: idx + 1,
                entries_total: entries.len(),
                bytes_processed: done_bytes,
                bytes_total,
            });
        }
    }

    writer.finish().map_err(map_zip_error)?;

    Ok(OperationSummary {
        format: ArchiveFormat::Zip,
        entries_processed: entries.len(),
        bytes_in: bytes_total,
        bytes_out: fs::metadata(output)?.len(),
        elapsed_ms: start.elapsed().as_millis(),
        output_path: output.display().to_string(),
    })
}

pub fn list(path: &Path) -> Result<Vec<ArchiveEntry>> {
    let file = BufReader::new(File::open(path)?);
    let archive = ZipArchive::new(file).map_err(map_zip_error)?;
    let mut entries = Vec::with_capacity(archive.len());

    for i in 0..archive.len() {
        let zentry = archive.by_index_data(i).map_err(map_zip_error)?;
        let decoded_name = decode_zip_filename(zentry.name_raw());
        let is_dir = zentry.is_dir() || decoded_name.ends_with('/') || decoded_name.ends_with('\\');
        entries.push(ArchiveEntry {
            path: normalize_entry_path(&decoded_name),
            is_dir,
            size: if is_dir { 0 } else { zentry.size() },
            compressed_size: if is_dir { 0 } else { zentry.compressed_size() },
            modified: zip_datetime_to_unix(zentry.last_modified()),
            encrypted: zentry.encrypted(),
            method: format!("{:?}", zentry.compression()),
        });
    }
    Ok(entries)
}

fn open_zip_entry<'a, R: Read + io::Seek>(
    archive: &'a mut ZipArchive<R>,
    index: usize,
    password: Option<&str>,
) -> Result<zip::read::ZipFile<'a, R>> {
    let is_enc = archive
        .by_index_data(index)
        .map_err(map_zip_error)?
        .encrypted();
    if is_enc {
        let Some(pw) = password.filter(|p| !p.is_empty()) else {
            return Err(OxideError::PasswordRequired);
        };
        archive
            .by_index_decrypt(index, pw.as_bytes())
            .map_err(map_zip_error)
    } else {
        archive.by_index(index).map_err(map_zip_error)
    }
}

pub fn extract(
    archive_path: &Path,
    dest: &Path,
    options: &ExtractOptions,
    progress: Option<ProgressCallback>,
    cancel: &CancelToken,
) -> Result<OperationSummary> {
    let start = Instant::now();
    let file = BufReader::new(File::open(archive_path)?);
    let mut archive = ZipArchive::new(file).map_err(map_zip_error)?;
    let total = archive.len();
    if total > options.max_entries {
        return Err(OxideError::TooManyEntries {
            limit: options.max_entries,
        });
    }

    let mut entry_paths = Vec::with_capacity(total);
    let mut bytes_total = 0u64;
    for i in 0..total {
        let meta = archive.by_index_data(i).map_err(map_zip_error)?;
        entry_paths.push(decode_zip_filename(meta.name_raw()));
        if !meta.is_dir() {
            bytes_total = bytes_total.saturating_add(meta.size());
        }
    }

    let root = determine_extract_root(dest, archive_path, &entry_paths, options.smart_extract);
    fs::create_dir_all(&root)?;

    let budget = BudgetTracker::new(options.max_total_size);
    let pw = options.password.as_deref();
    let mut bytes_out = 0u64;

    for (i, decoded) in entry_paths.iter().enumerate() {
        cancel.check()?;
        let rel = sanitize_archive_path(decoded)?;
        let Some(rel) = strip_leading_components(&rel, options.strip_components) else {
            continue;
        };
        if rel.as_os_str().is_empty() {
            continue;
        }
        let target = resolve_safe_destination(&root, &rel)?;

        let mut zf = open_zip_entry(&mut archive, i, pw)?;
        let is_dir = zf.is_dir() || decoded.ends_with('/') || decoded.ends_with('\\');
        if is_dir {
            fs::create_dir_all(&target)?;
        } else {
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            let Some(final_path) = resolve_overwrite_path(&target, options.overwrite)? else {
                continue;
            };
            let mut out = File::create(&final_path)?;
            let n = copy_limited(&mut zf, &mut out, &budget, cancel)?;
            out.flush()?;
            bytes_out += n;
        }

        if let Some(ref cb) = progress {
            cb(ProgressEvent {
                current_file: decoded.clone(),
                entries_done: i + 1,
                entries_total: total,
                bytes_processed: bytes_out,
                bytes_total,
            });
        }
    }

    Ok(OperationSummary {
        format: ArchiveFormat::Zip,
        entries_processed: total,
        bytes_in: fs::metadata(archive_path)?.len(),
        bytes_out,
        elapsed_ms: start.elapsed().as_millis(),
        output_path: root.display().to_string(),
    })
}

pub fn test_archive(
    archive_path: &Path,
    password: Option<&str>,
    progress: Option<ProgressCallback>,
    cancel: &CancelToken,
) -> Result<TestResult> {
    let file = BufReader::new(File::open(archive_path)?);
    let mut archive = ZipArchive::new(file).map_err(map_zip_error)?;
    let total = archive.len();
    let budget = BudgetTracker::new(u64::MAX);
    let mut verified = 0u64;
    let mut sink = io::sink();

    for i in 0..total {
        cancel.check()?;
        let name = {
            let meta = archive.by_index_data(i).map_err(map_zip_error)?;
            decode_zip_filename(meta.name_raw())
        };
        let mut zf = open_zip_entry(&mut archive, i, password)?;
        if !zf.is_dir() {
            verified += copy_limited(&mut zf, &mut sink, &budget, cancel)?;
        }
        if let Some(ref cb) = progress {
            cb(ProgressEvent {
                current_file: name,
                entries_done: i + 1,
                entries_total: total,
                bytes_processed: verified,
                bytes_total: 0,
            });
        }
    }

    Ok(TestResult {
        format: ArchiveFormat::Zip,
        entries_tested: total,
        bytes_verified: verified,
        ok: true,
    })
}

pub fn read_entry_bytes(
    archive_path: &Path,
    entry_path: &str,
    password: Option<&str>,
    max_bytes: usize,
) -> Result<Vec<u8>> {
    let norm = normalize_entry_path(entry_path);
    let file = BufReader::new(File::open(archive_path)?);
    let mut archive = ZipArchive::new(file).map_err(map_zip_error)?;

    let mut found = None;
    for i in 0..archive.len() {
        let meta = archive.by_index_data(i).map_err(map_zip_error)?;
        let decoded = decode_zip_filename(meta.name_raw());
        if !meta.is_dir() && normalize_entry_path(&decoded) == norm {
            found = Some(i);
            break;
        }
    }
    let Some(idx) = found else {
        return Err(OxideError::EntryNotFound(entry_path.to_string()));
    };
    let zf = open_zip_entry(&mut archive, idx, password)?;
    let mut buf = Vec::new();
    zf.take(max_bytes as u64).read_to_end(&mut buf)?;
    Ok(buf)
}

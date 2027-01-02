//! ZIP archive handling with multi-core parallel compression & extraction,
//! High-Speed Archiving (auto-store incompressible media), AES-256 encryption,
//! smart UTF-8/GBK filename decoding, and strict Zip Slip / Zip Bomb protection.

use crate::error::{OxideError, Result};
use crate::format::ArchiveFormat;
use crate::options::{
    clamp_level, effective_threads, is_incompressible_extension, map_zstd_level, run_in_pool,
    ArchiveEntry, CancelToken, CompressOptions, ExtractOptions, OperationSummary, ProgressCallback,
    ProgressEvent, TestResult, ZipMethod,
};
use crate::security::{
    copy_limited_with_buf, normalize_entry_path, sanitize_archive_path, strip_leading_components,
    BudgetTracker, SafePathCache,
};
use crate::smart_extract::determine_extract_root;
use crate::walk::collect_inputs;
use rayon::prelude::*;
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Instant;
use zip::result::ZipError;
use zip::write::{PreparedZipFile, SimpleFileOptions, ZipFileBuilder};
use zip::{AesMode, CompressionMethod, DateTime, ZipArchive, ZipWriter};

const PARALLEL_FILE_MAX_BYTES: u64 = 32 * 1024 * 1024;
const PARALLEL_BATCH_MAX_BYTES: u64 = 64 * 1024 * 1024;
const SMALL_READ_MAX_BYTES: u64 = 4 * 1024 * 1024;
const IN_MEM_EXTRACT_MAX_BYTES: u64 = 8 * 1024 * 1024;
const MAX_RAM_ARCHIVE_BYTES: u64 = 64 * 1024 * 1024;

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

fn zip_datetime_to_unix(dt: Option<DateTime>) -> Option<i64> {
    let dt = dt?;
    let days = crate::options::ymd_to_days(dt.year() as i32, dt.month() as u32, dt.day() as u32);
    let secs = (dt.hour() as i64) * 3600 + (dt.minute() as i64) * 60 + (dt.second() as i64);
    Some(days * 86_400 + secs)
}

fn unix_to_zip_datetime(unix: Option<i64>) -> Option<DateTime> {
    let ts = unix?;
    let days = ts.div_euclid(86_400);
    let sod = ts.rem_euclid(86_400);
    let (year, month, day) = crate::options::days_to_ymd(days);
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
    force_store: bool,
) -> zip::write::FileOptions<'a, 'a, ()> {
    let lvl = clamp_level(options.level);
    let (method, level_opt): (CompressionMethod, Option<i64>) = if lvl == 0 || force_store {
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

fn sanitize_zip_name(raw_path: &str) -> Result<String> {
    let safe_rel = sanitize_archive_path(raw_path)?;
    Ok(safe_rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/"))
}

struct PendingFile {
    zip_name: String,
    disk_path: PathBuf,
    size: u64,
    modified: Option<i64>,
    force_store: bool,
}

#[allow(clippy::too_many_arguments)]
fn flush_parallel_batch(
    writer: &mut ZipWriter<BufWriter<File>>,
    threads: usize,
    batch: &mut Vec<PendingFile>,
    options: &CompressOptions,
    entries_done: &mut usize,
    entries_total: usize,
    bytes_done: &mut u64,
    bytes_total: u64,
    progress: Option<&ProgressCallback>,
    cancel: &CancelToken,
) -> Result<()> {
    if batch.is_empty() {
        return Ok(());
    }
    let items = std::mem::take(batch);
    let prepared: Vec<Result<(String, u64, PreparedZipFile)>> = run_in_pool(threads, || {
        items
            .par_iter()
            .map(|item| {
                cancel.check()?;
                let fopts = build_file_options(options, item.modified, item.size, item.force_store);
                let mut builder =
                    ZipFileBuilder::new(&item.zip_name, fopts).map_err(map_zip_error)?;
                if item.size <= SMALL_READ_MAX_BYTES {
                    let data = fs::read(&item.disk_path)?;
                    builder.write_all(&data)?;
                } else {
                    let mut src =
                        BufReader::with_capacity(256 * 1024, File::open(&item.disk_path)?);
                    let mut buf = vec![0u8; 256 * 1024];
                    loop {
                        cancel.check()?;
                        let n = src.read(&mut buf)?;
                        if n == 0 {
                            break;
                        }
                        builder.write_all(&buf[..n])?;
                    }
                }
                let prep = builder.finish().map_err(map_zip_error)?;
                Ok((item.zip_name.clone(), item.size, prep))
            })
            .collect()
    });

    for res in prepared {
        let (zip_name, size, prep) = res?;
        writer.add_prepared_file(prep).map_err(map_zip_error)?;
        *entries_done += 1;
        *bytes_done = bytes_done.saturating_add(size);
        if let Some(cb) = progress {
            cb(ProgressEvent {
                current_file: zip_name,
                entries_done: *entries_done,
                entries_total,
                bytes_processed: *bytes_done,
                bytes_total,
            });
        }
    }
    Ok(())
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
    let mut writer = ZipWriter::new(BufWriter::with_capacity(512 * 1024, file));
    let threads = effective_threads(options.threads);
    let is_encrypted = options.password.as_deref().is_some_and(|p| !p.is_empty());
    let use_parallel = !is_encrypted && threads > 1;

    let mut entries_done = 0usize;
    let mut bytes_done = 0u64;
    let mut stream_buf = vec![0u8; 256 * 1024];

    if use_parallel {
        let max_batch_files = (threads * 4).max(128);
        let mut batch: Vec<PendingFile> = Vec::with_capacity(max_batch_files);
        let mut batch_bytes = 0u64;
        let mut large_files: Vec<PendingFile> = Vec::new();

        for entry in &entries {
            cancel.check()?;
            let zip_name = sanitize_zip_name(&entry.archive_path)?;
            if zip_name.is_empty() {
                continue;
            }
            if entry.is_dir {
                let fopts = build_file_options(options, entry.modified, 0, true);
                writer
                    .add_directory(format!("{zip_name}/"), fopts)
                    .map_err(map_zip_error)?;
                entries_done += 1;
                if let Some(ref cb) = progress {
                    cb(ProgressEvent {
                        current_file: zip_name,
                        entries_done,
                        entries_total: entries.len(),
                        bytes_processed: bytes_done,
                        bytes_total,
                    });
                }
            } else {
                let force_store =
                    options.auto_store_incompressible && is_incompressible_extension(&zip_name);
                let pf = PendingFile {
                    zip_name,
                    disk_path: entry.disk_path.clone(),
                    size: entry.size,
                    modified: entry.modified,
                    force_store,
                };
                if entry.size > PARALLEL_FILE_MAX_BYTES {
                    large_files.push(pf);
                } else {
                    if !batch.is_empty()
                        && (batch.len() >= max_batch_files
                            || batch_bytes.saturating_add(entry.size) > PARALLEL_BATCH_MAX_BYTES)
                    {
                        flush_parallel_batch(
                            &mut writer,
                            threads,
                            &mut batch,
                            options,
                            &mut entries_done,
                            entries.len(),
                            &mut bytes_done,
                            bytes_total,
                            progress.as_ref(),
                            cancel,
                        )?;
                        batch_bytes = 0;
                    }
                    batch_bytes = batch_bytes.saturating_add(entry.size);
                    batch.push(pf);
                }
            }
        }

        flush_parallel_batch(
            &mut writer,
            threads,
            &mut batch,
            options,
            &mut entries_done,
            entries.len(),
            &mut bytes_done,
            bytes_total,
            progress.as_ref(),
            cancel,
        )?;

        for lf in large_files {
            cancel.check()?;
            let fopts = build_file_options(options, lf.modified, lf.size, lf.force_store);
            writer
                .start_file(&lf.zip_name, fopts)
                .map_err(map_zip_error)?;
            let mut src = BufReader::with_capacity(256 * 1024, File::open(&lf.disk_path)?);
            loop {
                cancel.check()?;
                let n = src.read(&mut stream_buf)?;
                if n == 0 {
                    break;
                }
                writer.write_all(&stream_buf[..n])?;
                bytes_done += n as u64;
            }
            entries_done += 1;
            if let Some(ref cb) = progress {
                cb(ProgressEvent {
                    current_file: lf.zip_name,
                    entries_done,
                    entries_total: entries.len(),
                    bytes_processed: bytes_done,
                    bytes_total,
                });
            }
        }
    } else {
        for entry in &entries {
            cancel.check()?;
            let zip_name = sanitize_zip_name(&entry.archive_path)?;
            if zip_name.is_empty() {
                continue;
            }
            let force_store = !entry.is_dir
                && options.auto_store_incompressible
                && is_incompressible_extension(&zip_name);
            let fopts = build_file_options(options, entry.modified, entry.size, force_store);
            if entry.is_dir {
                writer
                    .add_directory(format!("{zip_name}/"), fopts)
                    .map_err(map_zip_error)?;
            } else {
                writer.start_file(&zip_name, fopts).map_err(map_zip_error)?;
                let mut src = BufReader::with_capacity(256 * 1024, File::open(&entry.disk_path)?);
                loop {
                    cancel.check()?;
                    let n = src.read(&mut stream_buf)?;
                    if n == 0 {
                        break;
                    }
                    writer.write_all(&stream_buf[..n])?;
                    bytes_done += n as u64;
                }
            }
            entries_done += 1;
            if let Some(ref cb) = progress {
                cb(ProgressEvent {
                    current_file: zip_name,
                    entries_done,
                    entries_total: entries.len(),
                    bytes_processed: bytes_done,
                    bytes_total,
                });
            }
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

enum ZipSource<'a> {
    Ram(Cursor<&'a [u8]>),
    File(BufReader<File>),
}

impl ZipSource<'_> {
    fn from_path(path: &Path, buf_size: usize) -> io::Result<Self> {
        Ok(ZipSource::File(BufReader::with_capacity(
            buf_size,
            File::open(path)?,
        )))
    }
}

impl Read for ZipSource<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            ZipSource::Ram(c) => c.read(buf),
            ZipSource::File(f) => f.read(buf),
        }
    }
}

impl io::Seek for ZipSource<'_> {
    fn seek(&mut self, pos: io::SeekFrom) -> io::Result<u64> {
        match self {
            ZipSource::Ram(c) => c.seek(pos),
            ZipSource::File(f) => f.seek(pos),
        }
    }
}

pub fn list(path: &Path) -> Result<Vec<ArchiveEntry>> {
    let src = ZipSource::from_path(path, 64 * 1024)?;
    let archive = ZipArchive::new(src).map_err(map_zip_error)?;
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

fn open_zip_entry<'a, 'b>(
    archive: &'a mut ZipArchive<ZipSource<'b>>,
    index: usize,
    password: Option<&str>,
) -> Result<zip::read::ZipFile<'a, ZipSource<'b>>> {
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

fn matches_any_target(entry_path: &str, targets: &[String]) -> bool {
    let norm = normalize_entry_path(entry_path);
    targets.iter().any(|raw| {
        let t = normalize_entry_path(raw);
        !t.is_empty() && (norm == t || norm.starts_with(&format!("{t}/")))
    })
}

struct ExtractFileTask {
    index: usize,
    size: u64,
    decoded_name: String,
    final_path: PathBuf,
}

enum ZipWritePayload {
    File {
        decoded_name: String,
        final_path: PathBuf,
        data: Vec<u8>,
    },
    AlreadyWritten {
        decoded_name: String,
        bytes: u64,
    },
}

pub fn extract_selected(
    archive_path: &Path,
    selected: Option<&[String]>,
    flatten: bool,
    dest: &Path,
    options: &ExtractOptions,
    progress: Option<ProgressCallback>,
    cancel: &CancelToken,
) -> Result<OperationSummary> {
    let start = Instant::now();
    let archive_len = fs::metadata(archive_path)?.len();
    let src = ZipSource::from_path(archive_path, 256 * 1024)?;
    let mut archive = ZipArchive::new(src).map_err(map_zip_error)?;
    let total = archive.len();
    if total > options.max_entries {
        return Err(OxideError::TooManyEntries {
            limit: options.max_entries,
        });
    }

    let mut entry_paths = Vec::with_capacity(total);
    let mut entry_sizes = Vec::with_capacity(total);
    let mut is_dirs = Vec::with_capacity(total);
    let mut bytes_total = 0u64;
    for i in 0..total {
        let meta = archive.by_index_data(i).map_err(map_zip_error)?;
        let decoded = decode_zip_filename(meta.name_raw());
        let is_dir = meta.is_dir() || decoded.ends_with('/') || decoded.ends_with('\\');
        let sz = meta.size();
        if !is_dir && selected.is_none_or(|s| matches_any_target(&decoded, s)) {
            bytes_total = bytes_total.saturating_add(sz);
        }
        entry_paths.push(decoded);
        entry_sizes.push(sz);
        is_dirs.push(is_dir);
    }

    let root = if selected.is_none() && options.smart_extract {
        determine_extract_root(dest, archive_path, &entry_paths, true)
    } else {
        dest.to_path_buf()
    };
    let root_is_fresh = !root.exists();
    fs::create_dir_all(&root)?;
    let mut path_cache = SafePathCache::new(&root, root_is_fresh)?;

    let mut dirs_to_create: BTreeSet<PathBuf> = BTreeSet::new();
    let mut file_tasks: Vec<ExtractFileTask> = Vec::new();
    let mut matched_entries = 0usize;

    for (i, decoded) in entry_paths.iter().enumerate() {
        cancel.check()?;
        if selected.is_some_and(|s| !matches_any_target(decoded, s)) {
            continue;
        }
        matched_entries += 1;
        let rel = sanitize_archive_path(decoded)?;
        let Some(rel) = (if selected.is_some() {
            Some(rel)
        } else {
            strip_leading_components(&rel, options.strip_components)
        }) else {
            continue;
        };
        if rel.as_os_str().is_empty() {
            continue;
        }

        if is_dirs[i] {
            if !flatten {
                let target = path_cache.resolve_safe(&rel)?;
                dirs_to_create.insert(target);
            }
            continue;
        }

        let target = if flatten {
            let Some(fname) = rel.file_name() else {
                continue;
            };
            path_cache.resolve_safe(Path::new(fname))?
        } else {
            path_cache.resolve_safe(&rel)?
        };
        if let Some(parent) = target.parent() {
            dirs_to_create.insert(parent.to_path_buf());
        }
        let Some(final_path) = path_cache.resolve_overwrite(&target, options.overwrite)? else {
            continue;
        };
        file_tasks.push(ExtractFileTask {
            index: i,
            size: entry_sizes[i],
            decoded_name: decoded.clone(),
            final_path,
        });
    }

    if let Some(sel) = selected {
        if matched_entries == 0 {
            return Err(OxideError::EntryNotFound(sel.join(", ")));
        }
    }

    for dir in dirs_to_create {
        fs::create_dir_all(dir)?;
    }

    let budget = BudgetTracker::new(options.max_total_size);
    let pw = options.password.as_deref();
    let task_count = file_tasks.len();
    let mut bytes_out = 0u64;

    if task_count >= 2 && effective_threads(0) > 1 {
        let ram_archive = if archive_len <= MAX_RAM_ARCHIVE_BYTES {
            drop(archive);
            Some(fs::read(archive_path)?)
        } else {
            drop(archive);
            None
        };
        let workers = effective_threads(0).clamp(2, 4).min(task_count);
        let chunk_size = task_count.div_ceil(workers);
        let (tx, rx) = mpsc::sync_channel::<Result<ZipWritePayload>>(16);
        let mut done = 0usize;
        let mut first_err: Option<OxideError> = None;

        std::thread::scope(|scope| {
            for chunk in file_tasks.chunks(chunk_size) {
                let tx_w = tx.clone();
                let ram_ref = ram_archive.as_deref();
                let budget_ref = &budget;
                let cancel_ref = cancel;
                scope.spawn(move || {
                    let src = match ram_ref {
                        Some(bytes) => ZipSource::Ram(Cursor::new(bytes)),
                        None => match ZipSource::from_path(archive_path, 256 * 1024) {
                            Ok(s) => s,
                            Err(e) => {
                                let _ = tx_w.send(Err(OxideError::Io(e)));
                                return;
                            }
                        },
                    };
                    let mut local_arc = match ZipArchive::new(src) {
                        Ok(a) => a,
                        Err(e) => {
                            let _ = tx_w.send(Err(map_zip_error(e)));
                            return;
                        }
                    };
                    let mut copy_buf = vec![0u8; 256 * 1024];

                    for task in chunk {
                        if let Err(e) = cancel_ref.check() {
                            let _ = tx_w.send(Err(e));
                            return;
                        }
                        let msg = (|| -> Result<ZipWritePayload> {
                            if task.size <= IN_MEM_EXTRACT_MAX_BYTES {
                                budget_ref.consume(task.size)?;
                                let mut data = Vec::with_capacity(task.size as usize);
                                let mut zf = open_zip_entry(&mut local_arc, task.index, pw)?;
                                zf.read_to_end(&mut data)?;
                                if data.len() as u64 > task.size {
                                    budget_ref.consume(data.len() as u64 - task.size)?;
                                }
                                Ok(ZipWritePayload::File {
                                    decoded_name: task.decoded_name.clone(),
                                    final_path: task.final_path.clone(),
                                    data,
                                })
                            } else {
                                let mut out = BufWriter::with_capacity(
                                    256 * 1024,
                                    File::create(&task.final_path)?,
                                );
                                let mut zf = open_zip_entry(&mut local_arc, task.index, pw)?;
                                let n = copy_limited_with_buf(
                                    &mut zf,
                                    &mut out,
                                    &mut copy_buf,
                                    budget_ref,
                                    cancel_ref,
                                )?;
                                out.flush()?;
                                Ok(ZipWritePayload::AlreadyWritten {
                                    decoded_name: task.decoded_name.clone(),
                                    bytes: n,
                                })
                            }
                        })();
                        match msg {
                            Ok(payload) => {
                                if tx_w.send(Ok(payload)).is_err() {
                                    return;
                                }
                            }
                            Err(e) => {
                                let _ = tx_w.send(Err(e));
                                return;
                            }
                        }
                    }
                });
            }
            drop(tx);

            // Dedicated sequential disk writer eliminates NTFS directory-lock contention.
            for msg in rx {
                match msg {
                    Ok(ZipWritePayload::File {
                        decoded_name,
                        final_path,
                        data,
                    }) => {
                        if let Err(e) =
                            File::create(&final_path).and_then(|mut f| f.write_all(&data))
                        {
                            first_err.get_or_insert(OxideError::Io(e));
                            cancel.cancel();
                            continue;
                        }
                        bytes_out += data.len() as u64;
                        done += 1;
                        if let Some(ref cb) = progress {
                            cb(ProgressEvent {
                                current_file: decoded_name,
                                entries_done: done,
                                entries_total: task_count,
                                bytes_processed: bytes_out,
                                bytes_total,
                            });
                        }
                    }
                    Ok(ZipWritePayload::AlreadyWritten {
                        decoded_name,
                        bytes,
                    }) => {
                        bytes_out += bytes;
                        done += 1;
                        if let Some(ref cb) = progress {
                            cb(ProgressEvent {
                                current_file: decoded_name,
                                entries_done: done,
                                entries_total: task_count,
                                bytes_processed: bytes_out,
                                bytes_total,
                            });
                        }
                    }
                    Err(e) => {
                        first_err.get_or_insert(e);
                        cancel.cancel();
                    }
                }
            }
        });
        if let Some(e) = first_err {
            return Err(e);
        }
    } else {
        let mut copy_buf = vec![0u8; 256 * 1024];
        for (idx, task) in file_tasks.iter().enumerate() {
            cancel.check()?;
            let mut zf = open_zip_entry(&mut archive, task.index, pw)?;
            let mut out = BufWriter::with_capacity(256 * 1024, File::create(&task.final_path)?);
            let n = copy_limited_with_buf(&mut zf, &mut out, &mut copy_buf, &budget, cancel)?;
            out.flush()?;
            bytes_out += n;
            if let Some(ref cb) = progress {
                cb(ProgressEvent {
                    current_file: task.decoded_name.clone(),
                    entries_done: idx + 1,
                    entries_total: task_count,
                    bytes_processed: bytes_out,
                    bytes_total,
                });
            }
        }
    }

    Ok(OperationSummary {
        format: ArchiveFormat::Zip,
        entries_processed: matched_entries,
        bytes_in: archive_len,
        bytes_out,
        elapsed_ms: start.elapsed().as_millis(),
        output_path: root.display().to_string(),
    })
}

pub fn extract(
    archive_path: &Path,
    dest: &Path,
    options: &ExtractOptions,
    progress: Option<ProgressCallback>,
    cancel: &CancelToken,
) -> Result<OperationSummary> {
    extract_selected(archive_path, None, false, dest, options, progress, cancel)
}

pub fn test_archive(
    archive_path: &Path,
    password: Option<&str>,
    progress: Option<ProgressCallback>,
    cancel: &CancelToken,
) -> Result<TestResult> {
    let archive_len = fs::metadata(archive_path)?.len();
    let ram_archive = if archive_len <= MAX_RAM_ARCHIVE_BYTES {
        Some(fs::read(archive_path)?)
    } else {
        None
    };
    let total_src = if let Some(ref bytes) = ram_archive {
        ZipSource::Ram(Cursor::new(bytes.as_slice()))
    } else {
        ZipSource::from_path(archive_path, 256 * 1024)?
    };
    let total = ZipArchive::new(total_src).map_err(map_zip_error)?.len();

    let budget = BudgetTracker::new(u64::MAX);
    let workers = effective_threads(0).min(8).min(total.max(1));

    if total >= 2 && workers > 1 {
        use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
        let done_counter = AtomicUsize::new(0);
        let verified_counter = AtomicU64::new(0);
        let chunk_size = total.div_ceil(workers);
        let indices: Vec<usize> = (0..total).collect();
        let mut first_err: Option<OxideError> = None;

        std::thread::scope(|scope| {
            let mut handles = Vec::new();
            for chunk in indices.chunks(chunk_size) {
                let ram_ref = ram_archive.as_deref();
                let budget_ref = &budget;
                let done_ref = &done_counter;
                let ver_ref = &verified_counter;
                let prog_ref = progress.as_ref();
                handles.push(scope.spawn(move || -> Result<()> {
                    let src = match ram_ref {
                        Some(b) => ZipSource::Ram(Cursor::new(b)),
                        None => ZipSource::from_path(archive_path, 256 * 1024)?,
                    };
                    let mut local_arc = ZipArchive::new(src).map_err(map_zip_error)?;
                    let mut copy_buf = vec![0u8; 256 * 1024];
                    let mut sink = io::sink();
                    for &i in chunk {
                        cancel.check()?;
                        let name = decode_zip_filename(
                            local_arc
                                .by_index_data(i)
                                .map_err(map_zip_error)?
                                .name_raw(),
                        );
                        let mut zf = open_zip_entry(&mut local_arc, i, password)?;
                        let bytes = if zf.is_dir() {
                            0
                        } else {
                            copy_limited_with_buf(
                                &mut zf,
                                &mut sink,
                                &mut copy_buf,
                                budget_ref,
                                cancel,
                            )?
                        };
                        let done = done_ref.fetch_add(1, Ordering::Relaxed) + 1;
                        let total_v = ver_ref.fetch_add(bytes, Ordering::Relaxed) + bytes;
                        if let Some(cb) = prog_ref {
                            cb(ProgressEvent {
                                current_file: name,
                                entries_done: done,
                                entries_total: total,
                                bytes_processed: total_v,
                                bytes_total: 0,
                            });
                        }
                    }
                    Ok(())
                }));
            }
            for h in handles {
                match h.join() {
                    Ok(Ok(())) => {}
                    Ok(Err(e)) => {
                        first_err.get_or_insert(e);
                        cancel.cancel();
                    }
                    Err(_) => {
                        first_err.get_or_insert(OxideError::Archive(
                            "ZIP test worker panicked".to_string(),
                        ));
                        cancel.cancel();
                    }
                }
            }
        });
        if let Some(e) = first_err {
            return Err(e);
        }
        return Ok(TestResult {
            format: ArchiveFormat::Zip,
            entries_tested: total,
            bytes_verified: verified_counter.load(Ordering::Relaxed),
            ok: true,
        });
    }

    let src = ZipSource::from_path(archive_path, 256 * 1024)?;
    let mut archive = ZipArchive::new(src).map_err(map_zip_error)?;
    let mut verified = 0u64;
    let mut sink = io::sink();
    let mut copy_buf = vec![0u8; 256 * 1024];

    for i in 0..total {
        cancel.check()?;
        let name = {
            let meta = archive.by_index_data(i).map_err(map_zip_error)?;
            decode_zip_filename(meta.name_raw())
        };
        let mut zf = open_zip_entry(&mut archive, i, password)?;
        if !zf.is_dir() {
            verified += copy_limited_with_buf(&mut zf, &mut sink, &mut copy_buf, &budget, cancel)?;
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
    let src = ZipSource::from_path(archive_path, 64 * 1024)?;
    let mut archive = ZipArchive::new(src).map_err(map_zip_error)?;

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

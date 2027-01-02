//! High-speed pure-Rust 7-Zip (`.7z`) engine powered by `sevenz-rust2`:
//! - Parallel multi-block solid LZMA2 compression (`prepare_block` + `push_prepared_block`)
//! - Solid sorting by `(extension, path)` for optimal compression ratio
//! - High-Speed Archiving (`EncoderMethod::COPY`) for incompressible media extensions
//! - Proper coder order (`[AES-256, LZMA2]`) so encrypted `.7z` compresses BEFORE encrypting
//! - Parallel multi-block extraction via `BlockDecoder` + multi-threaded single-block decode
//! - Strict Zip Slip / NTFS ADS / Windows reserved name / Zip Bomb protection.

use crate::error::{OxideError, Result};
use crate::format::ArchiveFormat;
use crate::options::{
    clamp_level, effective_threads, is_incompressible_extension, run_in_pool, ArchiveEntry,
    CancelToken, CompressOptions, ExtractOptions, OperationSummary, ProgressCallback,
    ProgressEvent, TestResult,
};
use crate::security::{
    copy_limited_with_buf, normalize_entry_path, sanitize_archive_path, strip_leading_components,
    BudgetTracker, SafePathCache,
};
use crate::smart_extract::determine_extract_root;
use crate::walk::collect_inputs;
use rayon::prelude::*;
use sevenz_rust2::encoder_options::{AesEncoderOptions, Lzma2Options};
use sevenz_rust2::{
    prepare_block, ArchiveEntry as SzEntry, ArchiveReader, ArchiveWriter, BlockDecoder,
    EncoderConfiguration, EncoderMethod, Error as SevenZError, NtTime, Password, PreparedBlock,
    SourceReader,
};
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

const MAX_WAVE_RAW_BYTES: u64 = 64 * 1024 * 1024;
const MIN_SOLID_BLOCK_BYTES: u64 = 512 * 1024;
const MAX_SOLID_BLOCK_BYTES: u64 = 16 * 1024 * 1024;
const MIN_DICT_BYTES: u32 = 64 * 1024;
const SMALL_READ_MAX_BYTES: u64 = 4 * 1024 * 1024;
const IN_MEM_EXTRACT_MAX_BYTES: u64 = 8 * 1024 * 1024;
const MAX_RAM_ARCHIVE_BYTES: u64 = 64 * 1024 * 1024;

fn map_sz_error(err: SevenZError) -> OxideError {
    match err {
        SevenZError::PasswordRequired => OxideError::PasswordRequired,
        SevenZError::MaybeBadPassword(_) => OxideError::InvalidPassword,
        SevenZError::Io(e, _) => OxideError::Io(e),
        SevenZError::FileNotFound => OxideError::EntryNotFound("entry not found".to_string()),
        other => {
            let msg = other.to_string();
            let lower = msg.to_ascii_lowercase();
            if lower.contains("password") && lower.contains("required") {
                OxideError::PasswordRequired
            } else if lower.contains("password") {
                OxideError::InvalidPassword
            } else {
                OxideError::Archive(msg)
            }
        }
    }
}

fn unix_to_nt_time(unix: i64) -> NtTime {
    const UNIX_TO_NT_EPOCH: u64 = 116_444_736_000_000_000;
    let ticks = (unix.max(0) as u64)
        .saturating_mul(10_000_000)
        .saturating_add(UNIX_TO_NT_EPOCH);
    NtTime::from(ticks)
}

fn nt_time_to_unix(nt: NtTime) -> Option<i64> {
    let st: SystemTime = nt.into();
    st.duration_since(UNIX_EPOCH)
        .ok()
        .map(|d| d.as_secs() as i64)
}

fn make_password(password: Option<&str>) -> Password {
    match password {
        Some(p) if !p.is_empty() => Password::from(p),
        _ => Password::empty(),
    }
}

/// Smart LZMA2 preset mapping tuned for high multi-core throughput AND strong solid ratio.
/// Returns `(lzma2_preset, max_dict_bytes)`.
fn map_lzma2_preset(level: u8) -> (u32, u32) {
    match clamp_level(level) {
        0..=2 => (1, 1024 * 1024),
        3 | 4 => (2, 2 * 1024 * 1024),
        5 | 6 => (2, 4 * 1024 * 1024),
        7 | 8 => (5, 8 * 1024 * 1024),
        _ => (7, 16 * 1024 * 1024),
    }
}

/// Round LZMA2 dictionary size up to an exact power of two so `sevenz-rust2`'s
/// 6-bit LZMA2 property header encodes the exact dictionary size with zero truncation.
fn quantize_dict_size(raw_bytes: u64, min_dict: u32, max_dict: u32) -> u32 {
    let clamped = raw_bytes.clamp(min_dict as u64, max_dict as u64) as u32;
    clamped.next_power_of_two().clamp(min_dict, max_dict)
}

/// Wrap codec configuration with AES-256 outermost so plaintext is compressed BEFORE encryption.
fn wrap_with_aes(codec: EncoderConfiguration, password: Option<&str>) -> Vec<EncoderConfiguration> {
    if let Some(pw) = password.filter(|p| !p.is_empty()) {
        vec![AesEncoderOptions::new(Password::from(pw)).into(), codec]
    } else {
        vec![codec]
    }
}

fn build_sz_file_entry(name: &str, size: u64, modified: Option<i64>) -> SzEntry {
    let mut meta = SzEntry::new_file(name);
    meta.size = size;
    meta.has_stream = size > 0;
    if let Some(ts) = modified {
        meta.last_modified_date = unix_to_nt_time(ts);
        meta.has_last_modified_date = true;
    }
    meta
}

struct SevenzFileItem {
    name: String,
    disk_path: PathBuf,
    size: u64,
    modified: Option<i64>,
    ext_key: String,
}

fn partition_solid_blocks(
    files: Vec<SevenzFileItem>,
    target_bytes: u64,
) -> Vec<Vec<SevenzFileItem>> {
    let mut blocks: Vec<Vec<SevenzFileItem>> = Vec::new();
    let mut cur: Vec<SevenzFileItem> = Vec::new();
    let mut cur_bytes = 0u64;

    for item in files {
        let item_sz = item.size;
        if !cur.is_empty() && cur_bytes.saturating_add(item_sz) > target_bytes {
            blocks.push(cur);
            cur = Vec::new();
            cur_bytes = 0;
        }
        cur_bytes = cur_bytes.saturating_add(item_sz);
        cur.push(item);
    }
    if !cur.is_empty() {
        blocks.push(cur);
    }
    blocks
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
    let total_count = entries.len();
    let lvl = clamp_level(options.level);
    let threads = effective_threads(options.threads);
    let pw = options.password.as_deref().filter(|p| !p.is_empty());

    if let Some(parent) = output.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }

    // 3-bucket partition: dirs/empty files, stored (COPY) incompressible media, and solid-sorted compressible files.
    let mut dir_and_empty: Vec<SzEntry> = Vec::new();
    let mut stored_files: Vec<SevenzFileItem> = Vec::new();
    let mut comp_files: Vec<SevenzFileItem> = Vec::new();
    let mut comp_bytes = 0u64;

    for entry in entries {
        cancel.check()?;
        let safe_rel = sanitize_archive_path(&entry.archive_path)?;
        if safe_rel.as_os_str().is_empty() {
            continue;
        }
        let name = safe_rel
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/");

        if entry.is_dir {
            let mut meta = SzEntry::new_directory(&name);
            if let Some(ts) = entry.modified {
                meta.last_modified_date = unix_to_nt_time(ts);
                meta.has_last_modified_date = true;
            }
            dir_and_empty.push(meta);
        } else if entry.size == 0 {
            dir_and_empty.push(build_sz_file_entry(&name, 0, entry.modified));
        } else {
            let ext_key = Path::new(&name)
                .extension()
                .map(|e| e.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default();
            let item = SevenzFileItem {
                disk_path: entry.disk_path,
                size: entry.size,
                modified: entry.modified,
                ext_key,
                name,
            };
            if lvl == 0
                || (options.auto_store_incompressible && is_incompressible_extension(&item.name))
            {
                stored_files.push(item);
            } else {
                comp_bytes = comp_bytes.saturating_add(item.size);
                comp_files.push(item);
            }
        }
    }

    // Solid sort by (extension, name) maximizes cross-file dictionary sharing.
    comp_files.sort_by(|a, b| a.ext_key.cmp(&b.ext_key).then_with(|| a.name.cmp(&b.name)));

    let out_buf = BufWriter::with_capacity(512 * 1024, File::create(output)?);
    let mut sz = ArchiveWriter::new(out_buf).map_err(map_sz_error)?;
    let (preset, max_dict) = map_lzma2_preset(lvl);
    let default_lzma_methods = wrap_with_aes(Lzma2Options::from_level(preset).into(), pw);
    if pw.is_some() {
        sz.set_encrypt_header(true);
    }

    let mut done_entries = 0usize;
    let mut done_bytes = 0u64;

    // 1. Push directories and empty files (no streams).
    for meta in dir_and_empty {
        cancel.check()?;
        sz.push_archive_entry(meta, None::<File>)
            .map_err(map_sz_error)?;
        done_entries += 1;
    }

    // 2. High-Speed Archiving: store incompressible media or level=0 files with EncoderMethod::COPY.
    if !stored_files.is_empty() {
        let copy_methods = wrap_with_aes(EncoderConfiguration::new(EncoderMethod::COPY), pw);
        sz.set_content_methods(copy_methods);

        let mut metas = Vec::with_capacity(stored_files.len());
        let mut readers = Vec::with_capacity(stored_files.len());
        let mut last_name = String::new();
        let mut stored_bytes = 0u64;
        for item in stored_files {
            cancel.check()?;
            let f = BufReader::with_capacity(128 * 1024, File::open(&item.disk_path)?);
            stored_bytes = stored_bytes.saturating_add(item.size);
            last_name = item.name.clone();
            metas.push(build_sz_file_entry(&item.name, item.size, item.modified));
            readers.push(SourceReader::new(f));
        }
        let stored_count = metas.len();
        sz.push_archive_entries(metas, readers)
            .map_err(map_sz_error)?;
        done_entries += stored_count;
        done_bytes = done_bytes.saturating_add(stored_bytes);
        if let Some(ref cb) = progress {
            cb(ProgressEvent {
                current_file: last_name,
                entries_done: done_entries,
                entries_total: total_count,
                bytes_processed: done_bytes,
                bytes_total,
            });
        }
    }

    // 3. Compress compressible files using parallel solid blocks when >= 2 files & multi-core.
    if comp_files.len() == 1 || threads <= 1 {
        for item in comp_files {
            cancel.check()?;
            let lzma2 = if threads > 1 && item.size >= 4 * 1024 * 1024 {
                let dict = quantize_dict_size(item.size / threads as u64, 256 * 1024, max_dict);
                let chunk = (item.size / threads as u64).max(dict as u64);
                let mut opts = Lzma2Options::from_level_mt(preset, threads as u32, chunk);
                opts.set_dictionary_size(dict);
                opts
            } else {
                let dict = quantize_dict_size(item.size, MIN_DICT_BYTES, max_dict);
                let mut opts = Lzma2Options::from_level(preset);
                opts.set_dictionary_size(dict);
                opts
            };
            sz.set_content_methods(wrap_with_aes(lzma2.into(), pw));

            let meta = build_sz_file_entry(&item.name, item.size, item.modified);
            let f = BufReader::with_capacity(128 * 1024, File::open(&item.disk_path)?);
            sz.push_archive_entry(meta, Some(f)).map_err(map_sz_error)?;
            done_entries += 1;
            done_bytes = done_bytes.saturating_add(item.size);
            if let Some(ref cb) = progress {
                cb(ProgressEvent {
                    current_file: item.name,
                    entries_done: done_entries,
                    entries_total: total_count,
                    bytes_processed: done_bytes,
                    bytes_total,
                });
            }
        }
    } else if !comp_files.is_empty() {
        let num_blocks = threads.min(32).min(comp_files.len()).max(1);
        let target_block_bytes =
            (comp_bytes / num_blocks as u64).clamp(MIN_SOLID_BLOCK_BYTES, MAX_SOLID_BLOCK_BYTES);
        let all_blocks = partition_solid_blocks(comp_files, target_block_bytes);

        let mut wave: Vec<Vec<SevenzFileItem>> = Vec::new();
        let mut wave_bytes = 0u64;
        let mut block_iter = all_blocks.into_iter().peekable();

        while let Some(blk) = block_iter.next() {
            let blk_bytes: u64 = blk.iter().map(|i| i.size).sum();
            wave_bytes = wave_bytes.saturating_add(blk_bytes);
            wave.push(blk);

            let flush_now = wave_bytes >= MAX_WAVE_RAW_BYTES || block_iter.peek().is_none();
            if !flush_now {
                continue;
            }
            cancel.check()?;
            let batch = std::mem::take(&mut wave);
            wave_bytes = 0;

            let prepared: Result<Vec<(PreparedBlock, u64, usize, String)>> =
                run_in_pool(threads, || {
                    batch
                        .into_par_iter()
                        .map(
                            |block_files| -> Result<(PreparedBlock, u64, usize, String)> {
                                cancel.check()?;
                                let raw_sum: u64 = block_files.iter().map(|i| i.size).sum();
                                let dict = quantize_dict_size(raw_sum, MIN_DICT_BYTES, max_dict);
                                let mut lzma2 = Lzma2Options::from_level(preset);
                                lzma2.set_dictionary_size(dict);
                                let methods = Arc::new(wrap_with_aes(lzma2.into(), pw));

                                let mut metas = Vec::with_capacity(block_files.len());
                                let mut readers: Vec<SourceReader<Box<dyn Read + Send>>> =
                                    Vec::with_capacity(block_files.len());
                                let mut last_name = String::new();
                                for item in &block_files {
                                    let reader_box: Box<dyn Read + Send> =
                                        if item.size <= SMALL_READ_MAX_BYTES {
                                            let data = fs::read(&item.disk_path)?;
                                            Box::new(Cursor::new(data))
                                        } else {
                                            Box::new(BufReader::with_capacity(
                                                256 * 1024,
                                                File::open(&item.disk_path)?,
                                            ))
                                        };
                                    metas.push(build_sz_file_entry(
                                        &item.name,
                                        item.size,
                                        item.modified,
                                    ));
                                    readers.push(SourceReader::new(reader_box));
                                    last_name = item.name.clone();
                                }
                                let blk_count = metas.len();
                                let pb =
                                    prepare_block(methods, metas, readers).map_err(map_sz_error)?;
                                Ok((pb, raw_sum, blk_count, last_name))
                            },
                        )
                        .collect()
                });

            for (pb, raw_sum, blk_count, last_name) in prepared? {
                cancel.check()?;
                sz.push_prepared_block(pb).map_err(map_sz_error)?;
                done_entries += blk_count;
                done_bytes = done_bytes.saturating_add(raw_sum);
                if let Some(ref cb) = progress {
                    cb(ProgressEvent {
                        current_file: last_name,
                        entries_done: done_entries,
                        entries_total: total_count,
                        bytes_processed: done_bytes,
                        bytes_total,
                    });
                }
            }
        }
    }

    // Restore LZMA2+AES content methods before finish() so header encryption uses AES properly.
    sz.set_content_methods(default_lzma_methods);
    sz.finish()?;

    Ok(OperationSummary {
        format: ArchiveFormat::SevenZ,
        entries_processed: total_count,
        bytes_in: bytes_total,
        bytes_out: fs::metadata(output)?.len(),
        elapsed_ms: start.elapsed().as_millis(),
        output_path: output.display().to_string(),
    })
}

pub fn list(path: &Path, password: Option<&str>) -> Result<Vec<ArchiveEntry>> {
    let f = BufReader::with_capacity(256 * 1024, File::open(path)?);
    let reader =
        ArchiveReader::new(SzSource::File(f), make_password(password)).map_err(map_sz_error)?;
    let archive = reader.archive();
    let total_raw: u64 = archive.files.iter().map(|f| f.size).sum();
    let file_size = fs::metadata(path)?.len();
    let mut entries = Vec::with_capacity(archive.files.len());

    for f in &archive.files {
        let is_dir = f.is_directory();
        let compressed_est = if is_dir || total_raw == 0 {
            0
        } else {
            ((f.size as u128 * file_size as u128) / total_raw as u128) as u64
        };
        entries.push(ArchiveEntry {
            path: normalize_entry_path(f.name()),
            is_dir,
            size: if is_dir { 0 } else { f.size },
            compressed_size: compressed_est,
            modified: if f.has_last_modified_date {
                nt_time_to_unix(f.last_modified_date())
            } else {
                None
            },
            encrypted: password.is_some_and(|p| !p.is_empty()),
            method: "LZMA2".to_string(),
        });
    }
    Ok(entries)
}

fn matches_any_target(entry_path: &str, targets: &[String]) -> bool {
    let norm = normalize_entry_path(entry_path);
    targets.iter().any(|raw| {
        let t = normalize_entry_path(raw);
        !t.is_empty() && (norm == t || norm.starts_with(&format!("{t}/")))
    })
}

enum SzSource<'a> {
    Ram(Cursor<&'a [u8]>),
    File(BufReader<File>),
}

impl Read for SzSource<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            SzSource::Ram(c) => c.read(buf),
            SzSource::File(f) => f.read(buf),
        }
    }
}

impl std::io::Seek for SzSource<'_> {
    fn seek(&mut self, pos: std::io::SeekFrom) -> io::Result<u64> {
        match self {
            SzSource::Ram(c) => c.seek(pos),
            SzSource::File(f) => f.seek(pos),
        }
    }
}

enum SzWritePayload {
    File {
        name: String,
        path: PathBuf,
        data: Vec<u8>,
    },
    AlreadyWritten {
        name: String,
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
    let pw = make_password(options.password.as_deref());
    let ram_archive = if archive_len <= MAX_RAM_ARCHIVE_BYTES {
        Some(fs::read(archive_path)?)
    } else {
        None
    };

    let threads = effective_threads(0);
    let source = if let Some(ref bytes) = ram_archive {
        SzSource::Ram(Cursor::new(bytes.as_slice()))
    } else {
        SzSource::File(BufReader::with_capacity(
            256 * 1024,
            File::open(archive_path)?,
        ))
    };
    let mut reader = ArchiveReader::new(source, pw.clone()).map_err(map_sz_error)?;
    reader.set_thread_count(threads as u32);

    let total = reader.archive().files.len();
    if total > options.max_entries {
        return Err(OxideError::TooManyEntries {
            limit: options.max_entries,
        });
    }
    let entry_paths: Vec<String> = reader
        .archive()
        .files
        .iter()
        .map(|f| f.name().to_string())
        .collect();
    let bytes_total: u64 = reader.archive().files.iter().map(|f| f.size).sum();
    let root = if selected.is_none() && options.smart_extract {
        determine_extract_root(dest, archive_path, &entry_paths, true)
    } else {
        dest.to_path_buf()
    };
    let root_is_fresh = !root.exists();
    fs::create_dir_all(&root)?;
    let mut path_cache = SafePathCache::new(&root, root_is_fresh)?;

    let budget = BudgetTracker::new(options.max_total_size);
    let block_count = reader.archive().blocks.len();

    // Fast path: decoupled parallel multi-block decompression -> single dedicated sequential writer.
    if selected.is_none() && block_count >= 2 && threads > 1 {
        let archive = reader.archive();
        let mut dirs_to_create: BTreeSet<PathBuf> = BTreeSet::new();
        let mut dest_paths: Vec<Option<PathBuf>> = vec![None; total];
        let mut empty_files: Vec<PathBuf> = Vec::new();
        let mut matched = 0usize;

        for (idx, entry) in archive.files.iter().enumerate() {
            cancel.check()?;
            let rel = sanitize_archive_path(entry.name())?;
            let Some(rel) = strip_leading_components(&rel, options.strip_components) else {
                continue;
            };
            if rel.as_os_str().is_empty() {
                continue;
            }
            matched += 1;
            if entry.is_directory() {
                if !flatten {
                    dirs_to_create.insert(path_cache.resolve_safe(&rel)?);
                }
            } else {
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
                if let Some(final_path) =
                    path_cache.resolve_overwrite(&target, options.overwrite)?
                {
                    if !entry.has_stream || entry.size == 0 {
                        empty_files.push(final_path);
                    } else {
                        dest_paths[idx] = Some(final_path);
                    }
                }
            }
        }

        for dir in dirs_to_create {
            fs::create_dir_all(dir)?;
        }
        for empty in empty_files {
            File::create(empty)?;
        }

        let workers = threads.min(8).min(block_count).max(1);
        let chunk_size = block_count.div_ceil(workers);
        let block_indices: Vec<usize> = (0..block_count).collect();
        let (tx, rx) = mpsc::sync_channel::<Result<SzWritePayload>>(16);
        let mut done = 0usize;
        let mut bytes_out = 0u64;
        let mut first_err: Option<OxideError> = None;

        std::thread::scope(|scope| {
            for chunk in block_indices.chunks(chunk_size) {
                let tx_w = tx.clone();
                let ram_ref = ram_archive.as_deref();
                let dest_ref = &dest_paths;
                let budget_ref = &budget;
                let pw_ref = &pw;
                scope.spawn(move || {
                    for &block_idx in chunk {
                        if let Err(e) = cancel.check() {
                            let _ = tx_w.send(Err(e));
                            return;
                        }
                        let first_idx = archive.stream_map.block_first_file_index[block_idx];
                        let mut copy_buf = vec![0u8; 256 * 1024];
                        let mut local_cursor = 0usize;
                        let mut loop_err: Option<OxideError> = None;

                        let decode_res = (|| -> Result<()> {
                            let mut src = if let Some(bytes) = ram_ref {
                                SzSource::Ram(Cursor::new(bytes))
                            } else {
                                SzSource::File(BufReader::with_capacity(
                                    256 * 1024,
                                    File::open(archive_path)?,
                                ))
                            };
                            let dec = BlockDecoder::new(1, block_idx, archive, pw_ref, &mut src);
                            dec.for_each_entries(
                                &mut |entry: &SzEntry, data_reader: &mut dyn Read| {
                                    if cancel.is_cancelled() {
                                        loop_err = Some(OxideError::Cancelled);
                                        return Ok(false);
                                    }
                                    let file_idx = first_idx + local_cursor;
                                    local_cursor += 1;
                                    let Some(final_path) =
                                        dest_ref.get(file_idx).and_then(|p| p.as_ref())
                                    else {
                                        return Ok(true);
                                    };
                                    let step = (|| -> Result<SzWritePayload> {
                                        if entry.size <= IN_MEM_EXTRACT_MAX_BYTES {
                                            budget_ref.consume(entry.size)?;
                                            let mut data = Vec::with_capacity(entry.size as usize);
                                            data_reader.read_to_end(&mut data)?;
                                            if data.len() as u64 > entry.size {
                                                budget_ref
                                                    .consume(data.len() as u64 - entry.size)?;
                                            }
                                            Ok(SzWritePayload::File {
                                                name: entry.name().to_string(),
                                                path: final_path.clone(),
                                                data,
                                            })
                                        } else {
                                            let mut out = BufWriter::with_capacity(
                                                256 * 1024,
                                                File::create(final_path)?,
                                            );
                                            let n = copy_limited_with_buf(
                                                data_reader,
                                                &mut out,
                                                &mut copy_buf,
                                                budget_ref,
                                                cancel,
                                            )?;
                                            out.flush()?;
                                            Ok(SzWritePayload::AlreadyWritten {
                                                name: entry.name().to_string(),
                                                bytes: n,
                                            })
                                        }
                                    })();
                                    match step {
                                        Ok(payload) => {
                                            if tx_w.send(Ok(payload)).is_err() {
                                                return Ok(false);
                                            }
                                        }
                                        Err(e) => {
                                            loop_err = Some(e);
                                            return Ok(false);
                                        }
                                    }
                                    Ok(true)
                                },
                            )
                            .map_err(map_sz_error)?;
                            Ok(())
                        })();

                        if let Some(e) = loop_err {
                            let _ = tx_w.send(Err(e));
                            return;
                        }
                        if let Err(e) = decode_res {
                            let _ = tx_w.send(Err(e));
                            return;
                        }
                    }
                });
            }
            drop(tx);

            for msg in rx {
                match msg {
                    Ok(SzWritePayload::File { name, path, data }) => {
                        if let Err(e) = File::create(&path).and_then(|mut f| f.write_all(&data)) {
                            first_err.get_or_insert(OxideError::Io(e));
                            cancel.cancel();
                            continue;
                        }
                        bytes_out += data.len() as u64;
                        done += 1;
                        if let Some(ref cb) = progress {
                            cb(ProgressEvent {
                                current_file: name,
                                entries_done: done,
                                entries_total: total,
                                bytes_processed: bytes_out,
                                bytes_total,
                            });
                        }
                    }
                    Ok(SzWritePayload::AlreadyWritten { name, bytes }) => {
                        bytes_out += bytes;
                        done += 1;
                        if let Some(ref cb) = progress {
                            cb(ProgressEvent {
                                current_file: name,
                                entries_done: done,
                                entries_total: total,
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

        return Ok(OperationSummary {
            format: ArchiveFormat::SevenZ,
            entries_processed: matched,
            bytes_in: archive_len,
            bytes_out,
            elapsed_ms: start.elapsed().as_millis(),
            output_path: root.display().to_string(),
        });
    }

    // Standard single-block (multi-threaded LZMA2 decode enabled) or selective extraction path.
    let mut copy_buf = vec![0u8; 256 * 1024];
    let mut done = 0usize;
    let mut matched = 0usize;
    let mut bytes_out = 0u64;
    let mut loop_err: Option<OxideError> = None;

    let res = reader.for_each_entries(|entry, data_reader| {
        if cancel.is_cancelled() {
            loop_err = Some(OxideError::Cancelled);
            return Ok(false);
        }
        done += 1;
        if selected.is_some_and(|s| !matches_any_target(entry.name(), s)) {
            return Ok(true);
        }
        matched += 1;
        let step = (|| -> Result<()> {
            let rel = sanitize_archive_path(entry.name())?;
            let Some(rel) = (if selected.is_some() {
                Some(rel)
            } else {
                strip_leading_components(&rel, options.strip_components)
            }) else {
                return Ok(());
            };
            if rel.as_os_str().is_empty() {
                return Ok(());
            }
            if entry.is_directory() {
                if !flatten {
                    let target = path_cache.resolve_safe(&rel)?;
                    fs::create_dir_all(&target)?;
                }
            } else {
                let target = if flatten {
                    let Some(fname) = rel.file_name() else {
                        return Ok(());
                    };
                    path_cache.resolve_safe(Path::new(fname))?
                } else {
                    path_cache.resolve_safe(&rel)?
                };
                if let Some(parent) = target.parent() {
                    if !parent.as_os_str().is_empty() && !parent.exists() {
                        fs::create_dir_all(parent)?;
                    }
                }
                let Some(final_path) = path_cache.resolve_overwrite(&target, options.overwrite)?
                else {
                    return Ok(());
                };
                if entry.size <= IN_MEM_EXTRACT_MAX_BYTES {
                    budget.consume(entry.size)?;
                    let mut data = Vec::with_capacity(entry.size as usize);
                    data_reader.read_to_end(&mut data)?;
                    if data.len() as u64 > entry.size {
                        budget.consume(data.len() as u64 - entry.size)?;
                    }
                    File::create(&final_path)?.write_all(&data)?;
                    bytes_out += data.len() as u64;
                } else {
                    let mut out = BufWriter::with_capacity(256 * 1024, File::create(&final_path)?);
                    let n = copy_limited_with_buf(
                        data_reader,
                        &mut out,
                        &mut copy_buf,
                        &budget,
                        cancel,
                    )?;
                    out.flush()?;
                    bytes_out += n;
                }
            }
            if let Some(ref cb) = progress {
                cb(ProgressEvent {
                    current_file: entry.name().to_string(),
                    entries_done: done,
                    entries_total: total,
                    bytes_processed: bytes_out,
                    bytes_total,
                });
            }
            Ok(())
        })();

        match step {
            Ok(()) => Ok(true),
            Err(e) => {
                loop_err = Some(e);
                Ok(false)
            }
        }
    });

    if let Some(e) = loop_err {
        return Err(e);
    }
    res.map_err(map_sz_error)?;

    if let Some(sel) = selected {
        if matched == 0 {
            return Err(OxideError::EntryNotFound(sel.join(", ")));
        }
    }

    Ok(OperationSummary {
        format: ArchiveFormat::SevenZ,
        entries_processed: matched,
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
    let pw = make_password(password);
    let ram_archive = if archive_len <= MAX_RAM_ARCHIVE_BYTES {
        Some(fs::read(archive_path)?)
    } else {
        None
    };
    let threads = effective_threads(0);
    let source = if let Some(ref bytes) = ram_archive {
        SzSource::Ram(Cursor::new(bytes.as_slice()))
    } else {
        SzSource::File(BufReader::with_capacity(
            256 * 1024,
            File::open(archive_path)?,
        ))
    };
    let mut reader = ArchiveReader::new(source, pw.clone()).map_err(map_sz_error)?;
    reader.set_thread_count(threads as u32);
    let total = reader.archive().files.len();
    let block_count = reader.archive().blocks.len();
    let budget = BudgetTracker::new(u64::MAX);

    if block_count >= 2 && threads > 1 {
        let archive = reader.archive();
        let workers = threads.min(8).min(block_count).max(1);
        let chunk_size = block_count.div_ceil(workers);
        let block_indices: Vec<usize> = (0..block_count).collect();
        let done_counter = AtomicUsize::new(0);
        let verified_counter = AtomicU64::new(0);
        let mut first_err: Option<OxideError> = None;

        std::thread::scope(|scope| {
            let mut handles = Vec::new();
            for chunk in block_indices.chunks(chunk_size) {
                let ram_ref = ram_archive.as_deref();
                let budget_ref = &budget;
                let pw_ref = &pw;
                let done_ref = &done_counter;
                let ver_ref = &verified_counter;
                let prog_ref = progress.as_ref();
                handles.push(scope.spawn(move || -> Result<()> {
                    let mut copy_buf = vec![0u8; 256 * 1024];
                    let mut sink = io::sink();
                    for &block_idx in chunk {
                        cancel.check()?;
                        let mut loop_err: Option<OxideError> = None;
                        let mut cb = |entry: &SzEntry, data_reader: &mut dyn Read| {
                            if cancel.is_cancelled() {
                                loop_err = Some(OxideError::Cancelled);
                                return Ok(false);
                            }
                            let n = if entry.is_directory() {
                                0
                            } else {
                                match copy_limited_with_buf(
                                    data_reader,
                                    &mut sink,
                                    &mut copy_buf,
                                    budget_ref,
                                    cancel,
                                ) {
                                    Ok(v) => v,
                                    Err(e) => {
                                        loop_err = Some(e);
                                        return Ok(false);
                                    }
                                }
                            };
                            let done = done_ref.fetch_add(1, Ordering::Relaxed) + 1;
                            let verified = ver_ref.fetch_add(n, Ordering::Relaxed) + n;
                            if let Some(p) = prog_ref {
                                p(ProgressEvent {
                                    current_file: entry.name().to_string(),
                                    entries_done: done,
                                    entries_total: total,
                                    bytes_processed: verified,
                                    bytes_total: 0,
                                });
                            }
                            Ok(true)
                        };
                        let res = {
                            let mut src = if let Some(bytes) = ram_ref {
                                SzSource::Ram(Cursor::new(bytes))
                            } else {
                                SzSource::File(BufReader::with_capacity(
                                    256 * 1024,
                                    File::open(archive_path)?,
                                ))
                            };
                            BlockDecoder::new(1, block_idx, archive, pw_ref, &mut src)
                                .for_each_entries(&mut cb)
                        };
                        if let Some(e) = loop_err {
                            return Err(e);
                        }
                        res.map_err(map_sz_error)?;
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
                            "7Z test worker panicked".to_string(),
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
            format: ArchiveFormat::SevenZ,
            entries_tested: total,
            bytes_verified: verified_counter.load(Ordering::Relaxed),
            ok: true,
        });
    }

    let mut copy_buf = vec![0u8; 256 * 1024];
    let mut done = 0usize;
    let mut verified = 0u64;
    let mut sink = io::sink();
    let mut loop_err: Option<OxideError> = None;

    let res = reader.for_each_entries(|entry, data_reader| {
        if cancel.is_cancelled() {
            loop_err = Some(OxideError::Cancelled);
            return Ok(false);
        }
        done += 1;
        if !entry.is_directory() {
            match copy_limited_with_buf(data_reader, &mut sink, &mut copy_buf, &budget, cancel) {
                Ok(n) => verified += n,
                Err(e) => {
                    loop_err = Some(e);
                    return Ok(false);
                }
            }
        }
        if let Some(ref cb) = progress {
            cb(ProgressEvent {
                current_file: entry.name().to_string(),
                entries_done: done,
                entries_total: total,
                bytes_processed: verified,
                bytes_total: 0,
            });
        }
        Ok(true)
    });

    if let Some(e) = loop_err {
        return Err(e);
    }
    res.map_err(map_sz_error)?;

    Ok(TestResult {
        format: ArchiveFormat::SevenZ,
        entries_tested: done,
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
    let f = BufReader::with_capacity(256 * 1024, File::open(archive_path)?);
    let mut reader =
        ArchiveReader::new(SzSource::File(f), make_password(password)).map_err(map_sz_error)?;
    reader.set_thread_count(effective_threads(0) as u32);
    let mut found: Option<Vec<u8>> = None;

    let res = reader.for_each_entries(|entry, data_reader| {
        if !entry.is_directory() && normalize_entry_path(entry.name()) == norm {
            let mut buf = Vec::new();
            data_reader
                .take(max_bytes as u64)
                .read_to_end(&mut buf)
                .map_err(|e| SevenZError::Io(e, std::borrow::Cow::Borrowed("")))?;
            found = Some(buf);
            return Ok(false);
        }
        Ok(true)
    });
    res.map_err(map_sz_error)?;
    found.ok_or_else(|| OxideError::EntryNotFound(entry_path.to_string()))
}

//! Clean-room parallel multi-block `.oxz` container format.
//!
//! Layout:
//! - Header (16 bytes): `b"OXZ\0"` | version `u16` (1) | flags `u16` (0) | chunk_size `u32` | entry_count `u32`
//! - Chunk table records (concatenated compressed chunks)
//! - Entry index table (serialized at end for streaming creation + O(1) random access preview)
//! - Trailer (44 bytes): index_offset `u64` | `b"OXZE"` | blake3_of_body `[u8; 32]`

use crate::codec::lzss_huffman::{compress_block, decompress_block};
use crate::error::{OxideError, Result};
use crate::format::ArchiveFormat;
use crate::options::{
    effective_threads, is_incompressible_extension, ArchiveEntry, CancelToken, CompressOptions,
    ExtractOptions, OperationSummary, ProgressCallback, ProgressEvent, TestResult,
};
use crate::security::{
    normalize_entry_path, resolve_overwrite_path, resolve_safe_destination_with_canon,
    sanitize_archive_path, strip_leading_components, BudgetTracker,
};
use crate::smart_extract::determine_extract_root;
use crate::walk::collect_inputs;
use rayon::prelude::*;
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::Instant;

const MAGIC: &[u8; 4] = b"OXZ\0";
const TRAILER_MAGIC: &[u8; 4] = b"OXZE";
const VERSION: u16 = 1;
const CHUNK_SIZE: usize = 256 * 1024;
const MAX_CHUNK_RAW_BYTES: u32 = 64 * 1024 * 1024;
const MAX_CHUNK_PACKED_BYTES: u32 = 64 * 1024 * 1024;
const HEADER_LEN: u64 = 16;
const TRAILER_LEN: u64 = 8 + 4 + 32;

struct ChunkMeta {
    offset: u64,
    raw_len: u32,
    packed_len: u32,
    hash: [u8; 32],
}

struct OxzEntry {
    path: String,
    is_dir: bool,
    size: u64,
    compressed_size: u64,
    modified: Option<i64>,
    chunk_start: u32,
    chunk_count: u32,
}

struct OxzIndex {
    entries: Vec<OxzEntry>,
    chunks: Vec<ChunkMeta>,
}

fn read_u16(r: &mut impl Read) -> Result<u16> {
    let mut b = [0u8; 2];
    r.read_exact(&mut b)?;
    Ok(u16::from_le_bytes(b))
}

fn read_u32(r: &mut impl Read) -> Result<u32> {
    let mut b = [0u8; 4];
    r.read_exact(&mut b)?;
    Ok(u32::from_le_bytes(b))
}

fn read_u64(r: &mut impl Read) -> Result<u64> {
    let mut b = [0u8; 8];
    r.read_exact(&mut b)?;
    Ok(u64::from_le_bytes(b))
}

fn read_i64(r: &mut impl Read) -> Result<i64> {
    let mut b = [0u8; 8];
    r.read_exact(&mut b)?;
    Ok(i64::from_le_bytes(b))
}

fn read_index(path: &Path, verify_whole_archive: bool) -> Result<(File, OxzIndex)> {
    let mut file = File::open(path)?;
    let file_len = file.metadata()?.len();
    if file_len < HEADER_LEN + TRAILER_LEN {
        return Err(OxideError::CorruptedArchive(
            "OXZ file is too small to contain header and trailer".to_string(),
        ));
    }

    let mut magic = [0u8; 4];
    file.read_exact(&mut magic)?;
    if &magic != MAGIC {
        return Err(OxideError::CorruptedArchive(
            "Invalid OXZ magic".to_string(),
        ));
    }
    let version = read_u16(&mut file)?;
    if version != VERSION {
        return Err(OxideError::UnsupportedFormat(format!(
            "Unsupported OXZ version {version}"
        )));
    }
    let _flags = read_u16(&mut file)?;
    let _chunk_size = read_u32(&mut file)?;
    let _header_entries = read_u32(&mut file)?;

    file.seek(SeekFrom::End(-(TRAILER_LEN as i64)))?;
    let index_offset = read_u64(&mut file)?;
    let mut tmagic = [0u8; 4];
    file.read_exact(&mut tmagic)?;
    if &tmagic != TRAILER_MAGIC {
        return Err(OxideError::CorruptedArchive(
            "Invalid OXZ trailer magic".to_string(),
        ));
    }
    let mut expected_digest = [0u8; 32];
    file.read_exact(&mut expected_digest)?;

    if index_offset < HEADER_LEN || index_offset >= file_len - TRAILER_LEN {
        return Err(OxideError::CorruptedArchive(
            "OXZ index offset out of bounds".to_string(),
        ));
    }

    if verify_whole_archive {
        // Verify whole-archive BLAKE3 hash (header + chunks + index).
        file.seek(SeekFrom::Start(0))?;
        let body_len = file_len - TRAILER_LEN;
        let mut hasher = blake3::Hasher::new();
        let mut remaining = body_len;
        let mut buf = vec![0u8; 128 * 1024];
        while remaining > 0 {
            let to_read = remaining.min(buf.len() as u64) as usize;
            file.read_exact(&mut buf[..to_read])?;
            hasher.update(&buf[..to_read]);
            remaining -= to_read as u64;
        }
        if hasher.finalize().as_bytes() != &expected_digest {
            return Err(OxideError::CorruptedArchive(
                "OXZ archive integrity hash mismatch".to_string(),
            ));
        }
    }

    // Parse index table with strict bounds checks before allocation.
    let index_bytes = (file_len - TRAILER_LEN).saturating_sub(index_offset);
    file.seek(SeekFrom::Start(index_offset))?;
    let chunk_count = read_u32(&mut file)? as usize;
    if (chunk_count as u64).saturating_mul(48) > index_bytes {
        return Err(OxideError::CorruptedArchive(
            "OXZ chunk table exceeds index section bounds".to_string(),
        ));
    }
    let mut chunks = Vec::with_capacity(chunk_count.min(1_000_000));
    for _ in 0..chunk_count {
        let offset = read_u64(&mut file)?;
        let raw_len = read_u32(&mut file)?;
        let packed_len = read_u32(&mut file)?;
        let mut hash = [0u8; 32];
        file.read_exact(&mut hash)?;
        if raw_len > MAX_CHUNK_RAW_BYTES || packed_len > MAX_CHUNK_PACKED_BYTES {
            return Err(OxideError::CorruptedArchive(
                "OXZ chunk size exceeds maximum allowed limit".to_string(),
            ));
        }
        if offset.saturating_add(packed_len as u64) > index_offset {
            return Err(OxideError::CorruptedArchive(
                "OXZ chunk bounds exceed archive body".to_string(),
            ));
        }
        chunks.push(ChunkMeta {
            offset,
            raw_len,
            packed_len,
            hash,
        });
    }

    let entry_count = read_u32(&mut file)? as usize;
    if (entry_count as u64).saturating_mul(29) > index_bytes {
        return Err(OxideError::CorruptedArchive(
            "OXZ entry table exceeds index section bounds".to_string(),
        ));
    }
    let mut entries = Vec::with_capacity(entry_count.min(1_000_000));
    for _ in 0..entry_count {
        let path_len = read_u32(&mut file)? as usize;
        if path_len > 65_536 {
            return Err(OxideError::CorruptedArchive(
                "OXZ entry path exceeds maximum allowed length".to_string(),
            ));
        }
        let mut pbytes = vec![0u8; path_len];
        file.read_exact(&mut pbytes)?;
        let path = String::from_utf8(pbytes)
            .map_err(|_| OxideError::CorruptedArchive("Invalid UTF-8 path in OXZ".to_string()))?;
        let mut flags = [0u8; 1];
        file.read_exact(&mut flags)?;
        let is_dir = (flags[0] & 1) != 0;
        let has_mod = (flags[0] & 2) != 0;
        let size = read_u64(&mut file)?;
        let compressed_size = read_u64(&mut file)?;
        let modified = if has_mod {
            Some(read_i64(&mut file)?)
        } else {
            None
        };
        let chunk_start = read_u32(&mut file)?;
        let e_chunk_count = read_u32(&mut file)?;
        if (chunk_start as usize).saturating_add(e_chunk_count as usize) > chunks.len() {
            return Err(OxideError::CorruptedArchive(
                "OXZ entry chunk references out of range".to_string(),
            ));
        }
        entries.push(OxzEntry {
            path,
            is_dir,
            size,
            compressed_size,
            modified,
            chunk_start,
            chunk_count: e_chunk_count,
        });
    }

    Ok((file, OxzIndex { entries, chunks }))
}

#[allow(clippy::too_many_arguments)]
fn flush_oxz_batch(
    pool: &rayon::ThreadPool,
    pending: &mut Vec<(usize, bool, Vec<u8>)>,
    level: u8,
    write_hashed: &mut impl FnMut(&[u8]) -> Result<()>,
    cursor: &mut u64,
    all_chunks: &mut Vec<ChunkMeta>,
    oxz_entries: &mut [OxzEntry],
    bytes_processed: &mut u64,
    bytes_total: u64,
    entries_total: usize,
    progress: Option<&ProgressCallback>,
) -> Result<()> {
    if pending.is_empty() {
        return Ok(());
    }
    let batch = std::mem::take(pending);
    let packed_batch: Vec<(usize, u32, [u8; 32], Vec<u8>)> = pool.install(|| {
        batch
            .par_iter()
            .map(|(entry_idx, force_store, raw)| {
                let hash = *blake3::hash(raw).as_bytes();
                let eff_level = if *force_store { 0 } else { level };
                let packed = compress_block(raw, eff_level);
                (*entry_idx, raw.len() as u32, hash, packed)
            })
            .collect()
    });

    let mut last_entry_idx = 0usize;
    for (entry_idx, raw_len, hash, packed) in packed_batch {
        let packed_len = packed.len() as u32;
        write_hashed(&packed)?;
        let chunk_idx = all_chunks.len() as u32;
        all_chunks.push(ChunkMeta {
            offset: *cursor,
            raw_len,
            packed_len,
            hash,
        });
        let e = &mut oxz_entries[entry_idx];
        if e.chunk_count == 0 {
            e.chunk_start = chunk_idx;
        }
        e.chunk_count += 1;
        e.compressed_size = e.compressed_size.saturating_add(packed_len as u64);
        *cursor += packed_len as u64;
        *bytes_processed = bytes_processed.saturating_add(raw_len as u64);
        last_entry_idx = entry_idx;
    }

    if let Some(cb) = progress {
        cb(ProgressEvent {
            current_file: oxz_entries[last_entry_idx].path.clone(),
            entries_done: last_entry_idx + 1,
            entries_total,
            bytes_processed: *bytes_processed,
            bytes_total,
        });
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
    let level = options.level.min(9);
    let threads = effective_threads(options.threads);

    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .build()
        .map_err(|e| OxideError::Codec(format!("Failed to create thread pool: {e}")))?;

    if let Some(parent) = output.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }

    let mut out = BufWriter::with_capacity(256 * 1024, File::create(output)?);
    let mut hasher = blake3::Hasher::new();

    let mut write_hashed = |data: &[u8]| -> Result<()> {
        out.write_all(data)?;
        hasher.update(data);
        Ok(())
    };

    // Write 16-byte header.
    let mut hdr = Vec::with_capacity(16);
    hdr.extend_from_slice(MAGIC);
    hdr.extend_from_slice(&VERSION.to_le_bytes());
    hdr.extend_from_slice(&0u16.to_le_bytes());
    hdr.extend_from_slice(&(CHUNK_SIZE as u32).to_le_bytes());
    hdr.extend_from_slice(&(entries.len() as u32).to_le_bytes());
    write_hashed(&hdr)?;

    let mut cursor: u64 = HEADER_LEN;
    let mut all_chunks: Vec<ChunkMeta> = Vec::new();
    let mut oxz_entries: Vec<OxzEntry> = entries
        .iter()
        .map(|entry| OxzEntry {
            path: entry.archive_path.clone(),
            is_dir: entry.is_dir,
            size: entry.size,
            compressed_size: 0,
            modified: entry.modified,
            chunk_start: 0,
            chunk_count: 0,
        })
        .collect();
    let mut bytes_processed: u64 = 0;

    // Cross-file parallel chunk batching keeps all CPU cores busy even for folders of many small files.
    let batch_limit = (threads * 2).max(4);
    let mut pending: Vec<(usize, bool, Vec<u8>)> = Vec::with_capacity(batch_limit);

    for (idx, entry) in entries.iter().enumerate() {
        cancel.check()?;
        if entry.is_dir || entry.size == 0 {
            continue;
        }
        let force_store =
            options.auto_store_incompressible && is_incompressible_extension(&entry.archive_path);
        let mut f = File::open(&entry.disk_path)?;
        loop {
            cancel.check()?;
            let mut buf = vec![0u8; CHUNK_SIZE];
            let mut filled = 0usize;
            while filled < CHUNK_SIZE {
                let n = f.read(&mut buf[filled..])?;
                if n == 0 {
                    break;
                }
                filled += n;
            }
            if filled == 0 {
                break;
            }
            buf.truncate(filled);
            pending.push((idx, force_store, buf));
            if pending.len() >= batch_limit {
                flush_oxz_batch(
                    &pool,
                    &mut pending,
                    level,
                    &mut write_hashed,
                    &mut cursor,
                    &mut all_chunks,
                    &mut oxz_entries,
                    &mut bytes_processed,
                    bytes_total,
                    entries.len(),
                    progress.as_ref(),
                )?;
            }
        }
    }

    flush_oxz_batch(
        &pool,
        &mut pending,
        level,
        &mut write_hashed,
        &mut cursor,
        &mut all_chunks,
        &mut oxz_entries,
        &mut bytes_processed,
        bytes_total,
        entries.len(),
        progress.as_ref(),
    )?;

    // Write index table.
    let index_offset = cursor;
    let mut index_buf = Vec::new();
    index_buf.extend_from_slice(&(all_chunks.len() as u32).to_le_bytes());
    for c in &all_chunks {
        index_buf.extend_from_slice(&c.offset.to_le_bytes());
        index_buf.extend_from_slice(&c.raw_len.to_le_bytes());
        index_buf.extend_from_slice(&c.packed_len.to_le_bytes());
        index_buf.extend_from_slice(&c.hash);
    }
    index_buf.extend_from_slice(&(oxz_entries.len() as u32).to_le_bytes());
    for e in &oxz_entries {
        let pbytes = e.path.as_bytes();
        index_buf.extend_from_slice(&(pbytes.len() as u32).to_le_bytes());
        index_buf.extend_from_slice(pbytes);
        let mut flags = 0u8;
        if e.is_dir {
            flags |= 1;
        }
        if e.modified.is_some() {
            flags |= 2;
        }
        index_buf.push(flags);
        index_buf.extend_from_slice(&e.size.to_le_bytes());
        index_buf.extend_from_slice(&e.compressed_size.to_le_bytes());
        if let Some(m) = e.modified {
            index_buf.extend_from_slice(&m.to_le_bytes());
        }
        index_buf.extend_from_slice(&e.chunk_start.to_le_bytes());
        index_buf.extend_from_slice(&e.chunk_count.to_le_bytes());
    }
    write_hashed(&index_buf)?;

    // Write trailer (not hashed itself).
    let digest = hasher.finalize();
    out.write_all(&index_offset.to_le_bytes())?;
    out.write_all(TRAILER_MAGIC)?;
    out.write_all(digest.as_bytes())?;
    out.flush()?;

    let out_size = fs::metadata(output)?.len();
    Ok(OperationSummary {
        format: ArchiveFormat::Oxz,
        entries_processed: oxz_entries.len(),
        bytes_in: bytes_total,
        bytes_out: out_size,
        elapsed_ms: start.elapsed().as_millis(),
        output_path: output.display().to_string(),
    })
}

pub fn list(path: &Path) -> Result<Vec<ArchiveEntry>> {
    let (_, index) = read_index(path, false)?;
    Ok(index
        .entries
        .into_iter()
        .map(|e| ArchiveEntry {
            path: e.path,
            is_dir: e.is_dir,
            size: e.size,
            compressed_size: e.compressed_size,
            modified: e.modified,
            encrypted: false,
            method: "OXZ-LZSS+Huff".to_string(),
        })
        .collect())
}

fn read_and_decompress_chunks(
    file: &mut File,
    chunks: &[ChunkMeta],
    start: u32,
    count: u32,
    budget: &BudgetTracker,
    cancel: &CancelToken,
    parallel: bool,
) -> Result<Vec<Vec<u8>>> {
    let s = start as usize;
    let e = s
        .checked_add(count as usize)
        .ok_or_else(|| OxideError::CorruptedArchive("OXZ chunk range overflow".to_string()))?;
    let chunk_slice = chunks
        .get(s..e)
        .ok_or_else(|| OxideError::CorruptedArchive("OXZ chunk range out of bounds".to_string()))?;
    let mut raw_packed = Vec::with_capacity(chunk_slice.len());
    for meta in chunk_slice {
        cancel.check()?;
        budget.consume(meta.raw_len as u64)?;
        file.seek(SeekFrom::Start(meta.offset))?;
        let mut buf = vec![0u8; meta.packed_len as usize];
        file.read_exact(&mut buf)?;
        raw_packed.push((meta.raw_len as usize, meta.hash, buf));
    }

    if parallel && raw_packed.len() > 1 {
        raw_packed
            .par_iter()
            .map(|(raw_len, expected_hash, packed)| {
                cancel.check()?;
                let data = decompress_block(packed, *raw_len)?;
                if blake3::hash(&data).as_bytes() != expected_hash {
                    return Err(OxideError::CorruptedArchive(
                        "OXZ chunk BLAKE3 checksum mismatch".to_string(),
                    ));
                }
                Ok(data)
            })
            .collect()
    } else {
        let mut out = Vec::with_capacity(raw_packed.len());
        for (raw_len, expected_hash, packed) in raw_packed {
            cancel.check()?;
            let data = decompress_block(&packed, raw_len)?;
            if blake3::hash(&data).as_bytes() != &expected_hash {
                return Err(OxideError::CorruptedArchive(
                    "OXZ chunk BLAKE3 checksum mismatch".to_string(),
                ));
            }
            out.push(data);
        }
        Ok(out)
    }
}

fn matches_any_target(entry_path: &str, targets: &[String]) -> bool {
    let norm = normalize_entry_path(entry_path);
    targets.iter().any(|raw| {
        let t = normalize_entry_path(raw);
        !t.is_empty() && (norm == t || norm.starts_with(&format!("{t}/")))
    })
}

struct OxzFileTask {
    entry_idx: usize,
    final_path: PathBuf,
}

pub fn extract_selected(
    archive: &Path,
    selected: Option<&[String]>,
    flatten: bool,
    dest: &Path,
    options: &ExtractOptions,
    progress: Option<ProgressCallback>,
    cancel: &CancelToken,
) -> Result<OperationSummary> {
    let start = Instant::now();
    let (mut file, index) = read_index(archive, false)?;
    if index.entries.len() > options.max_entries {
        return Err(OxideError::TooManyEntries {
            limit: options.max_entries,
        });
    }

    let entry_paths: Vec<String> = index.entries.iter().map(|e| e.path.clone()).collect();
    let root = if selected.is_none() && options.smart_extract {
        determine_extract_root(dest, archive, &entry_paths, true)
    } else {
        dest.to_path_buf()
    };
    fs::create_dir_all(&root)?;
    let canon_root = fs::canonicalize(&root)?;

    let mut dirs_to_create: BTreeSet<PathBuf> = BTreeSet::new();
    let mut file_tasks: Vec<OxzFileTask> = Vec::new();
    let mut matched_entries = 0usize;
    let mut bytes_total = 0u64;

    for (idx, entry) in index.entries.iter().enumerate() {
        cancel.check()?;
        if selected.is_some_and(|s| !matches_any_target(&entry.path, s)) {
            continue;
        }
        matched_entries += 1;
        let rel = sanitize_archive_path(&entry.path)?;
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

        if entry.is_dir {
            if !flatten {
                let target = resolve_safe_destination_with_canon(&root, &canon_root, &rel)?;
                dirs_to_create.insert(target);
            }
            continue;
        }

        bytes_total = bytes_total.saturating_add(entry.size);
        let target = if flatten {
            let Some(fname) = rel.file_name() else {
                continue;
            };
            resolve_safe_destination_with_canon(&root, &canon_root, Path::new(fname))?
        } else {
            resolve_safe_destination_with_canon(&root, &canon_root, &rel)?
        };
        if let Some(parent) = target.parent() {
            dirs_to_create.insert(parent.to_path_buf());
        }
        let Some(final_path) = resolve_overwrite_path(&target, options.overwrite)? else {
            continue;
        };
        file_tasks.push(OxzFileTask {
            entry_idx: idx,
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
    let task_count = file_tasks.len();
    let mut bytes_out: u64 = 0;

    if task_count >= 2 && effective_threads(0) > 1 {
        let done_counter = AtomicUsize::new(0);
        let bytes_counter = AtomicU64::new(0);
        let workers = effective_threads(0)
            .min(8)
            .min(task_count.div_ceil(4))
            .max(1);
        let chunk_size = task_count.div_ceil(workers);

        file_tasks
            .par_chunks(chunk_size)
            .try_for_each(|chunk| -> Result<()> {
                let mut local_file = File::open(archive)?;
                for task in chunk {
                    cancel.check()?;
                    let entry = &index.entries[task.entry_idx];
                    let chunks = read_and_decompress_chunks(
                        &mut local_file,
                        &index.chunks,
                        entry.chunk_start,
                        entry.chunk_count,
                        &budget,
                        cancel,
                        false,
                    )?;
                    let mut out =
                        BufWriter::with_capacity(64 * 1024, File::create(&task.final_path)?);
                    let mut written = 0u64;
                    for c in chunks {
                        out.write_all(&c)?;
                        written += c.len() as u64;
                    }
                    out.flush()?;
                    let done = done_counter.fetch_add(1, Ordering::Relaxed) + 1;
                    let total_written =
                        bytes_counter.fetch_add(written, Ordering::Relaxed) + written;
                    if let Some(ref cb) = progress {
                        cb(ProgressEvent {
                            current_file: entry.path.clone(),
                            entries_done: done,
                            entries_total: task_count,
                            bytes_processed: total_written,
                            bytes_total,
                        });
                    }
                }
                Ok(())
            })?;
        bytes_out = bytes_counter.load(Ordering::Relaxed);
    } else {
        for (idx, task) in file_tasks.iter().enumerate() {
            cancel.check()?;
            let entry = &index.entries[task.entry_idx];
            let chunks = read_and_decompress_chunks(
                &mut file,
                &index.chunks,
                entry.chunk_start,
                entry.chunk_count,
                &budget,
                cancel,
                true,
            )?;
            let mut out = BufWriter::with_capacity(64 * 1024, File::create(&task.final_path)?);
            for chunk in chunks {
                out.write_all(&chunk)?;
                bytes_out += chunk.len() as u64;
            }
            out.flush()?;
            if let Some(ref cb) = progress {
                cb(ProgressEvent {
                    current_file: entry.path.clone(),
                    entries_done: idx + 1,
                    entries_total: task_count,
                    bytes_processed: bytes_out,
                    bytes_total,
                });
            }
        }
    }

    Ok(OperationSummary {
        format: ArchiveFormat::Oxz,
        entries_processed: matched_entries,
        bytes_in: fs::metadata(archive)?.len(),
        bytes_out,
        elapsed_ms: start.elapsed().as_millis(),
        output_path: root.display().to_string(),
    })
}

pub fn extract(
    archive: &Path,
    dest: &Path,
    options: &ExtractOptions,
    progress: Option<ProgressCallback>,
    cancel: &CancelToken,
) -> Result<OperationSummary> {
    extract_selected(archive, None, false, dest, options, progress, cancel)
}

pub fn test_archive(
    archive: &Path,
    progress: Option<ProgressCallback>,
    cancel: &CancelToken,
) -> Result<TestResult> {
    let (mut file, index) = read_index(archive, true)?;
    let budget = BudgetTracker::new(u64::MAX);
    let bytes_total: u64 = index.entries.iter().map(|e| e.size).sum();
    let mut verified: u64 = 0;

    for (idx, entry) in index.entries.iter().enumerate() {
        cancel.check()?;
        if !entry.is_dir && entry.chunk_count > 0 {
            let chunks = read_and_decompress_chunks(
                &mut file,
                &index.chunks,
                entry.chunk_start,
                entry.chunk_count,
                &budget,
                cancel,
                true,
            )?;
            verified += chunks.iter().map(|c| c.len() as u64).sum::<u64>();
        }
        if let Some(ref cb) = progress {
            cb(ProgressEvent {
                current_file: entry.path.clone(),
                entries_done: idx + 1,
                entries_total: index.entries.len(),
                bytes_processed: verified,
                bytes_total,
            });
        }
    }

    Ok(TestResult {
        format: ArchiveFormat::Oxz,
        entries_tested: index.entries.len(),
        bytes_verified: verified,
        ok: true,
    })
}

/// Instant O(1) random-access read of a single entry (up to `max_bytes`).
pub fn read_entry_bytes(archive: &Path, entry_path: &str, max_bytes: usize) -> Result<Vec<u8>> {
    let (mut file, index) = read_index(archive, false)?;
    let norm = normalize_entry_path(entry_path);
    let Some(entry) = index
        .entries
        .iter()
        .find(|e| !e.is_dir && normalize_entry_path(&e.path) == norm)
    else {
        return Err(OxideError::EntryNotFound(entry_path.to_string()));
    };

    let mut result = Vec::with_capacity((entry.size as usize).min(max_bytes));
    let s = entry.chunk_start as usize;
    let e = s
        .checked_add(entry.chunk_count as usize)
        .ok_or_else(|| OxideError::CorruptedArchive("OXZ chunk range overflow".to_string()))?;
    let chunk_slice = index
        .chunks
        .get(s..e)
        .ok_or_else(|| OxideError::CorruptedArchive("OXZ chunk range out of bounds".to_string()))?;
    for meta in chunk_slice {
        if result.len() >= max_bytes {
            break;
        }
        if meta.raw_len > MAX_CHUNK_RAW_BYTES {
            return Err(OxideError::CorruptedArchive(
                "OXZ chunk size exceeds maximum allowed limit".to_string(),
            ));
        }
        file.seek(SeekFrom::Start(meta.offset))?;
        let mut buf = vec![0u8; meta.packed_len as usize];
        file.read_exact(&mut buf)?;
        let decoded = decompress_block(&buf, meta.raw_len as usize)?;
        if blake3::hash(&decoded).as_bytes() != &meta.hash {
            return Err(OxideError::CorruptedArchive(
                "OXZ chunk BLAKE3 checksum mismatch".to_string(),
            ));
        }
        let take = (max_bytes - result.len()).min(decoded.len());
        result.extend_from_slice(&decoded[..take]);
    }
    Ok(result)
}

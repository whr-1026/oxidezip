//! Clean-room parallel multi-block `.oxz` container format.
//!
//! Layout:
//! - Header (16 bytes): `b"OXZ\0"` | version `u16` (1) | flags `u16` (0) | chunk_size `u32` | entry_count `u32`
//! - Chunk table records (concatenated compressed chunks)
//! - Entry index table (serialized at end for streaming creation + O(1) random access preview)
//! - Trailer (44 bytes): index_offset `u64` | `b"OXZE"` | blake3_of_body `[u8; 32]`

use crate::codec::lzss_huffman::{compress_block_with_scratch, decompress_block, LzssScratch};
use crate::error::{OxideError, Result};
use crate::format::ArchiveFormat;
use crate::options::{
    effective_threads, is_incompressible_extension, run_in_pool, ArchiveEntry, CancelToken,
    CompressOptions, ExtractOptions, OperationSummary, ProgressCallback, ProgressEvent, TestResult,
};
use crate::security::{
    normalize_entry_path, sanitize_archive_path, strip_leading_components, BudgetTracker,
    SafePathCache,
};
use crate::smart_extract::determine_extract_root;
use crate::walk::collect_inputs;
use rayon::prelude::*;
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{BufWriter, Cursor, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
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

const MAX_RAM_ARCHIVE_BYTES: u64 = 64 * 1024 * 1024;
const SMALL_READ_MAX_BYTES: u64 = 4 * 1024 * 1024;

#[allow(clippy::too_many_arguments)]
fn flush_oxz_batch(
    threads: usize,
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
    let packed_batch: Vec<(usize, u32, [u8; 32], Vec<u8>)> = run_in_pool(threads, || {
        batch
            .par_iter()
            .map_init(
                LzssScratch::new,
                |scratch, (entry_idx, force_store, raw)| {
                    let hash = *blake3::hash(raw).as_bytes();
                    let eff_level = if *force_store { 0 } else { level };
                    let packed = compress_block_with_scratch(raw, eff_level, scratch);
                    (*entry_idx, raw.len() as u32, hash, packed)
                },
            )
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

    if let Some(parent) = output.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }

    let mut out = BufWriter::with_capacity(512 * 1024, File::create(output)?);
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
    let batch_limit = (threads * 4).max(32);
    let mut pending: Vec<(usize, bool, Vec<u8>)> = Vec::with_capacity(batch_limit);

    for (idx, entry) in entries.iter().enumerate() {
        cancel.check()?;
        if entry.is_dir || entry.size == 0 {
            continue;
        }
        let force_store =
            options.auto_store_incompressible && is_incompressible_extension(&entry.archive_path);
        if entry.size <= SMALL_READ_MAX_BYTES {
            let whole = fs::read(&entry.disk_path)?;
            for slice in whole.chunks(CHUNK_SIZE) {
                pending.push((idx, force_store, slice.to_vec()));
                if pending.len() >= batch_limit {
                    flush_oxz_batch(
                        threads,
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
        } else {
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
                        threads,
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
    }

    flush_oxz_batch(
        threads,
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

enum OxzSource<'a> {
    Ram(Cursor<&'a [u8]>),
    File(File),
}

impl Read for OxzSource<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        match self {
            OxzSource::Ram(c) => c.read(buf),
            OxzSource::File(f) => f.read(buf),
        }
    }
}

impl Seek for OxzSource<'_> {
    fn seek(&mut self, pos: SeekFrom) -> std::io::Result<u64> {
        match self {
            OxzSource::Ram(c) => c.seek(pos),
            OxzSource::File(f) => f.seek(pos),
        }
    }
}

fn read_and_decompress_chunks(
    file: &mut OxzSource<'_>,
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
    let (file, index) = read_index(archive, false)?;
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
    let root_is_fresh = !root.exists();
    fs::create_dir_all(&root)?;
    let mut path_cache = SafePathCache::new(&root, root_is_fresh)?;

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
                let target = path_cache.resolve_safe(&rel)?;
                dirs_to_create.insert(target);
            }
            continue;
        }

        bytes_total = bytes_total.saturating_add(entry.size);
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
    let archive_len = fs::metadata(archive)?.len();
    let mut bytes_out: u64 = 0;

    if task_count >= 2 && effective_threads(0) > 1 {
        // Read compact archives once into RAM so workers decompress with zero disk seeks/locks.
        let ram_archive = if archive_len <= MAX_RAM_ARCHIVE_BYTES {
            drop(file);
            Some(fs::read(archive)?)
        } else {
            drop(file);
            None
        };
        let workers = effective_threads(0).clamp(2, 4).min(task_count);
        let chunk_size = task_count.div_ceil(workers);
        let (tx, rx) = mpsc::sync_channel::<Result<(String, PathBuf, Vec<u8>)>>(16);
        let mut done = 0usize;
        let mut first_err: Option<OxideError> = None;

        std::thread::scope(|scope| {
            for chunk in file_tasks.chunks(chunk_size) {
                let tx_w = tx.clone();
                let ram_ref = ram_archive.as_deref();
                let idx_ref = &index;
                let budget_ref = &budget;
                let cancel_ref = cancel;
                scope.spawn(move || {
                    let mut local_src = match ram_ref {
                        Some(b) => OxzSource::Ram(Cursor::new(b)),
                        None => match File::open(archive) {
                            Ok(f) => OxzSource::File(f),
                            Err(e) => {
                                let _ = tx_w.send(Err(OxideError::Io(e)));
                                return;
                            }
                        },
                    };
                    for task in chunk {
                        if let Err(e) = cancel_ref.check() {
                            let _ = tx_w.send(Err(e));
                            return;
                        }
                        let entry = &idx_ref.entries[task.entry_idx];
                        let chunks_res = read_and_decompress_chunks(
                            &mut local_src,
                            &idx_ref.chunks,
                            entry.chunk_start,
                            entry.chunk_count,
                            budget_ref,
                            cancel_ref,
                            false,
                        );
                        match chunks_res {
                            Ok(chunks) => {
                                let total_len: usize = chunks.iter().map(|c| c.len()).sum();
                                let mut combined = Vec::with_capacity(total_len);
                                for c in chunks {
                                    combined.extend_from_slice(&c);
                                }
                                if tx_w
                                    .send(Ok((
                                        entry.path.clone(),
                                        task.final_path.clone(),
                                        combined,
                                    )))
                                    .is_err()
                                {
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
                    Ok((entry_path, final_path, data)) => {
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
                                current_file: entry_path,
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
        let mut src = OxzSource::File(file);
        for (idx, task) in file_tasks.iter().enumerate() {
            cancel.check()?;
            let entry = &index.entries[task.entry_idx];
            let chunks = read_and_decompress_chunks(
                &mut src,
                &index.chunks,
                entry.chunk_start,
                entry.chunk_count,
                &budget,
                cancel,
                true,
            )?;
            let mut out = BufWriter::with_capacity(256 * 1024, File::create(&task.final_path)?);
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
        bytes_in: archive_len,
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
    let (file, index) = read_index(archive, true)?;
    let mut src = OxzSource::File(file);
    let budget = BudgetTracker::new(u64::MAX);
    let bytes_total: u64 = index.entries.iter().map(|e| e.size).sum();
    let mut verified: u64 = 0;

    for (idx, entry) in index.entries.iter().enumerate() {
        cancel.check()?;
        if !entry.is_dir && entry.chunk_count > 0 {
            let chunks = read_and_decompress_chunks(
                &mut src,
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

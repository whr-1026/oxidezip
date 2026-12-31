//! Clean-room parallel multi-block `.oxz` container format.
//!
//! Layout:
//! - Header (16 bytes): `b"OXZ\0"` | version `u16` (1) | flags `u16` (0) | chunk_size `u32` | entry_count `u32`
//! - Chunk table records (concatenated compressed chunks with 40-byte chunk headers)
//! - Entry index table (serialized at end for streaming creation + O(1) random access preview)
//! - Trailer (44 bytes): index_offset `u64` | `b"OXZE"` | blake3_of_body `[u8; 32]`

use crate::codec::lzss_huffman::{compress_block, decompress_block};
use crate::error::{OxideError, Result};
use crate::format::ArchiveFormat;
use crate::options::{
    effective_threads, ArchiveEntry, CancelToken, CompressOptions, ExtractOptions,
    OperationSummary, ProgressCallback, ProgressEvent, TestResult,
};
use crate::security::{
    resolve_overwrite_path, resolve_safe_destination, sanitize_archive_path,
    strip_leading_components, BudgetTracker,
};
use crate::smart_extract::determine_extract_root;
use crate::walk::collect_inputs;
use rayon::prelude::*;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;

const MAGIC: &[u8; 4] = b"OXZ\0";
const TRAILER_MAGIC: &[u8; 4] = b"OXZE";
const VERSION: u16 = 1;
const CHUNK_SIZE: usize = 256 * 1024;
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

fn read_index(path: &Path) -> Result<(File, OxzIndex)> {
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

    // Verify whole-archive BLAKE3 hash (header + chunks + index).
    file.seek(SeekFrom::Start(0))?;
    let body_len = file_len - TRAILER_LEN;
    let mut hasher = blake3::Hasher::new();
    let mut remaining = body_len;
    let mut buf = vec![0u8; 64 * 1024];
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

    // Parse index table.
    file.seek(SeekFrom::Start(index_offset))?;
    let chunk_count = read_u32(&mut file)? as usize;
    let mut chunks = Vec::with_capacity(chunk_count.min(1_000_000));
    for _ in 0..chunk_count {
        let offset = read_u64(&mut file)?;
        let raw_len = read_u32(&mut file)?;
        let packed_len = read_u32(&mut file)?;
        let mut hash = [0u8; 32];
        file.read_exact(&mut hash)?;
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

    let mut out = File::create(output)?;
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
    let mut oxz_entries: Vec<OxzEntry> = Vec::with_capacity(entries.len());
    let mut bytes_processed: u64 = 0;

    for (idx, entry) in entries.iter().enumerate() {
        cancel.check()?;
        let chunk_start = all_chunks.len() as u32;
        let mut entry_packed: u64 = 0;
        let mut entry_chunks: u32 = 0;

        if !entry.is_dir && entry.size > 0 {
            let mut f = File::open(&entry.disk_path)?;
            // Read in batches of up to `threads * 2` chunks to bound memory while saturating all cores.
            let batch_limit = (threads * 2).max(2);
            loop {
                cancel.check()?;
                let mut raw_batch: Vec<Vec<u8>> = Vec::with_capacity(batch_limit);
                for _ in 0..batch_limit {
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
                    raw_batch.push(buf);
                }
                if raw_batch.is_empty() {
                    break;
                }

                let packed_batch: Vec<(u32, [u8; 32], Vec<u8>)> = pool.install(|| {
                    raw_batch
                        .par_iter()
                        .map(|raw| {
                            let hash = *blake3::hash(raw).as_bytes();
                            let packed = compress_block(raw, level);
                            (raw.len() as u32, hash, packed)
                        })
                        .collect()
                });

                for (raw_len, hash, packed) in packed_batch {
                    let packed_len = packed.len() as u32;
                    write_hashed(&packed)?;
                    all_chunks.push(ChunkMeta {
                        offset: cursor,
                        raw_len,
                        packed_len,
                        hash,
                    });
                    cursor += packed_len as u64;
                    entry_packed += packed_len as u64;
                    entry_chunks += 1;
                    bytes_processed += raw_len as u64;
                }
            }
        }

        oxz_entries.push(OxzEntry {
            path: entry.archive_path.clone(),
            is_dir: entry.is_dir,
            size: entry.size,
            compressed_size: entry_packed,
            modified: entry.modified,
            chunk_start,
            chunk_count: entry_chunks,
        });

        if let Some(ref cb) = progress {
            cb(ProgressEvent {
                current_file: entry.archive_path.clone(),
                entries_done: idx + 1,
                entries_total: entries.len(),
                bytes_processed,
                bytes_total,
            });
        }
    }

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
    let (_, index) = read_index(path)?;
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
) -> Result<Vec<Vec<u8>>> {
    let s = start as usize;
    let e = s + count as usize;
    let mut raw_packed = Vec::with_capacity(count as usize);
    for meta in &chunks[s..e] {
        cancel.check()?;
        budget.consume(meta.raw_len as u64)?;
        file.seek(SeekFrom::Start(meta.offset))?;
        let mut buf = vec![0u8; meta.packed_len as usize];
        file.read_exact(&mut buf)?;
        raw_packed.push((meta.raw_len as usize, meta.hash, buf));
    }

    let decoded: Result<Vec<Vec<u8>>> = raw_packed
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
        .collect();
    decoded
}

pub fn extract(
    archive: &Path,
    dest: &Path,
    options: &ExtractOptions,
    progress: Option<ProgressCallback>,
    cancel: &CancelToken,
) -> Result<OperationSummary> {
    let start = Instant::now();
    let (mut file, index) = read_index(archive)?;
    if index.entries.len() > options.max_entries {
        return Err(OxideError::TooManyEntries {
            limit: options.max_entries,
        });
    }

    let entry_paths: Vec<String> = index.entries.iter().map(|e| e.path.clone()).collect();
    let root = determine_extract_root(dest, archive, &entry_paths, options.smart_extract);
    fs::create_dir_all(&root)?;

    let budget = BudgetTracker::new(options.max_total_size);
    let bytes_total: u64 = index.entries.iter().map(|e| e.size).sum();
    let mut bytes_out: u64 = 0;

    for (idx, entry) in index.entries.iter().enumerate() {
        cancel.check()?;
        let rel = sanitize_archive_path(&entry.path)?;
        let Some(rel) = strip_leading_components(&rel, options.strip_components) else {
            continue;
        };
        if rel.as_os_str().is_empty() {
            continue;
        }
        let target = resolve_safe_destination(&root, &rel)?;

        if entry.is_dir {
            fs::create_dir_all(&target)?;
        } else {
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            let Some(final_path) = resolve_overwrite_path(&target, options.overwrite)? else {
                continue;
            };
            let chunks = read_and_decompress_chunks(
                &mut file,
                &index.chunks,
                entry.chunk_start,
                entry.chunk_count,
                &budget,
                cancel,
            )?;
            let mut out = File::create(&final_path)?;
            for chunk in chunks {
                out.write_all(&chunk)?;
                bytes_out += chunk.len() as u64;
            }
            out.flush()?;
        }

        if let Some(ref cb) = progress {
            cb(ProgressEvent {
                current_file: entry.path.clone(),
                entries_done: idx + 1,
                entries_total: index.entries.len(),
                bytes_processed: bytes_out,
                bytes_total,
            });
        }
    }

    Ok(OperationSummary {
        format: ArchiveFormat::Oxz,
        entries_processed: index.entries.len(),
        bytes_in: fs::metadata(archive)?.len(),
        bytes_out,
        elapsed_ms: start.elapsed().as_millis(),
        output_path: root.display().to_string(),
    })
}

pub fn test_archive(
    archive: &Path,
    progress: Option<ProgressCallback>,
    cancel: &CancelToken,
) -> Result<TestResult> {
    let (mut file, index) = read_index(archive)?;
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
    let (mut file, index) = read_index(archive)?;
    let norm = crate::security::normalize_entry_path(entry_path);
    let Some(entry) = index
        .entries
        .iter()
        .find(|e| !e.is_dir && crate::security::normalize_entry_path(&e.path) == norm)
    else {
        return Err(OxideError::EntryNotFound(entry_path.to_string()));
    };

    let mut result = Vec::with_capacity((entry.size as usize).min(max_bytes));
    let s = entry.chunk_start as usize;
    let e = s + entry.chunk_count as usize;
    for meta in &index.chunks[s..e] {
        if result.len() >= max_bytes {
            break;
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

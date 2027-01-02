//! Safe TAR and compressed TAR (`.tar`, `.tar.gz`, `.tar.zst`, `.tar.xz`, `.tar.bz2`) handling.
//!
//! Extraction never calls `tar::Archive::unpack` blindly; every entry path is strictly sanitized
//! and every payload enforces global byte/entry limits to defeat Zip Slip and Zip Bomb attacks.
//! Full extraction decouples TAR decompression from NTFS disk writes via a bounded channel.

use crate::error::{OxideError, Result};
use crate::format::ArchiveFormat;
use crate::formats::single_fmt::make_stream_writer;
use crate::options::{
    ArchiveEntry, CancelToken, CompressOptions, ExtractOptions, OperationSummary, ProgressCallback,
    ProgressEvent, TestResult,
};
use crate::security::{
    copy_limited_with_buf, normalize_entry_path, sanitize_archive_path, strip_leading_components,
    BudgetTracker, SafePathCache,
};
use crate::smart_extract::determine_extract_root;
use crate::walk::collect_inputs;
use bzip2::read::MultiBzDecoder;
use flate2::read::MultiGzDecoder;
use lzma_rust2::XzReader;
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Instant;

const IN_MEM_FILE_MAX_BYTES: u64 = 4 * 1024 * 1024;

fn open_tar_reader<'a>(format: ArchiveFormat, path: &Path) -> Result<Box<dyn Read + 'a>> {
    let reader = BufReader::with_capacity(256 * 1024, File::open(path)?);
    match format {
        ArchiveFormat::Tar => Ok(Box::new(reader)),
        ArchiveFormat::TarGz => Ok(Box::new(MultiGzDecoder::new(reader))),
        ArchiveFormat::TarZst => Ok(Box::new(
            zstd::stream::read::Decoder::new(reader)
                .map_err(|e| OxideError::Codec(format!("zstd decoder error: {e}")))?,
        )),
        ArchiveFormat::TarXz => Ok(Box::new(XzReader::new(reader, true))),
        ArchiveFormat::TarBz2 => Ok(Box::new(MultiBzDecoder::new(reader))),
        _ => Err(OxideError::UnsupportedFormat(format.display_name().into())),
    }
}

pub fn compress(
    format: ArchiveFormat,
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

    let out_file = File::create(output)?;
    let writer: Box<dyn Write> = match format {
        ArchiveFormat::Tar => Box::new(BufWriter::with_capacity(512 * 1024, out_file)),
        _ => make_stream_writer(format, out_file, options.level, options.threads)?,
    };

    let mut builder = tar::Builder::new(writer);
    let mut done_bytes = 0u64;

    for (idx, entry) in entries.iter().enumerate() {
        cancel.check()?;
        let safe_rel = sanitize_archive_path(&entry.archive_path)?;
        if safe_rel.as_os_str().is_empty() {
            continue;
        }
        if entry.is_dir {
            builder.append_dir(&safe_rel, &entry.disk_path)?;
        } else {
            let mut f = File::open(&entry.disk_path)?;
            builder.append_file(&safe_rel, &mut f)?;
            done_bytes += entry.size;
        }

        if let Some(ref cb) = progress {
            cb(ProgressEvent {
                current_file: entry.archive_path.clone(),
                entries_done: idx + 1,
                entries_total: entries.len(),
                bytes_processed: done_bytes,
                bytes_total,
            });
        }
    }

    let mut inner = builder.into_inner()?;
    inner.flush()?;
    drop(inner);

    Ok(OperationSummary {
        format,
        entries_processed: entries.len(),
        bytes_in: bytes_total,
        bytes_out: fs::metadata(output)?.len(),
        elapsed_ms: start.elapsed().as_millis(),
        output_path: output.display().to_string(),
    })
}

pub(crate) fn list_from_reader<R: Read>(
    format: ArchiveFormat,
    reader: R,
) -> Result<Vec<ArchiveEntry>> {
    let mut ar = tar::Archive::new(reader);
    let mut entries = Vec::new();
    for entry_res in ar.entries()? {
        let entry = entry_res?;
        let raw_path = entry.path()?.to_string_lossy().into_owned();
        let entry_type = entry.header().entry_type();
        let is_dir = entry_type.is_dir();
        let size = if is_dir { 0 } else { entry.size() };
        let modified = entry.header().mtime().ok().map(|t| t as i64);
        entries.push(ArchiveEntry {
            path: normalize_entry_path(&raw_path),
            is_dir,
            size,
            compressed_size: size,
            modified,
            encrypted: false,
            method: format.short_label().to_string(),
        });
    }
    Ok(entries)
}

pub fn list(format: ArchiveFormat, path: &Path) -> Result<Vec<ArchiveEntry>> {
    let reader = open_tar_reader(format, path)?;
    list_from_reader(format, reader)
}

fn matches_any_target(entry_path: &str, targets: &[String]) -> bool {
    let norm = normalize_entry_path(entry_path);
    targets.iter().any(|raw| {
        let t = normalize_entry_path(raw);
        !t.is_empty() && (norm == t || norm.starts_with(&format!("{t}/")))
    })
}

enum TarWriteCmd {
    Dir(PathBuf),
    File { path: PathBuf, data: Vec<u8> },
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn extract_selected_from_reader<R: Read>(
    format: ArchiveFormat,
    archive: &Path,
    root: &Path,
    reader: R,
    selected: Option<&[String]>,
    flatten: bool,
    options: &ExtractOptions,
    progress: Option<ProgressCallback>,
    cancel: &CancelToken,
) -> Result<OperationSummary> {
    let start = Instant::now();
    let root_is_fresh = !root.exists();
    fs::create_dir_all(root)?;
    let mut path_cache = SafePathCache::new(root, root_is_fresh)?;

    let mut ar = tar::Archive::new(reader);
    let budget = BudgetTracker::new(options.max_total_size);
    let mut copy_buf = vec![0u8; 256 * 1024];
    let mut count = 0usize;
    let mut matched = 0usize;
    let mut bytes_out = 0u64;
    let mut first_err: Option<OxideError> = None;

    // Decouple TAR decompression from NTFS writes via a dedicated writer thread for full extraction.
    let use_async_writer = selected.is_none();
    if use_async_writer {
        let (tx, rx) = mpsc::sync_channel::<TarWriteCmd>(16);
        let mut writer_err: Option<OxideError> = None;

        std::thread::scope(|scope| {
            let writer_handle = scope.spawn(move || -> Result<()> {
                for cmd in rx {
                    match cmd {
                        TarWriteCmd::Dir(p) => {
                            fs::create_dir_all(p)?;
                        }
                        TarWriteCmd::File { path, data } => {
                            if let Some(parent) = path.parent() {
                                if !parent.as_os_str().is_empty() && !parent.exists() {
                                    fs::create_dir_all(parent)?;
                                }
                            }
                            let mut f = File::create(&path)?;
                            f.write_all(&data)?;
                        }
                    }
                }
                Ok(())
            });

            let loop_res = (|| -> Result<()> {
                for entry_res in ar.entries()? {
                    cancel.check()?;
                    let mut entry = entry_res?;
                    count += 1;
                    if count > options.max_entries {
                        return Err(OxideError::TooManyEntries {
                            limit: options.max_entries,
                        });
                    }
                    let raw_path = entry.path()?.to_string_lossy().into_owned();
                    matched += 1;
                    let rel = sanitize_archive_path(&raw_path)?;
                    let Some(rel) = strip_leading_components(&rel, options.strip_components) else {
                        continue;
                    };
                    if rel.as_os_str().is_empty() {
                        continue;
                    }
                    let entry_type = entry.header().entry_type();
                    if entry_type.is_dir() {
                        if !flatten {
                            let target = path_cache.resolve_safe(&rel)?;
                            if tx.send(TarWriteCmd::Dir(target)).is_err() {
                                break;
                            }
                        }
                    } else if entry_type.is_file() {
                        let target = if flatten {
                            let Some(fname) = rel.file_name() else {
                                continue;
                            };
                            path_cache.resolve_safe(Path::new(fname))?
                        } else {
                            path_cache.resolve_safe(&rel)?
                        };
                        let Some(final_path) =
                            path_cache.resolve_overwrite(&target, options.overwrite)?
                        else {
                            continue;
                        };
                        let esize = entry.size();
                        if esize <= IN_MEM_FILE_MAX_BYTES {
                            budget.consume(esize)?;
                            let mut data = Vec::with_capacity(esize as usize);
                            entry.read_to_end(&mut data)?;
                            bytes_out += data.len() as u64;
                            if tx
                                .send(TarWriteCmd::File {
                                    path: final_path,
                                    data,
                                })
                                .is_err()
                            {
                                break;
                            }
                        } else {
                            if let Some(parent) = final_path.parent() {
                                fs::create_dir_all(parent)?;
                            }
                            let mut out =
                                BufWriter::with_capacity(256 * 1024, File::create(&final_path)?);
                            let n = copy_limited_with_buf(
                                &mut entry,
                                &mut out,
                                &mut copy_buf,
                                &budget,
                                cancel,
                            )?;
                            out.flush()?;
                            bytes_out += n;
                        }
                    } else {
                        // Skip symlinks, hardlinks, device nodes, and FIFOs to prevent symlink-escape attacks.
                        continue;
                    }

                    if let Some(ref cb) = progress {
                        cb(ProgressEvent {
                            current_file: raw_path,
                            entries_done: count,
                            entries_total: 0,
                            bytes_processed: bytes_out,
                            bytes_total: 0,
                        });
                    }
                }
                Ok(())
            })();

            drop(tx);
            match writer_handle.join() {
                Ok(Ok(())) => {}
                Ok(Err(e)) => writer_err = Some(e),
                Err(_) => {
                    writer_err = Some(OxideError::Archive(
                        "TAR writer thread panicked".to_string(),
                    ))
                }
            }
            if let Err(e) = loop_res {
                first_err = Some(e);
            }
        });

        if let Some(e) = first_err.or(writer_err) {
            return Err(e);
        }
    } else {
        for entry_res in ar.entries()? {
            cancel.check()?;
            let mut entry = entry_res?;
            count += 1;
            if count > options.max_entries {
                return Err(OxideError::TooManyEntries {
                    limit: options.max_entries,
                });
            }

            let raw_path = entry.path()?.to_string_lossy().into_owned();
            if selected.is_some_and(|s| !matches_any_target(&raw_path, s)) {
                continue;
            }
            matched += 1;
            let rel = sanitize_archive_path(&raw_path)?;
            if rel.as_os_str().is_empty() {
                continue;
            }
            let entry_type = entry.header().entry_type();

            if entry_type.is_dir() {
                if !flatten {
                    let target = path_cache.resolve_safe(&rel)?;
                    fs::create_dir_all(&target)?;
                }
            } else if entry_type.is_file() {
                let target = if flatten {
                    let Some(fname) = rel.file_name() else {
                        continue;
                    };
                    path_cache.resolve_safe(Path::new(fname))?
                } else {
                    path_cache.resolve_safe(&rel)?
                };
                if let Some(parent) = target.parent() {
                    fs::create_dir_all(parent)?;
                }
                let Some(final_path) = path_cache.resolve_overwrite(&target, options.overwrite)?
                else {
                    continue;
                };
                let mut out = BufWriter::with_capacity(256 * 1024, File::create(&final_path)?);
                let n =
                    copy_limited_with_buf(&mut entry, &mut out, &mut copy_buf, &budget, cancel)?;
                out.flush()?;
                bytes_out += n;
            } else {
                continue;
            }

            if let Some(ref cb) = progress {
                cb(ProgressEvent {
                    current_file: raw_path,
                    entries_done: count,
                    entries_total: 0,
                    bytes_processed: bytes_out,
                    bytes_total: 0,
                });
            }
        }
    }

    if let Some(sel) = selected {
        if matched == 0 {
            return Err(OxideError::EntryNotFound(sel.join(", ")));
        }
    }

    Ok(OperationSummary {
        format,
        entries_processed: matched,
        bytes_in: fs::metadata(archive)?.len(),
        bytes_out,
        elapsed_ms: start.elapsed().as_millis(),
        output_path: root.display().to_string(),
    })
}

#[allow(clippy::too_many_arguments)]
pub fn extract_selected(
    format: ArchiveFormat,
    archive: &Path,
    selected: Option<&[String]>,
    flatten: bool,
    dest: &Path,
    options: &ExtractOptions,
    progress: Option<ProgressCallback>,
    cancel: &CancelToken,
) -> Result<OperationSummary> {
    // Pre-scan paths when smart_extract is requested for full extraction.
    let root = if selected.is_none() && options.smart_extract {
        let listed = list(format, archive)?;
        let paths: Vec<String> = listed.into_iter().map(|e| e.path).collect();
        determine_extract_root(dest, archive, &paths, true)
    } else {
        dest.to_path_buf()
    };
    let reader = open_tar_reader(format, archive)?;
    extract_selected_from_reader(
        format, archive, &root, reader, selected, flatten, options, progress, cancel,
    )
}

pub fn extract(
    format: ArchiveFormat,
    archive: &Path,
    dest: &Path,
    options: &ExtractOptions,
    progress: Option<ProgressCallback>,
    cancel: &CancelToken,
) -> Result<OperationSummary> {
    extract_selected(
        format, archive, None, false, dest, options, progress, cancel,
    )
}

pub(crate) fn test_from_reader<R: Read>(
    format: ArchiveFormat,
    reader: R,
    cancel: &CancelToken,
) -> Result<TestResult> {
    let mut ar = tar::Archive::new(reader);
    let budget = BudgetTracker::new(u64::MAX);
    let mut copy_buf = vec![0u8; 256 * 1024];
    let mut count = 0usize;
    let mut verified = 0u64;
    let mut sink = io::sink();

    for entry_res in ar.entries()? {
        cancel.check()?;
        let mut entry = entry_res?;
        count += 1;
        if entry.header().entry_type().is_file() {
            verified +=
                copy_limited_with_buf(&mut entry, &mut sink, &mut copy_buf, &budget, cancel)?;
        }
    }

    Ok(TestResult {
        format,
        entries_tested: count,
        bytes_verified: verified,
        ok: true,
    })
}

pub fn test_archive(
    format: ArchiveFormat,
    archive: &Path,
    cancel: &CancelToken,
) -> Result<TestResult> {
    let reader = open_tar_reader(format, archive)?;
    test_from_reader(format, reader, cancel)
}

pub(crate) fn read_entry_from_reader<R: Read>(
    reader: R,
    entry_path: &str,
    max_bytes: usize,
) -> Result<Vec<u8>> {
    let norm = normalize_entry_path(entry_path);
    let mut ar = tar::Archive::new(reader);
    for entry_res in ar.entries()? {
        let entry = entry_res?;
        if entry.header().entry_type().is_file() {
            let p = normalize_entry_path(&entry.path()?.to_string_lossy());
            if p == norm {
                let mut buf = Vec::new();
                entry.take(max_bytes as u64).read_to_end(&mut buf)?;
                return Ok(buf);
            }
        }
    }
    Err(OxideError::EntryNotFound(entry_path.to_string()))
}

pub fn read_entry_bytes(
    format: ArchiveFormat,
    archive: &Path,
    entry_path: &str,
    max_bytes: usize,
) -> Result<Vec<u8>> {
    let reader = open_tar_reader(format, archive)?;
    read_entry_from_reader(reader, entry_path, max_bytes)
}

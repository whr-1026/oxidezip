//! Pure-Rust 7-Zip (`.7z`) handling powered by `sevenz-rust2` with LZMA2 multi-threaded
//! compression, AES-256 encryption, and strict Zip Slip / Zip Bomb protection.

use crate::error::{OxideError, Result};
use crate::format::ArchiveFormat;
use crate::options::{
    clamp_level, effective_threads, ArchiveEntry, CancelToken, CompressOptions, ExtractOptions,
    OperationSummary, ProgressCallback, ProgressEvent, TestResult,
};
use crate::security::{
    copy_limited, copy_limited_with_buf, normalize_entry_path, resolve_overwrite_path,
    resolve_safe_destination_with_canon, sanitize_archive_path, strip_leading_components,
    BudgetTracker,
};
use crate::smart_extract::determine_extract_root;
use crate::walk::collect_inputs;
use sevenz_rust2::encoder_options::{AesEncoderOptions, Lzma2Options};
use sevenz_rust2::{
    ArchiveEntry as SzEntry, ArchiveReader, ArchiveWriter, EncoderConfiguration,
    Error as SevenZError, NtTime, Password,
};
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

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
    // Windows NT FILETIME counts 100-ns intervals since 1601-01-01T00:00:00Z.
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

    let mut sz = ArchiveWriter::create(output).map_err(map_sz_error)?;
    let lvl = clamp_level(options.level) as u32;
    let threads = effective_threads(options.threads) as u32;
    let block_size = (bytes_total / (threads as u64).max(1)).clamp(1024 * 1024, 16 * 1024 * 1024);
    let lzma2 = if threads > 1 {
        Lzma2Options::from_level_mt(lvl, threads, block_size)
    } else {
        Lzma2Options::from_level(lvl)
    };

    let mut methods: Vec<EncoderConfiguration> = vec![lzma2.into()];
    if let Some(ref pw) = options.password {
        if !pw.is_empty() {
            methods.push(AesEncoderOptions::new(Password::from(pw.as_str())).into());
            sz.set_encrypt_header(true);
        }
    }
    sz.set_content_methods(methods);

    let mut done_bytes = 0u64;
    for (idx, entry) in entries.iter().enumerate() {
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
            sz.push_archive_entry(meta, None::<File>)
                .map_err(map_sz_error)?;
        } else {
            let mut meta = SzEntry::new_file(&name);
            meta.size = entry.size;
            meta.has_stream = entry.size > 0;
            if let Some(ts) = entry.modified {
                meta.last_modified_date = unix_to_nt_time(ts);
                meta.has_last_modified_date = true;
            }
            let f = BufReader::with_capacity(128 * 1024, File::open(&entry.disk_path)?);
            sz.push_archive_entry(meta, Some(f)).map_err(map_sz_error)?;
            done_bytes += entry.size;
        }

        if let Some(ref cb) = progress {
            cb(ProgressEvent {
                current_file: name,
                entries_done: idx + 1,
                entries_total: entries.len(),
                bytes_processed: done_bytes,
                bytes_total,
            });
        }
    }

    sz.finish()?;

    Ok(OperationSummary {
        format: ArchiveFormat::SevenZ,
        entries_processed: entries.len(),
        bytes_in: bytes_total,
        bytes_out: fs::metadata(output)?.len(),
        elapsed_ms: start.elapsed().as_millis(),
        output_path: output.display().to_string(),
    })
}

pub fn list(path: &Path, password: Option<&str>) -> Result<Vec<ArchiveEntry>> {
    let reader = ArchiveReader::open(path, make_password(password)).map_err(map_sz_error)?;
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
    let mut reader = ArchiveReader::open(archive_path, make_password(options.password.as_deref()))
        .map_err(map_sz_error)?;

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
    fs::create_dir_all(&root)?;
    let canon_root = fs::canonicalize(&root)?;

    let budget = BudgetTracker::new(options.max_total_size);
    let mut copy_buf = vec![0u8; 64 * 1024];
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
                    let target = resolve_safe_destination_with_canon(&root, &canon_root, &rel)?;
                    fs::create_dir_all(&target)?;
                }
            } else {
                let target = if flatten {
                    let Some(fname) = rel.file_name() else {
                        return Ok(());
                    };
                    resolve_safe_destination_with_canon(&root, &canon_root, Path::new(fname))?
                } else {
                    resolve_safe_destination_with_canon(&root, &canon_root, &rel)?
                };
                if let Some(parent) = target.parent() {
                    fs::create_dir_all(parent)?;
                }
                let Some(final_path) = resolve_overwrite_path(&target, options.overwrite)? else {
                    return Ok(());
                };
                let mut out = BufWriter::with_capacity(64 * 1024, File::create(&final_path)?);
                let n =
                    copy_limited_with_buf(data_reader, &mut out, &mut copy_buf, &budget, cancel)?;
                out.flush()?;
                bytes_out += n;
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
        bytes_in: fs::metadata(archive_path)?.len(),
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
    let mut reader =
        ArchiveReader::open(archive_path, make_password(password)).map_err(map_sz_error)?;
    let total = reader.archive().files.len();
    let budget = BudgetTracker::new(u64::MAX);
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
            match copy_limited(data_reader, &mut sink, &budget, cancel) {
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
    let mut reader =
        ArchiveReader::open(archive_path, make_password(password)).map_err(map_sz_error)?;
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

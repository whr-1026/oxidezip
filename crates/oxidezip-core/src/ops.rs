//! High-level archive modification and conversion operations:
//! selective extraction, append files, delete entries, and format conversion.

use crate::error::{OxideError, Result};
use crate::options::{
    CancelToken, CompressOptions, ExtractOptions, OperationSummary, ProgressCallback, ProgressEvent,
};
use crate::security::{
    normalize_entry_path, resolve_overwrite_path, resolve_safe_destination, sanitize_archive_path,
    BudgetTracker,
};
use crate::{compress, detect_format, extract, list, read_entry_bytes, test_archive};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

fn make_temp_dir(prefix: &str) -> Result<PathBuf> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("{prefix}_{}_{}", std::process::id(), nanos));
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn matches_any_target(entry_path: &str, targets: &[String]) -> bool {
    let norm = normalize_entry_path(entry_path);
    targets.iter().any(|raw| {
        let t = normalize_entry_path(raw);
        !t.is_empty() && (norm == t || norm.starts_with(&format!("{t}/")))
    })
}

fn copy_path_into(src: &Path, dst_root: &Path) -> Result<()> {
    let name = src
        .file_name()
        .ok_or_else(|| OxideError::Archive(format!("Invalid input path: {}", src.display())))?;
    let target = dst_root.join(name);
    if src.is_file() {
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(src, &target)?;
        return Ok(());
    }
    fs::create_dir_all(&target)?;
    for entry in walkdir::WalkDir::new(src) {
        let dent = entry.map_err(|e| OxideError::Io(std::io::Error::other(e.to_string())))?;
        let rel = dent.path().strip_prefix(src).unwrap_or(dent.path());
        let dst = target.join(rel);
        if dent.file_type().is_dir() {
            fs::create_dir_all(&dst)?;
        } else {
            if let Some(parent) = dst.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::copy(dent.path(), &dst)?;
        }
    }
    Ok(())
}

fn collect_top_level_children(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut items = Vec::new();
    for entry in fs::read_dir(dir)? {
        items.push(entry?.path());
    }
    items.sort();
    Ok(items)
}

fn replace_file_atomic(tmp: &Path, dest: &Path) -> Result<()> {
    if dest.exists() {
        let backup = dest.with_extension("oxz_bak_tmp");
        let _ = fs::remove_file(&backup);
        fs::rename(dest, &backup)?;
        match fs::rename(tmp, dest) {
            Ok(()) => {
                let _ = fs::remove_file(&backup);
                Ok(())
            }
            Err(e) => {
                let _ = fs::rename(&backup, dest);
                let _ = fs::remove_file(tmp);
                Err(OxideError::Io(e))
            }
        }
    } else {
        fs::rename(tmp, dest)?;
        Ok(())
    }
}

/// Selectively extract chosen files and/or folders (preserving their relative layout inside `dest`).
pub fn extract_entries(
    archive: &Path,
    selected: &[String],
    dest: &Path,
    options: &ExtractOptions,
    progress: Option<ProgressCallback>,
    cancel: &CancelToken,
) -> Result<OperationSummary> {
    let start = Instant::now();
    let format = detect_format(archive)?;
    let effective_dest = if dest.as_os_str().is_empty() {
        crate::default_extract_dir(archive)
    } else {
        dest.to_path_buf()
    };
    fs::create_dir_all(&effective_dest)?;

    let all_entries = list(archive, options.password.as_deref())?;
    let matched: Vec<_> = all_entries
        .into_iter()
        .filter(|e| matches_any_target(&e.path, selected))
        .collect();
    if matched.is_empty() {
        return Err(OxideError::EntryNotFound(selected.join(", ")));
    }

    let budget = BudgetTracker::new(options.max_total_size);
    let total = matched.len();
    let mut bytes_out = 0u64;

    for (idx, entry) in matched.iter().enumerate() {
        cancel.check()?;
        let safe_rel = sanitize_archive_path(&entry.path)?;
        if safe_rel.as_os_str().is_empty() {
            continue;
        }
        let target = resolve_safe_destination(&effective_dest, &safe_rel)?;
        if entry.is_dir {
            fs::create_dir_all(&target)?;
        } else {
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            let Some(final_path) = resolve_overwrite_path(&target, options.overwrite)? else {
                continue;
            };
            let max_bytes = options.max_total_size.min(512 * 1024 * 1024) as usize;
            let data =
                read_entry_bytes(archive, &entry.path, options.password.as_deref(), max_bytes)?;
            budget.consume(data.len() as u64)?;
            let mut out = File::create(&final_path)?;
            out.write_all(&data)?;
            out.flush()?;
            bytes_out += data.len() as u64;
        }
        if let Some(ref cb) = progress {
            cb(ProgressEvent {
                current_file: entry.path.clone(),
                entries_done: idx + 1,
                entries_total: total,
                bytes_processed: bytes_out,
                bytes_total: 0,
            });
        }
    }

    Ok(OperationSummary {
        format,
        entries_processed: total,
        bytes_in: fs::metadata(archive)?.len(),
        bytes_out,
        elapsed_ms: start.elapsed().as_millis(),
        output_path: effective_dest.display().to_string(),
    })
}

/// Safely remove one or more entries (files or folders) from a multi-file archive via atomic rewrite.
pub fn delete_entries(
    archive: &Path,
    targets: &[String],
    password: Option<&str>,
    cancel: &CancelToken,
) -> Result<OperationSummary> {
    let start = Instant::now();
    let format = detect_format(archive)?;
    if !format.supports_multiple_files() {
        return Err(OxideError::UnsupportedFormat(format!(
            "{} does not support deleting entries",
            format.short_label()
        )));
    }
    if targets.is_empty() {
        return Err(OxideError::Archive(
            "No entries selected for deletion".to_string(),
        ));
    }

    let staging = make_temp_dir("oxidezip_del")?;
    let res = (|| -> Result<OperationSummary> {
        let e_opts = ExtractOptions {
            password: password.map(str::to_string),
            ..Default::default()
        };
        extract(archive, &staging, &e_opts, None, cancel)?;

        let mut deleted = 0usize;
        for raw in targets {
            let norm = normalize_entry_path(raw);
            let rel = sanitize_archive_path(&norm)?;
            if rel.as_os_str().is_empty() {
                continue;
            }
            let target = resolve_safe_destination(&staging, &rel)?;
            if target.is_dir() {
                fs::remove_dir_all(&target)?;
                deleted += 1;
            } else if target.is_file() {
                fs::remove_file(&target)?;
                deleted += 1;
            }
        }
        if deleted == 0 {
            return Err(OxideError::EntryNotFound(targets.join(", ")));
        }

        let remaining = collect_top_level_children(&staging)?;
        let parent = archive.parent().unwrap_or_else(|| Path::new("."));
        let tmp_arc = parent.join(format!(
            ".oxidezip_rewrite_{}.{}",
            std::process::id(),
            format.default_extension()
        ));

        let c_opts = CompressOptions {
            format: Some(format),
            password: password.map(str::to_string),
            preserve_root_dir: true,
            ..Default::default()
        };

        let summary = if remaining.is_empty() {
            return Err(OxideError::Archive(
                "Cannot delete all entries from an archive (remove the archive file instead)"
                    .to_string(),
            ));
        } else {
            compress(&remaining, &tmp_arc, &c_opts, None, cancel)?
        };

        test_archive(&tmp_arc, password, None, cancel)?;
        replace_file_atomic(&tmp_arc, archive)?;

        Ok(OperationSummary {
            format,
            entries_processed: deleted,
            bytes_in: summary.bytes_in,
            bytes_out: fs::metadata(archive)?.len(),
            elapsed_ms: start.elapsed().as_millis(),
            output_path: archive.display().to_string(),
        })
    })();

    let _ = fs::remove_dir_all(&staging);
    res
}

/// Safely append files/folders into an existing multi-file archive via atomic rewrite.
pub fn add_entries(
    archive: &Path,
    inputs: &[PathBuf],
    target_subdir: &str,
    options: &CompressOptions,
    progress: Option<ProgressCallback>,
    cancel: &CancelToken,
) -> Result<OperationSummary> {
    let start = Instant::now();
    let format = detect_format(archive)?;
    if !format.supports_multiple_files() {
        return Err(OxideError::UnsupportedFormat(format!(
            "{} does not support appending entries",
            format.short_label()
        )));
    }
    if inputs.is_empty() {
        return Err(OxideError::Archive("No input files provided".to_string()));
    }

    let staging = make_temp_dir("oxidezip_add")?;
    let res = (|| -> Result<OperationSummary> {
        let e_opts = ExtractOptions {
            password: options.password.clone(),
            ..Default::default()
        };
        extract(archive, &staging, &e_opts, None, cancel)?;

        let clean_sub = sanitize_archive_path(&normalize_entry_path(target_subdir))?;
        let dst_dir = if clean_sub.as_os_str().is_empty() {
            staging.clone()
        } else {
            let d = resolve_safe_destination(&staging, &clean_sub)?;
            fs::create_dir_all(&d)?;
            d
        };

        for input in inputs {
            cancel.check()?;
            copy_path_into(input, &dst_dir)?;
        }

        let items = collect_top_level_children(&staging)?;
        let parent = archive.parent().unwrap_or_else(|| Path::new("."));
        let tmp_arc = parent.join(format!(
            ".oxidezip_add_{}.{}",
            std::process::id(),
            format.default_extension()
        ));
        let mut c_opts = options.clone();
        c_opts.format = Some(format);
        c_opts.preserve_root_dir = true;
        c_opts.volume_size = None;

        let summary = compress(&items, &tmp_arc, &c_opts, progress, cancel)?;
        test_archive(&tmp_arc, options.password.as_deref(), None, cancel)?;
        replace_file_atomic(&tmp_arc, archive)?;

        Ok(OperationSummary {
            format,
            entries_processed: summary.entries_processed,
            bytes_in: summary.bytes_in,
            bytes_out: fs::metadata(archive)?.len(),
            elapsed_ms: start.elapsed().as_millis(),
            output_path: archive.display().to_string(),
        })
    })();

    let _ = fs::remove_dir_all(&staging);
    res
}

/// Convert an archive from one supported format to another (e.g. `.zip` -> `.oxz` or `.tar.zst`).
pub fn convert_archive(
    source: &Path,
    output: &Path,
    src_password: Option<&str>,
    compress_options: &CompressOptions,
    progress: Option<ProgressCallback>,
    cancel: &CancelToken,
) -> Result<OperationSummary> {
    let start = Instant::now();
    let staging = make_temp_dir("oxidezip_cvt")?;
    let res = (|| -> Result<OperationSummary> {
        let e_opts = ExtractOptions {
            password: src_password.map(str::to_string),
            ..Default::default()
        };
        extract(source, &staging, &e_opts, None, cancel)?;
        let items = collect_top_level_children(&staging)?;
        if items.is_empty() {
            return Err(OxideError::Archive("Source archive is empty".to_string()));
        }
        let mut summary = compress(&items, output, compress_options, progress, cancel)?;
        summary.elapsed_ms = start.elapsed().as_millis();
        Ok(summary)
    })();
    let _ = fs::remove_dir_all(&staging);
    res
}

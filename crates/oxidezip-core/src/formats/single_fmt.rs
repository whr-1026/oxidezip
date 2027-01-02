//! Single-file stream compression and decompression (`.gz`, `.zst`, `.xz`, `.bz2`).

use crate::error::{OxideError, Result};
use crate::format::ArchiveFormat;
use crate::options::{
    clamp_level, effective_threads, map_zstd_level, ArchiveEntry, CancelToken, CompressOptions,
    ExtractOptions, OperationSummary, ProgressCallback, ProgressEvent, TestResult,
};
use crate::security::{
    copy_limited, normalize_entry_path, resolve_overwrite_path, resolve_safe_destination,
    sanitize_archive_path, BudgetTracker,
};
use bzip2::read::MultiBzDecoder;
use bzip2::write::BzEncoder;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use lzma_rust2::{XzOptions, XzReader, XzWriter, XzWriterMt};
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::num::NonZeroU64;
use std::path::{Path, PathBuf};
use std::time::Instant;

fn make_decoder<'a>(format: ArchiveFormat, file: File) -> Result<Box<dyn Read + 'a>> {
    let reader = BufReader::with_capacity(64 * 1024, file);
    match format {
        ArchiveFormat::Gz | ArchiveFormat::TarGz => Ok(Box::new(GzDecoder::new(reader))),
        ArchiveFormat::Zst | ArchiveFormat::TarZst => {
            let dec = zstd::stream::read::Decoder::new(reader)
                .map_err(|e| OxideError::Codec(format!("zstd decoder error: {e}")))?;
            Ok(Box::new(dec))
        }
        ArchiveFormat::Xz | ArchiveFormat::TarXz => Ok(Box::new(XzReader::new(reader, true))),
        ArchiveFormat::Bz2 | ArchiveFormat::TarBz2 => Ok(Box::new(MultiBzDecoder::new(reader))),
        _ => Err(OxideError::UnsupportedFormat(format.display_name().into())),
    }
}

pub fn make_stream_writer<'a>(
    format: ArchiveFormat,
    output: File,
    level: u8,
    threads: usize,
) -> Result<Box<dyn Write + 'a>> {
    let lvl = clamp_level(level);
    let writer = BufWriter::with_capacity(64 * 1024, output);
    match format {
        ArchiveFormat::Gz | ArchiveFormat::TarGz => Ok(Box::new(GzEncoder::new(
            writer,
            flate2::Compression::new(lvl as u32),
        ))),
        ArchiveFormat::Zst | ArchiveFormat::TarZst => {
            let mut enc = zstd::stream::write::Encoder::new(writer, map_zstd_level(lvl))
                .map_err(|e| OxideError::Codec(format!("zstd encoder error: {e}")))?;
            let t = effective_threads(threads) as u32;
            if t > 1 {
                let _ = enc.multithread(t);
            }
            Ok(Box::new(enc.auto_finish()))
        }
        ArchiveFormat::Xz | ArchiveFormat::TarXz => {
            let preset = match lvl {
                0..=2 => 1,
                3 | 4 => 2,
                5 | 6 => 3,
                7 | 8 => 5,
                _ => 7,
            };
            let mut opts = XzOptions::with_preset(preset);
            let t = effective_threads(threads).min(16) as u32;
            if t > 1 {
                opts.set_block_size(NonZeroU64::new(4 * 1024 * 1024));
                let enc = XzWriterMt::new(writer, opts, t)
                    .map_err(|e| OxideError::Codec(format!("xz mt encoder error: {e}")))?;
                Ok(Box::new(enc.auto_finish()))
            } else {
                let enc = XzWriter::new(writer, opts)
                    .map_err(|e| OxideError::Codec(format!("xz encoder error: {e}")))?;
                Ok(Box::new(enc.auto_finish()))
            }
        }
        ArchiveFormat::Bz2 | ArchiveFormat::TarBz2 => Ok(Box::new(BzEncoder::new(
            writer,
            bzip2::Compression::new(lvl.max(1) as u32),
        ))),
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
    if inputs.len() != 1 || !inputs[0].is_file() {
        return Err(OxideError::UnsupportedFormat(format!(
            "{} supports compressing exactly one file (use tar.{} for directories)",
            format.short_label(),
            format.default_extension()
        )));
    }
    let src_path = &inputs[0];
    let src_size = fs::metadata(src_path)?.len();
    if let Some(parent) = output.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }

    let mut reader = BufReader::with_capacity(64 * 1024, File::open(src_path)?);
    let out_file = File::create(output)?;
    let mut encoder = make_stream_writer(format, out_file, options.level, options.threads)?;

    let mut buf = vec![0u8; 64 * 1024];
    let mut done: u64 = 0;
    let file_name = src_path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    loop {
        cancel.check()?;
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        encoder.write_all(&buf[..n])?;
        done += n as u64;
        if let Some(ref cb) = progress {
            cb(ProgressEvent {
                current_file: file_name.clone(),
                entries_done: 0,
                entries_total: 1,
                bytes_processed: done,
                bytes_total: src_size,
            });
        }
    }
    encoder.flush()?;
    drop(encoder);

    if let Some(ref cb) = progress {
        cb(ProgressEvent {
            current_file: file_name,
            entries_done: 1,
            entries_total: 1,
            bytes_processed: src_size,
            bytes_total: src_size,
        });
    }

    Ok(OperationSummary {
        format,
        entries_processed: 1,
        bytes_in: src_size,
        bytes_out: fs::metadata(output)?.len(),
        elapsed_ms: start.elapsed().as_millis(),
        output_path: output.display().to_string(),
    })
}

pub fn list(format: ArchiveFormat, archive: &Path) -> Result<Vec<ArchiveEntry>> {
    let packed = fs::metadata(archive)?.len();
    let name = ArchiveFormat::strip_archive_extension(archive);
    Ok(vec![ArchiveEntry {
        path: name,
        is_dir: false,
        size: 0,
        compressed_size: packed,
        modified: None,
        encrypted: false,
        method: format.short_label().to_string(),
    }])
}

pub fn extract(
    format: ArchiveFormat,
    archive: &Path,
    dest: &Path,
    options: &ExtractOptions,
    progress: Option<ProgressCallback>,
    cancel: &CancelToken,
) -> Result<OperationSummary> {
    let start = Instant::now();
    fs::create_dir_all(dest)?;
    let out_name = ArchiveFormat::strip_archive_extension(archive);
    let safe_rel = sanitize_archive_path(&out_name)?;
    let target = resolve_safe_destination(dest, &safe_rel)?;
    let Some(final_path) = resolve_overwrite_path(&target, options.overwrite)? else {
        return Ok(OperationSummary {
            format,
            entries_processed: 0,
            bytes_in: fs::metadata(archive)?.len(),
            bytes_out: 0,
            elapsed_ms: start.elapsed().as_millis(),
            output_path: target.display().to_string(),
        });
    };

    let mut decoder = make_decoder(format, File::open(archive)?)?;
    let mut out = BufWriter::with_capacity(128 * 1024, File::create(&final_path)?);
    let budget = BudgetTracker::new(options.max_total_size);
    let written = copy_limited(&mut decoder, &mut out, &budget, cancel)?;
    out.flush()?;

    if let Some(ref cb) = progress {
        cb(ProgressEvent {
            current_file: out_name,
            entries_done: 1,
            entries_total: 1,
            bytes_processed: written,
            bytes_total: written,
        });
    }

    Ok(OperationSummary {
        format,
        entries_processed: 1,
        bytes_in: fs::metadata(archive)?.len(),
        bytes_out: written,
        elapsed_ms: start.elapsed().as_millis(),
        output_path: final_path.display().to_string(),
    })
}

pub fn test_archive(
    format: ArchiveFormat,
    archive: &Path,
    cancel: &CancelToken,
) -> Result<TestResult> {
    let mut decoder = make_decoder(format, File::open(archive)?)?;
    let mut sink = io::sink();
    let budget = BudgetTracker::new(u64::MAX);
    let verified = copy_limited(&mut decoder, &mut sink, &budget, cancel)?;
    Ok(TestResult {
        format,
        entries_tested: 1,
        bytes_verified: verified,
        ok: true,
    })
}

pub fn read_entry_bytes(
    format: ArchiveFormat,
    archive: &Path,
    entry_path: &str,
    max_bytes: usize,
) -> Result<Vec<u8>> {
    let expected = ArchiveFormat::strip_archive_extension(archive);
    if !entry_path.is_empty() && normalize_entry_path(entry_path) != normalize_entry_path(&expected)
    {
        return Err(OxideError::EntryNotFound(entry_path.to_string()));
    }
    let decoder = make_decoder(format, File::open(archive)?)?;
    let mut buf = Vec::new();
    decoder.take(max_bytes as u64).read_to_end(&mut buf)?;
    Ok(buf)
}

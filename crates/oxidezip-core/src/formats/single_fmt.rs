//! Single-file stream compression and decompression (`.gz`, `.zst`, `.xz`, `.bz2`),
//! including parallel multi-member RFC 1952 Gzip & concatenated Bzip2 encoding.

use crate::error::{OxideError, Result};
use crate::format::ArchiveFormat;
use crate::options::{
    clamp_level, effective_threads, map_zstd_level, run_in_pool, ArchiveEntry, CancelToken,
    CompressOptions, ExtractOptions, OperationSummary, ProgressCallback, ProgressEvent, TestResult,
};
use crate::security::{
    copy_limited_with_buf, normalize_entry_path, resolve_overwrite_path, resolve_safe_destination,
    sanitize_archive_path, BudgetTracker,
};
use bzip2::read::MultiBzDecoder;
use bzip2::write::BzEncoder;
use flate2::read::MultiGzDecoder;
use flate2::write::GzEncoder;
use lzma_rust2::{XzOptions, XzReader, XzWriter, XzWriterMt};
use rayon::prelude::*;
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::num::NonZeroU64;
use std::path::{Path, PathBuf};
use std::time::Instant;

const MEMBER_BLOCK_BYTES: usize = 1024 * 1024;

#[derive(Clone, Copy)]
enum MemberCodec {
    Gzip(u32),
    Bzip2(u32),
}

fn encode_member(codec: MemberCodec, data: &[u8]) -> io::Result<Vec<u8>> {
    let mut out = Vec::with_capacity(data.len() / 2 + 64);
    match codec {
        MemberCodec::Gzip(lvl) => {
            let mut enc = GzEncoder::new(&mut out, flate2::Compression::new(lvl));
            enc.write_all(data)?;
            enc.finish()?;
        }
        MemberCodec::Bzip2(lvl) => {
            let mut enc = BzEncoder::new(&mut out, bzip2::Compression::new(lvl.max(1)));
            enc.write_all(data)?;
            enc.finish()?;
        }
    }
    Ok(out)
}

/// Buffers incoming stream bytes into `1 MiB` independent blocks and compresses waves in parallel
/// into standard concatenated RFC 1952 Gzip members or independent Bzip2 streams.
struct ParallelMemberWriter<W: Write> {
    inner: Option<W>,
    codec: MemberCodec,
    threads: usize,
    max_wave: usize,
    current: Vec<u8>,
    wave: Vec<Vec<u8>>,
    finished: bool,
}

impl<W: Write> ParallelMemberWriter<W> {
    fn new(inner: W, codec: MemberCodec, threads: usize) -> Self {
        let max_wave = threads.clamp(2, 16);
        Self {
            inner: Some(inner),
            codec,
            threads,
            max_wave,
            current: Vec::with_capacity(MEMBER_BLOCK_BYTES),
            wave: Vec::with_capacity(max_wave),
            finished: false,
        }
    }

    fn flush_wave(&mut self) -> io::Result<()> {
        if self.wave.is_empty() {
            return Ok(());
        }
        let batch = std::mem::take(&mut self.wave);
        let codec = self.codec;
        let encoded: Vec<io::Result<Vec<u8>>> = if batch.len() == 1 {
            vec![encode_member(codec, &batch[0])]
        } else {
            run_in_pool(self.threads, || {
                batch.par_iter().map(|b| encode_member(codec, b)).collect()
            })
        };
        let Some(ref mut out) = self.inner else {
            return Ok(());
        };
        for res in encoded {
            let member = res?;
            out.write_all(&member)?;
        }
        Ok(())
    }

    fn finish_inner(&mut self) -> io::Result<()> {
        if self.finished {
            return Ok(());
        }
        self.finished = true;
        if !self.current.is_empty() {
            let last = std::mem::take(&mut self.current);
            self.wave.push(last);
        }
        self.flush_wave()?;
        if let Some(mut out) = self.inner.take() {
            out.flush()?;
        }
        Ok(())
    }
}

impl<W: Write> Write for ParallelMemberWriter<W> {
    fn write(&mut self, mut buf: &[u8]) -> io::Result<usize> {
        let total = buf.len();
        while !buf.is_empty() {
            let avail = MEMBER_BLOCK_BYTES - self.current.len();
            let take = buf.len().min(avail);
            self.current.extend_from_slice(&buf[..take]);
            buf = &buf[take..];
            if self.current.len() >= MEMBER_BLOCK_BYTES {
                let full =
                    std::mem::replace(&mut self.current, Vec::with_capacity(MEMBER_BLOCK_BYTES));
                self.wave.push(full);
                if self.wave.len() >= self.max_wave {
                    self.flush_wave()?;
                }
            }
        }
        Ok(total)
    }

    fn flush(&mut self) -> io::Result<()> {
        if self.finished {
            return Ok(());
        }
        if !self.current.is_empty() {
            let partial = std::mem::take(&mut self.current);
            self.wave.push(partial);
        }
        self.flush_wave()?;
        if let Some(ref mut out) = self.inner {
            out.flush()?;
        }
        Ok(())
    }
}

impl<W: Write> Drop for ParallelMemberWriter<W> {
    fn drop(&mut self) {
        let _ = self.finish_inner();
    }
}

fn make_decoder<'a>(format: ArchiveFormat, file: File) -> Result<Box<dyn Read + 'a>> {
    let reader = BufReader::with_capacity(256 * 1024, file);
    match format {
        ArchiveFormat::Gz | ArchiveFormat::TarGz => Ok(Box::new(MultiGzDecoder::new(reader))),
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
    let t = effective_threads(threads);
    let writer = BufWriter::with_capacity(512 * 1024, output);
    match format {
        ArchiveFormat::Gz | ArchiveFormat::TarGz => {
            if t > 1 {
                Ok(Box::new(ParallelMemberWriter::new(
                    writer,
                    MemberCodec::Gzip(lvl as u32),
                    t,
                )))
            } else {
                Ok(Box::new(GzEncoder::new(
                    writer,
                    flate2::Compression::new(lvl as u32),
                )))
            }
        }
        ArchiveFormat::Zst | ArchiveFormat::TarZst => {
            let mut enc = zstd::stream::write::Encoder::new(writer, map_zstd_level(lvl))
                .map_err(|e| OxideError::Codec(format!("zstd encoder error: {e}")))?;
            let zt = t.min(16) as u32;
            if zt > 1 {
                let _ = enc.multithread(zt);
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
            let xt = t.min(16) as u32;
            if xt > 1 {
                opts.set_block_size(NonZeroU64::new(4 * 1024 * 1024));
                let enc = XzWriterMt::new(writer, opts, xt)
                    .map_err(|e| OxideError::Codec(format!("xz mt encoder error: {e}")))?;
                Ok(Box::new(enc.auto_finish()))
            } else {
                let enc = XzWriter::new(writer, opts)
                    .map_err(|e| OxideError::Codec(format!("xz encoder error: {e}")))?;
                Ok(Box::new(enc.auto_finish()))
            }
        }
        ArchiveFormat::Bz2 | ArchiveFormat::TarBz2 => {
            if t > 1 {
                Ok(Box::new(ParallelMemberWriter::new(
                    writer,
                    MemberCodec::Bzip2(lvl.max(1) as u32),
                    t,
                )))
            } else {
                Ok(Box::new(BzEncoder::new(
                    writer,
                    bzip2::Compression::new(lvl.max(1) as u32),
                )))
            }
        }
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

    let mut reader = BufReader::with_capacity(256 * 1024, File::open(src_path)?);
    let out_file = File::create(output)?;
    let mut encoder = make_stream_writer(format, out_file, options.level, options.threads)?;

    let mut buf = vec![0u8; 256 * 1024];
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
    let mut out = BufWriter::with_capacity(512 * 1024, File::create(&final_path)?);
    let mut copy_buf = vec![0u8; 256 * 1024];
    let budget = BudgetTracker::new(options.max_total_size);
    let written = copy_limited_with_buf(&mut decoder, &mut out, &mut copy_buf, &budget, cancel)?;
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
    let mut copy_buf = vec![0u8; 256 * 1024];
    let budget = BudgetTracker::new(u64::MAX);
    let verified = copy_limited_with_buf(&mut decoder, &mut sink, &mut copy_buf, &budget, cancel)?;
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

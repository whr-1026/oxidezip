//! Built-in compression & decompression benchmark suite across supported formats.

use crate::error::Result;
use crate::format::ArchiveFormat;
use crate::options::{CancelToken, CompressOptions, ExtractOptions, ZipMethod};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Measured benchmark result for a single compression format.
#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct BenchResult {
    pub format: ArchiveFormat,
    pub label: String,
    pub original_bytes: u64,
    pub compressed_bytes: u64,
    pub ratio_pct: f64,
    pub compress_ms: u128,
    pub decompress_ms: u128,
    pub compress_mb_s: f64,
    pub decompress_mb_s: f64,
}

fn calc_mb_s(bytes: u64, elapsed_ms: f64) -> f64 {
    if elapsed_ms <= 0.001 {
        0.0
    } else {
        (bytes as f64 / (1024.0 * 1024.0)) / (elapsed_ms / 1000.0)
    }
}

fn build_synthetic_corpus(dir: &Path) -> Result<PathBuf> {
    let corpus = dir.join("oxidezip_bench_corpus");
    fs::create_dir_all(&corpus)?;

    // Mix of repetitive source-like text, structured JSON, and multilingual content (~2 MiB total).
    let mut code = String::with_capacity(900_000);
    for i in 0..5_000u32 {
        code.push_str(&format!(
            "pub fn process_chunk_{i}(input: &[u8], level: u8) -> Result<usize> {{ let h = (input.len() * 31) ^ {i}; if level > 6 {{ Ok(h + 1) }} else {{ Ok(h) }} }}\n"
        ));
    }
    fs::write(corpus.join("source_sample.rs"), code.as_bytes())?;

    let mut json = String::with_capacity(900_000);
    json.push('[');
    for i in 0..6_000u32 {
        if i > 0 {
            json.push(',');
        }
        json.push_str(&format!(
            "{{\"id\":{i},\"name\":\"项目模块_{}\",\"status\":\"active\",\"ratio\":{:.2}}}",
            i % 32,
            (i % 97) as f64 * 0.95
        ));
    }
    json.push(']');
    fs::write(corpus.join("dataset.json"), json.as_bytes())?;

    let mut log = String::with_capacity(400_000);
    for i in 0..3_000u32 {
        log.push_str(&format!(
            "2026-12-30T23:{:02}:{:02}Z INFO oxidezip::engine chunk={} packed={} saved=72.4%\n",
            (i / 60) % 60,
            i % 60,
            i,
            i * 37
        ));
    }
    fs::write(corpus.join("engine.log"), log.as_bytes())?;

    Ok(corpus)
}

fn dir_size(path: &Path) -> u64 {
    if path.is_file() {
        return fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    }
    walkdir::WalkDir::new(path)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .filter_map(|e| e.metadata().ok())
        .map(|m| m.len())
        .sum()
}

/// Run a live comparative benchmark across core archive formats.
/// When `input` is `None`, a built-in ~2 MiB mixed source/JSON/log corpus is generated.
pub fn run_benchmark(
    input: Option<&Path>,
    level: u8,
    threads: usize,
    cancel: &CancelToken,
) -> Result<Vec<BenchResult>> {
    let temp = std::env::temp_dir().join(format!(
        "oxidezip_bench_{}_{}",
        std::process::id(),
        Instant::now().elapsed().as_nanos()
    ));
    fs::create_dir_all(&temp)?;

    let target = match input {
        Some(p) => p.to_path_buf(),
        None => build_synthetic_corpus(&temp)?,
    };
    let original_bytes = dir_size(&target).max(1);

    let formats: &[(ArchiveFormat, ZipMethod, &str)] = &[
        (
            ArchiveFormat::Oxz,
            ZipMethod::Deflated,
            "OXZ (Pure-Rust MT)",
        ),
        (ArchiveFormat::Zip, ZipMethod::Zstd, "ZIP (Zstd MT)"),
        (
            ArchiveFormat::Zip,
            ZipMethod::Deflated,
            "ZIP (Deflate SIMD)",
        ),
        (
            ArchiveFormat::TarZst,
            ZipMethod::Deflated,
            "TAR.ZST (Zstd MT)",
        ),
        (
            ArchiveFormat::SevenZ,
            ZipMethod::Deflated,
            "7Z (LZMA2 Solid MT)",
        ),
        (
            ArchiveFormat::TarGz,
            ZipMethod::Deflated,
            "TAR.GZ (Gzip MT)",
        ),
        (
            ArchiveFormat::TarBz2,
            ZipMethod::Deflated,
            "TAR.BZ2 (Bzip2 MT)",
        ),
        (
            ArchiveFormat::TarXz,
            ZipMethod::Deflated,
            "TAR.XZ (LZMA2 MT)",
        ),
    ];

    let mut results = Vec::with_capacity(formats.len());
    for &(fmt, zmeth, label) in formats {
        if cancel.is_cancelled() {
            let _ = fs::remove_dir_all(&temp);
            return Err(crate::error::OxideError::Cancelled);
        }
        let archive_path = temp.join(format!("bench_out.{}", fmt.default_extension()));
        let extract_dir = temp.join(format!(
            "bench_ext_{}",
            fmt.default_extension().replace('.', "_")
        ));

        let c_opts = CompressOptions {
            format: Some(fmt),
            level,
            threads,
            zip_method: zmeth,
            ..Default::default()
        };
        let t0 = Instant::now();
        crate::compress(
            std::slice::from_ref(&target),
            &archive_path,
            &c_opts,
            None,
            cancel,
        )?;
        let c_elapsed = t0.elapsed();

        let compressed_bytes = fs::metadata(&archive_path).map(|m| m.len()).unwrap_or(0);
        let ratio_pct = (1.0 - (compressed_bytes as f64 / original_bytes as f64)) * 100.0;

        let e_opts = ExtractOptions::default();
        let t1 = Instant::now();
        crate::extract(&archive_path, &extract_dir, &e_opts, None, cancel)?;
        let d_elapsed = t1.elapsed();

        results.push(BenchResult {
            format: fmt,
            label: label.to_string(),
            original_bytes,
            compressed_bytes,
            ratio_pct,
            compress_ms: c_elapsed.as_millis(),
            decompress_ms: d_elapsed.as_millis(),
            compress_mb_s: calc_mb_s(original_bytes, c_elapsed.as_secs_f64() * 1000.0),
            decompress_mb_s: calc_mb_s(original_bytes, d_elapsed.as_secs_f64() * 1000.0),
        });

        let _ = fs::remove_file(&archive_path);
        let _ = fs::remove_dir_all(&extract_dir);
    }

    let _ = fs::remove_dir_all(&temp);
    Ok(results)
}

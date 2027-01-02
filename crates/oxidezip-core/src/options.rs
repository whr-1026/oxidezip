use crate::error::{OxideError, Result};
use crate::format::ArchiveFormat;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// Default maximum total extracted bytes across a single archive (16 GiB).
pub const DEFAULT_MAX_EXTRACT_SIZE: u64 = 16 * 1024 * 1024 * 1024;
/// Default maximum number of entries permitted during extraction.
pub const DEFAULT_MAX_ENTRIES: usize = 1_000_000;

/// Behavior when extracting a file whose destination path already exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "lowercase"))]
pub enum OverwritePolicy {
    #[default]
    Overwrite,
    Skip,
    Rename,
    Fail,
}

/// Optional compression method override for ZIP archives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "lowercase"))]
pub enum ZipMethod {
    Stored,
    #[default]
    Deflated,
    Zstd,
    Bzip2,
}

/// Parameters controlling archive creation.
#[derive(Debug, Clone)]
pub struct CompressOptions {
    pub format: Option<ArchiveFormat>,
    /// Unified compression level from 0 (Store) to 9 (Ultra).
    pub level: u8,
    /// Number of worker threads (0 = automatic CPU detection).
    pub threads: usize,
    /// Optional password for encrypted formats (ZIP AES-256, 7z AES-256).
    pub password: Option<String>,
    /// Glob patterns to exclude relative to input root (e.g. `*.tmp`, `target/**`).
    pub exclude_patterns: Vec<String>,
    /// Keep the top-level directory name when compressing a directory.
    pub preserve_root_dir: bool,
    /// Follow filesystem symlinks while collecting input files.
    pub follow_symlinks: bool,
    /// Compression codec for ZIP archives.
    pub zip_method: ZipMethod,
    /// Optional split volume size in bytes (creates `.001`, `.002`, ...).
    pub volume_size: Option<u64>,
    /// Automatically store known pre-compressed media/archive extensions without wasting CPU.
    pub auto_store_incompressible: bool,
}

impl Default for CompressOptions {
    fn default() -> Self {
        Self {
            format: None,
            level: 6,
            threads: 0,
            password: None,
            exclude_patterns: Vec::new(),
            preserve_root_dir: true,
            follow_symlinks: false,
            zip_method: ZipMethod::Deflated,
            volume_size: None,
            auto_store_incompressible: true,
        }
    }
}

/// Returns `true` for strictly pre-compressed binary/media/archive extensions where
/// re-compressing wastes CPU for negligible or zero size savings.
pub fn is_incompressible_extension(path: &str) -> bool {
    let Some((_, ext)) = path.rsplit_once('.') else {
        return false;
    };
    if ext.contains('/') || ext.contains('\\') {
        return false;
    }
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "jpg"
            | "jpeg"
            | "png"
            | "webp"
            | "avif"
            | "heic"
            | "heif"
            | "gif"
            | "jxl"
            | "mp4"
            | "m4v"
            | "mkv"
            | "mov"
            | "webm"
            | "wmv"
            | "flv"
            | "ts"
            | "avi"
            | "3gp"
            | "mp3"
            | "aac"
            | "m4a"
            | "ogg"
            | "opus"
            | "wma"
            | "flac"
            | "zip"
            | "7z"
            | "rar"
            | "gz"
            | "tgz"
            | "zst"
            | "tzst"
            | "xz"
            | "txz"
            | "bz2"
            | "tbz2"
            | "oxz"
            | "lz4"
            | "br"
            | "cab"
            | "deb"
            | "rpm"
            | "apk"
            | "ipa"
            | "jar"
            | "whl"
            | "nupkg"
            | "woff2"
            | "cbz"
            | "epub"
    )
}

/// Parameters controlling archive extraction.
#[derive(Debug, Clone)]
pub struct ExtractOptions {
    pub password: Option<String>,
    pub overwrite: OverwritePolicy,
    /// Avoid messy multi-file dumps by auto-creating `<archive_stem>/` when >1 top-level entry exists.
    pub smart_extract: bool,
    /// Maximum cumulative decompressed bytes allowed (anti Zip-Bomb guard).
    pub max_total_size: u64,
    /// Maximum archive entry count allowed.
    pub max_entries: usize,
    /// Optional number of leading path segments to strip from extracted entries.
    pub strip_components: usize,
}

impl Default for ExtractOptions {
    fn default() -> Self {
        Self {
            password: None,
            overwrite: OverwritePolicy::Overwrite,
            smart_extract: false,
            max_total_size: DEFAULT_MAX_EXTRACT_SIZE,
            max_entries: DEFAULT_MAX_ENTRIES,
            strip_components: 0,
        }
    }
}

/// Metadata for a single entry inside an archive.
#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ArchiveEntry {
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
    pub compressed_size: u64,
    pub modified: Option<i64>,
    pub encrypted: bool,
    pub method: String,
}

impl ArchiveEntry {
    /// Compression savings percentage in `[0.0, 100.0]` (may be negative if larger than raw).
    pub fn ratio_saved_pct(&self) -> f64 {
        if self.is_dir || self.size == 0 {
            0.0
        } else {
            (1.0 - (self.compressed_size as f64 / self.size as f64)) * 100.0
        }
    }
}

/// High-level summary of an archive file.
#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ArchiveInfo {
    pub format: ArchiveFormat,
    pub format_name: String,
    pub file_size: u64,
    pub entry_count: usize,
    pub file_count: usize,
    pub dir_count: usize,
    pub total_size: u64,
    pub total_compressed_size: u64,
    pub encrypted: bool,
    pub overall_ratio_pct: f64,
}

/// Summary returned after a successful integrity test.
#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct TestResult {
    pub format: ArchiveFormat,
    pub entries_tested: usize,
    pub bytes_verified: u64,
    pub ok: bool,
}

/// Summary returned after a compression or extraction operation.
#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct OperationSummary {
    pub format: ArchiveFormat,
    pub entries_processed: usize,
    pub bytes_in: u64,
    pub bytes_out: u64,
    pub elapsed_ms: u128,
    pub output_path: String,
}

/// Snapshot emitted during long-running operations.
#[derive(Debug, Clone, Default)]
pub struct ProgressEvent {
    pub current_file: String,
    pub entries_done: usize,
    pub entries_total: usize,
    pub bytes_processed: u64,
    pub bytes_total: u64,
}

pub type ProgressCallback = Arc<dyn Fn(ProgressEvent) + Send + Sync>;

/// Thread-safe cooperative cancellation flag.
#[derive(Debug, Clone, Default)]
pub struct CancelToken(Arc<AtomicBool>);

impl CancelToken {
    pub fn new() -> Self {
        Self(Arc::new(AtomicBool::new(false)))
    }

    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }

    pub fn check(&self) -> Result<()> {
        if self.is_cancelled() {
            Err(OxideError::Cancelled)
        } else {
            Ok(())
        }
    }
}

/// Resolve thread count (`0` => available parallelism, minimum 1).
pub fn effective_threads(requested: usize) -> usize {
    if requested == 0 {
        std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1)
    } else {
        requested.max(1)
    }
}

/// Run `f` on the global Rayon pool when using all cores (`threads == 0` or `>= avail`),
/// avoiding expensive per-call `ThreadPool` OS thread creation/teardown.
pub fn run_in_pool<R: Send>(threads: usize, f: impl FnOnce() -> R + Send) -> R {
    let avail = effective_threads(0);
    if threads == 0 || threads >= avail {
        f()
    } else if let Ok(pool) = rayon::ThreadPoolBuilder::new()
        .num_threads(threads.max(1))
        .build()
    {
        pool.install(f)
    } else {
        f()
    }
}

/// Map unified compression level `0..=9` to zstd's `-7..=22` scale.
pub fn map_zstd_level(level: u8) -> i32 {
    match level {
        0 => -1,
        1 => 1,
        2 => 2,
        3..=5 => 3,
        6 => 5,
        7 => 9,
        8 => 14,
        _ => 19,
    }
}

/// Clamp unified compression level to `0..=9`.
pub fn clamp_level(level: u8) -> u8 {
    level.min(9)
}

/// Howard Hinnant's civil calendar conversion (days since 1970-01-01 -> Y-M-D).
pub fn days_to_ymd(z: i64) -> (i32, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = y + if m <= 2 { 1 } else { 0 };
    (y as i32, m as u32, d as u32)
}

/// Howard Hinnant's civil calendar conversion (Y-M-D -> days since 1970-01-01).
pub fn ymd_to_days(y: i32, m: u32, d: u32) -> i64 {
    let y = y as i64 - if m <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let m = m as u64;
    let d = d as u64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe as i64 - 719_468
}

/// Format an optional Unix timestamp (UTC) as compact `YYYY-MM-DD HH:MM`.
pub fn format_unix_timestamp(ts: Option<i64>) -> String {
    let Some(t) = ts else {
        return "—".to_string();
    };
    let days = t.div_euclid(86_400);
    let sod = t.rem_euclid(86_400);
    let (y, m, d) = days_to_ymd(days);
    let hour = sod / 3600;
    let minute = (sod % 3600) / 60;
    format!("{y:04}-{m:02}-{d:02} {hour:02}:{minute:02}")
}

/// Format a byte count into a human-readable string (e.g. `12.40 MiB`).
pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut val = bytes as f64;
    let mut idx = 0usize;
    while val >= 1024.0 && idx < UNITS.len() - 1 {
        val /= 1024.0;
        idx += 1;
    }
    format!("{val:.2} {}", UNITS[idx])
}

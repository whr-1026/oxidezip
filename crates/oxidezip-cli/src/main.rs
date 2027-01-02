use clap::{Parser, Subcommand, ValueEnum};
use indicatif::{ProgressBar, ProgressStyle};
use oxidezip_core::{
    add_entries, archive_info, compress, compute_file_hashes, convert_archive, delete_entries,
    extract, format_bytes, join_volumes, list, read_entry_bytes, run_benchmark, split_file,
    test_archive, ArchiveFormat, CancelToken, CompressOptions, ExtractOptions, OverwritePolicy,
    ProgressCallback, ZipMethod, DEFAULT_MAX_EXTRACT_SIZE,
};
use serde::Serialize;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Parser)]
#[command(
    name = "oxidezip",
    version,
    about = "OxideZip — Fast, safe cross-platform compression & decompression tool in Rust"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Clone, Copy, ValueEnum)]
enum CliOverwrite {
    Overwrite,
    Skip,
    Rename,
    Fail,
}

impl From<CliOverwrite> for OverwritePolicy {
    fn from(value: CliOverwrite) -> Self {
        match value {
            CliOverwrite::Overwrite => OverwritePolicy::Overwrite,
            CliOverwrite::Skip => OverwritePolicy::Skip,
            CliOverwrite::Rename => OverwritePolicy::Rename,
            CliOverwrite::Fail => OverwritePolicy::Fail,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum CliZipMethod {
    Stored,
    Deflated,
    Zstd,
    Bzip2,
}

impl From<CliZipMethod> for ZipMethod {
    fn from(value: CliZipMethod) -> Self {
        match value {
            CliZipMethod::Stored => ZipMethod::Stored,
            CliZipMethod::Deflated => ZipMethod::Deflated,
            CliZipMethod::Zstd => ZipMethod::Zstd,
            CliZipMethod::Bzip2 => ZipMethod::Bzip2,
        }
    }
}

#[derive(Subcommand)]
enum Commands {
    /// Compress files or directories into an archive
    #[command(alias = "c")]
    Compress {
        /// Output archive path (format inferred from extension unless -f is set)
        output: PathBuf,
        /// Input files or directories
        #[arg(required = true)]
        inputs: Vec<PathBuf>,
        /// Override output format (zip, 7z, oxz, tar, tar.gz, tar.zst, tar.xz, tar.bz2, gz, zst, xz, bz2)
        #[arg(short, long)]
        format: Option<String>,
        /// Compression level (0 = store, 1 = fast, 6 = default, 9 = ultra)
        #[arg(short, long, default_value_t = 6)]
        level: u8,
        /// Worker threads (0 = auto)
        #[arg(short = 'j', long, default_value_t = 0)]
        threads: usize,
        /// Password for AES-256 encryption (zip / 7z)
        #[arg(short, long)]
        password: Option<String>,
        /// Exclude glob pattern (repeatable)
        #[arg(long)]
        exclude: Vec<String>,
        /// Compression method for ZIP archives
        #[arg(long, value_enum, default_value_t = CliZipMethod::Deflated)]
        zip_method: CliZipMethod,
        /// Do not include the root directory name itself when archiving a folder
        #[arg(long)]
        no_root_dir: bool,
        /// Disable automatic Stored mode for incompressible media/archive extensions
        #[arg(long)]
        no_auto_store: bool,
        /// Split output archive into volumes of N MiB (.001, .002, ...)
        #[arg(long)]
        split_mb: Option<u64>,
        /// Emit structured JSON output
        #[arg(long)]
        json: bool,
    },

    /// Extract an archive safely (with Zip Slip & Zip Bomb guards)
    #[command(alias = "x")]
    Extract {
        /// Input archive path
        archive: PathBuf,
        /// Output directory (defaults to current directory)
        #[arg(short, long, default_value = ".")]
        output: PathBuf,
        /// Password for encrypted archives
        #[arg(short, long)]
        password: Option<String>,
        /// Automatically wrap multi-root archives in <archive_stem>/
        #[arg(long)]
        smart: bool,
        /// Overwrite policy when destination file already exists
        #[arg(long, value_enum, default_value_t = CliOverwrite::Overwrite)]
        overwrite: CliOverwrite,
        /// Maximum cumulative extracted size in bytes (anti Zip-Bomb limit)
        #[arg(long, default_value_t = DEFAULT_MAX_EXTRACT_SIZE)]
        max_extract_size: u64,
        /// Number of leading path components to strip
        #[arg(long, default_value_t = 0)]
        strip_components: usize,
        /// Emit structured JSON output
        #[arg(long)]
        json: bool,
    },

    /// List entries inside an archive
    #[command(alias = "l")]
    List {
        archive: PathBuf,
        #[arg(short, long)]
        password: Option<String>,
        #[arg(long)]
        json: bool,
    },

    /// Verify archive integrity without writing extracted files to disk
    #[command(alias = "t")]
    Test {
        archive: PathBuf,
        #[arg(short, long)]
        password: Option<String>,
        #[arg(long)]
        json: bool,
    },

    /// Show summary metadata for an archive
    #[command(alias = "i")]
    Info {
        archive: PathBuf,
        #[arg(short, long)]
        password: Option<String>,
        #[arg(long)]
        json: bool,
    },

    /// Stream a single entry's raw contents to stdout
    Cat {
        archive: PathBuf,
        entry_path: String,
        #[arg(short, long)]
        password: Option<String>,
        /// Maximum bytes to output (default 64 MiB)
        #[arg(long, default_value_t = 64 * 1024 * 1024)]
        max_bytes: usize,
    },

    /// Benchmark supported formats on a file/directory or built-in corpus
    #[command(alias = "b")]
    Bench {
        /// Optional input file or directory (uses built-in ~2 MiB corpus when omitted)
        path: Option<PathBuf>,
        #[arg(short, long, default_value_t = 6)]
        level: u8,
        #[arg(short = 'j', long, default_value_t = 0)]
        threads: usize,
        #[arg(long)]
        json: bool,
    },

    /// Display all supported compression & archive formats
    Formats,

    /// Compute CRC32, SHA-256, and BLAKE3 hashes for a file
    Hash {
        file: PathBuf,
        #[arg(long)]
        json: bool,
    },

    /// Split a file into numbered volumes (.001, .002, ...)
    Split {
        file: PathBuf,
        /// Volume size in MiB (minimum 1 MiB)
        #[arg(long)]
        size_mb: u64,
        /// Remove the original unsplit file after splitting
        #[arg(long)]
        remove_original: bool,
    },

    /// Join split volumes (.001, .002, ...) back into a single file
    Join {
        first_volume: PathBuf,
        #[arg(short, long)]
        output: PathBuf,
    },

    /// Append files or folders into an existing archive
    Add {
        archive: PathBuf,
        #[arg(required = true)]
        inputs: Vec<PathBuf>,
        #[arg(long, default_value = "")]
        subdir: String,
        #[arg(short, long)]
        password: Option<String>,
        #[arg(short, long, default_value_t = 6)]
        level: u8,
    },

    /// Delete one or more entries from an existing archive
    Delete {
        archive: PathBuf,
        #[arg(required = true)]
        entries: Vec<String>,
        #[arg(short, long)]
        password: Option<String>,
    },

    /// Convert an archive from one format to another
    Convert {
        source: PathBuf,
        output: PathBuf,
        #[arg(short, long)]
        format: Option<String>,
        #[arg(short, long, default_value_t = 6)]
        level: u8,
        #[arg(short, long)]
        password: Option<String>,
        #[arg(long)]
        src_password: Option<String>,
    },
}

#[derive(Serialize)]
struct FormatRow {
    id: &'static str,
    extension: &'static str,
    name: &'static str,
    multi_file: bool,
    encryption: bool,
    multithread: bool,
    write: bool,
}

fn make_progress(enabled: bool) -> (Option<ProgressBar>, Option<ProgressCallback>) {
    if !enabled {
        return (None, None);
    }
    let pb = ProgressBar::new(100);
    if let Ok(style) =
        ProgressStyle::with_template("{spinner:.cyan} [{bar:32.cyan/blue}] {percent:>3}% {msg}")
    {
        pb.set_style(style.progress_chars("#>-"));
    }
    let pb_clone = pb.clone();
    let cb: ProgressCallback = Arc::new(move |ev| {
        if ev.bytes_total > 0 {
            let pct = ((ev.bytes_processed as f64 / ev.bytes_total as f64) * 100.0)
                .clamp(0.0, 100.0) as u64;
            pb_clone.set_position(pct);
        } else if ev.entries_total > 0 {
            let pct = ((ev.entries_done as f64 / ev.entries_total as f64) * 100.0).clamp(0.0, 100.0)
                as u64;
            pb_clone.set_position(pct);
        }
        pb_clone.set_message(ev.current_file);
    });
    (Some(pb), Some(cb))
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();
    let cancel = CancelToken::new();

    match cli.command {
        Commands::Compress {
            output,
            inputs,
            format,
            level,
            threads,
            password,
            exclude,
            zip_method,
            no_root_dir,
            no_auto_store,
            split_mb,
            json,
        } => {
            let parsed_fmt = match format {
                Some(ref name) => Some(
                    ArchiveFormat::from_name(name)
                        .ok_or_else(|| format!("Unknown format: {name}"))?,
                ),
                None => None,
            };
            let opts = CompressOptions {
                format: parsed_fmt,
                level,
                threads,
                password,
                exclude_patterns: exclude,
                preserve_root_dir: !no_root_dir,
                follow_symlinks: false,
                zip_method: zip_method.into(),
                volume_size: split_mb.map(|mb| mb.saturating_mul(1024 * 1024)),
                auto_store_incompressible: !no_auto_store,
            };
            let (pb, cb) = make_progress(!json);
            let summary = compress(&inputs, &output, &opts, cb, &cancel)?;
            if let Some(p) = pb {
                p.finish_and_clear();
            }
            if json {
                println!("{}", serde_json::to_string_pretty(&summary)?);
            } else {
                let ratio = if summary.bytes_in == 0 {
                    0.0
                } else {
                    (1.0 - (summary.bytes_out as f64 / summary.bytes_in as f64)) * 100.0
                };
                println!(
                    "Compressed {} entries -> {} ({} -> {}, {:.1}% saved, {} ms)",
                    summary.entries_processed,
                    summary.output_path,
                    format_bytes(summary.bytes_in),
                    format_bytes(summary.bytes_out),
                    ratio,
                    summary.elapsed_ms
                );
            }
        }

        Commands::Extract {
            archive,
            output,
            password,
            smart,
            overwrite,
            max_extract_size,
            strip_components,
            json,
        } => {
            let opts = ExtractOptions {
                password,
                overwrite: overwrite.into(),
                smart_extract: smart,
                max_total_size: max_extract_size,
                strip_components,
                ..Default::default()
            };
            let (pb, cb) = make_progress(!json);
            let summary = extract(&archive, &output, &opts, cb, &cancel)?;
            if let Some(p) = pb {
                p.finish_and_clear();
            }
            if json {
                println!("{}", serde_json::to_string_pretty(&summary)?);
            } else {
                println!(
                    "Extracted {} entries -> {} ({} written, {} ms)",
                    summary.entries_processed,
                    summary.output_path,
                    format_bytes(summary.bytes_out),
                    summary.elapsed_ms
                );
            }
        }

        Commands::List {
            archive,
            password,
            json,
        } => {
            let entries = list(&archive, password.as_deref())?;
            if json {
                println!("{}", serde_json::to_string_pretty(&entries)?);
            } else {
                println!(
                    "{:<12} {:<12} {:>7} {:<3} {:<13} PATH",
                    "SIZE", "PACKED", "SAVED", "ENC", "METHOD"
                );
                println!("{}", "-".repeat(78));
                let mut total_raw = 0u64;
                let mut total_packed = 0u64;
                for e in &entries {
                    let enc = if e.encrypted { "*" } else { "" };
                    let size_s = if e.is_dir {
                        "<DIR>".to_string()
                    } else {
                        total_raw += e.size;
                        total_packed += e.compressed_size;
                        format_bytes(e.size)
                    };
                    let packed_s = if e.is_dir {
                        "-".to_string()
                    } else {
                        format_bytes(e.compressed_size)
                    };
                    let ratio_s = if e.is_dir || e.size == 0 {
                        "-".to_string()
                    } else {
                        format!("{:.1}%", e.ratio_saved_pct())
                    };
                    println!(
                        "{:<12} {:<12} {:>7} {:<3} {:<13} {}",
                        size_s, packed_s, ratio_s, enc, e.method, e.path
                    );
                }
                println!("{}", "-".repeat(78));
                println!(
                    "Total: {} entries | Raw: {} | Packed: {}",
                    entries.len(),
                    format_bytes(total_raw),
                    format_bytes(total_packed)
                );
            }
        }

        Commands::Test {
            archive,
            password,
            json,
        } => {
            let (pb, cb) = make_progress(!json);
            let res = test_archive(&archive, password.as_deref(), cb, &cancel)?;
            if let Some(p) = pb {
                p.finish_and_clear();
            }
            if json {
                println!("{}", serde_json::to_string_pretty(&res)?);
            } else {
                println!(
                    "OK [{}] — verified {} entries ({})",
                    res.format,
                    res.entries_tested,
                    format_bytes(res.bytes_verified)
                );
            }
        }

        Commands::Info {
            archive,
            password,
            json,
        } => {
            let info = archive_info(&archive, password.as_deref())?;
            if json {
                println!("{}", serde_json::to_string_pretty(&info)?);
            } else {
                println!("Archive      : {}", archive.display());
                println!("Format       : {} ({})", info.format, info.format_name);
                println!("Archive Size : {}", format_bytes(info.file_size));
                println!(
                    "Entries      : {} ({} files, {} folders)",
                    info.entry_count, info.file_count, info.dir_count
                );
                println!("Raw Size     : {}", format_bytes(info.total_size));
                println!("Saved        : {:.1}%", info.overall_ratio_pct);
                println!(
                    "Encrypted    : {}",
                    if info.encrypted { "Yes" } else { "No" }
                );
            }
        }

        Commands::Cat {
            archive,
            entry_path,
            password,
            max_bytes,
        } => {
            let bytes = read_entry_bytes(&archive, &entry_path, password.as_deref(), max_bytes)?;
            let mut stdout = std::io::stdout().lock();
            stdout.write_all(&bytes)?;
            stdout.flush()?;
        }

        Commands::Bench {
            path,
            level,
            threads,
            json,
        } => {
            let results = run_benchmark(path.as_deref(), level, threads, &cancel)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&results)?);
            } else {
                println!(
                    "{:<22} {:>11} {:>8} {:>12} {:>12}",
                    "FORMAT", "PACKED", "SAVED", "COMP MB/s", "DECOMP MB/s"
                );
                println!("{}", "-".repeat(71));
                for r in &results {
                    println!(
                        "{:<22} {:>11} {:>7.1}% {:>11.1} {:>11.1}",
                        r.label,
                        format_bytes(r.compressed_bytes),
                        r.ratio_pct,
                        r.compress_mb_s,
                        r.decompress_mb_s
                    );
                }
            }
        }

        Commands::Formats => {
            let rows: Vec<FormatRow> = ArchiveFormat::ALL
                .iter()
                .map(|f| FormatRow {
                    id: f.short_label(),
                    extension: f.default_extension(),
                    name: f.display_name(),
                    multi_file: f.supports_multiple_files(),
                    encryption: f.supports_encryption(),
                    multithread: f.supports_multithread(),
                    write: f.supports_compress(),
                })
                .collect();
            println!(
                "{:<10} {:<10} {:<6} {:<6} {:<4} {:<6} DESCRIPTION",
                "FORMAT", "EXT", "MULTI", "AES", "MT", "WRITE"
            );
            println!("{}", "-".repeat(80));
            for r in rows {
                println!(
                    "{:<10} .{:<9} {:<6} {:<6} {:<4} {:<6} {}",
                    r.id,
                    r.extension,
                    if r.multi_file { "yes" } else { "no" },
                    if r.encryption { "yes" } else { "no" },
                    if r.multithread { "yes" } else { "no" },
                    if r.write { "yes" } else { "no" },
                    r.name
                );
            }
        }

        Commands::Hash { file, json } => {
            let h = compute_file_hashes(&file, None, &cancel)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&h)?);
            } else {
                println!("File   : {}", file.display());
                println!("Size   : {}", format_bytes(h.file_size));
                println!("CRC32  : {}", h.crc32);
                println!("SHA256 : {}", h.sha256);
                println!("BLAKE3 : {}", h.blake3);
            }
        }

        Commands::Split {
            file,
            size_mb,
            remove_original,
        } => {
            let bytes = size_mb.max(1).saturating_mul(1024 * 1024);
            let parts = split_file(&file, bytes, remove_original)?;
            println!("Split into {} volume(s):", parts.len());
            for p in parts {
                println!("  {}", p.display());
            }
        }

        Commands::Join {
            first_volume,
            output,
        } => {
            let total = join_volumes(&first_volume, &output, &cancel)?;
            println!("Joined -> {} ({})", output.display(), format_bytes(total));
        }

        Commands::Add {
            archive,
            inputs,
            subdir,
            password,
            level,
        } => {
            let opts = CompressOptions {
                level,
                password,
                ..Default::default()
            };
            let sum = add_entries(&archive, &inputs, &subdir, &opts, None, &cancel)?;
            println!(
                "Updated {} ({} entries, {})",
                sum.output_path,
                sum.entries_processed,
                format_bytes(sum.bytes_out)
            );
        }

        Commands::Delete {
            archive,
            entries,
            password,
        } => {
            let sum = delete_entries(&archive, &entries, password.as_deref(), &cancel)?;
            println!(
                "Deleted {} item(s) from {} (new size {})",
                sum.entries_processed,
                sum.output_path,
                format_bytes(sum.bytes_out)
            );
        }

        Commands::Convert {
            source,
            output,
            format,
            level,
            password,
            src_password,
        } => {
            let parsed_fmt = match format {
                Some(ref name) => Some(
                    ArchiveFormat::from_name(name)
                        .ok_or_else(|| format!("Unknown format: {name}"))?,
                ),
                None => None,
            };
            let opts = CompressOptions {
                format: parsed_fmt,
                level,
                password,
                ..Default::default()
            };
            let sum = convert_archive(
                &source,
                &output,
                src_password.as_deref(),
                &opts,
                None,
                &cancel,
            )?;
            println!(
                "Converted {} -> {} ({}, {} ms)",
                source.display(),
                sum.output_path,
                format_bytes(sum.bytes_out),
                sum.elapsed_ms
            );
        }
    }

    Ok(())
}

fn main() {
    if let Err(err) = run() {
        eprintln!("error: {err}");
        std::process::exit(1);
    }
}

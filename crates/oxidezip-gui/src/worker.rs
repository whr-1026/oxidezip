//! Background worker threads for all OxideZip desktop operations.

use oxidezip_core::{
    add_entries, archive_info, compress, compute_file_hashes, convert_archive, default_extract_dir,
    delete_entries, extract, extract_entries, extract_single_entry, list, read_entry_bytes,
    resolve_volume_to_temp, run_benchmark, test_archive, ArchiveEntry, ArchiveInfo, BenchResult,
    CancelToken, CompressOptions, ExtractOptions, FileHashes, OperationSummary, OverwritePolicy,
    OxideError, ProgressCallback, ProgressEvent, TestResult,
};
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

#[derive(Debug)]
pub enum WorkerEvent {
    Opened {
        display_path: PathBuf,
        backing_path: PathBuf,
        info: ArchiveInfo,
        entries: Vec<ArchiveEntry>,
        password: Option<String>,
        is_temp_joined: bool,
    },
    Compressed {
        summary: OperationSummary,
        verify_ok: Option<bool>,
    },
    Extracted {
        summary: OperationSummary,
        open_folder: bool,
    },
    BatchExtracted {
        count: usize,
        total_entries: usize,
        total_bytes: u64,
        elapsed_ms: u128,
        last_dir: PathBuf,
        open_folder: bool,
    },
    OpenWithSystemReady {
        path: PathBuf,
        temp_dir: PathBuf,
    },
    Modified {
        message: String,
    },
    Converted(OperationSummary),
    Tested(TestResult),
    PreviewLoaded {
        entry_path: String,
        bytes: Vec<u8>,
        truncated: bool,
    },
    HashComputed(FileHashes),
    BenchFinished(Vec<BenchResult>),
    PasswordNeeded {
        pending_action: PendingPasswordAction,
        wrong_password: bool,
    },
    Error(String),
}

#[derive(Debug, Clone)]
pub enum PendingPasswordAction {
    OpenArchive(PathBuf),
    Extract {
        archive: PathBuf,
        selected: Vec<String>,
        dest: PathBuf,
        options: ExtractOptions,
        open_folder: bool,
    },
    Test(PathBuf),
    Preview {
        archive: PathBuf,
        entry_path: String,
    },
}

pub struct JobHandle {
    pub label: String,
    pub rx: mpsc::Receiver<WorkerEvent>,
    pub progress: Arc<Mutex<ProgressEvent>>,
    pub cancel: CancelToken,
    pub started: Instant,
}

fn spawn_job<F>(ctx: egui::Context, label: String, work: F) -> JobHandle
where
    F: FnOnce(mpsc::Sender<WorkerEvent>, ProgressCallback, CancelToken) + Send + 'static,
{
    let (tx, rx) = mpsc::channel();
    let progress = Arc::new(Mutex::new(ProgressEvent::default()));
    let progress_bg = Arc::clone(&progress);
    let cancel = CancelToken::new();
    let cancel_bg = cancel.clone();
    let ctx_bg = ctx.clone();

    let cb: ProgressCallback = Arc::new(move |ev| {
        if let Ok(mut guard) = progress_bg.lock() {
            *guard = ev;
        }
        ctx_bg.request_repaint();
    });

    thread::spawn(move || {
        work(tx, cb, cancel_bg);
        ctx.request_repaint();
    });

    JobHandle {
        label,
        rx,
        progress,
        cancel,
        started: Instant::now(),
    }
}

pub fn start_open(ctx: egui::Context, path: PathBuf, password: Option<String>) -> JobHandle {
    spawn_job(ctx, "正在打开...".to_string(), move |tx, _, cancel| {
        let (backing_path, is_temp_joined) = match resolve_volume_to_temp(&path, &cancel) {
            Ok(Some(joined)) => (joined, true),
            Ok(None) => (path.clone(), false),
            Err(e) => {
                let _ = tx.send(WorkerEvent::Error(e.to_string()));
                return;
            }
        };

        let pw = password.as_deref();
        match archive_info(&backing_path, pw)
            .and_then(|info| list(&backing_path, pw).map(|e| (info, e)))
        {
            Ok((info, entries)) => {
                let _ = tx.send(WorkerEvent::Opened {
                    display_path: path,
                    backing_path,
                    info,
                    entries,
                    password,
                    is_temp_joined,
                });
            }
            Err(OxideError::PasswordRequired) => {
                let _ = tx.send(WorkerEvent::PasswordNeeded {
                    pending_action: PendingPasswordAction::OpenArchive(path),
                    wrong_password: false,
                });
            }
            Err(OxideError::InvalidPassword) => {
                let _ = tx.send(WorkerEvent::PasswordNeeded {
                    pending_action: PendingPasswordAction::OpenArchive(path),
                    wrong_password: true,
                });
            }
            Err(e) => {
                let _ = tx.send(WorkerEvent::Error(e.to_string()));
            }
        }
    })
}

pub fn start_compress(
    ctx: egui::Context,
    inputs: Vec<PathBuf>,
    output: PathBuf,
    options: CompressOptions,
    verify_after: bool,
) -> JobHandle {
    spawn_job(
        ctx,
        "正在压缩...".to_string(),
        move |tx, cb, cancel| match compress(&inputs, &output, &options, Some(cb), &cancel) {
            Ok(summary) => {
                let verify_ok = if verify_after && options.volume_size.is_none() {
                    Some(test_archive(&output, options.password.as_deref(), None, &cancel).is_ok())
                } else {
                    None
                };
                let _ = tx.send(WorkerEvent::Compressed { summary, verify_ok });
            }
            Err(e) => {
                let _ = tx.send(WorkerEvent::Error(e.to_string()));
            }
        },
    )
}

pub fn start_extract(
    ctx: egui::Context,
    archive: PathBuf,
    selected: Vec<String>,
    dest: PathBuf,
    options: ExtractOptions,
    open_folder: bool,
) -> JobHandle {
    spawn_job(ctx, "正在解压...".to_string(), move |tx, cb, cancel| {
        let res = if selected.is_empty() {
            extract(&archive, &dest, &options, Some(cb), &cancel)
        } else {
            extract_entries(&archive, &selected, &dest, &options, Some(cb), &cancel)
        };
        match res {
            Ok(summary) => {
                let _ = tx.send(WorkerEvent::Extracted {
                    summary,
                    open_folder,
                });
            }
            Err(OxideError::PasswordRequired) => {
                let _ = tx.send(WorkerEvent::PasswordNeeded {
                    pending_action: PendingPasswordAction::Extract {
                        archive,
                        selected,
                        dest,
                        options,
                        open_folder,
                    },
                    wrong_password: false,
                });
            }
            Err(OxideError::InvalidPassword) => {
                let _ = tx.send(WorkerEvent::PasswordNeeded {
                    pending_action: PendingPasswordAction::Extract {
                        archive,
                        selected,
                        dest,
                        options,
                        open_folder,
                    },
                    wrong_password: true,
                });
            }
            Err(e) => {
                let _ = tx.send(WorkerEvent::Error(e.to_string()));
            }
        }
    })
}

pub fn start_add_entries(
    ctx: egui::Context,
    archive: PathBuf,
    inputs: Vec<PathBuf>,
    subdir: String,
    options: CompressOptions,
) -> JobHandle {
    spawn_job(
        ctx,
        "正在追加文件...".to_string(),
        move |tx, cb, cancel| match add_entries(
            &archive,
            &inputs,
            &subdir,
            &options,
            Some(cb),
            &cancel,
        ) {
            Ok(_summary) => {
                let _ = tx.send(WorkerEvent::Modified {
                    message: "已追加文件到压缩包".to_string(),
                });
            }
            Err(e) => {
                let _ = tx.send(WorkerEvent::Error(e.to_string()));
            }
        },
    )
}

pub fn start_delete_entries(
    ctx: egui::Context,
    archive: PathBuf,
    targets: Vec<String>,
    password: Option<String>,
) -> JobHandle {
    spawn_job(
        ctx,
        "正在删除条目...".to_string(),
        move |tx, _, cancel| match delete_entries(&archive, &targets, password.as_deref(), &cancel)
        {
            Ok(summary) => {
                let count = summary.entries_processed;
                let _ = tx.send(WorkerEvent::Modified {
                    message: format!("已删除 {count} 项"),
                });
            }
            Err(e) => {
                let _ = tx.send(WorkerEvent::Error(e.to_string()));
            }
        },
    )
}

pub fn start_convert(
    ctx: egui::Context,
    source: PathBuf,
    output: PathBuf,
    src_password: Option<String>,
    options: CompressOptions,
) -> JobHandle {
    spawn_job(
        ctx,
        "正在转换格式...".to_string(),
        move |tx, cb, cancel| match convert_archive(
            &source,
            &output,
            src_password.as_deref(),
            &options,
            Some(cb),
            &cancel,
        ) {
            Ok(summary) => {
                let _ = tx.send(WorkerEvent::Converted(summary));
            }
            Err(e) => {
                let _ = tx.send(WorkerEvent::Error(e.to_string()));
            }
        },
    )
}

pub fn start_test(ctx: egui::Context, archive: PathBuf, password: Option<String>) -> JobHandle {
    spawn_job(
        ctx,
        "正在校验...".to_string(),
        move |tx, cb, cancel| match test_archive(&archive, password.as_deref(), Some(cb), &cancel) {
            Ok(res) => {
                let _ = tx.send(WorkerEvent::Tested(res));
            }
            Err(OxideError::PasswordRequired) => {
                let _ = tx.send(WorkerEvent::PasswordNeeded {
                    pending_action: PendingPasswordAction::Test(archive),
                    wrong_password: false,
                });
            }
            Err(OxideError::InvalidPassword) => {
                let _ = tx.send(WorkerEvent::PasswordNeeded {
                    pending_action: PendingPasswordAction::Test(archive),
                    wrong_password: true,
                });
            }
            Err(e) => {
                let _ = tx.send(WorkerEvent::Error(e.to_string()));
            }
        },
    )
}

pub fn start_preview(
    ctx: egui::Context,
    archive: PathBuf,
    entry_path: String,
    password: Option<String>,
) -> JobHandle {
    const MAX_PREVIEW: usize = 256 * 1024;
    spawn_job(
        ctx,
        "正在读取预览...".to_string(),
        move |tx, _, _| match read_entry_bytes(
            &archive,
            &entry_path,
            password.as_deref(),
            MAX_PREVIEW + 1,
        ) {
            Ok(mut bytes) => {
                let truncated = bytes.len() > MAX_PREVIEW;
                if truncated {
                    bytes.truncate(MAX_PREVIEW);
                }
                let _ = tx.send(WorkerEvent::PreviewLoaded {
                    entry_path,
                    bytes,
                    truncated,
                });
            }
            Err(OxideError::PasswordRequired) => {
                let _ = tx.send(WorkerEvent::PasswordNeeded {
                    pending_action: PendingPasswordAction::Preview {
                        archive,
                        entry_path,
                    },
                    wrong_password: false,
                });
            }
            Err(OxideError::InvalidPassword) => {
                let _ = tx.send(WorkerEvent::PasswordNeeded {
                    pending_action: PendingPasswordAction::Preview {
                        archive,
                        entry_path,
                    },
                    wrong_password: true,
                });
            }
            Err(e) => {
                let _ = tx.send(WorkerEvent::Error(e.to_string()));
            }
        },
    )
}

pub fn start_hash(ctx: egui::Context, path: PathBuf) -> JobHandle {
    spawn_job(
        ctx,
        "正在计算哈希...".to_string(),
        move |tx, cb, cancel| match compute_file_hashes(&path, Some(cb), &cancel) {
            Ok(hashes) => {
                let _ = tx.send(WorkerEvent::HashComputed(hashes));
            }
            Err(e) => {
                let _ = tx.send(WorkerEvent::Error(e.to_string()));
            }
        },
    )
}

pub fn start_batch_extract(
    ctx: egui::Context,
    archives: Vec<PathBuf>,
    open_folder: bool,
) -> JobHandle {
    let total_arcs = archives.len();
    spawn_job(
        ctx,
        format!("正在批量智能解压 {total_arcs} 个压缩包..."),
        move |tx, cb, cancel| {
            let start = Instant::now();
            let mut total_entries = 0usize;
            let mut total_bytes = 0u64;
            let mut last_dir = PathBuf::new();

            for (idx, arc) in archives.iter().enumerate() {
                if cancel.is_cancelled() {
                    let _ = tx.send(WorkerEvent::Error("操作已取消".to_string()));
                    return;
                }
                let joined_tmp = match resolve_volume_to_temp(arc, &cancel) {
                    Ok(v) => v,
                    Err(e) => {
                        let _ = tx.send(WorkerEvent::Error(format!(
                            "分卷合并失败 ({}): {e}",
                            arc.display()
                        )));
                        return;
                    }
                };
                let backing = joined_tmp.as_deref().unwrap_or(arc.as_path());
                let dest = default_extract_dir(arc);
                let opts = ExtractOptions {
                    smart_extract: true,
                    overwrite: OverwritePolicy::Overwrite,
                    ..Default::default()
                };
                cb(ProgressEvent {
                    current_file: arc
                        .file_name()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                    entries_done: idx,
                    entries_total: total_arcs,
                    bytes_processed: total_bytes,
                    bytes_total: 0,
                });
                let res = extract(backing, &dest, &opts, None, &cancel);
                if let Some(ref tmp_file) = joined_tmp {
                    if let Some(dir) = tmp_file.parent() {
                        let _ = std::fs::remove_dir_all(dir);
                    }
                }
                match res {
                    Ok(summary) => {
                        total_entries += summary.entries_processed;
                        total_bytes += summary.bytes_out;
                        last_dir = PathBuf::from(summary.output_path);
                    }
                    Err(e) => {
                        let _ = tx.send(WorkerEvent::Error(format!(
                            "批量解压中断 ({}): {e}",
                            arc.display()
                        )));
                        return;
                    }
                }
            }

            let _ = tx.send(WorkerEvent::BatchExtracted {
                count: total_arcs,
                total_entries,
                total_bytes,
                elapsed_ms: start.elapsed().as_millis(),
                last_dir,
                open_folder,
            });
        },
    )
}

fn is_dangerous_executable(entry_path: &str) -> bool {
    if entry_path.contains(':') {
        return true;
    }
    let trimmed = entry_path.trim_end_matches(|c: char| c == '.' || c.is_whitespace());
    let Some(ext) = Path::new(trimmed).extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "exe"
            | "msi"
            | "msp"
            | "mst"
            | "msu"
            | "bat"
            | "cmd"
            | "ps1"
            | "ps2"
            | "psm1"
            | "psd1"
            | "vbs"
            | "vbe"
            | "js"
            | "jse"
            | "wsf"
            | "wsh"
            | "scr"
            | "com"
            | "pif"
            | "reg"
            | "hta"
            | "lnk"
            | "dll"
            | "sys"
            | "jar"
            | "cpl"
            | "msc"
            | "inf"
            | "ins"
            | "isp"
            | "scf"
            | "url"
            | "appref-ms"
            | "sh"
            | "py"
            | "pyw"
            | "chm"
            | "iso"
            | "img"
            | "vhd"
            | "vhdx"
            | "diagcab"
            | "application"
            | "gadget"
    )
}

pub fn start_benchmark(ctx: egui::Context) -> JobHandle {
    spawn_job(
        ctx,
        "正在运行内置基准测速...".to_string(),
        move |tx, _, cancel| match run_benchmark(None, 6, 0, &cancel) {
            Ok(results) => {
                let _ = tx.send(WorkerEvent::BenchFinished(results));
            }
            Err(e) => {
                let _ = tx.send(WorkerEvent::Error(format!("测速失败: {e}")));
            }
        },
    )
}

pub fn start_open_with_system(
    ctx: egui::Context,
    archive: PathBuf,
    entry_path: String,
    password: Option<String>,
) -> JobHandle {
    spawn_job(
        ctx,
        "正在准备临时文件...".to_string(),
        move |tx, _, _| {
            if is_dangerous_executable(&entry_path) {
                let _ = tx.send(WorkerEvent::Error(
                    "安全拦截：禁止直接从压缩包运行可执行文件/脚本，请先解压后再检查运行"
                        .to_string(),
                ));
                return;
            }
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let temp_dir = std::env::temp_dir().join(format!(
                "oxidezip_open_{}_{}",
                std::process::id(),
                nanos
            ));
            let opts = ExtractOptions {
                password,
                overwrite: OverwritePolicy::Overwrite,
                ..Default::default()
            };
            match extract_single_entry(&archive, &entry_path, &temp_dir, &opts) {
                Ok(summary) => {
                    let file_name = Path::new(&entry_path)
                        .file_name()
                        .map(|s| s.to_os_string())
                        .unwrap_or_default();
                    let candidate = PathBuf::from(&summary.output_path).join(file_name);
                    let open_path = if candidate.is_file() {
                        candidate
                    } else {
                        std::fs::read_dir(&temp_dir)
                            .ok()
                            .and_then(|mut it| it.next())
                            .and_then(|e| e.ok())
                            .map(|e| e.path())
                            .unwrap_or_else(|| PathBuf::from(summary.output_path))
                    };
                    let _ = tx.send(WorkerEvent::OpenWithSystemReady {
                        path: open_path,
                        temp_dir,
                    });
                }
                Err(e) => {
                    let _ = std::fs::remove_dir_all(&temp_dir);
                    let _ = tx.send(WorkerEvent::Error(format!("打开失败: {e}")));
                }
            }
        },
    )
}

#[cfg(test)]
mod tests {
    use super::is_dangerous_executable;

    #[test]
    fn blocks_dangerous_executables_and_bypasses() {
        for bad in [
            "evil.exe",
            "trick.exe. ",
            "trick.BAT...",
            "doc.txt:evil.exe",
            "drop.jar",
            "run.ps1",
            "fake.lnk",
            "payload.iso",
            "script.sh",
            "setup.msi",
            "notes.chm",
        ] {
            assert!(is_dangerous_executable(bad), "expected blocked: {bad}");
        }
        for safe in [
            "report.pdf",
            "notes.txt",
            "photo.png",
            "main.rs",
            "README.md",
        ] {
            assert!(!is_dangerous_executable(safe), "expected allowed: {safe}");
        }
    }
}

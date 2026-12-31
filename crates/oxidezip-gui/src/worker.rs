//! Background worker threads for all OxideZip desktop operations.

use oxidezip_core::{
    add_entries, archive_info, compress, compute_file_hashes, convert_archive, delete_entries,
    extract, extract_entries, list, read_entry_bytes, resolve_volume_to_temp, test_archive,
    ArchiveEntry, ArchiveInfo, CancelToken, CompressOptions, ExtractOptions, FileHashes,
    OperationSummary, OxideError, ProgressCallback, ProgressEvent, TestResult,
};
use std::path::PathBuf;
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::Instant;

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

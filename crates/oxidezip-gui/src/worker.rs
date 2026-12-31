//! Minimal background worker orchestration with live progress and cooperative cancellation.

use oxidezip_core::{
    archive_info, compress, extract, extract_single_entry, list, test_archive, ArchiveEntry,
    ArchiveInfo, CancelToken, CompressOptions, ExtractOptions, OperationSummary, OxideError,
    ProgressCallback, ProgressEvent, TestResult,
};
use std::path::PathBuf;
use std::sync::{mpsc, Arc, Mutex};
use std::thread;

#[derive(Debug)]
pub enum WorkerEvent {
    Opened {
        path: PathBuf,
        info: ArchiveInfo,
        entries: Vec<ArchiveEntry>,
        password: Option<String>,
    },
    Compressed(OperationSummary),
    Extracted {
        summary: OperationSummary,
        open_folder: bool,
    },
    SingleExtracted {
        summary: OperationSummary,
        open_folder: bool,
    },
    Tested(TestResult),
    PasswordNeeded {
        pending_action: PendingPasswordAction,
        wrong_password: bool,
    },
    Error(String),
}

#[derive(Debug, Clone)]
pub enum PendingPasswordAction {
    OpenArchive(PathBuf),
    ExtractAll {
        archive: PathBuf,
        dest: PathBuf,
        options: ExtractOptions,
        open_folder: bool,
    },
    Test(PathBuf),
}

pub struct JobHandle {
    pub label: String,
    pub rx: mpsc::Receiver<WorkerEvent>,
    pub progress: Arc<Mutex<ProgressEvent>>,
    pub cancel: CancelToken,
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
    }
}

pub fn start_open(ctx: egui::Context, path: PathBuf, password: Option<String>) -> JobHandle {
    spawn_job(ctx, "正在打开...".to_string(), move |tx, _, _| {
        let pw = password.as_deref();
        match archive_info(&path, pw).and_then(|info| list(&path, pw).map(|e| (info, e))) {
            Ok((info, entries)) => {
                let _ = tx.send(WorkerEvent::Opened {
                    path,
                    info,
                    entries,
                    password,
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
) -> JobHandle {
    spawn_job(
        ctx,
        "正在压缩...".to_string(),
        move |tx, cb, cancel| match compress(&inputs, &output, &options, Some(cb), &cancel) {
            Ok(summary) => {
                let _ = tx.send(WorkerEvent::Compressed(summary));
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
    dest: PathBuf,
    options: ExtractOptions,
    open_folder: bool,
) -> JobHandle {
    spawn_job(
        ctx,
        "正在解压...".to_string(),
        move |tx, cb, cancel| match extract(&archive, &dest, &options, Some(cb), &cancel) {
            Ok(summary) => {
                let _ = tx.send(WorkerEvent::Extracted {
                    summary,
                    open_folder,
                });
            }
            Err(OxideError::PasswordRequired) => {
                let _ = tx.send(WorkerEvent::PasswordNeeded {
                    pending_action: PendingPasswordAction::ExtractAll {
                        archive,
                        dest,
                        options,
                        open_folder,
                    },
                    wrong_password: false,
                });
            }
            Err(OxideError::InvalidPassword) => {
                let _ = tx.send(WorkerEvent::PasswordNeeded {
                    pending_action: PendingPasswordAction::ExtractAll {
                        archive,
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
        },
    )
}

pub fn start_extract_single(
    ctx: egui::Context,
    archive: PathBuf,
    entry_path: String,
    dest_dir: PathBuf,
    options: ExtractOptions,
    open_folder: bool,
) -> JobHandle {
    spawn_job(
        ctx,
        format!("提取 {entry_path}"),
        move |tx, _, _| match extract_single_entry(&archive, &entry_path, &dest_dir, &options) {
            Ok(summary) => {
                let _ = tx.send(WorkerEvent::SingleExtracted {
                    summary,
                    open_folder,
                });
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

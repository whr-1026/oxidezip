//! Background worker thread orchestration with cooperative cancellation and live progress.

use oxidezip_core::{
    archive_info, compress, extract, extract_single_entry, list, read_entry_bytes, run_benchmark,
    test_archive, ArchiveEntry, ArchiveInfo, BenchResult, CancelToken, CompressOptions,
    ExtractOptions, OperationSummary, OxideError, ProgressCallback, ProgressEvent, TestResult,
};
use std::path::PathBuf;
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::Instant;

#[derive(Debug)]
pub enum WorkerEvent {
    Opened {
        path: PathBuf,
        info: ArchiveInfo,
        entries: Vec<ArchiveEntry>,
        password: Option<String>,
    },
    Compressed(OperationSummary),
    Extracted(OperationSummary),
    SingleExtracted(OperationSummary),
    Tested(TestResult),
    PreviewLoaded {
        entry_path: String,
        bytes: Vec<u8>,
        truncated: bool,
    },
    BenchDone(Vec<BenchResult>),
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
    spawn_job(ctx, format!("Open {}", path.display()), move |tx, _, _| {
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
        format!("Compress -> {}", output.display()),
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
) -> JobHandle {
    spawn_job(
        ctx,
        format!("Extract {}", archive.display()),
        move |tx, cb, cancel| match extract(&archive, &dest, &options, Some(cb), &cancel) {
            Ok(summary) => {
                let _ = tx.send(WorkerEvent::Extracted(summary));
            }
            Err(OxideError::PasswordRequired) => {
                let _ = tx.send(WorkerEvent::PasswordNeeded {
                    pending_action: PendingPasswordAction::ExtractAll {
                        archive,
                        dest,
                        options,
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
) -> JobHandle {
    spawn_job(
        ctx,
        format!("Extract {entry_path}"),
        move |tx, _, _| match extract_single_entry(&archive, &entry_path, &dest_dir, &options) {
            Ok(summary) => {
                let _ = tx.send(WorkerEvent::SingleExtracted(summary));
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
        format!("Test {}", archive.display()),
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
        format!("Preview {entry_path}"),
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

pub fn start_bench(ctx: egui::Context, path: Option<PathBuf>, level: u8) -> JobHandle {
    spawn_job(
        ctx,
        "Benchmark".to_string(),
        move |tx, _, cancel| match run_benchmark(path.as_deref(), level, 0, &cancel) {
            Ok(results) => {
                let _ = tx.send(WorkerEvent::BenchDone(results));
            }
            Err(e) => {
                let _ = tx.send(WorkerEvent::Error(e.to_string()));
            }
        },
    )
}

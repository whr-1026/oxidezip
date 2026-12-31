//! Dual-mode desktop archiver for OxideZip:
//! - Customer Mode (default): clean, plain-language UI for everyday users.
//! - Developer Mode (switchable in Settings): full pro archiver toolkit (NanaZip / 7-Zip style).

use crate::config::{AppConfig, AppMode};
use crate::theme::Palette;
use crate::tree::{build_rows, SortColumn};
use crate::worker::{
    start_add_entries, start_batch_extract, start_benchmark, start_compress, start_convert,
    start_delete_entries, start_extract, start_hash, start_open, start_open_with_system,
    start_preview, start_test, JobHandle, PendingPasswordAction, WorkerEvent,
};
use egui::{
    Align, Align2, Button, CentralPanel, Color32, ComboBox, CornerRadius, Frame, Key, Layout,
    Margin, Modifiers, Panel, ProgressBar, RichText, ScrollArea, Sense, Stroke, TextEdit, Vec2,
    ViewportCommand, Window,
};
use oxidezip_core::{
    default_extract_dir, detect_volume_set, fallback_user_dir, format_bytes, format_unix_timestamp,
    strip_verbatim_prefix, ArchiveEntry, ArchiveFormat, ArchiveInfo, BenchResult, CompressOptions,
    ExtractOptions, FileHashes, OverwritePolicy, ZipMethod,
};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

// Fixed column widths shared verbatim between table header and every row for razor-sharp alignment.
const COL_CHK: f32 = 24.0;
const COL_SIZE: f32 = 86.0;
const COL_PACKED: f32 = 82.0;
const COL_RATIO: f32 = 54.0;
const COL_MODIFIED: f32 = 120.0;
const COL_METHOD: f32 = 84.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SimplePreset {
    Recommended,
    Smaller,
    StoreOnly,
}

pub struct OxideZipApp {
    config: AppConfig,
    mode_override: Option<AppMode>,
    palette: Palette,
    recent: Vec<PathBuf>,

    // Open archive state
    display_archive: Option<PathBuf>,
    backing_archive: Option<PathBuf>,
    is_temp_joined: bool,
    temp_dirs: Vec<PathBuf>,
    current_info: Option<ArchiveInfo>,
    current_password: Option<String>,
    entries: Vec<ArchiveEntry>,
    current_dir: String,
    filter: String,
    sort_col: SortColumn,
    sort_asc: bool,
    selected: BTreeSet<String>,

    // Background job
    job: Option<JobHandle>,
    status_msg: String,
    status_is_error: bool,

    // Settings dialog
    settings_open: bool,

    // Benchmark dialog (Developer Mode)
    bench_open: bool,
    bench_results: Option<Vec<BenchResult>>,

    // Compress dialog
    comp_open: bool,
    comp_inputs: Vec<PathBuf>,
    comp_output: String,
    comp_preset: SimplePreset,
    comp_use_pw: bool,
    comp_format: ArchiveFormat,
    comp_zip_method: ZipMethod,
    comp_level: u8,
    comp_threads: usize,
    comp_split_mb: u64,
    comp_password: String,
    comp_show_pw: bool,
    comp_excludes: String,
    comp_verify: bool,
    comp_auto_store: bool,

    // Extract dialog
    ext_open: bool,
    ext_dest: String,
    ext_only_selected: bool,
    ext_smart: bool,
    ext_overwrite: OverwritePolicy,
    ext_password: String,
    ext_open_folder: bool,

    // Convert dialog
    cvt_open: bool,
    cvt_format: ArchiveFormat,
    cvt_output: String,
    cvt_level: u8,
    cvt_password: String,

    // Info & Hash dialog
    info_open: bool,
    hashes: Option<FileHashes>,
    hash_compare: String,

    // Quick View dialog (F3)
    view_open: bool,
    view_path: String,
    view_text: String,
    view_is_hex: bool,
    view_truncated: bool,

    // Delete confirm & password prompt
    del_open: bool,
    pw_open: bool,
    pw_input: String,
    pw_wrong: bool,
    pw_pending: Option<PendingPasswordAction>,
}

impl Drop for OxideZipApp {
    fn drop(&mut self) {
        if self.is_temp_joined {
            if let Some(ref b) = self.backing_archive {
                if let Some(dir) = b.parent() {
                    let _ = std::fs::remove_dir_all(dir);
                }
            }
        }
        for dir in self.temp_dirs.drain(..) {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

impl OxideZipApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        startup_paths: Vec<PathBuf>,
        startup_notice: Option<String>,
        mode_override: Option<AppMode>,
    ) -> Self {
        let config = AppConfig::load();
        let palette = if config.dark_theme {
            Palette::dark()
        } else {
            Palette::light()
        };
        palette.apply(&cc.egui_ctx);

        let ext_open_folder = config.open_folder_after_extract;
        let ext_smart = config.smart_extract_default;
        let comp_auto_store = config.auto_store_incompressible;

        let mut app = Self {
            config,
            mode_override,
            palette,
            recent: Vec::new(),
            display_archive: None,
            backing_archive: None,
            is_temp_joined: false,
            temp_dirs: Vec::new(),
            current_info: None,
            current_password: None,
            entries: Vec::new(),
            current_dir: String::new(),
            filter: String::new(),
            sort_col: SortColumn::Name,
            sort_asc: true,
            selected: BTreeSet::new(),
            job: None,
            status_msg: startup_notice.clone().unwrap_or_else(|| "就绪".to_string()),
            status_is_error: startup_notice.is_some(),
            settings_open: false,
            bench_open: false,
            bench_results: None,
            comp_open: false,
            comp_inputs: Vec::new(),
            comp_output: String::new(),
            comp_preset: SimplePreset::Recommended,
            comp_use_pw: false,
            comp_format: ArchiveFormat::Zip,
            comp_zip_method: ZipMethod::Deflated,
            comp_level: 6,
            comp_threads: 0,
            comp_split_mb: 0,
            comp_password: String::new(),
            comp_show_pw: false,
            comp_excludes: String::new(),
            comp_verify: false,
            comp_auto_store,
            ext_open: false,
            ext_dest: fallback_user_dir().display().to_string(),
            ext_only_selected: false,
            ext_smart,
            ext_overwrite: OverwritePolicy::Overwrite,
            ext_password: String::new(),
            ext_open_folder,
            cvt_open: false,
            cvt_format: ArchiveFormat::Oxz,
            cvt_output: String::new(),
            cvt_level: 6,
            cvt_password: String::new(),
            info_open: false,
            hashes: None,
            hash_compare: String::new(),
            view_open: false,
            view_path: String::new(),
            view_text: String::new(),
            view_is_hex: false,
            view_truncated: false,
            del_open: false,
            pw_open: false,
            pw_input: String::new(),
            pw_wrong: false,
            pw_pending: None,
        };

        app.update_window_title(&cc.egui_ctx);

        let existing: Vec<PathBuf> = startup_paths
            .into_iter()
            .map(|p| strip_verbatim_prefix(&p))
            .filter(|p| p.exists())
            .collect();
        if existing.len() == 1 && is_openable_archive(&existing[0]) {
            app.open_archive(&cc.egui_ctx, existing[0].clone(), None);
        } else if existing.len() > 1 && existing.iter().all(|p| is_openable_archive(p)) {
            let count = existing.len();
            app.set_status(format!("正在批量解压 {count} 个压缩包..."), false);
            app.job = Some(start_batch_extract(
                cc.egui_ctx.clone(),
                existing,
                app.ext_open_folder,
            ));
        } else if !existing.is_empty() {
            app.open_compress_with(existing);
        }
        app
    }

    fn effective_mode(&self) -> AppMode {
        self.mode_override.unwrap_or(self.config.mode)
    }

    fn is_dev(&self) -> bool {
        self.effective_mode() == AppMode::Developer
    }

    fn update_window_title(&self, ctx: &egui::Context) {
        let suffix = if self.is_dev() { " [开发模式]" } else { "" };
        let title = match self
            .display_archive
            .as_ref()
            .and_then(|d| d.file_name())
            .map(|s| s.to_string_lossy().into_owned())
        {
            Some(name) => format!("{name} - OxideZip{suffix}"),
            None => format!("OxideZip{suffix}"),
        };
        ctx.send_viewport_cmd(ViewportCommand::Title(title));
    }

    fn set_status(&mut self, msg: impl Into<String>, is_error: bool) {
        self.status_msg = msg.into();
        self.status_is_error = is_error;
    }

    fn seed_dir(&self) -> PathBuf {
        self.display_archive
            .as_deref()
            .map(default_extract_dir)
            .unwrap_or_else(fallback_user_dir)
    }

    fn open_archive(&mut self, ctx: &egui::Context, path: PathBuf, password: Option<String>) {
        let clean = strip_verbatim_prefix(&path);
        self.ext_dest = default_extract_dir(&clean).display().to_string();
        self.set_status(format!("正在打开: {}", clean.display()), false);
        self.job = Some(start_open(ctx.clone(), clean, password));
    }

    fn reload_current(&mut self, ctx: &egui::Context) {
        if let Some(path) = self.display_archive.clone() {
            self.open_archive(ctx, path, self.current_password.clone());
        }
    }

    fn open_compress_with(&mut self, inputs: Vec<PathBuf>) {
        self.comp_inputs = inputs;
        if let Some(first) = self.comp_inputs.first() {
            let clean = strip_verbatim_prefix(first);
            let parent = clean
                .parent()
                .filter(|d| !d.as_os_str().is_empty() && d.is_dir())
                .map(Path::to_path_buf)
                .unwrap_or_else(fallback_user_dir);
            let stem = clean
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "archive".to_string());
            let ext = if self.is_dev() {
                self.comp_format.default_extension()
            } else {
                self.preset_format().default_extension()
            };
            self.comp_output = parent.join(format!("{stem}.{ext}")).display().to_string();
        }
        self.comp_open = true;
    }

    fn preset_format(&self) -> ArchiveFormat {
        match self.comp_preset {
            SimplePreset::Recommended | SimplePreset::StoreOnly => ArchiveFormat::Zip,
            SimplePreset::Smaller => ArchiveFormat::SevenZ,
        }
    }

    fn sync_output_ext(output: &mut String, fmt: ArchiveFormat) {
        if output.trim().is_empty() {
            return;
        }
        let p = PathBuf::from(output.trim());
        let parent = p
            .parent()
            .filter(|d| !d.as_os_str().is_empty() && d.is_dir())
            .map(Path::to_path_buf)
            .unwrap_or_else(fallback_user_dir);
        let stem = ArchiveFormat::strip_archive_extension(&p);
        *output = parent
            .join(format!("{stem}.{}", fmt.default_extension()))
            .display()
            .to_string();
    }

    fn open_extract_dialog(&mut self, prefer_selected: bool) {
        if let Some(ref arc) = self.display_archive {
            let cur = PathBuf::from(self.ext_dest.trim());
            if self.ext_dest.trim().is_empty() || !cur.exists() {
                self.ext_dest = default_extract_dir(arc).display().to_string();
            }
            self.ext_password = self.current_password.clone().unwrap_or_default();
        }
        self.ext_only_selected = prefer_selected && !self.selected.is_empty();
        self.ext_open = true;
    }

    fn open_convert_dialog(&mut self) {
        if let Some(ref arc) = self.display_archive {
            let cur_fmt = self.current_info.as_ref().map(|i| i.format);
            self.cvt_format = if cur_fmt == Some(ArchiveFormat::Oxz) {
                ArchiveFormat::Zip
            } else {
                ArchiveFormat::Oxz
            };
            let parent = default_extract_dir(arc);
            let stem = ArchiveFormat::strip_archive_extension(arc);
            self.cvt_output = parent
                .join(format!("{stem}.{}", self.cvt_format.default_extension()))
                .display()
                .to_string();
            self.cvt_password.clear();
            self.cvt_open = true;
        }
    }

    fn pick_open_archive(&mut self, ctx: &egui::Context) {
        if let Some(path) = rfd::FileDialog::new()
            .set_directory(self.seed_dir())
            .add_filter(
                "压缩包",
                &[
                    "zip", "7z", "oxz", "tar", "gz", "tgz", "zst", "tzst", "xz", "txz", "bz2",
                    "tbz2", "cbz", "whl", "jar", "001",
                ],
            )
            .add_filter("所有文件", &["*"])
            .pick_file()
        {
            self.open_archive(ctx, path, None);
        }
    }

    fn trigger_smart_extract(&mut self, ctx: &egui::Context) {
        let Some(arc) = self.backing_archive.clone() else {
            return;
        };
        let Some(disp) = self.display_archive.clone() else {
            return;
        };
        let dest = default_extract_dir(&disp);
        let opts = ExtractOptions {
            password: self.current_password.clone(),
            smart_extract: true,
            overwrite: OverwritePolicy::Overwrite,
            ..Default::default()
        };
        self.set_status(format!("正在解压到: {}", dest.display()), false);
        self.job = Some(start_extract(
            ctx.clone(),
            arc,
            Vec::new(),
            dest,
            opts,
            self.ext_open_folder,
        ));
    }

    fn trigger_append_files(&mut self, ctx: &egui::Context) {
        if self.is_temp_joined {
            self.set_status("分卷压缩包不支持直接追加，请先转换为单文件压缩包", true);
            return;
        }
        let Some(arc) = self.backing_archive.clone() else {
            return;
        };
        if let Some(files) = rfd::FileDialog::new()
            .set_directory(self.seed_dir())
            .pick_files()
        {
            if !files.is_empty() {
                let opts = CompressOptions {
                    password: self.current_password.clone(),
                    auto_store_incompressible: self.comp_auto_store,
                    ..Default::default()
                };
                self.job = Some(start_add_entries(
                    ctx.clone(),
                    arc,
                    files,
                    self.current_dir.clone(),
                    opts,
                ));
            }
        }
    }

    fn trigger_preview(&mut self, ctx: &egui::Context, entry_path: String) {
        if let Some(arc) = self.backing_archive.clone() {
            self.job = Some(start_preview(
                ctx.clone(),
                arc,
                entry_path,
                self.current_password.clone(),
            ));
        }
    }

    fn trigger_open_with_system(&mut self, ctx: &egui::Context, entry_path: String) {
        if let Some(arc) = self.backing_archive.clone() {
            self.job = Some(start_open_with_system(
                ctx.clone(),
                arc,
                entry_path,
                self.current_password.clone(),
            ));
        }
    }

    fn can_modify_archive(&self) -> bool {
        !self.is_temp_joined
            && self
                .current_info
                .as_ref()
                .is_some_and(|i| i.format.supports_multiple_files())
    }

    fn open_status_summary(&self) -> String {
        let Some(ref info) = self.current_info else {
            return "就绪".to_string();
        };
        let suffix = if self.is_temp_joined { " [分卷]" } else { "" };
        if self.is_dev() {
            format!(
                "已打开 {}{suffix} · {} 个文件 · {} → {}（省 {:.1}%）",
                info.format.short_label(),
                info.file_count,
                format_bytes(info.total_size),
                format_bytes(info.file_size),
                info.overall_ratio_pct
            )
        } else {
            let name = self
                .display_archive
                .as_ref()
                .and_then(|d| d.file_name())
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "压缩包".to_string());
            format!(
                "已打开 {name}{suffix} · 共 {} 个文件（{}）",
                info.file_count,
                format_bytes(info.total_size)
            )
        }
    }

    fn poll_job(&mut self, ctx: &egui::Context) {
        let Some(ref job) = self.job else {
            return;
        };
        let ev = match job.rx.try_recv() {
            Ok(ev) => ev,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.job = None;
                self.set_status("后台任务异常中断", true);
                return;
            }
        };
        self.job = None;

        match ev {
            WorkerEvent::Opened {
                display_path,
                backing_path,
                info,
                entries,
                password,
                is_temp_joined,
            } => {
                if self.is_temp_joined && self.backing_archive.as_ref() != Some(&backing_path) {
                    if let Some(old) = self.backing_archive.take() {
                        if let Some(dir) = old.parent() {
                            let _ = std::fs::remove_dir_all(dir);
                        }
                    }
                }
                self.recent.retain(|p| p != &display_path);
                self.recent.insert(0, display_path.clone());
                self.recent.truncate(8);

                self.ext_dest = default_extract_dir(&display_path).display().to_string();
                self.display_archive = Some(display_path);
                self.backing_archive = Some(backing_path);
                self.is_temp_joined = is_temp_joined;
                self.current_info = Some(info);
                self.current_password = password;
                self.entries = entries;
                self.current_dir.clear();
                self.filter.clear();
                self.selected.clear();
                self.hashes = None;
                self.hash_compare.clear();

                self.update_window_title(ctx);
                let msg = self.open_status_summary();
                self.set_status(msg, false);
            }
            WorkerEvent::Compressed { summary, verify_ok } => {
                let ratio = if summary.bytes_in == 0 {
                    0.0
                } else {
                    (1.0 - (summary.bytes_out as f64 / summary.bytes_in as f64)) * 100.0
                };
                let vtag = match verify_ok {
                    Some(true) => " · 校验通过",
                    Some(false) => " · 校验失败!",
                    None => "",
                };
                if self.is_dev() {
                    self.set_status(
                        format!(
                            "压缩完成: {}（{} → {}，省 {:.1}%）{vtag}",
                            summary.output_path,
                            format_bytes(summary.bytes_in),
                            format_bytes(summary.bytes_out),
                            ratio
                        ),
                        verify_ok == Some(false),
                    );
                } else {
                    self.set_status(
                        format!(
                            "压缩完成: {}（{}）",
                            Path::new(&summary.output_path)
                                .file_name()
                                .map(|s| s.to_string_lossy().into_owned())
                                .unwrap_or_else(|| summary.output_path.clone()),
                            format_bytes(summary.bytes_out)
                        ),
                        verify_ok == Some(false),
                    );
                }
                let out_path = PathBuf::from(&summary.output_path);
                if out_path.exists() {
                    let pw = non_empty(&self.comp_password);
                    self.open_archive(ctx, out_path, pw);
                }
            }
            WorkerEvent::Extracted {
                summary,
                open_folder,
            } => {
                if self.is_dev() {
                    self.set_status(
                        format!(
                            "解压完成: {}（{} 项，{}，{} ms）",
                            summary.output_path,
                            summary.entries_processed,
                            format_bytes(summary.bytes_out),
                            summary.elapsed_ms
                        ),
                        false,
                    );
                } else {
                    self.set_status(
                        format!(
                            "已解压到: {}（共 {} 项）",
                            summary.output_path, summary.entries_processed
                        ),
                        false,
                    );
                }
                if open_folder {
                    reveal_folder(Path::new(&summary.output_path));
                }
            }
            WorkerEvent::BatchExtracted {
                count,
                total_entries,
                total_bytes,
                elapsed_ms,
                last_dir,
                open_folder,
            } => {
                if self.is_dev() {
                    self.set_status(
                        format!(
                            "批量解压完成：{count} 个压缩包 · {total_entries} 项 · {}（{elapsed_ms} ms）",
                            format_bytes(total_bytes)
                        ),
                        false,
                    );
                } else {
                    self.set_status(
                        format!("已完成批量解压：共 {count} 个压缩包（{total_entries} 项）"),
                        false,
                    );
                }
                if open_folder && last_dir.exists() {
                    reveal_folder(&last_dir);
                }
            }
            WorkerEvent::OpenWithSystemReady { path, temp_dir } => {
                self.temp_dirs.push(temp_dir);
                let name = path
                    .file_name()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| path.display().to_string());
                self.set_status(format!("已使用系统默认程序打开: {name}"), false);
                reveal_folder(&path);
            }
            WorkerEvent::Modified { message } => {
                self.set_status(message, false);
                self.selected.clear();
                self.reload_current(ctx);
            }
            WorkerEvent::Converted(summary) => {
                self.set_status(
                    format!(
                        "转换完成: {}（{}，{} ms）",
                        summary.output_path,
                        format_bytes(summary.bytes_out),
                        summary.elapsed_ms
                    ),
                    false,
                );
                let p = PathBuf::from(&summary.output_path);
                if p.exists() {
                    let pw = non_empty(&self.cvt_password);
                    self.open_archive(ctx, p, pw);
                }
            }
            WorkerEvent::Tested(res) => {
                self.set_status(
                    format!(
                        "测试通过 [{}] · {} 项 · {}",
                        res.format,
                        res.entries_tested,
                        format_bytes(res.bytes_verified)
                    ),
                    false,
                );
            }
            WorkerEvent::PreviewLoaded {
                entry_path,
                bytes,
                truncated,
            } => {
                self.view_path = entry_path;
                self.view_truncated = truncated;
                if let Ok(s) = std::str::from_utf8(&bytes) {
                    if !s.contains('\0') {
                        self.view_text = s.to_string();
                        self.view_is_hex = false;
                    } else {
                        self.view_text = format_hex_dump(&bytes[..bytes.len().min(4096)]);
                        self.view_is_hex = true;
                    }
                } else {
                    self.view_text = format_hex_dump(&bytes[..bytes.len().min(4096)]);
                    self.view_is_hex = true;
                }
                self.view_open = true;
            }
            WorkerEvent::HashComputed(h) => {
                self.hashes = Some(h);
                self.set_status("哈希计算完成（CRC32 / SHA-256 / BLAKE3）", false);
            }
            WorkerEvent::BenchFinished(results) => {
                self.bench_results = Some(results);
                self.set_status("内置性能测速完成", false);
            }
            WorkerEvent::PasswordNeeded {
                pending_action,
                wrong_password,
            } => {
                self.pw_pending = Some(pending_action);
                self.pw_wrong = wrong_password;
                self.pw_input.clear();
                self.pw_open = true;
                self.set_status(
                    if wrong_password {
                        "密码错误，请重新输入"
                    } else {
                        "请输入密码以继续"
                    },
                    wrong_password,
                );
            }
            WorkerEvent::Error(msg) => self.set_status(msg, true),
        }
    }

    fn handle_drop(&mut self, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| strip_verbatim_prefix(f.path()))
                .collect()
        });
        if dropped.is_empty() {
            return;
        }
        if dropped.len() == 1 && is_openable_archive(&dropped[0]) {
            self.open_archive(ctx, dropped[0].clone(), None);
        } else if dropped.len() > 1 && dropped.iter().all(|p| is_openable_archive(p)) {
            let count = dropped.len();
            self.set_status(format!("正在批量解压 {count} 个压缩包..."), false);
            self.job = Some(start_batch_extract(
                ctx.clone(),
                dropped,
                self.ext_open_folder,
            ));
        } else if self.is_dev() && self.can_modify_archive() && !self.comp_open {
            if let Some(arc) = self.backing_archive.clone() {
                let opts = CompressOptions {
                    password: self.current_password.clone(),
                    auto_store_incompressible: self.comp_auto_store,
                    ..Default::default()
                };
                self.job = Some(start_add_entries(
                    ctx.clone(),
                    arc,
                    dropped,
                    self.current_dir.clone(),
                    opts,
                ));
            }
        } else {
            self.open_compress_with(dropped);
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            if self.pw_open {
                self.pw_open = false;
                self.pw_pending = None;
            } else if self.del_open {
                self.del_open = false;
            } else if self.settings_open {
                self.settings_open = false;
            } else if self.bench_open {
                self.bench_open = false;
            } else if self.view_open {
                self.view_open = false;
            } else if self.info_open {
                self.info_open = false;
            } else if self.cvt_open {
                self.cvt_open = false;
            } else if self.ext_open {
                self.ext_open = false;
            } else if self.comp_open {
                self.comp_open = false;
            } else if !self.filter.is_empty() {
                self.filter.clear();
            }
            return;
        }
        if self.comp_open
            || self.ext_open
            || self.cvt_open
            || self.pw_open
            || self.del_open
            || self.settings_open
            || self.bench_open
        {
            return;
        }
        let typing = ctx.egui_wants_keyboard_input();
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::O)) {
            self.pick_open_archive(ctx);
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::N)) {
            self.comp_open = true;
        }
        if self.display_archive.is_some() {
            if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::E)) {
                self.open_extract_dialog(!self.selected.is_empty());
            }
            if self.is_dev() && ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::T)) {
                if let Some(arc) = self.backing_archive.clone() {
                    self.job = Some(start_test(ctx.clone(), arc, self.current_password.clone()));
                }
            }
            if !typing && ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::A)) {
                let rows = build_rows(
                    &self.entries,
                    &self.current_dir,
                    &self.filter,
                    self.sort_col,
                    self.sort_asc,
                );
                for r in rows {
                    self.selected.insert(r.full_path);
                }
            }
            if !typing
                && !self.current_dir.is_empty()
                && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Backspace))
            {
                self.go_up();
            }
            if !typing && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F3)) {
                if let Some(first) = self.selected.iter().next().cloned() {
                    let is_file = self
                        .entries
                        .iter()
                        .any(|e| !e.is_dir && e.path.trim_matches('/') == first);
                    if is_file {
                        self.trigger_preview(ctx, first);
                    }
                }
            }
            if !typing
                && self.is_dev()
                && !self.selected.is_empty()
                && self.can_modify_archive()
                && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Delete))
            {
                self.del_open = true;
            }
            if !typing
                && self.selected.len() == 1
                && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter))
            {
                if let Some(target) = self.selected.iter().next().cloned() {
                    let rows = build_rows(
                        &self.entries,
                        &self.current_dir,
                        &self.filter,
                        self.sort_col,
                        self.sort_asc,
                    );
                    if let Some(row) = rows.iter().find(|r| r.full_path == target) {
                        if row.is_dir {
                            self.current_dir = target;
                            self.filter.clear();
                            self.selected.clear();
                        } else if self.is_dev() {
                            self.trigger_preview(ctx, target);
                        } else {
                            self.trigger_open_with_system(ctx, target);
                        }
                    }
                }
            }
        }
    }

    fn go_up(&mut self) {
        self.current_dir = match self.current_dir.rsplit_once('/') {
            Some((p, _)) => p.to_string(),
            None => String::new(),
        };
        self.selected.clear();
    }

    fn render_toolbar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let p = self.palette;
        let is_dev = self.is_dev();
        let has_arc = self.display_archive.is_some();
        let can_mod = self.can_modify_archive();
        let has_sel = !self.selected.is_empty();
        let busy = self.job.is_some();

        Panel::top("toolbar")
            .exact_size(40.0)
            .frame(
                Frame::new()
                    .fill(p.bg_chrome)
                    .inner_margin(Margin::symmetric(10, 6))
                    .stroke(Stroke::new(1.0, p.border)),
            )
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let tb_btn = |ui: &mut egui::Ui, en: bool, txt: &str| {
                        ui.add_enabled(
                            en,
                            Button::new(RichText::new(txt).size(12.5))
                                .min_size(Vec2::new(0.0, 27.0)),
                        )
                        .clicked()
                    };

                    if !is_dev {
                        // Customer Mode: minimal, plain-language 4-button bar + Settings
                        if tb_btn(ui, !busy, "打开") {
                            self.pick_open_archive(ctx);
                        }
                        if tb_btn(ui, !busy, "压缩") {
                            self.comp_open = true;
                        }
                        ui.separator();
                        let ext_btn = ui.add_enabled(
                            has_arc && !busy,
                            Button::new(
                                RichText::new(if has_sel { "解压选中" } else { "解压" })
                                    .size(12.5)
                                    .color(if has_arc {
                                        Color32::WHITE
                                    } else {
                                        p.text_muted
                                    }),
                            )
                            .fill(if has_arc { p.accent } else { p.bg_chrome })
                            .stroke(if has_arc {
                                Stroke::NONE
                            } else {
                                Stroke::new(1.0, p.border)
                            })
                            .min_size(Vec2::new(62.0, 27.0)),
                        );
                        if ext_btn.clicked() {
                            self.open_extract_dialog(has_sel);
                        }
                        let quick_resp = ui.add_enabled(
                            has_arc && !busy,
                            Button::new(RichText::new("一键解压").size(12.5))
                                .min_size(Vec2::new(72.0, 27.0)),
                        );
                        if quick_resp
                            .on_hover_text("自动解压到压缩包所在位置，文件较多时自动新建文件夹")
                            .clicked()
                        {
                            self.trigger_smart_extract(ctx);
                        }
                    } else {
                        // Developer Mode: complete pro toolbar
                        if tb_btn(ui, !busy, "打开") {
                            self.pick_open_archive(ctx);
                        }
                        if tb_btn(ui, !busy, "新建压缩") {
                            self.comp_open = true;
                        }
                        if tb_btn(ui, has_arc && can_mod && !busy, "追加") {
                            self.trigger_append_files(ctx);
                        }
                        ui.separator();
                        let ext_btn = ui.add_enabled(
                            has_arc && !busy,
                            Button::new(
                                RichText::new(if has_sel { "解压选中" } else { "解压" })
                                    .size(12.5)
                                    .color(if has_arc {
                                        Color32::WHITE
                                    } else {
                                        p.text_muted
                                    }),
                            )
                            .fill(if has_arc { p.accent } else { p.bg_chrome })
                            .stroke(if has_arc {
                                Stroke::NONE
                            } else {
                                Stroke::new(1.0, p.border)
                            })
                            .min_size(Vec2::new(0.0, 27.0)),
                        );
                        if ext_btn.clicked() {
                            self.open_extract_dialog(has_sel);
                        }
                        if tb_btn(ui, has_arc && !busy, "智能解压") {
                            self.trigger_smart_extract(ctx);
                        }
                        ui.separator();
                        if tb_btn(ui, has_arc && !busy, "测试") {
                            if let Some(arc) = self.backing_archive.clone() {
                                self.set_status("正在校验完整性...", false);
                                self.job = Some(start_test(
                                    ctx.clone(),
                                    arc,
                                    self.current_password.clone(),
                                ));
                            }
                        }
                        if tb_btn(ui, has_arc && can_mod && has_sel && !busy, "删除") {
                            self.del_open = true;
                        }
                        if tb_btn(ui, has_arc && !busy, "转换") {
                            self.open_convert_dialog();
                        }
                        if tb_btn(ui, has_arc && !busy, "信息/哈希") {
                            self.info_open = true;
                        }
                        if tb_btn(ui, !busy, "测速") {
                            self.bench_open = true;
                        }
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add(
                                Button::new(RichText::new("设置").size(12.0))
                                    .min_size(Vec2::new(50.0, 26.0)),
                            )
                            .clicked()
                        {
                            self.settings_open = true;
                        }
                        if is_dev {
                            ui.label(RichText::new("[开发模式]").size(11.5).color(p.text_muted));
                        }
                    });
                });
            });
    }

    fn render_address_bar(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        if self.display_archive.is_none() {
            return;
        }
        Panel::top("address_bar")
            .exact_size(32.0)
            .frame(
                Frame::new()
                    .fill(p.bg_surface)
                    .inner_margin(Margin::symmetric(10, 4))
                    .stroke(Stroke::new(1.0, p.border)),
            )
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    if ui
                        .add_enabled(
                            !self.current_dir.is_empty(),
                            Button::new("↑").min_size(Vec2::new(24.0, 22.0)),
                        )
                        .clicked()
                    {
                        self.go_up();
                    }
                    let root_name = self
                        .display_archive
                        .as_ref()
                        .and_then(|d| d.file_name())
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_else(|| "根目录".to_string());
                    if ui
                        .add(
                            Button::new(RichText::new(root_name).size(12.0).color(p.text_primary))
                                .fill(Color32::TRANSPARENT)
                                .stroke(Stroke::NONE),
                        )
                        .clicked()
                    {
                        self.current_dir.clear();
                        self.selected.clear();
                    }
                    if !self.current_dir.is_empty() {
                        let parts: Vec<String> =
                            self.current_dir.split('/').map(str::to_string).collect();
                        let mut acc = String::new();
                        for part in parts {
                            ui.label(RichText::new("/").size(12.0).color(p.text_muted));
                            if !acc.is_empty() {
                                acc.push('/');
                            }
                            acc.push_str(&part);
                            let target = acc.clone();
                            if ui
                                .add(
                                    Button::new(
                                        RichText::new(&part).size(12.0).color(p.text_primary),
                                    )
                                    .fill(Color32::TRANSPARENT)
                                    .stroke(Stroke::NONE),
                                )
                                .clicked()
                            {
                                self.current_dir = target;
                                self.selected.clear();
                            }
                        }
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let hint = if self.is_dev() {
                            "筛选..."
                        } else {
                            "搜索文件..."
                        };
                        ui.add(
                            TextEdit::singleline(&mut self.filter)
                                .hint_text(hint)
                                .desired_width(170.0),
                        );
                    });
                });
            });
    }

    fn render_status_bar(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        let mode_lbl = self.effective_mode().label();
        Panel::bottom("status")
            .exact_size(26.0)
            .frame(
                Frame::new()
                    .fill(p.bg_chrome)
                    .inner_margin(Margin::symmetric(10, 3))
                    .stroke(Stroke::new(1.0, p.border)),
            )
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    if let Some(ref job) = self.job {
                        let prog = job
                            .progress
                            .lock()
                            .ok()
                            .map(|g| g.clone())
                            .unwrap_or_default();
                        let frac = if prog.bytes_total > 0 {
                            (prog.bytes_processed as f32 / prog.bytes_total as f32).clamp(0.0, 1.0)
                        } else if prog.entries_total > 0 {
                            (prog.entries_done as f32 / prog.entries_total as f32).clamp(0.0, 1.0)
                        } else {
                            0.4
                        };
                        let msg = if self.is_dev() && prog.bytes_processed > 0 {
                            let secs = job.started.elapsed().as_secs_f64().max(0.001);
                            let mb_s = (prog.bytes_processed as f64 / (1024.0 * 1024.0)) / secs;
                            format!(
                                "{:.0}% · {:.1} MB/s · {}",
                                frac * 100.0,
                                mb_s,
                                prog.current_file
                            )
                        } else if prog.bytes_total > 0 {
                            format!("{:.0}% · {}", frac * 100.0, prog.current_file)
                        } else {
                            job.label.clone()
                        };
                        ui.add(
                            ProgressBar::new(frac)
                                .desired_width(260.0)
                                .animate(true)
                                .text(msg),
                        );
                        if ui.small_button("取消").clicked() {
                            job.cancel.cancel();
                        }
                    } else {
                        let col = if self.status_is_error {
                            p.danger
                        } else {
                            p.text_muted
                        };
                        ui.label(RichText::new(&self.status_msg).size(11.5).color(col));

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .add(
                                    Button::new(
                                        RichText::new(mode_lbl).size(11.0).color(p.text_muted),
                                    )
                                    .fill(Color32::TRANSPARENT)
                                    .stroke(Stroke::NONE),
                                )
                                .on_hover_text("点击打开设置切换客户模式 / 开发模式")
                                .clicked()
                            {
                                self.settings_open = true;
                            }
                            if !self.selected.is_empty() {
                                let sel_bytes: u64 = self
                                    .entries
                                    .iter()
                                    .filter(|e| {
                                        !e.is_dir
                                            && self.selected.contains(e.path.trim_matches('/'))
                                    })
                                    .map(|e| e.size)
                                    .sum();
                                ui.label(
                                    RichText::new(format!(
                                        "已选 {} 项（{}）  |",
                                        self.selected.len(),
                                        format_bytes(sel_bytes)
                                    ))
                                    .size(11.5)
                                    .color(p.text_muted),
                                );
                            }
                        });
                    }
                });
            });
    }

    fn render_empty_workspace(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let p = self.palette;
        let is_dev = self.is_dev();
        CentralPanel::default()
            .frame(Frame::new().fill(p.bg_surface).inner_margin(Margin::same(16)))
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    if !is_dev {
                        ui.add_space((ui.available_height() * 0.25).max(36.0));
                        ui.label(
                            RichText::new("OxideZip")
                                .size(22.0)
                                .strong()
                                .color(p.text_primary),
                        );
                        ui.add_space(10.0);
                        ui.label(
                            RichText::new("把压缩包或文件夹拖到这里，或点击下方按钮开始")
                                .size(14.0)
                                .color(p.text_muted),
                        );
                        ui.add_space(22.0);
                        // Center the two primary buttons cleanly
                        ui.allocate_ui(Vec2::new(300.0, 38.0), |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 12.0;
                                if ui
                                    .add(
                                        Button::new(
                                            RichText::new("打开压缩包")
                                                .size(13.5)
                                                .strong()
                                                .color(Color32::WHITE),
                                        )
                                        .fill(p.accent)
                                        .stroke(Stroke::NONE)
                                        .min_size(Vec2::new(136.0, 36.0)),
                                    )
                                    .clicked()
                                {
                                    self.pick_open_archive(ctx);
                                }
                                if ui
                                    .add(
                                        Button::new(
                                            RichText::new("压缩文件 / 文件夹").size(13.0),
                                        )
                                        .min_size(Vec2::new(152.0, 36.0)),
                                    )
                                    .clicked()
                                {
                                    self.comp_open = true;
                                }
                            });
                        });
                        ui.add_space(16.0);
                        ui.label(
                            RichText::new("支持 ZIP、7Z、TAR、分卷等常见格式 · 一次拖入多个压缩包可批量解压")
                                .size(11.5)
                                .color(p.text_muted),
                        );
                        if !self.recent.is_empty() {
                            ui.add_space(22.0);
                            ui.label(RichText::new("最近打开").size(11.5).color(p.text_muted));
                            ui.add_space(4.0);
                            let list: Vec<PathBuf> = self.recent.iter().take(5).cloned().collect();
                            for path in list {
                                let label = path.display().to_string();
                                if ui
                                    .add(
                                        Button::new(
                                            RichText::new(label).size(12.0).color(p.accent),
                                        )
                                        .fill(Color32::TRANSPARENT)
                                        .stroke(Stroke::NONE),
                                    )
                                    .clicked()
                                {
                                    self.open_archive(ctx, path, None);
                                }
                            }
                        }
                    } else {
                        ui.add_space((ui.available_height() * 0.30).max(40.0));
                        ui.label(
                            RichText::new("拖放压缩包到此打开，或拖放文件 / 文件夹新建压缩")
                                .size(14.0)
                                .color(p.text_muted),
                        );
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(
                                "Ctrl+O 打开 · Ctrl+N 新建 · Ctrl+E 解压 · Ctrl+T 测试 · F3 查看 · Del 删除",
                            )
                            .size(11.5)
                            .color(p.text_muted),
                        );
                        ui.add_space(14.0);
                        ui.allocate_ui(Vec2::new(300.0, 32.0), |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                if ui
                                    .add(Button::new("打开压缩包").min_size(Vec2::new(96.0, 28.0)))
                                    .clicked()
                                {
                                    self.pick_open_archive(ctx);
                                }
                                if ui
                                    .add(Button::new("新建压缩").min_size(Vec2::new(92.0, 28.0)))
                                    .clicked()
                                {
                                    self.comp_open = true;
                                }
                                if ui
                                    .add(Button::new("性能测速").min_size(Vec2::new(92.0, 28.0)))
                                    .clicked()
                                {
                                    self.bench_open = true;
                                }
                            });
                        });
                        if !self.recent.is_empty() {
                            ui.add_space(20.0);
                            ui.label(RichText::new("最近打开").size(11.5).color(p.text_muted));
                            ui.add_space(4.0);
                            let list = self.recent.clone();
                            for path in list {
                                let label = path.display().to_string();
                                if ui
                                    .add(
                                        Button::new(
                                            RichText::new(label).size(12.0).color(p.accent),
                                        )
                                        .fill(Color32::TRANSPARENT)
                                        .stroke(Stroke::NONE),
                                    )
                                    .clicked()
                                {
                                    self.open_archive(ctx, path, None);
                                }
                            }
                        }
                    }
                });
            });
    }

    fn render_file_table(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let p = self.palette;
        let is_dev = self.is_dev();
        let rows = build_rows(
            &self.entries,
            &self.current_dir,
            &self.filter,
            self.sort_col,
            self.sort_asc,
        );

        let all_checked =
            !rows.is_empty() && rows.iter().all(|r| self.selected.contains(&r.full_path));
        let mut next_dir: Option<String> = None;
        let mut preview_req: Option<String> = None;
        let mut open_sys_req: Option<String> = None;
        let mut open_ext_sel = false;
        let mut append_req = false;
        let mut del_req = false;
        let can_mod = self.can_modify_archive();

        CentralPanel::default()
            .frame(Frame::new().fill(p.bg_surface).inner_margin(Margin::ZERO))
            .show(ui, |ui| {
                Frame::new()
                    .fill(p.bg_chrome)
                    .inner_margin(Margin::symmetric(10, 5))
                    .stroke(Stroke::new(1.0, p.border))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            let mut hdr_chk = all_checked;
                            if ui
                                .add_sized(
                                    [COL_CHK, 16.0],
                                    egui::Checkbox::without_text(&mut hdr_chk),
                                )
                                .changed()
                            {
                                if hdr_chk {
                                    for r in &rows {
                                        self.selected.insert(r.full_path.clone());
                                    }
                                } else {
                                    self.selected.clear();
                                }
                            }
                            self.sort_header_btn(ui, "名称", SortColumn::Name, None);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                if is_dev {
                                    self.sort_header_btn(
                                        ui,
                                        "方式",
                                        SortColumn::Method,
                                        Some(COL_METHOD),
                                    );
                                }
                                self.sort_header_btn(
                                    ui,
                                    "修改时间",
                                    SortColumn::Modified,
                                    Some(COL_MODIFIED),
                                );
                                if is_dev {
                                    self.sort_header_btn(
                                        ui,
                                        "压缩率",
                                        SortColumn::Ratio,
                                        Some(COL_RATIO),
                                    );
                                    self.sort_header_btn(
                                        ui,
                                        "压缩后",
                                        SortColumn::Packed,
                                        Some(COL_PACKED),
                                    );
                                }
                                self.sort_header_btn(ui, "大小", SortColumn::Size, Some(COL_SIZE));
                            });
                        });
                    });

                ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;

                        if !self.current_dir.is_empty() && self.filter.trim().is_empty() {
                            let up_resp = Frame::new()
                                .fill(p.bg_surface)
                                .inner_margin(Margin::symmetric(10, 5))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.add_space(COL_CHK + 6.0);
                                        ui.label(
                                            RichText::new(if is_dev {
                                                "[D] .."
                                            } else {
                                                "返回上一级"
                                            })
                                            .size(12.5)
                                            .color(p.text_muted),
                                        );
                                    });
                                })
                                .response
                                .interact(Sense::click());
                            if up_resp.double_clicked() {
                                self.go_up();
                            }
                        }

                        for (idx, row) in rows.iter().enumerate() {
                            let is_sel = self.selected.contains(&row.full_path);
                            let bg = if is_sel {
                                p.bg_selected
                            } else if idx % 2 == 1 {
                                p.bg_stripe
                            } else {
                                p.bg_surface
                            };

                            let resp = Frame::new()
                                .fill(bg)
                                .inner_margin(Margin::symmetric(10, if is_dev { 4 } else { 6 }))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0;
                                        let mut chk = is_sel;
                                        if ui
                                            .add_sized(
                                                [COL_CHK, 16.0],
                                                egui::Checkbox::without_text(&mut chk),
                                            )
                                            .changed()
                                        {
                                            if chk {
                                                self.selected.insert(row.full_path.clone());
                                            } else {
                                                self.selected.remove(&row.full_path);
                                            }
                                        }

                                        let (prefix, pcol) = match (is_dev, row.is_dir) {
                                            (true, true) => ("[D]", p.warning),
                                            (true, false) => ("[F]", p.text_muted),
                                            (false, true) => ("[文件夹]", p.warning),
                                            (false, false) => ("[文件]", p.text_muted),
                                        };
                                        ui.label(RichText::new(prefix).size(11.0).color(pcol));
                                        let name_disp = if row.encrypted {
                                            format!("{} (已加密)", row.display_name)
                                        } else {
                                            row.display_name.clone()
                                        };
                                        ui.label(
                                            RichText::new(name_disp)
                                                .size(12.5)
                                                .color(p.text_primary),
                                        );

                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                ui.spacing_mut().item_spacing.x = 6.0;
                                                let mtime_s = format_unix_timestamp(row.modified);
                                                let size_s = if row.is_dir {
                                                    "—".to_string()
                                                } else {
                                                    format_bytes(row.size)
                                                };

                                                if is_dev {
                                                    let method_s = if row.is_dir {
                                                        "—"
                                                    } else {
                                                        row.method.as_str()
                                                    };
                                                    ui.add_sized(
                                                        [COL_METHOD, 16.0],
                                                        egui::Label::new(
                                                            RichText::new(method_s)
                                                                .size(11.5)
                                                                .color(p.text_muted),
                                                        ),
                                                    );
                                                }
                                                ui.add_sized(
                                                    [COL_MODIFIED, 16.0],
                                                    egui::Label::new(
                                                        RichText::new(mtime_s)
                                                            .size(11.5)
                                                            .color(p.text_muted),
                                                    ),
                                                );
                                                if is_dev {
                                                    let ratio_s = if row.is_dir || row.size == 0 {
                                                        "—".to_string()
                                                    } else {
                                                        format!("{:.0}%", row.ratio_pct)
                                                    };
                                                    let packed_s = if row.is_dir {
                                                        "—".to_string()
                                                    } else {
                                                        format_bytes(row.compressed_size)
                                                    };
                                                    ui.add_sized(
                                                        [COL_RATIO, 16.0],
                                                        egui::Label::new(
                                                            RichText::new(ratio_s)
                                                                .size(11.5)
                                                                .color(p.success),
                                                        ),
                                                    );
                                                    ui.add_sized(
                                                        [COL_PACKED, 16.0],
                                                        egui::Label::new(
                                                            RichText::new(packed_s)
                                                                .size(11.5)
                                                                .color(p.text_muted),
                                                        ),
                                                    );
                                                }
                                                ui.add_sized(
                                                    [COL_SIZE, 16.0],
                                                    egui::Label::new(
                                                        RichText::new(size_s)
                                                            .size(11.5)
                                                            .color(p.text_primary),
                                                    ),
                                                );
                                            },
                                        );
                                    });
                                })
                                .response
                                .interact(Sense::click());

                            if resp.clicked() && !ctx.input(|i| i.modifiers.ctrl) {
                                self.selected.clear();
                                self.selected.insert(row.full_path.clone());
                            } else if resp.clicked() {
                                if is_sel {
                                    self.selected.remove(&row.full_path);
                                } else {
                                    self.selected.insert(row.full_path.clone());
                                }
                            }
                            if resp.double_clicked() {
                                if row.is_dir {
                                    next_dir = Some(row.full_path.clone());
                                } else if is_dev {
                                    preview_req = Some(row.full_path.clone());
                                } else {
                                    open_sys_req = Some(row.full_path.clone());
                                }
                            }

                            resp.context_menu(|ui| {
                                if !self.selected.contains(&row.full_path) {
                                    self.selected.clear();
                                    self.selected.insert(row.full_path.clone());
                                }
                                if !is_dev {
                                    if row.is_dir {
                                        if ui.button("打开").clicked() {
                                            next_dir = Some(row.full_path.clone());
                                            ui.close();
                                        }
                                    } else {
                                        if ui.button("打开").clicked() {
                                            open_sys_req = Some(row.full_path.clone());
                                            ui.close();
                                        }
                                        if ui.button("预览内容").clicked() {
                                            preview_req = Some(row.full_path.clone());
                                            ui.close();
                                        }
                                    }
                                    if ui.button("解压选中项...").clicked() {
                                        open_ext_sel = true;
                                        ui.close();
                                    }
                                    ui.separator();
                                    if ui.button("复制名称").clicked() {
                                        ctx.copy_text(row.display_name.clone());
                                        self.set_status("已复制名称", false);
                                        ui.close();
                                    }
                                } else {
                                    if row.is_dir {
                                        if ui.button("打开文件夹").clicked() {
                                            next_dir = Some(row.full_path.clone());
                                            ui.close();
                                        }
                                    } else {
                                        if ui.button("查看文件内容 (F3)").clicked() {
                                            preview_req = Some(row.full_path.clone());
                                            ui.close();
                                        }
                                        if ui.button("用默认程序打开").clicked() {
                                            open_sys_req = Some(row.full_path.clone());
                                            ui.close();
                                        }
                                    }
                                    if ui.button("解压选中项...").clicked() {
                                        open_ext_sel = true;
                                        ui.close();
                                    }
                                    if can_mod && ui.button("向此处追加文件...").clicked() {
                                        append_req = true;
                                        ui.close();
                                    }
                                    if can_mod && ui.button("删除选中项 (Del)").clicked() {
                                        del_req = true;
                                        ui.close();
                                    }
                                    ui.separator();
                                    if ui.button("复制路径").clicked() {
                                        ctx.copy_text(row.full_path.clone());
                                        self.set_status("已复制路径", false);
                                        ui.close();
                                    }
                                }
                            });
                        }
                    });
            });

        if let Some(dir) = next_dir {
            self.current_dir = dir;
            self.filter.clear();
            self.selected.clear();
        }
        if let Some(ep) = preview_req {
            self.trigger_preview(ctx, ep);
        }
        if let Some(ep) = open_sys_req {
            self.trigger_open_with_system(ctx, ep);
        }
        if open_ext_sel {
            self.open_extract_dialog(true);
        }
        if append_req {
            self.trigger_append_files(ctx);
        }
        if del_req {
            self.del_open = true;
        }
    }

    fn sort_header_btn(
        &mut self,
        ui: &mut egui::Ui,
        label: &str,
        col: SortColumn,
        width: Option<f32>,
    ) {
        let arrow = if self.sort_col == col {
            if self.sort_asc {
                " ▲"
            } else {
                " ▼"
            }
        } else {
            ""
        };
        let btn = Button::new(
            RichText::new(format!("{label}{arrow}"))
                .size(11.5)
                .strong()
                .color(self.palette.text_primary),
        )
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::NONE);
        let resp = match width {
            Some(w) => ui.add_sized([w, 18.0], btn),
            None => ui.add(btn),
        };
        if resp.clicked() {
            if self.sort_col == col {
                self.sort_asc = !self.sort_asc;
            } else {
                self.sort_col = col;
                self.sort_asc = true;
            }
        }
    }

    fn render_dialogs(&mut self, ctx: &egui::Context) {
        let p = self.palette;
        let is_dev = self.is_dev();

        // 1. Compress Dialog (simple preset view for Customer Mode, full pro view for Developer Mode)
        let mut comp_open = self.comp_open;
        let mut comp_close = false;
        if comp_open {
            let title = if is_dev {
                "新建压缩包"
            } else {
                "压缩文件"
            };
            let win_w = if is_dev { 500.0 } else { 460.0 };
            Window::new(title)
                .open(&mut comp_open)
                .collapsible(false)
                .resizable(false)
                .default_width(win_w)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        if ui.button("添加文件").clicked() {
                            if let Some(files) = rfd::FileDialog::new()
                                .set_directory(self.seed_dir())
                                .pick_files()
                            {
                                for f in files {
                                    if !self.comp_inputs.contains(&f) {
                                        self.comp_inputs.push(f);
                                    }
                                }
                                if self.comp_output.trim().is_empty() {
                                    self.open_compress_with(self.comp_inputs.clone());
                                }
                            }
                        }
                        if ui.button("添加文件夹").clicked() {
                            if let Some(d) = rfd::FileDialog::new()
                                .set_directory(self.seed_dir())
                                .pick_folder()
                            {
                                if !self.comp_inputs.contains(&d) {
                                    self.comp_inputs.push(d);
                                }
                                if self.comp_output.trim().is_empty() {
                                    self.open_compress_with(self.comp_inputs.clone());
                                }
                            }
                        }
                        if ui.button("清空").clicked() {
                            self.comp_inputs.clear();
                        }
                    });
                    Frame::new()
                        .fill(p.bg_surface)
                        .stroke(Stroke::new(1.0, p.border))
                        .corner_radius(CornerRadius::same(3))
                        .inner_margin(Margin::same(6))
                        .show(ui, |ui| {
                            ScrollArea::vertical().max_height(76.0).show(ui, |ui| {
                                if self.comp_inputs.is_empty() {
                                    ui.label(
                                        RichText::new("尚未添加文件或文件夹")
                                            .size(12.0)
                                            .color(p.text_muted),
                                    );
                                }
                                let mut rm = None;
                                for (i, item) in self.comp_inputs.iter().enumerate() {
                                    ui.horizontal(|ui| {
                                        if ui.small_button("×").clicked() {
                                            rm = Some(i);
                                        }
                                        ui.label(
                                            RichText::new(item.display().to_string()).size(12.0),
                                        );
                                    });
                                }
                                if let Some(i) = rm {
                                    self.comp_inputs.remove(i);
                                }
                            });
                        });

                    ui.add_space(6.0);
                    if !is_dev {
                        egui::Grid::new("comp_simple_grid")
                            .num_columns(2)
                            .spacing([12.0, 8.0])
                            .show(ui, |ui| {
                                ui.label("保存位置:");
                                ui.horizontal(|ui| {
                                    ui.add(
                                        TextEdit::singleline(&mut self.comp_output)
                                            .desired_width(275.0),
                                    );
                                    if ui.button("更改...").clicked() {
                                        let ext = self.preset_format().default_extension();
                                        if let Some(save) = rfd::FileDialog::new()
                                            .set_directory(self.seed_dir())
                                            .set_file_name(format!("archive.{ext}"))
                                            .save_file()
                                        {
                                            self.comp_output = save.display().to_string();
                                        }
                                    }
                                });
                                ui.end_row();

                                ui.label("压缩方式:");
                                let prev = self.comp_preset;
                                ui.vertical(|ui| {
                                    ui.radio_value(
                                        &mut self.comp_preset,
                                        SimplePreset::Recommended,
                                        "推荐（通用 .zip，速度最快）",
                                    );
                                    ui.radio_value(
                                        &mut self.comp_preset,
                                        SimplePreset::Smaller,
                                        "体积更小（.7z）",
                                    );
                                    ui.radio_value(
                                        &mut self.comp_preset,
                                        SimplePreset::StoreOnly,
                                        "仅打包（不压缩）",
                                    );
                                });
                                if self.comp_preset != prev {
                                    let fmt = self.preset_format();
                                    Self::sync_output_ext(&mut self.comp_output, fmt);
                                }
                                ui.end_row();
                            });

                        ui.add_space(4.0);
                        ui.checkbox(&mut self.comp_use_pw, "设置密码保护");
                        if self.comp_use_pw {
                            ui.horizontal(|ui| {
                                ui.add_space(20.0);
                                ui.add(
                                    TextEdit::singleline(&mut self.comp_password)
                                        .password(!self.comp_show_pw)
                                        .hint_text("请输入密码")
                                        .desired_width(220.0),
                                );
                                ui.checkbox(&mut self.comp_show_pw, "显示密码");
                            });
                        }
                    } else {
                        egui::Grid::new("comp_grid")
                            .num_columns(2)
                            .spacing([12.0, 6.0])
                            .show(ui, |ui| {
                                ui.label("输出路径:");
                                ui.horizontal(|ui| {
                                    ui.add(
                                        TextEdit::singleline(&mut self.comp_output)
                                            .desired_width(305.0),
                                    );
                                    if ui.button("浏览...").clicked() {
                                        if let Some(save) = rfd::FileDialog::new()
                                            .set_directory(self.seed_dir())
                                            .set_file_name(format!(
                                                "archive.{}",
                                                self.comp_format.default_extension()
                                            ))
                                            .save_file()
                                        {
                                            self.comp_output = save.display().to_string();
                                        }
                                    }
                                });
                                ui.end_row();

                                ui.label("格式:");
                                ui.horizontal(|ui| {
                                    let prev = self.comp_format;
                                    ComboBox::from_id_salt("c_fmt")
                                        .selected_text(self.comp_format.short_label())
                                        .width(110.0)
                                        .show_ui(ui, |ui| {
                                            for &fmt in ArchiveFormat::ALL {
                                                ui.selectable_value(
                                                    &mut self.comp_format,
                                                    fmt,
                                                    fmt.short_label(),
                                                );
                                            }
                                        });
                                    if self.comp_format != prev {
                                        Self::sync_output_ext(
                                            &mut self.comp_output,
                                            self.comp_format,
                                        );
                                    }
                                    if self.comp_format == ArchiveFormat::Zip {
                                        ui.label("算法:");
                                        ComboBox::from_id_salt("c_zmeth")
                                            .selected_text(format!("{:?}", self.comp_zip_method))
                                            .width(96.0)
                                            .show_ui(ui, |ui| {
                                                ui.selectable_value(
                                                    &mut self.comp_zip_method,
                                                    ZipMethod::Deflated,
                                                    "Deflated",
                                                );
                                                ui.selectable_value(
                                                    &mut self.comp_zip_method,
                                                    ZipMethod::Zstd,
                                                    "Zstd",
                                                );
                                                ui.selectable_value(
                                                    &mut self.comp_zip_method,
                                                    ZipMethod::Bzip2,
                                                    "Bzip2",
                                                );
                                                ui.selectable_value(
                                                    &mut self.comp_zip_method,
                                                    ZipMethod::Stored,
                                                    "Stored",
                                                );
                                            });
                                    }
                                });
                                ui.end_row();

                                ui.label("压缩等级:");
                                ui.horizontal(|ui| {
                                    for (lv, name) in [
                                        (0u8, "0 存储"),
                                        (1, "1 最快"),
                                        (3, "3 较快"),
                                        (6, "6 标准"),
                                        (9, "9 极限"),
                                    ] {
                                        if ui
                                            .selectable_label(self.comp_level == lv, name)
                                            .clicked()
                                        {
                                            self.comp_level = lv;
                                        }
                                    }
                                });
                                ui.end_row();

                                ui.label("线程 / 分卷:");
                                ui.horizontal(|ui| {
                                    ComboBox::from_id_salt("c_thr")
                                        .selected_text(if self.comp_threads == 0 {
                                            "自动线程".to_string()
                                        } else {
                                            format!("{} 线程", self.comp_threads)
                                        })
                                        .width(100.0)
                                        .show_ui(ui, |ui| {
                                            for t in [0usize, 1, 2, 4, 8, 16] {
                                                let lbl = if t == 0 {
                                                    "自动线程".to_string()
                                                } else {
                                                    format!("{t} 线程")
                                                };
                                                ui.selectable_value(&mut self.comp_threads, t, lbl);
                                            }
                                        });
                                    ui.label("分卷:");
                                    ComboBox::from_id_salt("c_split")
                                        .selected_text(if self.comp_split_mb == 0 {
                                            "不分卷".to_string()
                                        } else {
                                            format!("{} MB", self.comp_split_mb)
                                        })
                                        .width(100.0)
                                        .show_ui(ui, |ui| {
                                            for mb in [0u64, 10, 50, 100, 500, 1024] {
                                                let lbl = if mb == 0 {
                                                    "不分卷".to_string()
                                                } else {
                                                    format!("{mb} MB")
                                                };
                                                ui.selectable_value(
                                                    &mut self.comp_split_mb,
                                                    mb,
                                                    lbl,
                                                );
                                            }
                                        });
                                });
                                ui.end_row();

                                if self.comp_format.supports_encryption() {
                                    ui.label("AES-256 密码:");
                                    ui.horizontal(|ui| {
                                        ui.add(
                                            TextEdit::singleline(&mut self.comp_password)
                                                .password(!self.comp_show_pw)
                                                .desired_width(220.0),
                                        );
                                        ui.checkbox(&mut self.comp_show_pw, "显示");
                                    });
                                    ui.end_row();
                                }

                                ui.label("排除规则:");
                                ui.add(
                                    TextEdit::singleline(&mut self.comp_excludes)
                                        .hint_text("可选，例如 *.tmp, target/**")
                                        .desired_width(305.0),
                                );
                                ui.end_row();
                            });

                        ui.checkbox(
                            &mut self.comp_auto_store,
                            "高速归档（图片/音视频/压缩包免重复压缩）",
                        );
                        ui.checkbox(&mut self.comp_verify, "压缩完成后自动校验完整性");
                    }

                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        let ready =
                            !self.comp_inputs.is_empty() && !self.comp_output.trim().is_empty();
                        if ui
                            .add_enabled(
                                ready,
                                Button::new(
                                    RichText::new("开始压缩").color(Color32::WHITE).strong(),
                                )
                                .fill(p.accent)
                                .stroke(Stroke::NONE)
                                .min_size(Vec2::new(88.0, 28.0)),
                            )
                            .clicked()
                        {
                            let opts = if !is_dev {
                                let (fmt, zmeth, lvl) = match self.comp_preset {
                                    SimplePreset::Recommended => {
                                        (ArchiveFormat::Zip, ZipMethod::Deflated, 6)
                                    }
                                    SimplePreset::Smaller => {
                                        (ArchiveFormat::SevenZ, ZipMethod::Deflated, 6)
                                    }
                                    SimplePreset::StoreOnly => {
                                        (ArchiveFormat::Zip, ZipMethod::Stored, 0)
                                    }
                                };
                                CompressOptions {
                                    format: Some(fmt),
                                    level: lvl,
                                    threads: 0,
                                    password: if self.comp_use_pw {
                                        non_empty(&self.comp_password)
                                    } else {
                                        None
                                    },
                                    exclude_patterns: Vec::new(),
                                    preserve_root_dir: true,
                                    follow_symlinks: false,
                                    zip_method: zmeth,
                                    volume_size: None,
                                    auto_store_incompressible: self
                                        .config
                                        .auto_store_incompressible,
                                }
                            } else {
                                let excludes = self
                                    .comp_excludes
                                    .split(',')
                                    .map(|s| s.trim().to_string())
                                    .filter(|s| !s.is_empty())
                                    .collect();
                                CompressOptions {
                                    format: Some(self.comp_format),
                                    level: self.comp_level,
                                    threads: self.comp_threads,
                                    password: non_empty(&self.comp_password),
                                    exclude_patterns: excludes,
                                    preserve_root_dir: true,
                                    follow_symlinks: false,
                                    zip_method: self.comp_zip_method,
                                    volume_size: if self.comp_split_mb > 0 {
                                        Some(self.comp_split_mb * 1024 * 1024)
                                    } else {
                                        None
                                    },
                                    auto_store_incompressible: self.comp_auto_store,
                                }
                            };
                            let verify = is_dev && self.comp_verify;
                            self.job = Some(start_compress(
                                ctx.clone(),
                                self.comp_inputs.clone(),
                                PathBuf::from(self.comp_output.trim()),
                                opts,
                                verify,
                            ));
                            comp_close = true;
                        }
                        if ui
                            .add(Button::new("取消").min_size(Vec2::new(68.0, 28.0)))
                            .clicked()
                        {
                            comp_close = true;
                        }
                    });
                });
        }
        self.comp_open = comp_open && !comp_close;

        // 2. Extract Dialog
        let mut ext_open = self.ext_open;
        let mut ext_close = false;
        if ext_open {
            let title = if is_dev { "解压" } else { "解压文件" };
            let win_w = if is_dev { 470.0 } else { 440.0 };
            Window::new(title)
                .open(&mut ext_open)
                .collapsible(false)
                .resizable(false)
                .default_width(win_w)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    egui::Grid::new("ext_grid")
                        .num_columns(2)
                        .spacing([12.0, 6.0])
                        .show(ui, |ui| {
                            ui.label("解压到:");
                            ui.horizontal(|ui| {
                                ui.add(
                                    TextEdit::singleline(&mut self.ext_dest).desired_width(265.0),
                                );
                                if ui
                                    .button(if is_dev { "浏览..." } else { "更改..." })
                                    .clicked()
                                {
                                    let seed = PathBuf::from(self.ext_dest.trim());
                                    let start = if seed.is_dir() { seed } else { self.seed_dir() };
                                    if let Some(dir) =
                                        rfd::FileDialog::new().set_directory(start).pick_folder()
                                    {
                                        self.ext_dest = dir.display().to_string();
                                    }
                                }
                            });
                            ui.end_row();

                            ui.label("快捷位置:");
                            ui.horizontal(|ui| {
                                if ui.small_button("压缩包所在位置").clicked() {
                                    if let Some(ref arc) = self.display_archive {
                                        self.ext_dest =
                                            default_extract_dir(arc).display().to_string();
                                    }
                                }
                                if ui.small_button("新建同名文件夹").clicked() {
                                    if let Some(ref arc) = self.display_archive {
                                        let stem = ArchiveFormat::strip_archive_extension(arc);
                                        self.ext_dest = default_extract_dir(arc)
                                            .join(stem)
                                            .display()
                                            .to_string();
                                    }
                                }
                            });
                            ui.end_row();

                            if is_dev || !self.selected.is_empty() {
                                ui.label("范围:");
                                ui.horizontal(|ui| {
                                    ui.radio_value(&mut self.ext_only_selected, false, "全部文件");
                                    ui.add_enabled_ui(!self.selected.is_empty(), |ui| {
                                        ui.radio_value(
                                            &mut self.ext_only_selected,
                                            true,
                                            format!("仅选中 {} 项", self.selected.len()),
                                        );
                                    });
                                });
                                ui.end_row();
                            }

                            if is_dev {
                                ui.label("同名冲突:");
                                ComboBox::from_id_salt("e_ov")
                                    .selected_text(match self.ext_overwrite {
                                        OverwritePolicy::Overwrite => "覆盖",
                                        OverwritePolicy::Skip => "跳过",
                                        OverwritePolicy::Rename => "自动重命名",
                                        OverwritePolicy::Fail => "冲突报错",
                                    })
                                    .width(120.0)
                                    .show_ui(ui, |ui| {
                                        ui.selectable_value(
                                            &mut self.ext_overwrite,
                                            OverwritePolicy::Overwrite,
                                            "覆盖",
                                        );
                                        ui.selectable_value(
                                            &mut self.ext_overwrite,
                                            OverwritePolicy::Skip,
                                            "跳过",
                                        );
                                        ui.selectable_value(
                                            &mut self.ext_overwrite,
                                            OverwritePolicy::Rename,
                                            "自动重命名",
                                        );
                                        ui.selectable_value(
                                            &mut self.ext_overwrite,
                                            OverwritePolicy::Fail,
                                            "冲突报错",
                                        );
                                    });
                                ui.end_row();
                            }

                            if self.current_info.as_ref().is_some_and(|i| i.encrypted) {
                                ui.label("密码:");
                                ui.add(
                                    TextEdit::singleline(&mut self.ext_password)
                                        .password(true)
                                        .desired_width(220.0),
                                );
                                ui.end_row();
                            }
                        });
                    if !self.ext_only_selected {
                        ui.checkbox(
                            &mut self.ext_smart,
                            if is_dev {
                                "智能解压（多顶层条目自动建同名子目录）"
                            } else {
                                "自动整理文件夹（文件较多时自动新建同名文件夹）"
                            },
                        );
                    }
                    ui.checkbox(&mut self.ext_open_folder, "解压完成后打开文件夹");
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui
                            .add(
                                Button::new(
                                    RichText::new("开始解压").color(Color32::WHITE).strong(),
                                )
                                .fill(p.accent)
                                .stroke(Stroke::NONE)
                                .min_size(Vec2::new(88.0, 28.0)),
                            )
                            .clicked()
                        {
                            if let Some(arc) = self.backing_archive.clone() {
                                let dest = if self.ext_dest.trim().is_empty() {
                                    self.seed_dir()
                                } else {
                                    PathBuf::from(self.ext_dest.trim())
                                };
                                self.ext_dest = dest.display().to_string();
                                let sel = if self.ext_only_selected {
                                    self.selected.iter().cloned().collect()
                                } else {
                                    Vec::new()
                                };
                                let opts = ExtractOptions {
                                    password: non_empty(&self.ext_password)
                                        .or_else(|| self.current_password.clone()),
                                    smart_extract: self.ext_smart && sel.is_empty(),
                                    overwrite: self.ext_overwrite,
                                    ..Default::default()
                                };
                                self.job = Some(start_extract(
                                    ctx.clone(),
                                    arc,
                                    sel,
                                    dest,
                                    opts,
                                    self.ext_open_folder,
                                ));
                            }
                            ext_close = true;
                        }
                        if ui
                            .add(Button::new("取消").min_size(Vec2::new(68.0, 28.0)))
                            .clicked()
                        {
                            ext_close = true;
                        }
                    });
                });
        }
        self.ext_open = ext_open && !ext_close;

        // 3. Settings Dialog (Dual Mode Switch + Theme + Defaults)
        let mut settings_open = self.settings_open;
        let mut settings_close = false;
        if settings_open {
            Window::new("设置")
                .open(&mut settings_open)
                .collapsible(false)
                .resizable(false)
                .default_width(460.0)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    let mut changed = false;
                    let mut current_mode = self.effective_mode();
                    ui.label(RichText::new("使用模式").strong().size(13.0));
                    ui.add_space(4.0);
                    if ui
                        .radio_value(
                            &mut current_mode,
                            AppMode::Customer,
                            "客户模式（默认 · 简洁易用）",
                        )
                        .clicked()
                    {
                        self.mode_override = None;
                        self.config.mode = AppMode::Customer;
                        changed = true;
                    }
                    ui.horizontal(|ui| {
                        ui.add_space(22.0);
                        ui.label(
                            RichText::new("仅显示打开、压缩、解压、一键解压等常用功能，操作直观。")
                                .size(11.5)
                                .color(p.text_muted),
                        );
                    });
                    ui.add_space(4.0);
                    if ui
                        .radio_value(
                            &mut current_mode,
                            AppMode::Developer,
                            "开发模式（专业完整功能）",
                        )
                        .clicked()
                    {
                        self.mode_override = None;
                        self.config.mode = AppMode::Developer;
                        changed = true;
                    }
                    ui.horizontal(|ui| {
                        ui.add_space(22.0);
                        ui.label(
                            RichText::new(
                                "解锁全部高级功能：12 种格式、分卷切片、排除规则、包内增删、格式转换、三合一哈希校验、Hex 查看与性能测速。",
                            )
                            .size(11.5)
                            .color(p.text_muted),
                        );
                    });

                    ui.add_space(6.0);
                    ui.separator();
                    ui.add_space(4.0);

                    ui.label(RichText::new("外观主题").strong().size(13.0));
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        let prev_dark = self.config.dark_theme;
                        ui.radio_value(&mut self.config.dark_theme, false, "浅色（默认）");
                        ui.radio_value(&mut self.config.dark_theme, true, "深色");
                        if self.config.dark_theme != prev_dark {
                            self.palette = if self.config.dark_theme {
                                Palette::dark()
                            } else {
                                Palette::light()
                            };
                            self.palette.apply(ctx);
                            changed = true;
                        }
                    });

                    ui.add_space(6.0);
                    ui.separator();
                    ui.add_space(4.0);

                    ui.label(RichText::new("常用默认选项").strong().size(13.0));
                    ui.add_space(4.0);
                    if ui
                        .checkbox(
                            &mut self.config.open_folder_after_extract,
                            "解压完成后自动打开目标文件夹",
                        )
                        .changed()
                    {
                        self.ext_open_folder = self.config.open_folder_after_extract;
                        changed = true;
                    }
                    if ui
                        .checkbox(
                            &mut self.config.smart_extract_default,
                            "智能解压（多文件自动新建同名文件夹）",
                        )
                        .changed()
                    {
                        self.ext_smart = self.config.smart_extract_default;
                        changed = true;
                    }
                    if ui
                        .checkbox(
                            &mut self.config.auto_store_incompressible,
                            "高速归档（图片/音视频/已有压缩包免重复压缩）",
                        )
                        .changed()
                    {
                        self.comp_auto_store = self.config.auto_store_incompressible;
                        changed = true;
                    }

                    if changed {
                        self.config.save();
                        self.update_window_title(ctx);
                        if self.display_archive.is_some() {
                            let msg = self.open_status_summary();
                            self.set_status(msg, false);
                        } else {
                            self.set_status(
                                format!("已切换到{}", self.effective_mode().label()),
                                false,
                            );
                        }
                    }

                    if self.is_dev() {
                        ui.add_space(6.0);
                        ui.separator();
                        ui.label(
                            RichText::new(format!(
                                "配置文件: {}",
                                AppConfig::config_path().display()
                            ))
                            .size(10.5)
                            .color(p.text_muted),
                        );
                    }

                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui
                            .add(Button::new("完成").min_size(Vec2::new(72.0, 26.0)))
                            .clicked()
                        {
                            settings_close = true;
                        }
                    });
                });
        }
        self.settings_open = settings_open && !settings_close;

        // 4. Benchmark Dialog (Developer Mode)
        let mut bench_open = self.bench_open;
        if bench_open {
            Window::new("性能测速（内置语料）")
                .open(&mut bench_open)
                .collapsible(false)
                .resizable(true)
                .default_width(560.0)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(
                                self.job.is_none(),
                                Button::new(
                                    RichText::new("开始测速（内置 ~2 MiB 混合语料）")
                                        .color(Color32::WHITE),
                                )
                                .fill(p.accent)
                                .stroke(Stroke::NONE),
                            )
                            .clicked()
                        {
                            self.set_status("正在运行内置性能测速...", false);
                            self.job = Some(start_benchmark(ctx.clone()));
                        }
                    });
                    ui.add_space(6.0);
                    if let Some(ref results) = self.bench_results {
                        egui::Grid::new("bench_grid")
                            .striped(true)
                            .num_columns(5)
                            .spacing([18.0, 6.0])
                            .show(ui, |ui| {
                                ui.label(RichText::new("格式").strong());
                                ui.label(RichText::new("压缩后").strong());
                                ui.label(RichText::new("节省").strong());
                                ui.label(RichText::new("压缩 MB/s").strong());
                                ui.label(RichText::new("解压 MB/s").strong());
                                ui.end_row();
                                for r in results {
                                    ui.label(&r.label);
                                    ui.label(format_bytes(r.compressed_bytes));
                                    ui.label(format!("{:.1}%", r.ratio_pct));
                                    ui.label(format!("{:.1}", r.compress_mb_s));
                                    ui.label(format!("{:.1}", r.decompress_mb_s));
                                    ui.end_row();
                                }
                            });
                    } else {
                        ui.label(
                            RichText::new(
                                "点击上方按钮，一键实测本机 7 种压缩格式的吞吐与压缩率。",
                            )
                            .size(12.0)
                            .color(p.text_muted),
                        );
                    }
                });
        }
        self.bench_open = bench_open;

        // 5. Convert Dialog
        let mut cvt_open = self.cvt_open;
        let mut cvt_close = false;
        if cvt_open {
            Window::new("转换压缩包格式")
                .open(&mut cvt_open)
                .collapsible(false)
                .resizable(false)
                .default_width(450.0)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    egui::Grid::new("cvt_grid")
                        .num_columns(2)
                        .spacing([12.0, 6.0])
                        .show(ui, |ui| {
                            ui.label("目标格式:");
                            let prev = self.cvt_format;
                            ComboBox::from_id_salt("cvt_fmt")
                                .selected_text(self.cvt_format.short_label())
                                .width(120.0)
                                .show_ui(ui, |ui| {
                                    for &fmt in ArchiveFormat::ALL
                                        .iter()
                                        .filter(|f| f.supports_multiple_files())
                                    {
                                        ui.selectable_value(
                                            &mut self.cvt_format,
                                            fmt,
                                            fmt.short_label(),
                                        );
                                    }
                                });
                            if self.cvt_format != prev {
                                Self::sync_output_ext(&mut self.cvt_output, self.cvt_format);
                            }
                            ui.end_row();

                            ui.label("输出路径:");
                            ui.horizontal(|ui| {
                                ui.add(
                                    TextEdit::singleline(&mut self.cvt_output).desired_width(270.0),
                                );
                                if ui.button("浏览...").clicked() {
                                    if let Some(save) = rfd::FileDialog::new()
                                        .set_directory(self.seed_dir())
                                        .save_file()
                                    {
                                        self.cvt_output = save.display().to_string();
                                    }
                                }
                            });
                            ui.end_row();

                            ui.label("压缩等级:");
                            ui.horizontal(|ui| {
                                for (lv, name) in [(1u8, "1 最快"), (6, "6 标准"), (9, "9 极限")]
                                {
                                    if ui.selectable_label(self.cvt_level == lv, name).clicked() {
                                        self.cvt_level = lv;
                                    }
                                }
                            });
                            ui.end_row();

                            if self.cvt_format.supports_encryption() {
                                ui.label("新密码(可选):");
                                ui.add(
                                    TextEdit::singleline(&mut self.cvt_password)
                                        .password(true)
                                        .desired_width(200.0),
                                );
                                ui.end_row();
                            }
                        });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui
                            .add(
                                Button::new(
                                    RichText::new("开始转换").color(Color32::WHITE).strong(),
                                )
                                .fill(p.accent)
                                .stroke(Stroke::NONE),
                            )
                            .clicked()
                        {
                            if let Some(src) = self.backing_archive.clone() {
                                let opts = CompressOptions {
                                    format: Some(self.cvt_format),
                                    level: self.cvt_level,
                                    password: non_empty(&self.cvt_password),
                                    auto_store_incompressible: self.comp_auto_store,
                                    ..Default::default()
                                };
                                self.job = Some(start_convert(
                                    ctx.clone(),
                                    src,
                                    PathBuf::from(self.cvt_output.trim()),
                                    self.current_password.clone(),
                                    opts,
                                ));
                            }
                            cvt_close = true;
                        }
                        if ui.button("取消").clicked() {
                            cvt_close = true;
                        }
                    });
                });
        }
        self.cvt_open = cvt_open && !cvt_close;

        // 6. Info & Hash Calculator Dialog
        let mut info_open = self.info_open;
        if info_open {
            Window::new("压缩包信息与哈希校验")
                .open(&mut info_open)
                .collapsible(false)
                .resizable(true)
                .default_width(540.0)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    if let (Some(ref path), Some(ref info)) =
                        (&self.display_archive, &self.current_info)
                    {
                        egui::Grid::new("info_grid")
                            .num_columns(2)
                            .spacing([14.0, 4.0])
                            .show(ui, |ui| {
                                ui.label("路径:");
                                ui.label(RichText::new(path.display().to_string()).size(12.0));
                                ui.end_row();
                                ui.label("格式:");
                                ui.label(info.format_name.as_str());
                                ui.end_row();
                                ui.label("条目:");
                                ui.label(format!(
                                    "{} 个文件 / {} 个文件夹",
                                    info.file_count, info.dir_count
                                ));
                                ui.end_row();
                                ui.label("大小:");
                                ui.label(format!(
                                    "{} → {}（节省 {:.1}%）",
                                    format_bytes(info.total_size),
                                    format_bytes(info.file_size),
                                    info.overall_ratio_pct
                                ));
                                ui.end_row();
                                ui.label("加密:");
                                ui.label(if info.encrypted {
                                    "是（AES-256）"
                                } else {
                                    "否"
                                });
                                ui.end_row();
                                if let Some(vols) = detect_volume_set(path) {
                                    ui.label("分卷数:");
                                    ui.label(format!("{} 卷", vols.len()));
                                    ui.end_row();
                                }
                            });
                        ui.separator();
                        ui.horizontal(|ui| {
                            if ui
                                .add_enabled(
                                    self.job.is_none(),
                                    Button::new("计算哈希 (CRC32 / SHA-256 / BLAKE3)"),
                                )
                                .clicked()
                            {
                                self.job = Some(start_hash(ctx.clone(), path.clone()));
                            }
                        });
                        let mut copied_lbl: Option<&str> = None;
                        if let Some(ref h) = self.hashes {
                            ui.add_space(4.0);
                            for (lbl, val) in [
                                ("CRC32", &h.crc32),
                                ("SHA256", &h.sha256),
                                ("BLAKE3", &h.blake3),
                            ] {
                                ui.horizontal(|ui| {
                                    ui.add_sized(
                                        [54.0, 18.0],
                                        egui::Label::new(RichText::new(lbl).strong().size(11.5)),
                                    );
                                    ui.label(RichText::new(val).monospace().size(11.0));
                                    if ui.small_button("复制").clicked() {
                                        ctx.copy_text(val.clone());
                                        copied_lbl = Some(lbl);
                                    }
                                });
                            }
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.label("比对值:");
                                ui.add(
                                    TextEdit::singleline(&mut self.hash_compare)
                                        .hint_text("粘贴官方哈希自动比对")
                                        .desired_width(300.0),
                                );
                                let cmp = self.hash_compare.trim().to_ascii_lowercase();
                                if !cmp.is_empty() {
                                    let matched =
                                        cmp == h.crc32 || cmp == h.sha256 || cmp == h.blake3;
                                    if matched {
                                        ui.label(RichText::new("一致").strong().color(p.success));
                                    } else {
                                        ui.label(RichText::new("不一致").strong().color(p.danger));
                                    }
                                }
                            });
                        }
                        if let Some(lbl) = copied_lbl {
                            self.set_status(format!("已复制 {lbl}"), false);
                        }
                    }
                });
        }
        self.info_open = info_open;

        // 7. Quick View Dialog (F3 / Preview)
        let mut view_open = self.view_open;
        if view_open {
            Window::new(format!("查看 — {}", self.view_path))
                .open(&mut view_open)
                .collapsible(false)
                .resizable(true)
                .default_size([620.0, 440.0])
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(if self.view_is_hex { "HEX" } else { "UTF-8" })
                                .size(11.0)
                                .color(p.text_muted),
                        );
                        if self.view_truncated {
                            ui.label(
                                RichText::new("（仅显示前 256 KiB）")
                                    .size(11.0)
                                    .color(p.warning),
                            );
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.small_button("复制").clicked() {
                                ctx.copy_text(self.view_text.clone());
                                self.set_status("已复制内容", false);
                            }
                            if ui.small_button("提取此文件...").clicked() {
                                self.selected.clear();
                                self.selected.insert(self.view_path.clone());
                                self.open_extract_dialog(true);
                            }
                        });
                    });
                    ui.separator();
                    Frame::new()
                        .fill(p.bg_surface)
                        .stroke(Stroke::new(1.0, p.border))
                        .inner_margin(Margin::same(8))
                        .show(ui, |ui| {
                            ScrollArea::both()
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.label(RichText::new(&self.view_text).monospace().size(12.0));
                                });
                        });
                });
        }
        self.view_open = view_open;

        // 8. Delete Confirm
        let mut del_open = self.del_open;
        let mut del_close = false;
        if del_open {
            Window::new("确认删除")
                .open(&mut del_open)
                .collapsible(false)
                .resizable(false)
                .default_width(340.0)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(format!(
                        "确定从压缩包中删除选中的 {} 项？",
                        self.selected.len()
                    ));
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui
                            .add(
                                Button::new(RichText::new("删除").color(Color32::WHITE))
                                    .fill(p.danger)
                                    .stroke(Stroke::NONE),
                            )
                            .clicked()
                        {
                            if let Some(arc) = self.backing_archive.clone() {
                                let targets: Vec<String> = self.selected.iter().cloned().collect();
                                self.job = Some(start_delete_entries(
                                    ctx.clone(),
                                    arc,
                                    targets,
                                    self.current_password.clone(),
                                ));
                            }
                            del_close = true;
                        }
                        if ui.button("取消").clicked() {
                            del_close = true;
                        }
                    });
                });
        }
        self.del_open = del_open && !del_close;

        // 9. Password Prompt
        let mut pw_open = self.pw_open;
        let mut pw_close = false;
        if pw_open {
            Window::new("输入密码")
                .open(&mut pw_open)
                .collapsible(false)
                .resizable(false)
                .default_width(320.0)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    if self.pw_wrong {
                        ui.label(RichText::new("密码错误，请重试").color(p.danger));
                    }
                    ui.add(
                        TextEdit::singleline(&mut self.pw_input)
                            .password(true)
                            .hint_text("请输入密码")
                            .desired_width(260.0),
                    );
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui.button("确定").clicked() {
                            let pw = self.pw_input.clone();
                            if let Some(pending) = self.pw_pending.take() {
                                match pending {
                                    PendingPasswordAction::OpenArchive(path) => {
                                        self.open_archive(ctx, path, Some(pw));
                                    }
                                    PendingPasswordAction::Extract {
                                        archive,
                                        selected,
                                        dest,
                                        mut options,
                                        open_folder,
                                    } => {
                                        options.password = Some(pw);
                                        self.job = Some(start_extract(
                                            ctx.clone(),
                                            archive,
                                            selected,
                                            dest,
                                            options,
                                            open_folder,
                                        ));
                                    }
                                    PendingPasswordAction::Test(archive) => {
                                        self.job = Some(start_test(ctx.clone(), archive, Some(pw)));
                                    }
                                    PendingPasswordAction::Preview {
                                        archive,
                                        entry_path,
                                    } => {
                                        self.job = Some(start_preview(
                                            ctx.clone(),
                                            archive,
                                            entry_path,
                                            Some(pw),
                                        ));
                                    }
                                }
                            }
                            pw_close = true;
                        }
                        if ui.button("取消").clicked() {
                            self.pw_pending = None;
                            pw_close = true;
                        }
                    });
                });
        }
        self.pw_open = pw_open && !pw_close;
    }

    fn render_drop_overlay(&self, ctx: &egui::Context) {
        if !ctx.input(|i| !i.raw.hovered_files.is_empty()) {
            return;
        }
        let p = self.palette;
        let msg = if self.is_dev() && self.can_modify_archive() {
            "松开以追加到当前压缩包，或拖入压缩包直接打开"
        } else {
            "松开即可打开压缩包或开始压缩"
        };
        egui::Area::new(egui::Id::unique("drop_overlay"))
            .fixed_pos(egui::Pos2::ZERO)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                let rect = ctx.content_rect();
                ui.painter().rect_filled(rect, 0.0, p.drop_overlay);
                ui.painter().rect_stroke(
                    rect.shrink(16.0),
                    CornerRadius::same(6),
                    Stroke::new(2.0, p.accent),
                    egui::StrokeKind::Inside,
                );
                ui.painter().text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    msg,
                    egui::FontId::proportional(16.0),
                    p.text_primary,
                );
            });
    }
}

impl eframe::App for OxideZipApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll_job(&ctx);
        self.handle_drop(&ctx);
        self.handle_shortcuts(&ctx);
        self.render_toolbar(ui, &ctx);
        self.render_address_bar(ui);
        self.render_status_bar(ui);
        if self.display_archive.is_some() {
            self.render_file_table(ui, &ctx);
        } else {
            self.render_empty_workspace(ui, &ctx);
        }
        self.render_dialogs(&ctx);
        self.render_drop_overlay(&ctx);
    }
}

fn non_empty(s: &str) -> Option<String> {
    let t = s.trim();
    if t.is_empty() {
        None
    } else {
        Some(t.to_string())
    }
}

fn is_openable_archive(path: &Path) -> bool {
    path.is_file()
        && (ArchiveFormat::from_path(path).is_some()
            || detect_volume_set(path).is_some()
            || ArchiveFormat::detect(path).is_some())
}

fn reveal_folder(dir: &Path) {
    if !dir.exists() {
        return;
    }
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("explorer").arg(dir).spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(dir).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = std::process::Command::new("xdg-open").arg(dir).spawn();
    }
}

fn format_hex_dump(bytes: &[u8]) -> String {
    let mut out = String::new();
    for (i, chunk) in bytes.chunks(16).enumerate() {
        out.push_str(&format!("{:08X}  ", i * 16));
        for j in 0..16 {
            if let Some(b) = chunk.get(j) {
                out.push_str(&format!("{b:02X} "));
            } else {
                out.push_str("   ");
            }
            if j == 7 {
                out.push(' ');
            }
        }
        out.push(' ');
        for &b in chunk {
            out.push(if b.is_ascii_graphic() || b == b' ' {
                b as char
            } else {
                '.'
            });
        }
        out.push('\n');
    }
    out
}

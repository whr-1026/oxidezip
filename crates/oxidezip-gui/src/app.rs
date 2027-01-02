//! Tactile dual-mode desktop archiver for OxideZip:
//! - Custom borderless chrome with smooth animated rounded-pill hover feedback & crimson close pill.
//! - Customer Mode (default): clean, plain-language UI for everyday users.
//! - Developer Mode (switchable via top `客户 | 开发` pill or Settings): full pro toolkit.

use crate::config::{AppConfig, AppMode};
use crate::theme::Palette;
use crate::tree::{build_rows, SortColumn};
use crate::widgets::{
    danger_button, draw_icon, ghost_button, handle_window_resize, icon_button, lerp_color,
    primary_button, secondary_button, segmented_mode_pill, show_modal, IconKind,
};
use crate::win_assoc::{self, AssocSummary};
use crate::worker::{
    start_add_entries, start_batch_extract, start_benchmark, start_compress, start_convert,
    start_delete_entries, start_extract, start_hash, start_open, start_open_with_system,
    start_preview, start_test, JobHandle, PendingPasswordAction, WorkerEvent,
};
use egui::{
    Align, Align2, CentralPanel, Color32, ComboBox, CornerRadius, CursorIcon, FontId, Frame, Key,
    Layout, Margin, Modifiers, Panel, Pos2, ProgressBar, Rect, RichText, ScrollArea, Sense, Stroke,
    StrokeKind, TextEdit, Vec2, ViewportCommand,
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
    theme_override: Option<bool>,
    palette: Palette,
    logo_tex: egui::TextureHandle,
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
    assoc_summary: AssocSummary,
    assoc_feedback: Option<(String, bool)>,
    assoc_refresh_rx: Option<std::sync::mpsc::Receiver<()>>,
    prev_window_focused: bool,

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
        open_settings: bool,
        mode_override: Option<AppMode>,
        theme_override: Option<bool>,
    ) -> Self {
        let config = AppConfig::load();
        let is_dark = theme_override.unwrap_or(config.dark_theme);
        let palette = if is_dark {
            Palette::dark()
        } else {
            Palette::light()
        };
        palette.apply(&cc.egui_ctx);
        let logo_tex = cc.egui_ctx.load_texture(
            "oxidezip_logo",
            crate::icon::build_logo_color_image(),
            egui::TextureOptions::LINEAR,
        );

        let ext_open_folder = config.open_folder_after_extract;
        let ext_smart = config.smart_extract_default;
        let comp_auto_store = config.auto_store_incompressible;

        let mut app = Self {
            config,
            mode_override,
            theme_override,
            palette,
            logo_tex,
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
            settings_open: open_settings,
            assoc_summary: win_assoc::query_summary(),
            assoc_feedback: None,
            assoc_refresh_rx: None,
            prev_window_focused: true,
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

    fn effective_dark(&self) -> bool {
        self.theme_override.unwrap_or(self.config.dark_theme)
    }

    fn is_dev(&self) -> bool {
        self.effective_mode() == AppMode::Developer
    }

    fn set_mode(&mut self, ctx: &egui::Context, mode: AppMode) {
        self.mode_override = None;
        self.config.mode = mode;
        self.config.save();
        self.update_window_title(ctx);
        if self.display_archive.is_some() {
            let msg = self.open_status_summary();
            self.set_status(msg, false);
        } else {
            self.set_status(format!("已切换到{}", mode.label()), false);
        }
    }

    fn set_dark_theme(&mut self, ctx: &egui::Context, dark: bool) {
        self.theme_override = None;
        self.config.dark_theme = dark;
        self.config.save();
        self.palette = if dark {
            Palette::dark()
        } else {
            Palette::light()
        };
        self.palette.apply(ctx);
    }

    fn open_settings(&mut self) {
        self.settings_open = true;
        self.assoc_summary = win_assoc::query_summary();
        self.assoc_feedback = None;
    }

    fn window_title_text(&self) -> String {
        let suffix = if self.is_dev() { " [开发模式]" } else { "" };
        match self
            .display_archive
            .as_ref()
            .and_then(|d| d.file_name())
            .map(|s| s.to_string_lossy().into_owned())
        {
            Some(name) => format!("{name} - OxideZip{suffix}"),
            None => format!("OxideZip{suffix}"),
        }
    }

    fn update_window_title(&self, ctx: &egui::Context) {
        ctx.send_viewport_cmd(ViewportCommand::Title(self.window_title_text()));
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
            self.cvt_format = if matches!(cur_fmt, Some(ArchiveFormat::Oxz | ArchiveFormat::Rar)) {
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
                    "zip", "7z", "rar", "cbr", "oxz", "tar", "gz", "tgz", "zst", "tzst", "xz",
                    "txz", "bz2", "tbz2", "cbz", "whl", "jar", "001",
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
                .is_some_and(|i| i.format.supports_multiple_files() && i.format.supports_compress())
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

    /// Custom borderless 38px titlebar matching Image 2: segmented mode pill, tactile icon buttons,
    /// double-click maximize, drag-to-move, and vivid crimson rounded-pill close hover.
    fn render_title_bar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let p = self.palette;
        let is_max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        let title_text = self.window_title_text();
        let cur_mode = self.effective_mode();
        let is_dark = self.effective_dark();

        Panel::top("custom_titlebar")
            .exact_size(38.0)
            .frame(
                Frame::new()
                    .fill(p.bg_chrome)
                    .inner_margin(Margin::symmetric(10, 4)),
            )
            .show(ui, |ui| {
                let bar_rect = ui.max_rect();
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;

                    // Logo + window title (draggable area on the left)
                    let (logo_rect, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
                    ui.painter().image(
                        self.logo_tex.id(),
                        logo_rect,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                    ui.label(
                        RichText::new(&title_text)
                            .size(12.5)
                            .strong()
                            .color(p.text_primary),
                    );

                    // Right-side tactile controls (Image 2 style)
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;

                        if icon_button(
                            ui,
                            "win_close",
                            p,
                            IconKind::WinClose,
                            Vec2::new(34.0, 28.0),
                            true,
                            "关闭",
                        )
                        .clicked()
                        {
                            ctx.send_viewport_cmd(ViewportCommand::Close);
                        }

                        if icon_button(
                            ui,
                            "win_max",
                            p,
                            if is_max {
                                IconKind::WinRestore
                            } else {
                                IconKind::WinMax
                            },
                            Vec2::new(32.0, 28.0),
                            false,
                            if is_max { "还原" } else { "最大化" },
                        )
                        .clicked()
                        {
                            ctx.send_viewport_cmd(ViewportCommand::Maximized(!is_max));
                        }

                        if icon_button(
                            ui,
                            "win_min",
                            p,
                            IconKind::WinMin,
                            Vec2::new(32.0, 28.0),
                            false,
                            "最小化",
                        )
                        .clicked()
                        {
                            ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                        }

                        ui.add_space(4.0);
                        let sep_x = ui.cursor().left();
                        ui.painter().line_segment(
                            [
                                Pos2::new(sep_x, bar_rect.center().y - 8.0),
                                Pos2::new(sep_x, bar_rect.center().y + 8.0),
                            ],
                            Stroke::new(1.0, p.border),
                        );
                        ui.add_space(4.0);

                        if icon_button(
                            ui,
                            "tb_settings",
                            p,
                            IconKind::Settings,
                            Vec2::new(30.0, 28.0),
                            false,
                            "设置",
                        )
                        .clicked()
                        {
                            self.open_settings();
                        }

                        if icon_button(
                            ui,
                            "tb_theme",
                            p,
                            if is_dark {
                                IconKind::Sun
                            } else {
                                IconKind::Moon
                            },
                            Vec2::new(30.0, 28.0),
                            false,
                            if is_dark {
                                "切换到浅色主题"
                            } else {
                                "切换到深色主题"
                            },
                        )
                        .clicked()
                        {
                            self.set_dark_theme(ctx, !is_dark);
                        }

                        ui.add_space(2.0);
                        if let Some(new_mode) = segmented_mode_pill(ui, p, cur_mode) {
                            self.set_mode(ctx, new_mode);
                        }

                        // Remaining empty span supports dragging the frameless window & double-click maximize
                        let drag_w = ui.available_width().max(0.0);
                        if drag_w > 4.0 {
                            let (_, drag_resp) = ui.allocate_exact_size(
                                Vec2::new(drag_w, 28.0),
                                Sense::click_and_drag(),
                            );
                            if drag_resp.double_clicked() {
                                ctx.send_viewport_cmd(ViewportCommand::Maximized(!is_max));
                            } else if drag_resp.drag_started_by(egui::PointerButton::Primary) {
                                ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                            }
                        }
                    });
                });

                // Subtle bottom hairline
                ui.painter().line_segment(
                    [
                        Pos2::new(bar_rect.left(), bar_rect.bottom()),
                        Pos2::new(bar_rect.right(), bar_rect.bottom()),
                    ],
                    Stroke::new(1.0, p.border),
                );
            });
    }

    fn render_toolbar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let p = self.palette;
        let is_dev = self.is_dev();
        let has_arc = self.display_archive.is_some();
        let can_mod = self.can_modify_archive();
        let has_sel = !self.selected.is_empty();
        let busy = self.job.is_some();

        Panel::top("toolbar")
            .exact_size(42.0)
            .frame(
                Frame::new()
                    .fill(p.bg_chrome)
                    .inner_margin(Margin::symmetric(10, 6)),
            )
            .show(ui, |ui| {
                let r = ui.max_rect();
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;

                    if !is_dev {
                        if ghost_button(ui, "act_open", p, Some(IconKind::Open), "打开", !busy)
                            .clicked()
                        {
                            self.pick_open_archive(ctx);
                        }
                        if ghost_button(ui, "act_comp", p, Some(IconKind::Compress), "压缩", !busy)
                            .clicked()
                        {
                            self.comp_open = true;
                        }
                        ui.add_space(4.0);
                        if primary_button(
                            ui,
                            "act_ext",
                            p,
                            Some(IconKind::Extract),
                            if has_sel { "解压选中" } else { "解压" },
                            Vec2::new(76.0, 28.0),
                            has_arc && !busy,
                        )
                        .clicked()
                        {
                            self.open_extract_dialog(has_sel);
                        }
                        if ghost_button(
                            ui,
                            "act_smart",
                            p,
                            Some(IconKind::Bolt),
                            "一键解压",
                            has_arc && !busy,
                        )
                        .on_hover_text("自动解压到压缩包所在位置，文件较多时自动新建文件夹")
                        .clicked()
                        {
                            self.trigger_smart_extract(ctx);
                        }
                    } else {
                        if ghost_button(ui, "dev_open", p, Some(IconKind::Open), "打开", !busy)
                            .clicked()
                        {
                            self.pick_open_archive(ctx);
                        }
                        if ghost_button(
                            ui,
                            "dev_comp",
                            p,
                            Some(IconKind::Compress),
                            "新建压缩",
                            !busy,
                        )
                        .clicked()
                        {
                            self.comp_open = true;
                        }
                        if ghost_button(
                            ui,
                            "dev_add",
                            p,
                            Some(IconKind::Add),
                            "追加",
                            has_arc && can_mod && !busy,
                        )
                        .clicked()
                        {
                            self.trigger_append_files(ctx);
                        }
                        ui.add_space(4.0);
                        if primary_button(
                            ui,
                            "dev_ext",
                            p,
                            Some(IconKind::Extract),
                            if has_sel { "解压选中" } else { "解压" },
                            Vec2::new(76.0, 28.0),
                            has_arc && !busy,
                        )
                        .clicked()
                        {
                            self.open_extract_dialog(has_sel);
                        }
                        if ghost_button(
                            ui,
                            "dev_smart",
                            p,
                            Some(IconKind::Bolt),
                            "智能解压",
                            has_arc && !busy,
                        )
                        .clicked()
                        {
                            self.trigger_smart_extract(ctx);
                        }
                        ui.add_space(4.0);
                        if ghost_button(
                            ui,
                            "dev_test",
                            p,
                            Some(IconKind::Test),
                            "测试",
                            has_arc && !busy,
                        )
                        .clicked()
                        {
                            if let Some(arc) = self.backing_archive.clone() {
                                self.set_status("正在校验完整性...", false);
                                self.job = Some(start_test(
                                    ctx.clone(),
                                    arc,
                                    self.current_password.clone(),
                                ));
                            }
                        }
                        if danger_button(
                            ui,
                            "dev_del",
                            p,
                            Some(IconKind::Trash),
                            "删除",
                            has_arc && can_mod && has_sel && !busy,
                            false,
                        )
                        .clicked()
                        {
                            self.del_open = true;
                        }
                        if ghost_button(
                            ui,
                            "dev_cvt",
                            p,
                            Some(IconKind::Convert),
                            "转换",
                            has_arc && !busy,
                        )
                        .clicked()
                        {
                            self.open_convert_dialog();
                        }
                        if ghost_button(
                            ui,
                            "dev_info",
                            p,
                            Some(IconKind::Hash),
                            "哈希",
                            has_arc && !busy,
                        )
                        .clicked()
                        {
                            self.info_open = true;
                        }
                        if ghost_button(ui, "dev_bench", p, Some(IconKind::Gauge), "测速", !busy)
                            .clicked()
                        {
                            self.bench_open = true;
                        }
                    }
                });
                ui.painter().line_segment(
                    [
                        Pos2::new(r.left(), r.bottom()),
                        Pos2::new(r.right(), r.bottom()),
                    ],
                    Stroke::new(1.0, p.border),
                );
            });
    }

    fn render_address_bar(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        if self.display_archive.is_none() {
            return;
        }
        Panel::top("address_bar")
            .exact_size(36.0)
            .frame(
                Frame::new()
                    .fill(p.bg_surface)
                    .inner_margin(Margin::symmetric(10, 4)),
            )
            .show(ui, |ui| {
                let r = ui.max_rect();
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    if !self.current_dir.is_empty() {
                        if icon_button(
                            ui,
                            "nav_up",
                            p,
                            IconKind::ArrowUp,
                            Vec2::new(26.0, 24.0),
                            false,
                            "返回上一级 (Backspace)",
                        )
                        .clicked()
                        {
                            self.go_up();
                        }
                    } else {
                        let (ir, _) = ui.allocate_exact_size(Vec2::new(26.0, 24.0), Sense::hover());
                        draw_icon(
                            ui.painter(),
                            IconKind::ArrowUp,
                            ir.center(),
                            12.0,
                            p.text_muted.gamma_multiply(0.35),
                        );
                    }

                    let root_name = self
                        .display_archive
                        .as_ref()
                        .and_then(|d| d.file_name())
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_else(|| "根目录".to_string());
                    if ghost_button(ui, "bc_root", p, None, &root_name, true).clicked() {
                        self.current_dir.clear();
                        self.selected.clear();
                    }

                    if !self.current_dir.is_empty() {
                        let parts: Vec<String> =
                            self.current_dir.split('/').map(str::to_string).collect();
                        let mut acc = String::new();
                        for (idx, part) in parts.into_iter().enumerate() {
                            ui.label(RichText::new("/").size(12.0).color(p.text_muted));
                            if !acc.is_empty() {
                                acc.push('/');
                            }
                            acc.push_str(&part);
                            let target = acc.clone();
                            if ghost_button(ui, ("bc", idx), p, None, &part, true).clicked() {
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
                        Frame::new()
                            .fill(p.bg_chrome)
                            .stroke(Stroke::new(1.0, p.border))
                            .corner_radius(CornerRadius::same(13))
                            .inner_margin(Margin::symmetric(8, 2))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    let (sr, _) =
                                        ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                                    draw_icon(
                                        ui.painter(),
                                        IconKind::Search,
                                        sr.center(),
                                        12.5,
                                        p.text_muted,
                                    );
                                    ui.add(
                                        TextEdit::singleline(&mut self.filter)
                                            .frame(Frame::NONE)
                                            .hint_text(hint)
                                            .desired_width(142.0),
                                    );
                                    if !self.filter.is_empty()
                                        && icon_button(
                                            ui,
                                            "search_clear",
                                            p,
                                            IconKind::WinClose,
                                            Vec2::splat(18.0),
                                            true,
                                            "清除搜索",
                                        )
                                        .clicked()
                                    {
                                        self.filter.clear();
                                    }
                                });
                            });
                    });
                });
                ui.painter().line_segment(
                    [
                        Pos2::new(r.left(), r.bottom()),
                        Pos2::new(r.right(), r.bottom()),
                    ],
                    Stroke::new(1.0, p.border),
                );
            });
    }

    fn render_status_bar(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        let mode_lbl = self.effective_mode().label();
        Panel::bottom("status")
            .exact_size(34.0)
            .frame(
                Frame::new()
                    .fill(p.bg_chrome)
                    .inner_margin(Margin::symmetric(10, 3)),
            )
            .show(ui, |ui| {
                let r = ui.max_rect();
                ui.painter().line_segment(
                    [Pos2::new(r.left(), r.top()), Pos2::new(r.right(), r.top())],
                    Stroke::new(1.0, p.border),
                );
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
                                .desired_width(280.0)
                                .animate(true)
                                .text(msg),
                        );
                        if secondary_button(
                            ui,
                            "job_cancel",
                            p,
                            "取消",
                            Vec2::new(50.0, 20.0),
                            true,
                        )
                        .clicked()
                        {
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
                            if ghost_button(ui, "st_mode", p, None, mode_lbl, true)
                                .on_hover_text("点击打开设置")
                                .clicked()
                            {
                                self.open_settings();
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
                                        "已选 {} 项（{}）",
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
                        ui.add_space((ui.available_height() * 0.20).max(28.0));
                        let (emblem_rect, _) =
                            ui.allocate_exact_size(Vec2::splat(60.0), Sense::hover());
                        ui.painter().image(
                            self.logo_tex.id(),
                            emblem_rect,
                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                            Color32::WHITE,
                        );
                        ui.add_space(10.0);
                        ui.label(
                            RichText::new("OxideZip")
                                .size(24.0)
                                .strong()
                                .color(p.text_primary),
                        );
                        ui.add_space(10.0);
                        ui.label(
                            RichText::new("把压缩包或文件夹拖到这里，或点击下方按钮开始")
                                .size(14.0)
                                .color(p.text_muted),
                        );
                        ui.add_space(24.0);
                        ui.allocate_ui(Vec2::new(320.0, 40.0), |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 12.0;
                                if primary_button(
                                    ui,
                                    "wl_open",
                                    p,
                                    Some(IconKind::Open),
                                    "打开压缩包",
                                    Vec2::new(146.0, 38.0),
                                    true,
                                )
                                .clicked()
                                {
                                    self.pick_open_archive(ctx);
                                }
                                if secondary_button(
                                    ui,
                                    "wl_comp",
                                    p,
                                    "压缩文件 / 文件夹",
                                    Vec2::new(158.0, 38.0),
                                    true,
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
                            for (i, path) in list.into_iter().enumerate() {
                                let label = path.display().to_string();
                                if ghost_button(ui, ("rec_c", i), p, Some(IconKind::File), &label, true)
                                    .clicked()
                                {
                                    self.open_archive(ctx, path, None);
                                }
                            }
                        }
                    } else {
                        ui.add_space((ui.available_height() * 0.24).max(32.0));
                        let (emblem_rect, _) =
                            ui.allocate_exact_size(Vec2::splat(44.0), Sense::hover());
                        ui.painter().image(
                            self.logo_tex.id(),
                            emblem_rect,
                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                            Color32::WHITE,
                        );
                        ui.add_space(10.0);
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
                        ui.add_space(16.0);
                        ui.allocate_ui(Vec2::new(320.0, 36.0), |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 10.0;
                                if secondary_button(
                                    ui,
                                    "wl_d_open",
                                    p,
                                    "打开压缩包",
                                    Vec2::new(98.0, 32.0),
                                    true,
                                )
                                .clicked()
                                {
                                    self.pick_open_archive(ctx);
                                }
                                if secondary_button(
                                    ui,
                                    "wl_d_comp",
                                    p,
                                    "新建压缩",
                                    Vec2::new(94.0, 32.0),
                                    true,
                                )
                                .clicked()
                                {
                                    self.comp_open = true;
                                }
                                if secondary_button(
                                    ui,
                                    "wl_d_bench",
                                    p,
                                    "性能测速",
                                    Vec2::new(94.0, 32.0),
                                    true,
                                )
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
                            for (i, path) in list.into_iter().enumerate() {
                                let label = path.display().to_string();
                                if ghost_button(ui, ("rec_d", i), p, Some(IconKind::File), &label, true)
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
                // Header row with hoverable sort pills
                Frame::new()
                    .fill(p.bg_chrome)
                    .inner_margin(Margin::symmetric(10, 4))
                    .show(ui, |ui| {
                        let hr = ui.max_rect();
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            let mut hdr_chk = all_checked;
                            let chk_resp = ui.add_sized(
                                [COL_CHK, 16.0],
                                egui::Checkbox::without_text(&mut hdr_chk),
                            );
                            if chk_resp.hovered() {
                                ctx.set_cursor_icon(CursorIcon::PointingHand);
                            }
                            if chk_resp.changed() {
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
                        ui.painter().line_segment(
                            [
                                Pos2::new(hr.left(), hr.bottom()),
                                Pos2::new(hr.right(), hr.bottom()),
                            ],
                            Stroke::new(1.0, p.border),
                        );
                    });

                ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.add_space(3.0);
                        ui.spacing_mut().item_spacing.y = 2.0;

                        if !self.current_dir.is_empty() && self.filter.trim().is_empty() {
                            let row_h = if is_dev { 26.0 } else { 30.0 };
                            let avail_w = (ui.available_width() - 12.0).max(120.0);
                            let (up_rect, up_resp) =
                                ui.allocate_exact_size(Vec2::new(avail_w, row_h), Sense::click());
                            let up_rect = up_rect.translate(Vec2::new(6.0, 0.0));
                            let up_hov = up_resp.hovered();
                            if up_hov {
                                ctx.set_cursor_icon(CursorIcon::PointingHand);
                            }
                            let ht = ctx.animate_bool_responsive(
                                ui.make_persistent_id("row_parent_up"),
                                up_hov,
                            );
                            if ht > 0.01 {
                                ui.painter().rect_filled(
                                    up_rect,
                                    CornerRadius::same(6),
                                    lerp_color(Color32::TRANSPARENT, p.bg_hover, ht),
                                );
                            }
                            draw_icon(
                                ui.painter(),
                                IconKind::ArrowUp,
                                Pos2::new(up_rect.left() + COL_CHK + 14.0, up_rect.center().y),
                                12.5,
                                p.text_muted,
                            );
                            ui.painter().text(
                                Pos2::new(up_rect.left() + COL_CHK + 28.0, up_rect.center().y),
                                Align2::LEFT_CENTER,
                                if is_dev { ".." } else { "返回上一级" },
                                FontId::proportional(12.5),
                                p.text_muted,
                            );
                            if up_resp.double_clicked() {
                                self.go_up();
                            }
                        }

                        for (idx, row) in rows.iter().enumerate() {
                            let is_sel = self.selected.contains(&row.full_path);
                            let row_id = ui.make_persistent_id(("file_row", &row.full_path));
                            let row_h = if is_dev { 27.0 } else { 31.0 };

                            let (outer_rect, _) = ui.allocate_exact_size(
                                Vec2::new(ui.available_width(), row_h),
                                Sense::hover(),
                            );
                            let card_rect = outer_rect.shrink2(Vec2::new(6.0, 0.0));
                            let resp = ui.interact(card_rect, row_id, Sense::click());
                            let hovered = resp.hovered();
                            if hovered {
                                ctx.set_cursor_icon(CursorIcon::PointingHand);
                            }

                            let hover_t = ctx.animate_bool_responsive(row_id.with("hov"), hovered);
                            let base_bg = if is_sel {
                                p.bg_selected
                            } else if idx % 2 == 1 {
                                p.bg_stripe
                            } else {
                                p.bg_surface
                            };
                            let fill = if is_sel {
                                lerp_color(p.bg_selected, p.bg_hover, hover_t * 0.45)
                            } else {
                                lerp_color(base_bg, p.bg_hover, hover_t)
                            };
                            ui.painter()
                                .rect_filled(card_rect, CornerRadius::same(6), fill);
                            if is_sel {
                                let bar = Rect::from_min_max(
                                    Pos2::new(card_rect.left() + 1.5, card_rect.top() + 5.0),
                                    Pos2::new(card_rect.left() + 4.5, card_rect.bottom() - 5.0),
                                );
                                ui.painter()
                                    .rect_filled(bar, CornerRadius::same(2), p.accent);
                            }

                            // Checkbox drawn cleanly on the left
                            let mut chk = is_sel;
                            let chk_rect = Rect::from_center_size(
                                Pos2::new(card_rect.left() + 16.0, card_rect.center().y),
                                Vec2::splat(16.0),
                            );
                            let chk_resp = ui.put(chk_rect, egui::Checkbox::without_text(&mut chk));
                            if chk_resp.hovered() {
                                ctx.set_cursor_icon(CursorIcon::PointingHand);
                            }
                            if chk_resp.changed() {
                                if chk {
                                    self.selected.insert(row.full_path.clone());
                                } else {
                                    self.selected.remove(&row.full_path);
                                }
                            }

                            // Vector folder / file icon
                            let (ikind, icol) = if row.is_dir {
                                (IconKind::Folder, p.warning)
                            } else {
                                (IconKind::File, p.text_muted)
                            };
                            let icon_c = Pos2::new(card_rect.left() + 40.0, card_rect.center().y);
                            draw_icon(ui.painter(), ikind, icon_c, 14.5, icol);

                            // Name label
                            let name_disp = if row.encrypted {
                                format!("{} (已加密)", row.display_name)
                            } else {
                                row.display_name.clone()
                            };
                            ui.painter().text(
                                Pos2::new(card_rect.left() + 56.0, card_rect.center().y),
                                Align2::LEFT_CENTER,
                                name_disp,
                                FontId::proportional(12.5),
                                p.text_primary,
                            );

                            // Right-aligned fixed columns (pixel-aligned with header!)
                            let mut rx = card_rect.right() - 4.0;
                            let paint_col =
                                |painter: &egui::Painter,
                                 right_x: &mut f32,
                                 w: f32,
                                 text: &str,
                                 col: Color32| {
                                    let rect = Rect::from_min_max(
                                        Pos2::new(*right_x - w, card_rect.top()),
                                        Pos2::new(*right_x, card_rect.bottom()),
                                    );
                                    painter.text(
                                        rect.center(),
                                        Align2::CENTER_CENTER,
                                        text,
                                        FontId::proportional(11.5),
                                        col,
                                    );
                                    *right_x -= w + 6.0;
                                };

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
                                paint_col(
                                    ui.painter(),
                                    &mut rx,
                                    COL_METHOD,
                                    method_s,
                                    p.text_muted,
                                );
                            }
                            paint_col(ui.painter(), &mut rx, COL_MODIFIED, &mtime_s, p.text_muted);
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
                                paint_col(ui.painter(), &mut rx, COL_RATIO, &ratio_s, p.success);
                                paint_col(
                                    ui.painter(),
                                    &mut rx,
                                    COL_PACKED,
                                    &packed_s,
                                    p.text_muted,
                                );
                            }
                            paint_col(ui.painter(), &mut rx, COL_SIZE, &size_s, p.text_primary);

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
        let text = format!("{label}{arrow}");
        let sz = Vec2::new(width.unwrap_or(68.0), 22.0);
        let (rect, resp) = ui.allocate_exact_size(sz, Sense::click());
        let hovered = resp.hovered();
        if hovered {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        let ht = ui
            .ctx()
            .animate_bool_responsive(ui.make_persistent_id(("sort_hdr", label)), hovered);
        if ht > 0.01 {
            ui.painter().rect_filled(
                rect,
                CornerRadius::same(6),
                lerp_color(Color32::TRANSPARENT, self.palette.bg_hover, ht),
            );
        }
        let col_fg = if self.sort_col == col {
            self.palette.text_primary
        } else {
            lerp_color(self.palette.text_muted, self.palette.text_primary, ht)
        };
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            text,
            FontId::proportional(11.5),
            col_fg,
        );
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

        // 1. Compress Dialog
        let mut comp_open = self.comp_open;
        let mut comp_close = false;
        let comp_title = if is_dev {
            "新建压缩包"
        } else {
            "压缩文件"
        };
        show_modal(
            ctx,
            "dlg_compress",
            comp_title,
            p,
            if is_dev { 510.0 } else { 470.0 },
            false,
            &mut comp_open,
            |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if secondary_button(ui, "c_add_f", p, "添加文件", Vec2::new(80.0, 26.0), true)
                        .clicked()
                    {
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
                    if secondary_button(ui, "c_add_d", p, "添加文件夹", Vec2::new(88.0, 26.0), true)
                        .clicked()
                    {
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
                    if ghost_button(
                        ui,
                        "c_clr",
                        p,
                        Some(IconKind::Trash),
                        "清空",
                        !self.comp_inputs.is_empty(),
                    )
                    .clicked()
                    {
                        self.comp_inputs.clear();
                    }
                });
                ui.add_space(6.0);
                Frame::new()
                    .fill(p.bg_surface)
                    .stroke(Stroke::new(1.0, p.border))
                    .corner_radius(CornerRadius::same(7))
                    .inner_margin(Margin::same(6))
                    .show(ui, |ui| {
                        ScrollArea::vertical().max_height(78.0).show(ui, |ui| {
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
                                    if icon_button(
                                        ui,
                                        ("c_rm", i),
                                        p,
                                        IconKind::WinClose,
                                        Vec2::splat(20.0),
                                        true,
                                        "移除",
                                    )
                                    .clicked()
                                    {
                                        rm = Some(i);
                                    }
                                    ui.label(RichText::new(item.display().to_string()).size(12.0));
                                });
                            }
                            if let Some(i) = rm {
                                self.comp_inputs.remove(i);
                            }
                        });
                    });

                ui.add_space(8.0);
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
                                if secondary_button(
                                    ui,
                                    "cs_browse",
                                    p,
                                    "更改...",
                                    Vec2::new(66.0, 24.0),
                                    true,
                                )
                                .clicked()
                                {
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
                                if secondary_button(
                                    ui,
                                    "cd_browse",
                                    p,
                                    "浏览...",
                                    Vec2::new(64.0, 24.0),
                                    true,
                                )
                                .clicked()
                                {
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
                                        for &fmt in ArchiveFormat::ALL
                                            .iter()
                                            .filter(|f| f.supports_compress())
                                        {
                                            ui.selectable_value(
                                                &mut self.comp_format,
                                                fmt,
                                                fmt.short_label(),
                                            );
                                        }
                                    });
                                if self.comp_format != prev {
                                    Self::sync_output_ext(&mut self.comp_output, self.comp_format);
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
                                    if ui.selectable_label(self.comp_level == lv, name).clicked() {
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
                                            ui.selectable_value(&mut self.comp_split_mb, mb, lbl);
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

                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let ready = !self.comp_inputs.is_empty() && !self.comp_output.trim().is_empty();
                    if primary_button(
                        ui,
                        "c_submit",
                        p,
                        Some(IconKind::Compress),
                        "开始压缩",
                        Vec2::new(100.0, 30.0),
                        ready,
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
                                auto_store_incompressible: self.config.auto_store_incompressible,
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
                    if secondary_button(ui, "c_cancel", p, "取消", Vec2::new(72.0, 30.0), true)
                        .clicked()
                    {
                        comp_close = true;
                    }
                });
            },
        );
        self.comp_open = comp_open && !comp_close;

        // 2. Extract Dialog
        let mut ext_open = self.ext_open;
        let mut ext_close = false;
        let ext_title = if is_dev { "解压" } else { "解压文件" };
        show_modal(
            ctx,
            "dlg_extract",
            ext_title,
            p,
            if is_dev { 480.0 } else { 450.0 },
            false,
            &mut ext_open,
            |ui| {
                egui::Grid::new("ext_grid")
                    .num_columns(2)
                    .spacing([12.0, 8.0])
                    .show(ui, |ui| {
                        ui.label("解压到:");
                        ui.horizontal(|ui| {
                            ui.add(TextEdit::singleline(&mut self.ext_dest).desired_width(265.0));
                            if secondary_button(
                                ui,
                                "e_browse",
                                p,
                                if is_dev { "浏览..." } else { "更改..." },
                                Vec2::new(66.0, 24.0),
                                true,
                            )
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
                            if ghost_button(ui, "e_same", p, None, "压缩包所在位置", true).clicked()
                            {
                                if let Some(ref arc) = self.display_archive {
                                    self.ext_dest = default_extract_dir(arc).display().to_string();
                                }
                            }
                            if ghost_button(ui, "e_sub", p, None, "新建同名文件夹", true).clicked()
                            {
                                if let Some(ref arc) = self.display_archive {
                                    let stem = ArchiveFormat::strip_archive_extension(arc);
                                    self.ext_dest =
                                        default_extract_dir(arc).join(stem).display().to_string();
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
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if primary_button(
                        ui,
                        "e_submit",
                        p,
                        Some(IconKind::Extract),
                        "开始解压",
                        Vec2::new(100.0, 30.0),
                        true,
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
                    if secondary_button(ui, "e_cancel", p, "取消", Vec2::new(72.0, 30.0), true)
                        .clicked()
                    {
                        ext_close = true;
                    }
                });
            },
        );
        self.ext_open = ext_open && !ext_close;

        // 3. Settings Dialog
        let mut settings_open = self.settings_open;
        let mut settings_close = false;
        show_modal(
            ctx,
            "dlg_settings",
            "设置",
            p,
            520.0,
            false,
            &mut settings_open,
            |ui| {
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
                    self.set_mode(ctx, AppMode::Customer);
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
                    self.set_mode(ctx, AppMode::Developer);
                }
                ui.horizontal(|ui| {
                    ui.add_space(22.0);
                    ui.label(
                        RichText::new(
                            "解锁全部高级功能：13 种格式、分卷切片、排除规则、包内增删、格式转换、三合一哈希校验、Hex 查看与性能测速。",
                        )
                        .size(11.5)
                        .color(p.text_muted),
                    );
                });

                ui.add_space(8.0);
                ui.separator();
                ui.add_space(6.0);

                ui.label(RichText::new("外观主题").strong().size(13.0));
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let mut dark = self.effective_dark();
                    let prev_dark = dark;
                    ui.radio_value(&mut dark, false, "浅色（默认）");
                    ui.radio_value(&mut dark, true, "深色（暖黑）");
                    if dark != prev_dark {
                        self.set_dark_theme(ctx, dark);
                    }
                });

                ui.add_space(4.0);
                ui.separator();
                ui.add_space(4.0);

                ui.label(RichText::new("系统默认解压途径").strong().size(13.0));
                ui.add_space(2.0);
                let is_supported = self.assoc_summary.supported;
                let is_registered = self.assoc_summary.registered;
                let def_cnt = self.assoc_summary.default_count;
                let tot_cnt = self.assoc_summary.total_count;
                let is_full = is_supported && def_cnt == tot_cnt && tot_cnt > 0;
                let (st_text, st_color) = if !is_supported {
                    ("当前系统暂不支持一键关联".to_string(), p.text_muted)
                } else if is_full {
                    (
                        format!("已完全设为本机默认解压程序（{def_cnt} / {tot_cnt} 项格式已生效）"),
                        p.success,
                    )
                } else if is_registered {
                    (
                        format!(
                            "已注册 {tot_cnt} 项关联 · 已默认接管 {def_cnt} / {tot_cnt} 项（点灰色格式标签选「始终」秒设）"
                        ),
                        p.warning,
                    )
                } else {
                    (
                        format!("尚未设为本机默认解压程序（当前已接管 {def_cnt} / {tot_cnt} 项）"),
                        p.text_muted,
                    )
                };
                ui.add(egui::Label::new(RichText::new(st_text).size(11.3).color(st_color)).wrap());
                ui.add_space(4.0);

                if is_supported {
                    let items_snapshot = self.assoc_summary.items.clone();
                    let mut clicked_ext: Option<&'static str> = None;
                    for row_slice in items_snapshot.chunks(8) {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            for item in row_slice {
                                let (rect, resp) = ui.allocate_exact_size(
                                    Vec2::new(56.0, 21.0),
                                    Sense::click(),
                                );
                                let hov = resp.hovered();
                                if hov {
                                    ctx.set_cursor_icon(CursorIcon::PointingHand);
                                }
                                let t = ctx.animate_bool_responsive(
                                    ui.make_persistent_id(("ext_pill", item.ext)),
                                    hov,
                                );
                                let (bg, border, fg) = if item.is_oxidezip {
                                    (
                                        lerp_color(
                                            p.success.gamma_multiply(0.14),
                                            p.success.gamma_multiply(0.24),
                                            t,
                                        ),
                                        p.success.gamma_multiply(0.55),
                                        p.success,
                                    )
                                } else {
                                    (
                                        lerp_color(p.bg_capsule, p.bg_hover, t),
                                        lerp_color(p.border, p.accent, t * 0.8),
                                        lerp_color(p.text_primary, p.accent, t * 0.4),
                                    )
                                };
                                ui.painter().rect_filled(rect, CornerRadius::same(6), bg);
                                ui.painter().rect_stroke(
                                    rect,
                                    CornerRadius::same(6),
                                    Stroke::new(1.0, border),
                                    StrokeKind::Inside,
                                );
                                ui.painter().text(
                                    rect.center(),
                                    Align2::CENTER_CENTER,
                                    item.ext,
                                    FontId::proportional(11.0),
                                    fg,
                                );
                                let tip = if item.is_oxidezip {
                                    format!("{}：已由 OxideZip 默认打开（点击可重新选择）", item.ext)
                                } else {
                                    format!(
                                        "{}：当前由 {} 打开 · 点击呼出系统原生弹窗点「始终」即可接管",
                                        item.ext, item.current_owner
                                    )
                                };
                                if resp.on_hover_text(tip).clicked() {
                                    clicked_ext = Some(item.ext);
                                }
                            }
                        });
                        ui.add_space(3.0);
                    }
                    if let Some(ext) = clicked_ext {
                        if !self.assoc_summary.registered {
                            if let Ok(sum) = win_assoc::register_as_default() {
                                self.assoc_summary = sum;
                            }
                        }
                        let (tx, rx) = std::sync::mpsc::channel();
                        self.assoc_refresh_rx = Some(rx);
                        let ctx_bg = ctx.clone();
                        std::thread::spawn(move || {
                            let _ = win_assoc::open_with_dialog_for_ext(ext);
                            let _ = tx.send(());
                            ctx_bg.request_repaint();
                        });
                        self.assoc_feedback = Some((
                            format!("已打开 {ext} 原生选择弹窗，选中 OxideZip 后点「始终」即可自动变绿。"),
                            false,
                        ));
                    }

                    ui.add_space(2.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let reg_clicked = if is_full {
                            secondary_button(
                                ui,
                                "set_re_assoc",
                                p,
                                "重新注册关联",
                                Vec2::new(108.0, 26.0),
                                true,
                            )
                            .clicked()
                        } else {
                            primary_button(
                                ui,
                                "set_def_assoc",
                                p,
                                Some(IconKind::Bolt),
                                "一键注册并设为默认",
                                Vec2::new(164.0, 26.0),
                                true,
                            )
                            .clicked()
                        };
                        if reg_clicked {
                            match win_assoc::register_as_default() {
                                Ok(sum) => {
                                    let full = sum.default_count == sum.total_count;
                                    let dc = sum.default_count;
                                    let tc = sum.total_count;
                                    self.assoc_summary = sum;
                                    if full {
                                        self.assoc_feedback = Some((
                                            format!("已完全设为本机默认解压程序（{dc}/{tc} 项生效）！"),
                                            false,
                                        ));
                                        self.set_status("已设为本机默认解压程序", false);
                                    } else {
                                        let open_err = win_assoc::open_windows_default_apps().err();
                                        let msg = match open_err {
                                            None => format!(
                                                "已注册 {tc} 项独立关联并接管 {dc}/{tc} 项！请在系统设置勾选，或直接点上方灰色标签选「始终」。"
                                            ),
                                            Some(e) => format!(
                                                "已接管 {dc}/{tc} 项；打开系统设置失败: {e}（可直接点上方灰色格式标签）"
                                            ),
                                        };
                                        self.assoc_feedback = Some((msg, false));
                                        self.set_status(
                                            format!("已注册关联（{dc}/{tc} 项已生效）"),
                                            false,
                                        );
                                    }
                                }
                                Err(e) => {
                                    self.assoc_feedback =
                                        Some((format!("设置失败: {e}"), true));
                                    self.set_status(format!("设置默认程序失败: {e}"), true);
                                }
                            }
                        }

                        if secondary_button(
                            ui,
                            "set_win_def",
                            p,
                            "系统默认应用",
                            Vec2::new(98.0, 26.0),
                            true,
                        )
                        .on_hover_text("直达 Windows 11「默认应用 → OxideZip」专属页")
                        .clicked()
                        {
                            if let Err(e) = win_assoc::open_windows_default_apps() {
                                self.assoc_feedback = Some((e.clone(), true));
                                self.set_status(e, true);
                            }
                        }

                        if ghost_button(ui, "set_ref_assoc", p, None, "刷新", true)
                            .on_hover_text(format!(
                                "使用系统 AssocQueryStringW 实时重新检测 {} 项格式",
                                self.assoc_summary.total_count
                            ))
                            .clicked()
                        {
                            self.assoc_summary = win_assoc::query_summary();
                        }

                        if is_registered
                            && danger_button(ui, "set_un_assoc", p, None, "取消关联", true, false)
                                .on_hover_text("移除 OxideZip 写入的所有独立 ProgID 与右键菜单")
                                .clicked()
                        {
                            match win_assoc::unregister_default() {
                                Ok(()) => {
                                    self.assoc_summary = win_assoc::query_summary();
                                    self.assoc_feedback = Some((
                                        "已安全取消所有 OxideZip 关联与右键菜单".to_string(),
                                        false,
                                    ));
                                    self.set_status("已取消默认解压程序关联", false);
                                }
                                Err(e) => {
                                    self.assoc_feedback =
                                        Some((format!("取消失败: {e}"), true));
                                    self.set_status(format!("取消默认关联失败: {e}"), true);
                                }
                            }
                        }
                    });
                    if let Some((ref msg, is_err)) = self.assoc_feedback {
                        ui.add_space(2.0);
                        let col = if is_err { p.danger } else { p.success };
                        ui.add(egui::Label::new(RichText::new(msg).size(11.0).color(col)).wrap());
                    }
                }

                ui.add_space(8.0);
                ui.separator();
                ui.add_space(6.0);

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
                }

                if self.is_dev() {
                    ui.add_space(6.0);
                    ui.separator();
                    ui.label(
                        RichText::new(format!("配置文件: {}", AppConfig::config_path().display()))
                            .size(10.5)
                            .color(p.text_muted),
                    );
                }

                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if primary_button(ui, "set_done", p, None, "完成", Vec2::new(80.0, 28.0), true)
                        .clicked()
                    {
                        settings_close = true;
                    }
                });
            },
        );
        self.settings_open = settings_open && !settings_close;

        // 4. Benchmark Dialog (Developer Mode)
        let mut bench_open = self.bench_open;
        show_modal(
            ctx,
            "dlg_bench",
            "性能测速（内置语料）",
            p,
            560.0,
            true,
            &mut bench_open,
            |ui| {
                ui.horizontal(|ui| {
                    if primary_button(
                        ui,
                        "b_run",
                        p,
                        Some(IconKind::Gauge),
                        "开始测速（内置 ~2 MiB 混合语料）",
                        Vec2::new(220.0, 30.0),
                        self.job.is_none(),
                    )
                    .clicked()
                    {
                        self.set_status("正在运行内置性能测速...", false);
                        self.job = Some(start_benchmark(ctx.clone()));
                    }
                });
                ui.add_space(10.0);
                if let Some(ref results) = self.bench_results {
                    egui::Grid::new("bench_grid")
                        .striped(true)
                        .num_columns(5)
                        .spacing([20.0, 7.0])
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
                                ui.label(
                                    RichText::new(format!("{:.1}%", r.ratio_pct)).color(p.success),
                                );
                                ui.label(format!("{:.1}", r.compress_mb_s));
                                ui.label(format!("{:.1}", r.decompress_mb_s));
                                ui.end_row();
                            }
                        });
                } else {
                    ui.label(
                        RichText::new("点击上方按钮，一键实测本机 8 种压缩格式的吞吐与压缩率。")
                            .size(12.0)
                            .color(p.text_muted),
                    );
                }
            },
        );
        self.bench_open = bench_open;

        // 5. Convert Dialog
        let mut cvt_open = self.cvt_open;
        let mut cvt_close = false;
        show_modal(
            ctx,
            "dlg_convert",
            "转换压缩包格式",
            p,
            460.0,
            false,
            &mut cvt_open,
            |ui| {
                egui::Grid::new("cvt_grid")
                    .num_columns(2)
                    .spacing([12.0, 8.0])
                    .show(ui, |ui| {
                        ui.label("目标格式:");
                        let prev = self.cvt_format;
                        ComboBox::from_id_salt("cvt_fmt")
                            .selected_text(self.cvt_format.short_label())
                            .width(120.0)
                            .show_ui(ui, |ui| {
                                for &fmt in ArchiveFormat::ALL.iter().filter(|f| {
                                    f.supports_multiple_files() && f.supports_compress()
                                }) {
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
                            ui.add(TextEdit::singleline(&mut self.cvt_output).desired_width(270.0));
                            if secondary_button(
                                ui,
                                "cvt_browse",
                                p,
                                "浏览...",
                                Vec2::new(64.0, 24.0),
                                true,
                            )
                            .clicked()
                            {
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
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if primary_button(
                        ui,
                        "cvt_go",
                        p,
                        Some(IconKind::Convert),
                        "开始转换",
                        Vec2::new(100.0, 30.0),
                        true,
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
                    if secondary_button(ui, "cvt_cancel", p, "取消", Vec2::new(72.0, 30.0), true)
                        .clicked()
                    {
                        cvt_close = true;
                    }
                });
            },
        );
        self.cvt_open = cvt_open && !cvt_close;

        // 6. Info & Hash Dialog
        let mut info_open = self.info_open;
        show_modal(
            ctx,
            "dlg_info",
            "压缩包信息与哈希校验",
            p,
            550.0,
            true,
            &mut info_open,
            |ui| {
                if let (Some(ref path), Some(ref info)) =
                    (&self.display_archive, &self.current_info)
                {
                    egui::Grid::new("info_grid")
                        .num_columns(2)
                        .spacing([14.0, 5.0])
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
                    ui.add_space(6.0);
                    ui.separator();
                    ui.add_space(6.0);
                    if primary_button(
                        ui,
                        "h_calc",
                        p,
                        Some(IconKind::Hash),
                        "计算哈希 (CRC32 / SHA-256 / BLAKE3)",
                        Vec2::new(260.0, 28.0),
                        self.job.is_none(),
                    )
                    .clicked()
                    {
                        self.job = Some(start_hash(ctx.clone(), path.clone()));
                    }
                    let mut copied_lbl: Option<&str> = None;
                    if let Some(ref h) = self.hashes {
                        ui.add_space(8.0);
                        for (lbl, val) in [
                            ("CRC32", &h.crc32),
                            ("SHA256", &h.sha256),
                            ("BLAKE3", &h.blake3),
                        ] {
                            ui.horizontal(|ui| {
                                ui.add_sized(
                                    [56.0, 18.0],
                                    egui::Label::new(RichText::new(lbl).strong().size(11.5)),
                                );
                                ui.label(RichText::new(val).monospace().size(11.0));
                                if ghost_button(ui, ("h_cp", lbl), p, None, "复制", true).clicked()
                                {
                                    ctx.copy_text(val.clone());
                                    copied_lbl = Some(lbl);
                                }
                            });
                        }
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label("比对值:");
                            ui.add(
                                TextEdit::singleline(&mut self.hash_compare)
                                    .hint_text("粘贴官方哈希自动比对")
                                    .desired_width(300.0),
                            );
                            let cmp = self.hash_compare.trim().to_ascii_lowercase();
                            if !cmp.is_empty() {
                                let matched = cmp == h.crc32 || cmp == h.sha256 || cmp == h.blake3;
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
            },
        );
        self.info_open = info_open;

        // 7. Quick View Dialog (F3 / Preview)
        let mut view_open = self.view_open;
        let view_title = format!("查看 — {}", self.view_path);
        show_modal(
            ctx,
            "dlg_view",
            &view_title,
            p,
            620.0,
            true,
            &mut view_open,
            |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(if self.view_is_hex { "HEX" } else { "UTF-8" })
                            .size(11.5)
                            .color(p.text_muted),
                    );
                    if self.view_truncated {
                        ui.label(
                            RichText::new("（仅显示前 256 KiB）")
                                .size(11.5)
                                .color(p.warning),
                        );
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ghost_button(ui, "v_copy", p, None, "复制", true).clicked() {
                            ctx.copy_text(self.view_text.clone());
                            self.set_status("已复制内容", false);
                        }
                        if ghost_button(ui, "v_ext", p, Some(IconKind::Extract), "提取此文件", true)
                            .clicked()
                        {
                            self.selected.clear();
                            self.selected.insert(self.view_path.clone());
                            self.open_extract_dialog(true);
                        }
                    });
                });
                ui.add_space(6.0);
                Frame::new()
                    .fill(p.bg_surface)
                    .stroke(Stroke::new(1.0, p.border))
                    .corner_radius(CornerRadius::same(7))
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        ScrollArea::both()
                            .max_height(360.0)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.label(RichText::new(&self.view_text).monospace().size(12.0));
                            });
                    });
            },
        );
        self.view_open = view_open;

        // 8. Delete Confirm
        let mut del_open = self.del_open;
        let mut del_close = false;
        show_modal(
            ctx,
            "dlg_del",
            "确认删除",
            p,
            340.0,
            false,
            &mut del_open,
            |ui| {
                ui.label(format!(
                    "确定从压缩包中删除选中的 {} 项？",
                    self.selected.len()
                ));
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if danger_button(
                        ui,
                        "del_confirm",
                        p,
                        Some(IconKind::Trash),
                        "删除",
                        true,
                        true,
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
                    if secondary_button(ui, "del_cancel", p, "取消", Vec2::new(72.0, 28.0), true)
                        .clicked()
                    {
                        del_close = true;
                    }
                });
            },
        );
        self.del_open = del_open && !del_close;

        // 9. Password Prompt
        let mut pw_open = self.pw_open;
        let mut pw_close = false;
        show_modal(
            ctx,
            "dlg_pw",
            "输入密码",
            p,
            330.0,
            false,
            &mut pw_open,
            |ui| {
                if self.pw_wrong {
                    ui.label(RichText::new("密码错误，请重试").color(p.danger));
                }
                ui.add(
                    TextEdit::singleline(&mut self.pw_input)
                        .password(true)
                        .hint_text("请输入密码")
                        .desired_width(280.0),
                );
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if primary_button(ui, "pw_ok", p, None, "确定", Vec2::new(80.0, 28.0), true)
                        .clicked()
                    {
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
                    if secondary_button(ui, "pw_cancel", p, "取消", Vec2::new(72.0, 28.0), true)
                        .clicked()
                    {
                        self.pw_pending = None;
                        pw_close = true;
                    }
                });
            },
        );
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
            .fixed_pos(Pos2::ZERO)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                let rect = ctx.content_rect();
                ui.painter().rect_filled(rect, 0.0, p.drop_overlay);
                ui.painter().rect_stroke(
                    rect.shrink(16.0),
                    CornerRadius::same(10),
                    Stroke::new(2.0, p.accent),
                    StrokeKind::Inside,
                );
                ui.painter().text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    msg,
                    FontId::proportional(16.0),
                    p.text_primary,
                );
            });
    }

    fn render_outer_border(&self, ctx: &egui::Context) {
        let is_max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        if is_max {
            return;
        }
        let p = self.palette;
        ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::unique("outer_frame_stroke"),
        ))
        .rect_stroke(
            ctx.content_rect(),
            CornerRadius::ZERO,
            Stroke::new(1.0, p.border_hover),
            StrokeKind::Inside,
        );
    }
}

impl eframe::App for OxideZipApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if let Some(ref rx) = self.assoc_refresh_rx {
            if rx.try_recv().is_ok() {
                self.assoc_summary = win_assoc::query_summary();
                self.assoc_refresh_rx = None;
            }
        }
        let focused = ctx.input(|i| i.viewport().focused).unwrap_or(true);
        if focused && !self.prev_window_focused && self.settings_open {
            self.assoc_summary = win_assoc::query_summary();
        }
        self.prev_window_focused = focused;
        self.poll_job(&ctx);
        self.handle_drop(&ctx);
        self.handle_shortcuts(&ctx);
        handle_window_resize(&ctx);
        self.render_title_bar(ui, &ctx);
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
        self.render_outer_border(&ctx);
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

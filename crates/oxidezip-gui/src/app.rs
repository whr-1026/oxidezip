//! Main OxideZip desktop client application (`eframe` / `egui 0.38`).

use crate::i18n::Lang;
use crate::theme::Palette;
use crate::tree::{build_rows, collect_folders, file_badge, SortColumn};
use crate::worker::{
    start_bench, start_compress, start_extract, start_extract_single, start_open, start_preview,
    start_test, JobHandle, PendingPasswordAction, WorkerEvent,
};
use chrono::{DateTime, Local};
use egui::{
    Align, Align2, Button, CentralPanel, Color32, ComboBox, CornerRadius, Frame, Layout, Margin,
    Panel, ProgressBar, RichText, ScrollArea, Sense, Stroke, TextEdit, Vec2, Window,
};
use egui_extras::{Column, TableBuilder};
use oxidezip_core::{
    format_bytes, ArchiveEntry, ArchiveFormat, ArchiveInfo, BenchResult, CompressOptions,
    ExtractOptions, OverwritePolicy, ZipMethod, DEFAULT_MAX_EXTRACT_SIZE,
};
use std::path::PathBuf;

pub struct OxideZipApp {
    lang: Lang,
    palette: Palette,
    recent_archives: Vec<PathBuf>,

    // Currently loaded archive state
    current_archive: Option<PathBuf>,
    current_info: Option<ArchiveInfo>,
    current_password: Option<String>,
    entries: Vec<ArchiveEntry>,
    folders: Vec<String>,
    current_dir: String,
    search: String,
    sort_col: SortColumn,
    sort_asc: bool,
    selected_entry: Option<String>,

    // Preview pane state
    show_preview: bool,
    preview_path: Option<String>,
    preview_text: String,
    preview_is_binary: bool,
    preview_truncated: bool,

    // Active background job
    job: Option<JobHandle>,
    status_text: String,
    status_is_error: bool,

    // Modals
    compress_open: bool,
    comp_inputs: Vec<PathBuf>,
    comp_output: String,
    comp_format: ArchiveFormat,
    comp_zip_method: ZipMethod,
    comp_level: u8,
    comp_threads: usize,
    comp_password: String,
    comp_show_pw: bool,
    comp_excludes: String,

    extract_open: bool,
    ext_dest: String,
    ext_smart: bool,
    ext_overwrite: OverwritePolicy,
    ext_password: String,
    ext_max_gib: u64,

    password_open: bool,
    pw_input: String,
    pw_wrong: bool,
    pw_pending: Option<PendingPasswordAction>,

    bench_open: bool,
    bench_level: u8,
    bench_results: Vec<BenchResult>,
    bench_custom_path: Option<PathBuf>,
}

impl OxideZipApp {
    pub fn new(cc: &eframe::CreationContext<'_>, initial_archive: Option<PathBuf>) -> Self {
        let palette = Palette::dark();
        palette.apply(&cc.egui_ctx);

        let mut app = Self {
            lang: Lang::Zh,
            palette,
            recent_archives: Vec::new(),
            current_archive: None,
            current_info: None,
            current_password: None,
            entries: Vec::new(),
            folders: Vec::new(),
            current_dir: String::new(),
            search: String::new(),
            sort_col: SortColumn::Name,
            sort_asc: true,
            selected_entry: None,
            show_preview: true,
            preview_path: None,
            preview_text: String::new(),
            preview_is_binary: false,
            preview_truncated: false,
            job: None,
            status_text: "就绪 · 拖入任意压缩包即可浏览，拖入文件或文件夹即可创建压缩包"
                .to_string(),
            status_is_error: false,
            compress_open: false,
            comp_inputs: Vec::new(),
            comp_output: String::new(),
            comp_format: ArchiveFormat::Zip,
            comp_zip_method: ZipMethod::Deflated,
            comp_level: 6,
            comp_threads: 0,
            comp_password: String::new(),
            comp_show_pw: false,
            comp_excludes: String::new(),
            extract_open: false,
            ext_dest: String::new(),
            ext_smart: true,
            ext_overwrite: OverwritePolicy::Overwrite,
            ext_password: String::new(),
            ext_max_gib: DEFAULT_MAX_EXTRACT_SIZE / (1024 * 1024 * 1024),
            password_open: false,
            pw_input: String::new(),
            pw_wrong: false,
            pw_pending: None,
            bench_open: false,
            bench_level: 6,
            bench_results: Vec::new(),
            bench_custom_path: None,
        };

        if let Some(path) = initial_archive {
            if path.exists() {
                app.open_archive_path(&cc.egui_ctx, path, None);
            }
        }
        app
    }

    fn set_status(&mut self, text: impl Into<String>, is_error: bool) {
        self.status_text = text.into();
        self.status_is_error = is_error;
    }

    fn push_recent(&mut self, path: &PathBuf) {
        self.recent_archives.retain(|p| p != path);
        self.recent_archives.insert(0, path.clone());
        self.recent_archives.truncate(6);
    }

    fn open_archive_path(&mut self, ctx: &egui::Context, path: PathBuf, password: Option<String>) {
        self.set_status(
            format!(
                "{} {}",
                self.lang.pick("正在打开:", "Opening:"),
                path.display()
            ),
            false,
        );
        self.job = Some(start_open(ctx.clone(), path, password));
    }

    fn open_compress_with_inputs(&mut self, inputs: Vec<PathBuf>) {
        self.comp_inputs = inputs;
        if let Some(first) = self.comp_inputs.first() {
            let parent = first.parent().unwrap_or_else(|| std::path::Path::new("."));
            let stem = first
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "archive".to_string());
            let ext = self.comp_format.default_extension();
            self.comp_output = parent.join(format!("{stem}.{ext}")).display().to_string();
        }
        self.compress_open = true;
    }

    fn refresh_comp_output_extension(&mut self) {
        if self.comp_output.trim().is_empty() {
            return;
        }
        let p = PathBuf::from(self.comp_output.trim());
        let parent = p.parent().unwrap_or_else(|| std::path::Path::new("."));
        let stem = ArchiveFormat::strip_archive_extension(&p);
        let ext = self.comp_format.default_extension();
        self.comp_output = parent.join(format!("{stem}.{ext}")).display().to_string();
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
                self.set_status(
                    self.lang
                        .pick("后台任务异常中断", "Background job disconnected"),
                    true,
                );
                return;
            }
        };
        self.job = None;

        match ev {
            WorkerEvent::Opened {
                path,
                info,
                entries,
                password,
            } => {
                self.push_recent(&path);
                self.folders = collect_folders(&entries);
                self.current_dir.clear();
                self.search.clear();
                self.selected_entry = None;
                self.preview_path = None;
                self.preview_text.clear();
                self.preview_is_binary = false;
                self.preview_truncated = false;
                self.current_archive = Some(path.clone());
                self.current_password = password;
                self.current_info = Some(info.clone());
                self.entries = entries;

                // Automatically preview the first small text-like file for instant usability.
                if self.show_preview {
                    if let Some(first_file) = self.entries.iter().find(|e| {
                        !e.is_dir && e.size > 0 && e.size <= 128 * 1024 && is_text_name(&e.path)
                    }) {
                        let ep = first_file.path.clone();
                        self.selected_entry = Some(ep.clone());
                        self.job = Some(start_preview(
                            ctx.clone(),
                            path.clone(),
                            ep,
                            self.current_password.clone(),
                        ));
                    }
                }

                self.set_status(
                    format!(
                        "{} {} · {} {} · {} ({:.1}%)",
                        self.lang.pick("已打开", "Opened"),
                        info.format.short_label(),
                        info.file_count,
                        self.lang.pick("个文件", "files"),
                        format_bytes(info.total_size),
                        info.overall_ratio_pct
                    ),
                    false,
                );
            }
            WorkerEvent::Compressed(sum) => {
                let ratio = if sum.bytes_in == 0 {
                    0.0
                } else {
                    (1.0 - (sum.bytes_out as f64 / sum.bytes_in as f64)) * 100.0
                };
                self.set_status(
                    format!(
                        "{} {} ({} → {}, {:.1}%, {} ms)",
                        self.lang.pick("压缩完成:", "Compressed:"),
                        sum.output_path,
                        format_bytes(sum.bytes_in),
                        format_bytes(sum.bytes_out),
                        ratio,
                        sum.elapsed_ms
                    ),
                    false,
                );
                let out_path = PathBuf::from(&sum.output_path);
                if out_path.exists() {
                    self.open_archive_path(ctx, out_path, self.non_empty_comp_pw());
                }
            }
            WorkerEvent::Extracted(sum) => {
                self.set_status(
                    format!(
                        "{} {} ({} · {} ms)",
                        self.lang.pick("解压完成:", "Extracted:"),
                        sum.output_path,
                        format_bytes(sum.bytes_out),
                        sum.elapsed_ms
                    ),
                    false,
                );
            }
            WorkerEvent::SingleExtracted(sum) => {
                self.set_status(
                    format!(
                        "{} {}",
                        self.lang.pick("已提取文件:", "Extracted file:"),
                        sum.output_path
                    ),
                    false,
                );
            }
            WorkerEvent::Tested(res) => {
                self.set_status(
                    format!(
                        "✓ {} [{}] · {} {} ({})",
                        self.lang.pick("完整性校验通过", "Integrity check passed"),
                        res.format,
                        res.entries_tested,
                        self.lang.pick("项", "entries"),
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
                self.preview_path = Some(entry_path);
                self.preview_truncated = truncated;
                if let Ok(text) = std::str::from_utf8(&bytes) {
                    if !text.contains('\0') {
                        self.preview_text = text.to_string();
                        self.preview_is_binary = false;
                    } else {
                        self.preview_text = format_hex_dump(&bytes[..bytes.len().min(4096)]);
                        self.preview_is_binary = true;
                    }
                } else {
                    self.preview_text = format_hex_dump(&bytes[..bytes.len().min(4096)]);
                    self.preview_is_binary = true;
                }
            }
            WorkerEvent::BenchDone(results) => {
                self.bench_results = results;
                self.set_status(
                    self.lang.pick("性能基准测试完成", "Benchmark complete"),
                    false,
                );
            }
            WorkerEvent::PasswordNeeded {
                pending_action,
                wrong_password,
            } => {
                self.pw_pending = Some(pending_action);
                self.pw_wrong = wrong_password;
                self.pw_input.clear();
                self.password_open = true;
                self.set_status(
                    if wrong_password {
                        self.lang
                            .pick("密码错误，请重新输入", "Wrong password, please retry")
                    } else {
                        self.lang.pick(
                            "此压缩包已加密，请输入密码",
                            "Archive is encrypted — password required",
                        )
                    },
                    wrong_password,
                );
            }
            WorkerEvent::Error(msg) => {
                self.set_status(msg, true);
            }
        }
    }

    fn non_empty_comp_pw(&self) -> Option<String> {
        let trimmed = self.comp_password.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    }

    fn handle_drag_and_drop(&mut self, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        if dropped.is_empty() {
            return;
        }
        if dropped.len() == 1
            && dropped[0].is_file()
            && ArchiveFormat::from_path(&dropped[0]).is_some()
        {
            self.open_archive_path(ctx, dropped[0].clone(), None);
        } else {
            self.open_compress_with_inputs(dropped);
        }
    }

    fn trigger_open_dialog(&mut self, ctx: &egui::Context) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter(
                "Archives",
                &[
                    "zip", "7z", "oxz", "tar", "gz", "tgz", "zst", "tzst", "xz", "txz", "bz2",
                    "tbz2", "cbz", "whl", "jar",
                ],
            )
            .add_filter("All Files", &["*"])
            .pick_file()
        {
            self.open_archive_path(ctx, path, None);
        }
    }

    fn trigger_quick_smart_extract(&mut self, ctx: &egui::Context) {
        let Some(archive) = self.current_archive.clone() else {
            return;
        };
        if let Some(dest) = rfd::FileDialog::new().pick_folder() {
            let opts = ExtractOptions {
                password: self.current_password.clone(),
                smart_extract: true,
                overwrite: OverwritePolicy::Overwrite,
                max_total_size: self.ext_max_gib.saturating_mul(1024 * 1024 * 1024),
                ..Default::default()
            };
            self.set_status(
                format!(
                    "{} {}",
                    self.lang.pick("正在智能解压至:", "Smart extracting to:"),
                    dest.display()
                ),
                false,
            );
            self.job = Some(start_extract(ctx.clone(), archive, dest, opts));
        }
    }

    fn render_toolbar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let p = self.palette;
        let lang = self.lang;
        let has_archive = self.current_archive.is_some();
        let busy = self.job.is_some();

        Panel::top("top_toolbar")
            .exact_size(52.0)
            .frame(
                Frame::new()
                    .fill(p.bg_toolbar)
                    .inner_margin(Margin::symmetric(14, 8))
                    .stroke(Stroke::new(1.0, p.border)),
            )
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    // Brand title & badge
                    ui.label(
                        RichText::new("OxideZip")
                            .strong()
                            .size(18.0)
                            .color(p.accent),
                    );
                    ui.add_space(6.0);
                    Frame::new()
                        .fill(p.accent_soft)
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(Margin::symmetric(6, 2))
                        .show(ui, |ui| {
                            ui.label(RichText::new("RUST").size(10.0).strong().color(p.accent));
                        });

                    ui.add_space(14.0);
                    ui.separator();
                    ui.add_space(8.0);

                    if ui
                        .add_enabled(
                            !busy,
                            Button::new(lang.pick("打开压缩包", "Open"))
                                .min_size(Vec2::new(84.0, 30.0)),
                        )
                        .clicked()
                    {
                        self.trigger_open_dialog(ctx);
                    }

                    if ui
                        .add_enabled(
                            !busy,
                            Button::new(
                                RichText::new(lang.pick("新建压缩", "Compress"))
                                    .color(Color32::WHITE)
                                    .strong(),
                            )
                            .fill(if p.is_dark {
                                Color32::from_rgb(14, 116, 144)
                            } else {
                                Color32::from_rgb(2, 132, 199)
                            })
                            .stroke(Stroke::NONE)
                            .min_size(Vec2::new(82.0, 30.0)),
                        )
                        .clicked()
                    {
                        self.compress_open = true;
                    }

                    if ui
                        .add_enabled(
                            has_archive && !busy,
                            Button::new(lang.pick("解压全部", "Extract"))
                                .min_size(Vec2::new(76.0, 30.0)),
                        )
                        .clicked()
                    {
                        if let Some(ref arc) = self.current_archive {
                            if self.ext_dest.is_empty() {
                                if let Some(par) = arc.parent() {
                                    self.ext_dest = par.display().to_string();
                                }
                            }
                            self.ext_password = self.current_password.clone().unwrap_or_default();
                        }
                        self.extract_open = true;
                    }

                    if ui
                        .add_enabled(
                            has_archive && !busy,
                            Button::new(lang.pick("智能解压", "Smart Unzip"))
                                .min_size(Vec2::new(80.0, 30.0)),
                        )
                        .clicked()
                    {
                        self.trigger_quick_smart_extract(ctx);
                    }

                    if ui
                        .add_enabled(
                            has_archive && !busy,
                            Button::new(lang.pick("校验", "Verify"))
                                .min_size(Vec2::new(58.0, 30.0)),
                        )
                        .clicked()
                    {
                        if let Some(arc) = self.current_archive.clone() {
                            self.set_status(
                                lang.pick("正在校验压缩包完整性...", "Verifying archive..."),
                                false,
                            );
                            self.job =
                                Some(start_test(ctx.clone(), arc, self.current_password.clone()));
                        }
                    }

                    if ui
                        .add_enabled(
                            !busy,
                            Button::new(lang.pick("性能基准", "Benchmark"))
                                .min_size(Vec2::new(76.0, 30.0)),
                        )
                        .clicked()
                    {
                        self.bench_open = true;
                    }

                    // Right-aligned toggles
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let theme_lbl = if p.is_dark {
                            lang.pick("浅色", "Light")
                        } else {
                            lang.pick("深色", "Dark")
                        };
                        if ui
                            .add(Button::new(theme_lbl).min_size(Vec2::new(54.0, 28.0)))
                            .clicked()
                        {
                            self.palette = if p.is_dark {
                                Palette::light()
                            } else {
                                Palette::dark()
                            };
                            self.palette.apply(ctx);
                        }

                        if ui
                            .add(
                                Button::new(match lang {
                                    Lang::Zh => "EN",
                                    Lang::En => "中文",
                                })
                                .min_size(Vec2::new(48.0, 28.0)),
                            )
                            .clicked()
                        {
                            self.lang = lang.toggle();
                        }

                        if has_archive {
                            let prev_lbl = lang.pick("预览", "Preview");
                            let prev_txt = if self.show_preview {
                                RichText::new(prev_lbl).color(p.accent).strong()
                            } else {
                                RichText::new(prev_lbl).color(p.text_primary)
                            };
                            if ui
                                .add(
                                    Button::new(prev_txt)
                                        .fill(if self.show_preview {
                                            p.accent_soft
                                        } else {
                                            p.bg_card
                                        })
                                        .stroke(Stroke::new(
                                            1.0,
                                            if self.show_preview {
                                                p.accent
                                            } else {
                                                p.border
                                            },
                                        ))
                                        .min_size(Vec2::new(56.0, 28.0)),
                                )
                                .clicked()
                            {
                                self.show_preview = !self.show_preview;
                            }
                        }
                    });
                });
            });
    }

    fn render_status_bar(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        let lang = self.lang;

        Panel::bottom("bottom_status")
            .exact_size(34.0)
            .frame(
                Frame::new()
                    .fill(p.bg_toolbar)
                    .inner_margin(Margin::symmetric(14, 6))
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
                            0.35
                        };
                        let secs = job.started.elapsed().as_secs_f64().max(0.001);
                        let mb_s = (prog.bytes_processed as f64 / (1024.0 * 1024.0)) / secs;
                        let text = if prog.bytes_processed > 0 {
                            format!(
                                "{:.0}% · {:.1} MB/s · {}",
                                frac * 100.0,
                                mb_s,
                                prog.current_file
                            )
                        } else {
                            job.label.clone()
                        };
                        ui.add(
                            ProgressBar::new(frac)
                                .desired_width(280.0)
                                .animate(true)
                                .corner_radius(CornerRadius::same(4))
                                .text(text),
                        );
                        if ui.button(lang.pick("取消", "Cancel")).clicked() {
                            job.cancel.cancel();
                        }
                    } else {
                        let col = if self.status_is_error {
                            p.danger
                        } else if self.status_text.starts_with('✓') {
                            p.success
                        } else {
                            p.text_muted
                        };
                        ui.label(RichText::new(&self.status_text).size(12.5).color(col));
                    }
                });
            });
    }

    fn render_welcome(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let p = self.palette;
        let lang = self.lang;

        CentralPanel::default()
            .frame(Frame::new().fill(p.bg_app).inner_margin(Margin::same(32)))
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(28.0);
                    ui.label(
                        RichText::new(lang.pick(
                            "OxideZip — 纯 Rust 现代跨平台压缩客户端",
                            "OxideZip — Modern Rust Archiver & Compression Suite",
                        ))
                        .size(26.0)
                        .strong()
                        .color(p.text_primary),
                    );
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(lang.pick(
                            "内置纯 Rust 并行 .oxz 引擎 · 支持 12 种格式 · AES-256 加密 · GBK 中文兼容 · Zip Slip / 炸弹防护",
                            "Pure-Rust parallel .oxz engine · 12 formats · AES-256 · GBK decoding · Zip Slip & Bomb guards",
                        ))
                        .size(13.5)
                        .color(p.text_muted),
                    );
                    ui.add_space(28.0);

                    // Large interactive drop zone card
                    let drop_card = Frame::new()
                        .fill(p.bg_card)
                        .stroke(Stroke::new(1.5, p.border))
                        .corner_radius(CornerRadius::same(14))
                        .inner_margin(Margin::symmetric(40, 32));
                    drop_card.show(ui, |ui| {
                        ui.set_max_width(720.0);
                        ui.vertical_centered(|ui| {
                            ui.label(
                                RichText::new(lang.pick(
                                    "拖放压缩包到此处即可秒开浏览",
                                    "Drop any archive here to inspect immediately",
                                ))
                                .size(17.0)
                                .strong()
                                .color(p.text_primary),
                            );
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(lang.pick(
                                    "或直接拖放文件 / 文件夹以创建新的压缩包",
                                    "Or drop files / folders to create a new archive",
                                ))
                                .size(13.0)
                                .color(p.text_muted),
                            );
                            ui.add_space(22.0);

                            // 4 crisp action cards in a row
                            ui.horizontal(|ui| {
                                let card_w = 158.0;
                                if action_card(
                                    ui,
                                    p,
                                    card_w,
                                    lang.pick("打开压缩包", "Open Archive"),
                                    lang.pick("浏览 / 预览 / 解压", "Browse & extract"),
                                ) {
                                    self.trigger_open_dialog(ctx);
                                }
                                ui.add_space(10.0);
                                if action_card(
                                    ui,
                                    p,
                                    card_w,
                                    lang.pick("压缩文件", "Compress Files"),
                                    lang.pick("选择一个或多个文件", "Pick one or more files"),
                                ) {
                                    if let Some(files) = rfd::FileDialog::new().pick_files() {
                                        if !files.is_empty() {
                                            self.open_compress_with_inputs(files);
                                        }
                                    }
                                }
                                ui.add_space(10.0);
                                if action_card(
                                    ui,
                                    p,
                                    card_w,
                                    lang.pick("压缩文件夹", "Compress Folder"),
                                    lang.pick("打包整个目录树", "Archive a directory"),
                                ) {
                                    if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                                        self.open_compress_with_inputs(vec![dir]);
                                    }
                                }
                                ui.add_space(10.0);
                                if action_card(
                                    ui,
                                    p,
                                    card_w,
                                    lang.pick("性能基准", "Benchmark"),
                                    lang.pick("横向对比 7 种引擎", "Compare 7 engines"),
                                ) {
                                    self.bench_open = true;
                                }
                            });
                        });
                    });

                    ui.add_space(24.0);

                    // Format badge strip (centered horizontally under drop card)
                    let mut total_badge_w = 0.0_f32;
                    for fmt in ArchiveFormat::ALL {
                        total_badge_w += fmt.short_label().len() as f32 * 8.2 + 22.0 + 8.0;
                    }
                    ui.horizontal(|ui| {
                        let pad = ((ui.available_width() - total_badge_w) * 0.5).max(0.0);
                        ui.add_space(pad);
                        for fmt in ArchiveFormat::ALL {
                            let is_oxz = *fmt == ArchiveFormat::Oxz;
                            Frame::new()
                                .fill(if is_oxz { p.accent_soft } else { p.bg_panel })
                                .stroke(Stroke::new(1.0, if is_oxz { p.accent } else { p.border }))
                                .corner_radius(CornerRadius::same(6))
                                .inner_margin(Margin::symmetric(10, 4))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new(fmt.short_label())
                                            .size(11.5)
                                            .strong()
                                            .color(if is_oxz { p.accent } else { p.text_muted }),
                                    );
                                });
                            ui.add_space(6.0);
                        }
                    });

                    if !self.recent_archives.is_empty() {
                        ui.add_space(24.0);
                        ui.label(
                            RichText::new(lang.pick("最近打开", "Recent Archives"))
                                .size(13.0)
                                .strong()
                                .color(p.text_muted),
                        );
                        ui.add_space(6.0);
                        let recents = self.recent_archives.clone();
                        for path in recents {
                            if ui
                                .button(path.display().to_string())
                                .clicked()
                            {
                                self.open_archive_path(ctx, path, None);
                            }
                        }
                    }
                });
            });
    }

    fn render_explorer(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let p = self.palette;
        let lang = self.lang;

        // Left Sidebar: Folder tree + Archive summary card
        Panel::left("left_sidebar")
            .resizable(true)
            .default_size(230.0)
            .min_size(180.0)
            .max_size(360.0)
            .frame(
                Frame::new()
                    .fill(p.bg_panel)
                    .inner_margin(Margin::same(10))
                    .stroke(Stroke::new(1.0, p.border)),
            )
            .show(ui, |ui| {
                // Summary Card
                if let Some(ref info) = self.current_info {
                    Frame::new()
                        .fill(p.bg_card)
                        .stroke(Stroke::new(1.0, p.border))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                Frame::new()
                                    .fill(p.accent_soft)
                                    .corner_radius(CornerRadius::same(4))
                                    .inner_margin(Margin::symmetric(6, 2))
                                    .show(ui, |ui| {
                                        ui.label(
                                            RichText::new(info.format.short_label())
                                                .size(11.0)
                                                .strong()
                                                .color(p.accent),
                                        );
                                    });
                                if info.encrypted {
                                    ui.label(
                                        RichText::new(lang.pick("AES加密", "AES"))
                                            .size(11.0)
                                            .color(p.warning),
                                    );
                                }
                            });
                            ui.add_space(6.0);
                            if let Some(ref arc) = self.current_archive {
                                if let Some(name) = arc.file_name() {
                                    ui.label(
                                        RichText::new(name.to_string_lossy())
                                            .strong()
                                            .size(13.0)
                                            .color(p.text_primary),
                                    );
                                }
                            }
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(format!(
                                    "{}: {} / {}",
                                    lang.pick("条目", "Entries"),
                                    info.file_count,
                                    info.dir_count
                                ))
                                .size(11.5)
                                .color(p.text_muted),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "{}: {}",
                                    lang.pick("原始", "Raw"),
                                    format_bytes(info.total_size)
                                ))
                                .size(11.5)
                                .color(p.text_muted),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "{}: {} ({:.1}%)",
                                    lang.pick("体积", "Packed"),
                                    format_bytes(info.file_size),
                                    info.overall_ratio_pct
                                ))
                                .size(11.5)
                                .color(p.success),
                            );
                        });
                }

                ui.add_space(10.0);
                ui.label(
                    RichText::new(lang.pick("目录结构", "Folders"))
                        .size(12.0)
                        .strong()
                        .color(p.text_muted),
                );
                ui.add_space(4.0);

                ScrollArea::vertical().show(ui, |ui| {
                    let folders = self.folders.clone();
                    for folder in folders {
                        let is_selected = self.current_dir == folder;
                        let depth = if folder.is_empty() {
                            0
                        } else {
                            folder.matches('/').count() + 1
                        };
                        let label = if folder.is_empty() {
                            lang.pick("根目录", "Root").to_string()
                        } else {
                            folder.rsplit('/').next().unwrap_or(&folder).to_string()
                        };
                        let indent = (depth as f32) * 12.0;
                        ui.horizontal(|ui| {
                            ui.add_space(indent);
                            let resp = ui.selectable_label(
                                is_selected,
                                RichText::new(format!("[D] {label}")).size(12.5).color(
                                    if is_selected {
                                        p.accent
                                    } else {
                                        p.text_primary
                                    },
                                ),
                            );
                            if resp.clicked() {
                                self.current_dir = folder;
                                self.search.clear();
                            }
                        });
                    }
                });
            });

        // Right Collapsible Quick Preview Pane
        if self.show_preview {
            Panel::right("right_preview")
                .resizable(true)
                .default_size(340.0)
                .min_size(240.0)
                .max_size(560.0)
                .frame(
                    Frame::new()
                        .fill(p.bg_panel)
                        .inner_margin(Margin::same(12))
                        .stroke(Stroke::new(1.0, p.border)),
                )
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(lang.pick("快速预览", "Quick Preview"))
                                .strong()
                                .size(13.5)
                                .color(p.text_primary),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if self.preview_is_binary {
                                ui.label(RichText::new("HEX").size(10.5).color(p.warning));
                            } else if self.preview_path.is_some() {
                                ui.label(RichText::new("UTF-8").size(10.5).color(p.accent));
                            }
                        });
                    });
                    if let Some(ref pp) = self.preview_path {
                        ui.add_space(4.0);
                        ui.label(RichText::new(pp).size(11.5).color(p.text_muted));
                    }
                    ui.separator();

                    if self.preview_path.is_none() {
                        ui.add_space(24.0);
                        ui.label(
                            RichText::new(lang.pick(
                                "点击任意文件即可免解压预览内容",
                                "Select any file to preview directly from memory",
                            ))
                            .size(12.5)
                            .color(p.text_muted),
                        );
                    } else {
                        Frame::new()
                            .fill(p.bg_card)
                            .stroke(Stroke::new(1.0, p.border))
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(Margin::same(10))
                            .show(ui, |ui| {
                                ScrollArea::both()
                                    .auto_shrink([false, false])
                                    .show(ui, |ui| {
                                        ui.label(
                                            RichText::new(&self.preview_text)
                                                .monospace()
                                                .size(12.0)
                                                .color(p.text_primary),
                                        );
                                        if self.preview_truncated {
                                            ui.add_space(6.0);
                                            ui.label(
                                                RichText::new(lang.pick(
                                                    "...（已截断，仅展示前 256 KiB）",
                                                    "... (truncated to first 256 KiB)",
                                                ))
                                                .size(11.0)
                                                .color(p.warning),
                                            );
                                        }
                                    });
                            });
                    }
                });
        }

        // Center Pane: Breadcrumb + Search + Sortable File Table
        CentralPanel::default()
            .frame(Frame::new().fill(p.bg_app).inner_margin(Margin::same(12)))
            .show(ui, |ui| {
                // Breadcrumb & Search Bar
                ui.horizontal(|ui| {
                    if ui.small_button(lang.pick("根目录", "Root")).clicked() {
                        self.current_dir.clear();
                    }
                    if !self.current_dir.is_empty() {
                        let parts: Vec<String> =
                            self.current_dir.split('/').map(|s| s.to_string()).collect();
                        let mut acc = String::new();
                        for part in parts {
                            ui.label(RichText::new("/").color(p.text_muted));
                            if !acc.is_empty() {
                                acc.push('/');
                            }
                            acc.push_str(&part);
                            let target = acc.clone();
                            if ui.small_button(&part).clicked() {
                                self.current_dir = target;
                            }
                        }
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add(
                            TextEdit::singleline(&mut self.search)
                                .hint_text(lang.pick("搜索文件...", "Search files..."))
                                .desired_width(210.0),
                        );
                    });
                });

                ui.add_space(8.0);

                let rows = build_rows(
                    &self.entries,
                    &self.current_dir,
                    &self.search,
                    self.sort_col,
                    self.sort_asc,
                );

                let mut next_dir: Option<String> = None;
                let mut preview_req: Option<String> = None;
                let mut extract_single_req: Option<String> = None;
                let mut copy_path_req: Option<String> = None;

                let available_h = ui.available_height();
                TableBuilder::new(ui)
                    .striped(true)
                    .resizable(true)
                    .sense(Sense::click())
                    .max_scroll_height(available_h)
                    .cell_layout(Layout::left_to_right(Align::Center))
                    .column(Column::remainder().at_least(200.0))
                    .column(Column::initial(92.0).at_least(68.0))
                    .column(Column::initial(92.0).at_least(68.0))
                    .column(Column::initial(74.0).at_least(56.0))
                    .column(Column::initial(128.0).at_least(96.0))
                    .header(26.0, |mut header| {
                        let cols = [
                            (SortColumn::Name, lang.pick("名称", "Name")),
                            (SortColumn::Size, lang.pick("原始大小", "Size")),
                            (SortColumn::Packed, lang.pick("压缩后", "Packed")),
                            (SortColumn::Ratio, lang.pick("节省", "Saved")),
                            (SortColumn::Modified, lang.pick("修改时间", "Modified")),
                        ];
                        for (col, title) in cols {
                            header.col(|ui| {
                                let arrow = if self.sort_col == col {
                                    if self.sort_asc {
                                        " ▲"
                                    } else {
                                        " ▼"
                                    }
                                } else {
                                    ""
                                };
                                if ui
                                    .add(
                                        Button::new(
                                            RichText::new(format!("{title}{arrow}"))
                                                .strong()
                                                .size(12.0)
                                                .color(p.text_primary),
                                        )
                                        .fill(Color32::TRANSPARENT)
                                        .stroke(Stroke::NONE),
                                    )
                                    .clicked()
                                {
                                    if self.sort_col == col {
                                        self.sort_asc = !self.sort_asc;
                                    } else {
                                        self.sort_col = col;
                                        self.sort_asc = true;
                                    }
                                }
                            });
                        }
                    })
                    .body(|mut body| {
                        for row in rows {
                            let is_sel =
                                self.selected_entry.as_deref() == Some(row.full_path.as_str());
                            let badge = file_badge(&row.display_name, row.is_dir);
                            let badge_color = match badge {
                                "DIR" => p.warning,
                                "CODE" => p.accent,
                                "TXT" => p.success,
                                "CFG" => Color32::from_rgb(167, 139, 250),
                                _ => p.text_muted,
                            };

                            body.row(26.0, |mut trow| {
                                trow.set_selected(is_sel);
                                let resp = trow
                                    .col(|ui| {
                                        Frame::new()
                                            .fill(Color32::from_rgba_unmultiplied(
                                                badge_color.r(),
                                                badge_color.g(),
                                                badge_color.b(),
                                                38,
                                            ))
                                            .corner_radius(CornerRadius::same(3))
                                            .inner_margin(Margin::symmetric(5, 1))
                                            .show(ui, |ui| {
                                                ui.label(
                                                    RichText::new(badge)
                                                        .size(9.5)
                                                        .strong()
                                                        .color(badge_color),
                                                );
                                            });
                                        let name_txt = if row.encrypted {
                                            format!("{} *", row.display_name)
                                        } else {
                                            row.display_name.clone()
                                        };
                                        ui.label(
                                            RichText::new(name_txt)
                                                .size(12.5)
                                                .color(p.text_primary),
                                        );
                                    })
                                    .1;

                                trow.col(|ui| {
                                    let s = if row.is_dir {
                                        "—".to_string()
                                    } else {
                                        format_bytes(row.size)
                                    };
                                    ui.label(RichText::new(s).size(12.0).color(p.text_muted));
                                });
                                trow.col(|ui| {
                                    let s = if row.is_dir {
                                        "—".to_string()
                                    } else {
                                        format_bytes(row.compressed_size)
                                    };
                                    ui.label(RichText::new(s).size(12.0).color(p.text_muted));
                                });
                                trow.col(|ui| {
                                    let s = if row.is_dir || row.size == 0 {
                                        "—".to_string()
                                    } else {
                                        format!("{:.1}%", row.ratio_pct)
                                    };
                                    ui.label(RichText::new(s).size(12.0).color(p.success));
                                });
                                trow.col(|ui| {
                                    let s = format_mtime(row.modified);
                                    ui.label(RichText::new(s).size(11.5).color(p.text_muted));
                                });

                                let row_resp = trow.response().union(resp);
                                if row_resp.clicked() {
                                    self.selected_entry = Some(row.full_path.clone());
                                    if !row.is_dir && self.show_preview {
                                        preview_req = Some(row.full_path.clone());
                                    }
                                }
                                if row_resp.double_clicked() {
                                    if row.is_dir {
                                        next_dir = Some(row.full_path.clone());
                                    } else {
                                        self.show_preview = true;
                                        preview_req = Some(row.full_path.clone());
                                    }
                                }
                                row_resp.context_menu(|ui| {
                                    if !row.is_dir {
                                        if ui
                                            .button(lang.pick("预览文件", "Preview File"))
                                            .clicked()
                                        {
                                            self.show_preview = true;
                                            preview_req = Some(row.full_path.clone());
                                            ui.close();
                                        }
                                        if ui
                                            .button(
                                                lang.pick("仅解压此项...", "Extract This File..."),
                                            )
                                            .clicked()
                                        {
                                            extract_single_req = Some(row.full_path.clone());
                                            ui.close();
                                        }
                                    } else if ui
                                        .button(lang.pick("打开文件夹", "Open Folder"))
                                        .clicked()
                                    {
                                        next_dir = Some(row.full_path.clone());
                                        ui.close();
                                    }
                                    if ui.button(lang.pick("复制路径", "Copy Path")).clicked() {
                                        copy_path_req = Some(row.full_path.clone());
                                        ui.close();
                                    }
                                });
                            });
                        }
                    });

                if let Some(dir) = next_dir {
                    self.current_dir = dir;
                    self.search.clear();
                }
                if let Some(ep) = preview_req {
                    if let Some(arc) = self.current_archive.clone() {
                        self.job = Some(start_preview(
                            ctx.clone(),
                            arc,
                            ep,
                            self.current_password.clone(),
                        ));
                    }
                }
                if let Some(ep) = extract_single_req {
                    if let Some(arc) = self.current_archive.clone() {
                        if let Some(dest) = rfd::FileDialog::new().pick_folder() {
                            let opts = ExtractOptions {
                                password: self.current_password.clone(),
                                overwrite: OverwritePolicy::Overwrite,
                                ..Default::default()
                            };
                            self.job = Some(start_extract_single(ctx.clone(), arc, ep, dest, opts));
                        }
                    }
                }
                if let Some(path) = copy_path_req {
                    ctx.copy_text(path);
                    self.set_status(
                        lang.pick("已复制路径到剪贴板", "Copied path to clipboard"),
                        false,
                    );
                }
            });
    }

    fn render_modals(&mut self, ctx: &egui::Context) {
        let p = self.palette;
        let lang = self.lang;

        // 1. Compress Modal
        let mut comp_open = self.compress_open;
        let mut comp_close_req = false;
        if comp_open {
            Window::new(lang.pick("新建压缩包", "Create Archive"))
                .open(&mut comp_open)
                .collapsible(false)
                .resizable(false)
                .default_width(500.0)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        if ui.button(lang.pick("添加文件", "Add Files")).clicked() {
                            if let Some(files) = rfd::FileDialog::new().pick_files() {
                                for f in files {
                                    if !self.comp_inputs.contains(&f) {
                                        self.comp_inputs.push(f);
                                    }
                                }
                                if self.comp_output.is_empty() {
                                    self.open_compress_with_inputs(self.comp_inputs.clone());
                                }
                            }
                        }
                        if ui.button(lang.pick("添加文件夹", "Add Folder")).clicked() {
                            if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                                if !self.comp_inputs.contains(&dir) {
                                    self.comp_inputs.push(dir);
                                }
                                if self.comp_output.is_empty() {
                                    self.open_compress_with_inputs(self.comp_inputs.clone());
                                }
                            }
                        }
                        if ui.button(lang.pick("清空", "Clear")).clicked() {
                            self.comp_inputs.clear();
                        }
                    });

                    Frame::new()
                        .fill(p.bg_panel)
                        .stroke(Stroke::new(1.0, p.border))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::same(8))
                        .show(ui, |ui| {
                            ScrollArea::vertical().max_height(100.0).show(ui, |ui| {
                                if self.comp_inputs.is_empty() {
                                    ui.label(
                                        RichText::new(lang.pick(
                                            "尚未添加文件或文件夹",
                                            "No inputs selected yet",
                                        ))
                                        .color(p.text_muted),
                                    );
                                }
                                let mut remove_idx = None;
                                for (idx, item) in self.comp_inputs.iter().enumerate() {
                                    ui.horizontal(|ui| {
                                        if ui.small_button("×").clicked() {
                                            remove_idx = Some(idx);
                                        }
                                        ui.label(item.display().to_string());
                                    });
                                }
                                if let Some(i) = remove_idx {
                                    self.comp_inputs.remove(i);
                                }
                            });
                        });

                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.label(lang.pick("格式:", "Format:"));
                        let prev_fmt = self.comp_format;
                        ComboBox::from_id_salt("comp_fmt_cb")
                            .selected_text(self.comp_format.display_name())
                            .width(240.0)
                            .show_ui(ui, |ui| {
                                for &fmt in ArchiveFormat::ALL {
                                    ui.selectable_value(
                                        &mut self.comp_format,
                                        fmt,
                                        fmt.display_name(),
                                    );
                                }
                            });
                        if self.comp_format != prev_fmt {
                            self.refresh_comp_output_extension();
                        }
                    });

                    if self.comp_format == ArchiveFormat::Zip {
                        ui.horizontal(|ui| {
                            ui.label(lang.pick("ZIP 算法:", "ZIP Codec:"));
                            ComboBox::from_id_salt("zip_method_cb")
                                .selected_text(format!("{:?}", self.comp_zip_method))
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
                        });
                    }

                    ui.horizontal(|ui| {
                        ui.label(lang.pick("输出路径:", "Output:"));
                        ui.add(TextEdit::singleline(&mut self.comp_output).desired_width(290.0));
                        if ui.button("...").clicked() {
                            if let Some(save) = rfd::FileDialog::new()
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

                    ui.horizontal(|ui| {
                        ui.label(lang.pick("压缩等级:", "Level:"));
                        ui.add(egui::Slider::new(&mut self.comp_level, 0..=9));
                        ui.label(match self.comp_level {
                            0 => lang.pick("仅存储", "Store"),
                            1..=3 => lang.pick("极速", "Fast"),
                            4..=6 => lang.pick("均衡", "Normal"),
                            _ => lang.pick("极限", "Ultra"),
                        });
                    });

                    ui.horizontal(|ui| {
                        ui.label(lang.pick("线程数 (0=自动):", "Threads (0=auto):"));
                        ui.add(egui::DragValue::new(&mut self.comp_threads).range(0..=64));
                    });

                    if self.comp_format.supports_encryption() {
                        ui.horizontal(|ui| {
                            ui.label(lang.pick("AES-256 密码:", "AES-256 Password:"));
                            ui.add(
                                TextEdit::singleline(&mut self.comp_password)
                                    .password(!self.comp_show_pw)
                                    .desired_width(200.0),
                            );
                            ui.checkbox(&mut self.comp_show_pw, lang.pick("显示", "Show"));
                        });
                    }

                    ui.horizontal(|ui| {
                        ui.label(lang.pick("排除规则:", "Exclude:"));
                        ui.add(
                            TextEdit::singleline(&mut self.comp_excludes)
                                .hint_text("*.tmp, *.log")
                                .desired_width(260.0),
                        );
                    });

                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        let can_go =
                            !self.comp_inputs.is_empty() && !self.comp_output.trim().is_empty();
                        if ui
                            .add_enabled(
                                can_go,
                                Button::new(
                                    RichText::new(lang.pick("开始压缩", "Start Compression"))
                                        .color(Color32::WHITE)
                                        .strong(),
                                )
                                .fill(p.accent),
                            )
                            .clicked()
                        {
                            let excludes = self
                                .comp_excludes
                                .split(',')
                                .map(|s| s.trim().to_string())
                                .filter(|s| !s.is_empty())
                                .collect();
                            let opts = CompressOptions {
                                format: Some(self.comp_format),
                                level: self.comp_level,
                                threads: self.comp_threads,
                                password: self.non_empty_comp_pw(),
                                exclude_patterns: excludes,
                                preserve_root_dir: true,
                                follow_symlinks: false,
                                zip_method: self.comp_zip_method,
                            };
                            let inputs = self.comp_inputs.clone();
                            let out = PathBuf::from(self.comp_output.trim());
                            self.set_status(
                                format!(
                                    "{} {}",
                                    lang.pick("正在压缩至:", "Compressing to:"),
                                    out.display()
                                ),
                                false,
                            );
                            self.job = Some(start_compress(ctx.clone(), inputs, out, opts));
                            comp_close_req = true;
                        }
                        if ui.button(lang.pick("取消", "Cancel")).clicked() {
                            comp_close_req = true;
                        }
                    });
                });
        }
        self.compress_open = comp_open && !comp_close_req;

        // 2. Extract Modal
        let mut ext_open = self.extract_open;
        let mut ext_close_req = false;
        if ext_open {
            Window::new(lang.pick("解压选项", "Extract Options"))
                .open(&mut ext_open)
                .collapsible(false)
                .resizable(false)
                .default_width(460.0)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(lang.pick("目标文件夹:", "Destination:"));
                        ui.add(TextEdit::singleline(&mut self.ext_dest).desired_width(260.0));
                        if ui.button("...").clicked() {
                            if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                                self.ext_dest = dir.display().to_string();
                            }
                        }
                    });
                    ui.checkbox(
                        &mut self.ext_smart,
                        lang.pick(
                            "智能解压（多个顶层文件自动创建同名子目录，避免散落）",
                            "Smart Extract (auto-wrap multi-root archives)",
                        ),
                    );
                    ui.horizontal(|ui| {
                        ui.label(lang.pick("同名冲突:", "Overwrite:"));
                        ComboBox::from_id_salt("overwrite_cb")
                            .selected_text(match self.ext_overwrite {
                                OverwritePolicy::Overwrite => lang.pick("覆盖", "Overwrite"),
                                OverwritePolicy::Skip => lang.pick("跳过", "Skip"),
                                OverwritePolicy::Rename => lang.pick("自动重命名", "Rename"),
                                OverwritePolicy::Fail => lang.pick("报错停止", "Fail"),
                            })
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut self.ext_overwrite,
                                    OverwritePolicy::Overwrite,
                                    lang.pick("覆盖", "Overwrite"),
                                );
                                ui.selectable_value(
                                    &mut self.ext_overwrite,
                                    OverwritePolicy::Skip,
                                    lang.pick("跳过", "Skip"),
                                );
                                ui.selectable_value(
                                    &mut self.ext_overwrite,
                                    OverwritePolicy::Rename,
                                    lang.pick("自动重命名", "Rename"),
                                );
                                ui.selectable_value(
                                    &mut self.ext_overwrite,
                                    OverwritePolicy::Fail,
                                    lang.pick("报错停止", "Fail"),
                                );
                            });
                    });
                    ui.horizontal(|ui| {
                        ui.label(lang.pick("密码（可选）:", "Password (optional):"));
                        ui.add(
                            TextEdit::singleline(&mut self.ext_password)
                                .password(true)
                                .desired_width(200.0),
                        );
                    });
                    ui.horizontal(|ui| {
                        ui.label(lang.pick("防炸弹上限 (GiB):", "Zip-Bomb limit (GiB):"));
                        ui.add(egui::DragValue::new(&mut self.ext_max_gib).range(1..=1024));
                    });
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if ui
                            .add(
                                Button::new(
                                    RichText::new(lang.pick("开始解压", "Extract Now"))
                                        .color(Color32::WHITE)
                                        .strong(),
                                )
                                .fill(p.accent),
                            )
                            .clicked()
                        {
                            if let Some(arc) = self.current_archive.clone() {
                                let dest = PathBuf::from(self.ext_dest.trim());
                                let pw = if self.ext_password.trim().is_empty() {
                                    self.current_password.clone()
                                } else {
                                    Some(self.ext_password.trim().to_string())
                                };
                                let opts = ExtractOptions {
                                    password: pw,
                                    overwrite: self.ext_overwrite,
                                    smart_extract: self.ext_smart,
                                    max_total_size: self
                                        .ext_max_gib
                                        .saturating_mul(1024 * 1024 * 1024),
                                    ..Default::default()
                                };
                                self.job = Some(start_extract(ctx.clone(), arc, dest, opts));
                            }
                            ext_close_req = true;
                        }
                        if ui.button(lang.pick("取消", "Cancel")).clicked() {
                            ext_close_req = true;
                        }
                    });
                });
        }
        self.extract_open = ext_open && !ext_close_req;

        // 3. Password Prompt Modal
        let mut pw_open = self.password_open;
        let mut pw_close_req = false;
        if pw_open {
            Window::new(lang.pick("输入密码", "Password Required"))
                .open(&mut pw_open)
                .collapsible(false)
                .resizable(false)
                .default_width(360.0)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    if self.pw_wrong {
                        ui.label(
                            RichText::new(lang.pick("密码错误，请重试", "Incorrect password"))
                                .color(p.danger),
                        );
                    }
                    ui.add(
                        TextEdit::singleline(&mut self.pw_input)
                            .password(true)
                            .hint_text(lang.pick("请输入 AES 密码", "Enter password"))
                            .desired_width(280.0),
                    );
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button(lang.pick("确定", "Unlock")).clicked() {
                            let pw = self.pw_input.clone();
                            if let Some(pending) = self.pw_pending.take() {
                                match pending {
                                    PendingPasswordAction::OpenArchive(path) => {
                                        self.open_archive_path(ctx, path, Some(pw));
                                    }
                                    PendingPasswordAction::ExtractAll {
                                        archive,
                                        dest,
                                        mut options,
                                    } => {
                                        options.password = Some(pw);
                                        self.job = Some(start_extract(
                                            ctx.clone(),
                                            archive,
                                            dest,
                                            options,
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
                            pw_close_req = true;
                        }
                        if ui.button(lang.pick("取消", "Cancel")).clicked() {
                            self.pw_pending = None;
                            pw_close_req = true;
                        }
                    });
                });
        }
        self.password_open = pw_open && !pw_close_req;

        // 4. Benchmark Modal
        let mut bench_open = self.bench_open;
        if bench_open {
            Window::new(lang.pick("压缩性能基准对比", "Compression Benchmark"))
                .open(&mut bench_open)
                .collapsible(false)
                .resizable(true)
                .default_width(600.0)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(lang.pick("等级:", "Level:"));
                        ui.add(egui::Slider::new(&mut self.bench_level, 1..=9));
                        if ui
                            .button(lang.pick("选择测试目录", "Pick Folder"))
                            .clicked()
                        {
                            self.bench_custom_path = rfd::FileDialog::new().pick_folder();
                        }
                        if ui
                            .add_enabled(
                                self.job.is_none(),
                                Button::new(
                                    RichText::new(lang.pick("运行基准测试", "Run Benchmark"))
                                        .color(Color32::WHITE)
                                        .strong(),
                                )
                                .fill(p.accent),
                            )
                            .clicked()
                        {
                            self.set_status(
                                lang.pick("正在运行 7 引擎基准对比...", "Running benchmark..."),
                                false,
                            );
                            self.job = Some(start_bench(
                                ctx.clone(),
                                self.bench_custom_path.clone(),
                                self.bench_level,
                            ));
                        }
                    });
                    if let Some(ref cp) = self.bench_custom_path {
                        ui.label(
                            RichText::new(cp.display().to_string())
                                .size(11.5)
                                .color(p.text_muted),
                        );
                    } else {
                        ui.label(
                            RichText::new(lang.pick(
                                "使用内置 2 MiB 混合样本（源代码 + JSON + 日志）",
                                "Using built-in ~2 MiB mixed corpus (Rust + JSON + log)",
                            ))
                            .size(11.5)
                            .color(p.text_muted),
                        );
                    }
                    ui.separator();

                    if !self.bench_results.is_empty() {
                        let max_comp = self
                            .bench_results
                            .iter()
                            .map(|r| r.compress_mb_s)
                            .fold(1.0_f64, f64::max);
                        for r in &self.bench_results {
                            ui.horizontal(|ui| {
                                ui.set_min_width(540.0);
                                ui.label(
                                    RichText::new(format!("{:<20}", r.label))
                                        .monospace()
                                        .size(12.0),
                                );
                                let frac = (r.compress_mb_s / max_comp).clamp(0.03, 1.0) as f32;
                                ui.add(
                                    ProgressBar::new(frac)
                                        .desired_width(180.0)
                                        .fill(if r.format == ArchiveFormat::Oxz {
                                            p.accent
                                        } else {
                                            p.success
                                        })
                                        .text(format!("{:.1} MB/s", r.compress_mb_s)),
                                );
                                ui.label(
                                    RichText::new(format!(
                                        "{:.1}%  ({})",
                                        r.ratio_pct,
                                        format_bytes(r.compressed_bytes)
                                    ))
                                    .size(11.5)
                                    .color(p.text_muted),
                                );
                            });
                            ui.add_space(4.0);
                        }
                    }
                });
        }
        self.bench_open = bench_open;
    }

    fn render_drag_overlay(&self, ctx: &egui::Context) {
        let hovering = ctx.input(|i| !i.raw.hovered_files.is_empty());
        if !hovering {
            return;
        }
        let p = self.palette;
        let lang = self.lang;
        egui::Area::new(egui::Id::unique("drag_overlay"))
            .fixed_pos(egui::Pos2::ZERO)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                let rect = ctx.content_rect();
                ui.painter().rect_filled(rect, 0.0, p.drop_overlay);
                ui.painter().rect_stroke(
                    rect.shrink(24.0),
                    CornerRadius::same(16),
                    Stroke::new(3.0, p.accent),
                    egui::StrokeKind::Inside,
                );
                ui.painter().text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    lang.pick(
                        "松开以打开压缩包或创建新压缩",
                        "Drop to open archive or compress files",
                    ),
                    egui::FontId::proportional(24.0),
                    p.text_primary,
                );
            });
    }
}

impl eframe::App for OxideZipApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll_job(&ctx);
        self.handle_drag_and_drop(&ctx);

        self.render_toolbar(ui, &ctx);
        self.render_status_bar(ui);

        if self.current_archive.is_some() {
            self.render_explorer(ui, &ctx);
        } else {
            self.render_welcome(ui, &ctx);
        }

        self.render_modals(&ctx);
        self.render_drag_overlay(&ctx);
    }
}

fn action_card(ui: &mut egui::Ui, p: Palette, width: f32, title: &str, subtitle: &str) -> bool {
    let desired = Vec2::new(width, 72.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());
    let bg = if resp.hovered() {
        p.bg_hover
    } else {
        p.bg_panel
    };
    let border = if resp.hovered() { p.accent } else { p.border };
    ui.painter().rect(
        rect,
        CornerRadius::same(10),
        bg,
        Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    );
    ui.painter().text(
        rect.center() - Vec2::new(0.0, 10.0),
        Align2::CENTER_CENTER,
        title,
        egui::FontId::proportional(14.5),
        p.text_primary,
    );
    ui.painter().text(
        rect.center() + Vec2::new(0.0, 12.0),
        Align2::CENTER_CENTER,
        subtitle,
        egui::FontId::proportional(11.5),
        p.text_muted,
    );
    resp.clicked()
}

fn is_text_name(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    [
        ".rs", ".md", ".txt", ".json", ".toml", ".yaml", ".yml", ".xml", ".csv", ".log", ".js",
        ".ts", ".py", ".c", ".h", ".cpp", ".go", ".java", ".html", ".css", ".sh", ".ps1", ".ini",
    ]
    .iter()
    .any(|ext| lower.ends_with(ext))
}

fn format_mtime(ts: Option<i64>) -> String {
    let Some(t) = ts else {
        return "—".to_string();
    };
    let Some(utc) = DateTime::from_timestamp(t, 0) else {
        return "—".to_string();
    };
    utc.with_timezone(&Local)
        .format("%Y-%m-%d %H:%M")
        .to_string()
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
            let ch = if b.is_ascii_graphic() || b == b' ' {
                b as char
            } else {
                '.'
            };
            out.push(ch);
        }
        out.push('\n');
    }
    out
}

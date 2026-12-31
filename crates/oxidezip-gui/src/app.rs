//! Minimalist, lightweight desktop client for OxideZip (`eframe` / `egui 0.38` glow-only).

use crate::theme::Palette;
use crate::tree::build_rows;
use crate::worker::{
    start_compress, start_extract, start_extract_single, start_open, start_test, JobHandle,
    PendingPasswordAction, WorkerEvent,
};
use egui::{
    Align, Align2, Button, CentralPanel, Color32, ComboBox, CornerRadius, Frame, Layout, Margin,
    Panel, ProgressBar, RichText, ScrollArea, Sense, Stroke, TextEdit, Vec2, Window,
};
use oxidezip_core::{
    default_extract_dir, fallback_user_dir, format_bytes, strip_verbatim_prefix, ArchiveEntry,
    ArchiveFormat, ArchiveInfo, CompressOptions, ExtractOptions, OverwritePolicy,
};
use std::path::{Path, PathBuf};

pub struct OxideZipApp {
    palette: Palette,
    recent: Vec<PathBuf>,

    current_archive: Option<PathBuf>,
    current_info: Option<ArchiveInfo>,
    current_password: Option<String>,
    entries: Vec<ArchiveEntry>,
    current_dir: String,
    search: String,

    job: Option<JobHandle>,
    status_text: String,
    status_is_error: bool,

    // Compress dialog
    compress_open: bool,
    comp_inputs: Vec<PathBuf>,
    comp_output: String,
    comp_format: ArchiveFormat,
    comp_level: u8,
    comp_password: String,

    // Extract dialog
    extract_open: bool,
    ext_dest: String,
    ext_smart: bool,
    ext_open_folder: bool,
    ext_password: String,

    // Password prompt dialog
    password_open: bool,
    pw_input: String,
    pw_wrong: bool,
    pw_pending: Option<PendingPasswordAction>,
}

impl OxideZipApp {
    pub fn new(cc: &eframe::CreationContext<'_>, startup_paths: Vec<PathBuf>) -> Self {
        let palette = Palette::dark();
        palette.apply(&cc.egui_ctx);

        let mut app = Self {
            palette,
            recent: Vec::new(),
            current_archive: None,
            current_info: None,
            current_password: None,
            entries: Vec::new(),
            current_dir: String::new(),
            search: String::new(),
            job: None,
            status_text: "就绪 · 拖入压缩包浏览，或拖入文件/文件夹直接压缩".to_string(),
            status_is_error: false,
            compress_open: false,
            comp_inputs: Vec::new(),
            comp_output: String::new(),
            comp_format: ArchiveFormat::Zip,
            comp_level: 6,
            comp_password: String::new(),
            extract_open: false,
            ext_dest: fallback_user_dir().display().to_string(),
            ext_smart: true,
            ext_open_folder: true,
            ext_password: String::new(),
            password_open: false,
            pw_input: String::new(),
            pw_wrong: false,
            pw_pending: None,
        };

        // Handle arguments passed by Windows "打开方式", Explorer right-click, or CLI.
        let existing: Vec<PathBuf> = startup_paths
            .into_iter()
            .map(|p| strip_verbatim_prefix(&p))
            .filter(|p| p.exists())
            .collect();
        if existing.len() == 1 && is_openable_archive(&existing[0]) {
            app.open_archive(&cc.egui_ctx, existing[0].clone(), None);
        } else if !existing.is_empty() {
            app.open_compress_with(existing);
        }
        app
    }

    fn set_status(&mut self, text: impl Into<String>, is_error: bool) {
        self.status_text = text.into();
        self.status_is_error = is_error;
    }

    fn push_recent(&mut self, path: &PathBuf) {
        self.recent.retain(|p| p != path);
        self.recent.insert(0, path.clone());
        self.recent.truncate(5);
    }

    fn dialog_seed_dir(&self) -> PathBuf {
        if let Some(ref arc) = self.current_archive {
            return default_extract_dir(arc);
        }
        fallback_user_dir()
    }

    fn open_archive(&mut self, ctx: &egui::Context, path: PathBuf, password: Option<String>) {
        let clean = strip_verbatim_prefix(&path);
        // Always refresh the default extract directory to a guaranteed-existing folder.
        self.ext_dest = default_extract_dir(&clean).display().to_string();
        self.set_status(format!("正在打开: {}", clean.display()), false);
        self.job = Some(start_open(ctx.clone(), clean, password));
    }

    fn open_compress_with(&mut self, inputs: Vec<PathBuf>) {
        self.comp_inputs = inputs;
        if let Some(first) = self.comp_inputs.first() {
            let clean = strip_verbatim_prefix(first);
            let parent = clean
                .parent()
                .filter(|p| !p.as_os_str().is_empty() && p.is_dir())
                .map(Path::to_path_buf)
                .unwrap_or_else(fallback_user_dir);
            let stem = clean
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "archive".to_string());
            self.comp_output = parent
                .join(format!("{stem}.{}", self.comp_format.default_extension()))
                .display()
                .to_string();
        }
        self.compress_open = true;
    }

    fn refresh_comp_ext(&mut self) {
        if self.comp_output.trim().is_empty() {
            return;
        }
        let p = PathBuf::from(self.comp_output.trim());
        let parent = p
            .parent()
            .filter(|d| !d.as_os_str().is_empty() && d.is_dir())
            .map(Path::to_path_buf)
            .unwrap_or_else(fallback_user_dir);
        let stem = ArchiveFormat::strip_archive_extension(&p);
        self.comp_output = parent
            .join(format!("{stem}.{}", self.comp_format.default_extension()))
            .display()
            .to_string();
    }

    fn open_extract_dialog(&mut self) {
        if let Some(ref arc) = self.current_archive {
            let cur = PathBuf::from(self.ext_dest.trim());
            if self.ext_dest.trim().is_empty() || !cur.exists() {
                self.ext_dest = default_extract_dir(arc).display().to_string();
            }
            self.ext_password = self.current_password.clone().unwrap_or_default();
        }
        self.extract_open = true;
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
                path,
                info,
                entries,
                password,
            } => {
                self.push_recent(&path);
                self.ext_dest = default_extract_dir(&path).display().to_string();
                self.current_dir.clear();
                self.search.clear();
                self.current_archive = Some(path);
                self.current_password = password;
                self.current_info = Some(info.clone());
                self.entries = entries;
                self.set_status(
                    format!(
                        "已打开 {} · {} 个文件 · {}（省 {:.1}%）",
                        info.format.short_label(),
                        info.file_count,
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
                        "压缩完成: {} ({} → {}, 省 {:.1}%)",
                        sum.output_path,
                        format_bytes(sum.bytes_in),
                        format_bytes(sum.bytes_out),
                        ratio
                    ),
                    false,
                );
                let out_path = PathBuf::from(&sum.output_path);
                if out_path.exists() {
                    let pw = non_empty(&self.comp_password);
                    self.open_archive(ctx, out_path, pw);
                }
            }
            WorkerEvent::Extracted {
                summary,
                open_folder,
            } => {
                self.set_status(
                    format!(
                        "解压完成: {} ({})",
                        summary.output_path,
                        format_bytes(summary.bytes_out)
                    ),
                    false,
                );
                if open_folder {
                    reveal_folder(Path::new(&summary.output_path));
                }
            }
            WorkerEvent::SingleExtracted {
                summary,
                open_folder,
            } => {
                self.set_status(format!("已提取: {}", summary.output_path), false);
                if open_folder {
                    let target = Path::new(&summary.output_path);
                    let dir = target.parent().unwrap_or(target);
                    reveal_folder(dir);
                }
            }
            WorkerEvent::Tested(res) => {
                self.set_status(
                    format!(
                        "✓ 校验通过 [{}] · {} 项 ({})",
                        res.format,
                        res.entries_tested,
                        format_bytes(res.bytes_verified)
                    ),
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
                        "密码错误，请重新输入"
                    } else {
                        "此压缩包已加密，请输入密码"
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
        } else {
            self.open_compress_with(dropped);
        }
    }

    fn pick_open_archive(&mut self, ctx: &egui::Context) {
        if let Some(path) = rfd::FileDialog::new()
            .set_directory(self.dialog_seed_dir())
            .add_filter(
                "压缩包",
                &[
                    "zip", "7z", "oxz", "tar", "gz", "tgz", "zst", "tzst", "xz", "txz", "bz2",
                    "tbz2", "cbz", "whl", "jar",
                ],
            )
            .add_filter("所有文件", &["*"])
            .pick_file()
        {
            self.open_archive(ctx, path, None);
        }
    }

    fn render_toolbar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let p = self.palette;
        let has_arc = self.current_archive.is_some();
        let busy = self.job.is_some();

        Panel::top("toolbar")
            .exact_size(46.0)
            .frame(
                Frame::new()
                    .fill(p.bg_panel)
                    .inner_margin(Margin::symmetric(14, 7))
                    .stroke(Stroke::new(1.0, p.border)),
            )
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.label(
                        RichText::new("OxideZip")
                            .strong()
                            .size(16.5)
                            .color(p.accent),
                    );
                    ui.add_space(12.0);

                    if ui
                        .add_enabled(!busy, Button::new("打开").min_size(Vec2::new(58.0, 28.0)))
                        .clicked()
                    {
                        self.pick_open_archive(ctx);
                    }
                    if ui
                        .add_enabled(
                            !busy,
                            Button::new("新建压缩").min_size(Vec2::new(76.0, 28.0)),
                        )
                        .clicked()
                    {
                        self.compress_open = true;
                    }
                    if ui
                        .add_enabled(
                            has_arc && !busy,
                            Button::new(
                                RichText::new("解压")
                                    .color(if has_arc {
                                        Color32::WHITE
                                    } else {
                                        p.text_muted
                                    })
                                    .strong(),
                            )
                            .fill(if has_arc {
                                Color32::from_rgb(2, 132, 199)
                            } else {
                                p.bg_card
                            })
                            .stroke(Stroke::NONE)
                            .min_size(Vec2::new(62.0, 28.0)),
                        )
                        .clicked()
                    {
                        self.open_extract_dialog();
                    }
                    if ui
                        .add_enabled(
                            has_arc && !busy,
                            Button::new("校验").min_size(Vec2::new(54.0, 28.0)),
                        )
                        .clicked()
                    {
                        if let Some(arc) = self.current_archive.clone() {
                            self.set_status("正在校验完整性...", false);
                            self.job =
                                Some(start_test(ctx.clone(), arc, self.current_password.clone()));
                        }
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let lbl = if p.is_dark { "浅色" } else { "深色" };
                        if ui
                            .add(Button::new(lbl).min_size(Vec2::new(50.0, 26.0)))
                            .clicked()
                        {
                            self.palette = if p.is_dark {
                                Palette::light()
                            } else {
                                Palette::dark()
                            };
                            self.palette.apply(ctx);
                        }
                    });
                });
            });
    }

    fn render_status_bar(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        Panel::bottom("status")
            .exact_size(30.0)
            .frame(
                Frame::new()
                    .fill(p.bg_panel)
                    .inner_margin(Margin::symmetric(14, 5))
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
                        ui.add(
                            ProgressBar::new(frac)
                                .desired_width(240.0)
                                .animate(true)
                                .text(if prog.current_file.is_empty() {
                                    job.label.clone()
                                } else {
                                    prog.current_file
                                }),
                        );
                        if ui.small_button("取消").clicked() {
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
                        ui.label(RichText::new(&self.status_text).size(12.0).color(col));
                    }
                });
            });
    }

    fn render_home(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let p = self.palette;
        CentralPanel::default()
            .frame(Frame::new().fill(p.bg_app).inner_margin(Margin::same(28)))
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(76.0);
                    Frame::new()
                        .fill(p.bg_card)
                        .stroke(Stroke::new(1.5, p.border))
                        .corner_radius(CornerRadius::same(14))
                        .inner_margin(Margin::symmetric(44, 38))
                        .show(ui, |ui| {
                            ui.set_max_width(480.0);
                            ui.vertical_centered(|ui| {
                                ui.label(
                                    RichText::new("OxideZip")
                                        .size(28.0)
                                        .strong()
                                        .color(p.text_primary),
                                );
                                ui.add_space(6.0);
                                ui.label(
                                    RichText::new("拖放压缩包直接浏览 · 拖放文件或文件夹立即压缩")
                                        .size(13.0)
                                        .color(p.text_muted),
                                );
                                ui.add_space(24.0);
                                let row_w = 124.0 + 12.0 + 112.0;
                                ui.horizontal(|ui| {
                                    ui.add_space(((ui.available_width() - row_w) * 0.5).max(0.0));
                                    if ui
                                        .add(
                                            Button::new(
                                                RichText::new("打开压缩包")
                                                    .color(Color32::WHITE)
                                                    .strong(),
                                            )
                                            .fill(Color32::from_rgb(2, 132, 199))
                                            .stroke(Stroke::NONE)
                                            .min_size(Vec2::new(124.0, 36.0)),
                                        )
                                        .clicked()
                                    {
                                        self.pick_open_archive(ctx);
                                    }
                                    ui.add_space(12.0);
                                    if ui
                                        .add(Button::new("新建压缩").min_size(Vec2::new(112.0, 36.0)))
                                        .clicked()
                                    {
                                        self.compress_open = true;
                                    }
                                });
                            });
                        });

                    ui.add_space(18.0);
                    ui.label(
                        RichText::new("支持 ZIP · 7Z · OXZ · TAR.ZST · TAR.GZ · TAR.XZ · TAR.BZ2 · GZ · ZST · XZ · BZ2")
                            .size(11.5)
                            .color(p.text_muted),
                    );

                    if !self.recent.is_empty() {
                        ui.add_space(22.0);
                        ui.label(RichText::new("最近打开").size(12.0).color(p.text_muted));
                        ui.add_space(4.0);
                        let list = self.recent.clone();
                        for path in list {
                            let label = path
                                .file_name()
                                .map(|s| s.to_string_lossy().into_owned())
                                .unwrap_or_else(|| path.display().to_string());
                            if ui.small_button(label).clicked() {
                                self.open_archive(ctx, path, None);
                            }
                        }
                    }
                });
            });
    }

    fn render_explorer(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let p = self.palette;
        CentralPanel::default()
            .frame(Frame::new().fill(p.bg_app).inner_margin(Margin::same(14)))
            .show(ui, |ui| {
                // Single-line compact archive header + search
                ui.horizontal(|ui| {
                    if let Some(ref info) = self.current_info {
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
                    }
                    if let Some(ref arc) = self.current_archive {
                        let name = arc
                            .file_name()
                            .map(|s| s.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        ui.label(
                            RichText::new(name)
                                .strong()
                                .size(13.5)
                                .color(p.text_primary),
                        );
                    }
                    if let Some(ref info) = self.current_info {
                        ui.label(
                            RichText::new(format!(
                                "{} 项 · {} → {}（省 {:.0}%）",
                                info.file_count,
                                format_bytes(info.total_size),
                                format_bytes(info.file_size),
                                info.overall_ratio_pct
                            ))
                            .size(12.0)
                            .color(p.text_muted),
                        );
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add(
                            TextEdit::singleline(&mut self.search)
                                .hint_text("搜索...")
                                .desired_width(170.0),
                        );
                        if !self.current_dir.is_empty() && ui.small_button("← 上一级").clicked()
                        {
                            self.current_dir = match self.current_dir.rsplit_once('/') {
                                Some((parent, _)) => parent.to_string(),
                                None => String::new(),
                            };
                        }
                    });
                });

                ui.add_space(8.0);

                // Clean single-pane file list
                let rows = build_rows(&self.entries, &self.current_dir, &self.search);
                let mut next_dir: Option<String> = None;
                let mut extract_one: Option<String> = None;

                Frame::new()
                    .fill(p.bg_panel)
                    .stroke(Stroke::new(1.0, p.border))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::same(6))
                    .show(ui, |ui| {
                        // Column headers (fixed widths match row cells identically)
                        ui.horizontal(|ui| {
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new("名称")
                                    .size(12.0)
                                    .strong()
                                    .color(p.text_muted),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.add_space(8.0);
                                ui.add_sized(
                                    [56.0, 18.0],
                                    egui::Label::new(
                                        RichText::new("操作")
                                            .size(12.0)
                                            .strong()
                                            .color(p.text_muted),
                                    ),
                                );
                                ui.add_sized(
                                    [62.0, 18.0],
                                    egui::Label::new(
                                        RichText::new("节省")
                                            .size(12.0)
                                            .strong()
                                            .color(p.text_muted),
                                    ),
                                );
                                ui.add_sized(
                                    [90.0, 18.0],
                                    egui::Label::new(
                                        RichText::new("大小")
                                            .size(12.0)
                                            .strong()
                                            .color(p.text_muted),
                                    ),
                                );
                            });
                        });
                        ui.separator();

                        ScrollArea::vertical()
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                for (i, row) in rows.iter().enumerate() {
                                    let row_bg = if i % 2 == 1 {
                                        Color32::from_rgba_unmultiplied(
                                            p.bg_hover.r(),
                                            p.bg_hover.g(),
                                            p.bg_hover.b(),
                                            34,
                                        )
                                    } else {
                                        Color32::TRANSPARENT
                                    };
                                    let resp = Frame::new()
                                        .fill(row_bg)
                                        .corner_radius(CornerRadius::same(5))
                                        .inner_margin(Margin::symmetric(8, 5))
                                        .show(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                let (tag, tag_col) = if row.is_dir {
                                                    ("DIR", p.warning)
                                                } else {
                                                    ("FILE", p.accent)
                                                };
                                                ui.label(
                                                    RichText::new(tag)
                                                        .size(10.0)
                                                        .strong()
                                                        .color(tag_col),
                                                );
                                                let label = if row.encrypted {
                                                    format!("{} *", row.display_name)
                                                } else {
                                                    row.display_name.clone()
                                                };
                                                ui.label(
                                                    RichText::new(label)
                                                        .size(12.5)
                                                        .color(p.text_primary),
                                                );

                                                ui.with_layout(
                                                    Layout::right_to_left(Align::Center),
                                                    |ui| {
                                                        let act = if row.is_dir {
                                                            "进入"
                                                        } else {
                                                            "提取"
                                                        };
                                                        if ui
                                                            .add_sized(
                                                                [56.0, 22.0],
                                                                Button::new(
                                                                    RichText::new(act).size(11.5),
                                                                ),
                                                            )
                                                            .clicked()
                                                        {
                                                            if row.is_dir {
                                                                next_dir =
                                                                    Some(row.full_path.clone());
                                                            } else {
                                                                extract_one =
                                                                    Some(row.full_path.clone());
                                                            }
                                                        }
                                                        let ratio_s = if row.is_dir || row.size == 0
                                                        {
                                                            "—".to_string()
                                                        } else {
                                                            format!("{:.0}%", row.ratio_pct)
                                                        };
                                                        ui.add_sized(
                                                            [62.0, 18.0],
                                                            egui::Label::new(
                                                                RichText::new(ratio_s)
                                                                    .size(12.0)
                                                                    .color(p.success),
                                                            ),
                                                        );
                                                        let size_s = if row.is_dir {
                                                            "—".to_string()
                                                        } else {
                                                            format_bytes(row.size)
                                                        };
                                                        ui.add_sized(
                                                            [90.0, 18.0],
                                                            egui::Label::new(
                                                                RichText::new(size_s)
                                                                    .size(12.0)
                                                                    .color(p.text_muted),
                                                            ),
                                                        );
                                                    },
                                                );
                                            });
                                        })
                                        .response
                                        .interact(Sense::click());

                                    if resp.double_clicked() && row.is_dir {
                                        next_dir = Some(row.full_path.clone());
                                    }
                                    resp.context_menu(|ui| {
                                        if row.is_dir {
                                            if ui.button("打开文件夹").clicked() {
                                                next_dir = Some(row.full_path.clone());
                                                ui.close();
                                            }
                                        } else if ui.button("仅解压此项...").clicked() {
                                            extract_one = Some(row.full_path.clone());
                                            ui.close();
                                        }
                                        if ui.button("复制路径").clicked() {
                                            ctx.copy_text(row.full_path.clone());
                                            self.set_status("已复制路径", false);
                                            ui.close();
                                        }
                                    });
                                }
                            });
                    });

                if let Some(dir) = next_dir {
                    self.current_dir = dir;
                    self.search.clear();
                }
                if let Some(ep) = extract_one {
                    if let Some(arc) = self.current_archive.clone() {
                        if let Some(dest) = rfd::FileDialog::new()
                            .set_directory(self.dialog_seed_dir())
                            .pick_folder()
                        {
                            let opts = ExtractOptions {
                                password: self.current_password.clone(),
                                overwrite: OverwritePolicy::Overwrite,
                                ..Default::default()
                            };
                            self.job = Some(start_extract_single(
                                ctx.clone(),
                                arc,
                                ep,
                                dest,
                                opts,
                                self.ext_open_folder,
                            ));
                        }
                    }
                }
            });
    }

    fn render_modals(&mut self, ctx: &egui::Context) {
        let p = self.palette;

        // 1. Minimal Extract Dialog
        let mut ext_open = self.extract_open;
        let mut ext_close = false;
        if ext_open {
            Window::new("解压文件")
                .open(&mut ext_open)
                .collapsible(false)
                .resizable(false)
                .default_width(430.0)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("解压到:");
                        ui.add(TextEdit::singleline(&mut self.ext_dest).desired_width(270.0));
                        if ui.button("浏览...").clicked() {
                            let seed = PathBuf::from(self.ext_dest.trim());
                            let start = if seed.is_dir() {
                                seed
                            } else {
                                self.dialog_seed_dir()
                            };
                            if let Some(dir) =
                                rfd::FileDialog::new().set_directory(start).pick_folder()
                            {
                                self.ext_dest = dir.display().to_string();
                            }
                        }
                    });
                    ui.add_space(4.0);
                    ui.checkbox(&mut self.ext_smart, "智能解压（多文件自动创建同名子目录）");
                    ui.checkbox(&mut self.ext_open_folder, "解压完成后打开目标文件夹");
                    if self.current_info.as_ref().is_some_and(|i| i.encrypted) {
                        ui.horizontal(|ui| {
                            ui.label("密码:");
                            ui.add(
                                TextEdit::singleline(&mut self.ext_password)
                                    .password(true)
                                    .desired_width(220.0),
                            );
                        });
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui
                            .add(
                                Button::new(
                                    RichText::new("开始解压").color(Color32::WHITE).strong(),
                                )
                                .fill(Color32::from_rgb(2, 132, 199))
                                .stroke(Stroke::NONE),
                            )
                            .clicked()
                        {
                            if let Some(arc) = self.current_archive.clone() {
                                let dest = if self.ext_dest.trim().is_empty() {
                                    default_extract_dir(&arc)
                                } else {
                                    PathBuf::from(self.ext_dest.trim())
                                };
                                self.ext_dest = dest.display().to_string();
                                let pw = non_empty(&self.ext_password)
                                    .or_else(|| self.current_password.clone());
                                let opts = ExtractOptions {
                                    password: pw,
                                    smart_extract: self.ext_smart,
                                    overwrite: OverwritePolicy::Overwrite,
                                    ..Default::default()
                                };
                                self.job = Some(start_extract(
                                    ctx.clone(),
                                    arc,
                                    dest,
                                    opts,
                                    self.ext_open_folder,
                                ));
                            }
                            ext_close = true;
                        }
                        if ui.button("取消").clicked() {
                            ext_close = true;
                        }
                    });
                });
        }
        self.extract_open = ext_open && !ext_close;

        // 2. Minimal Compress Dialog
        let mut comp_open = self.compress_open;
        let mut comp_close = false;
        if comp_open {
            Window::new("新建压缩")
                .open(&mut comp_open)
                .collapsible(false)
                .resizable(false)
                .default_width(450.0)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        if ui.button("添加文件").clicked() {
                            if let Some(files) = rfd::FileDialog::new()
                                .set_directory(self.dialog_seed_dir())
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
                            if let Some(dir) = rfd::FileDialog::new()
                                .set_directory(self.dialog_seed_dir())
                                .pick_folder()
                            {
                                if !self.comp_inputs.contains(&dir) {
                                    self.comp_inputs.push(dir);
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
                        .fill(p.bg_panel)
                        .stroke(Stroke::new(1.0, p.border))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::same(6))
                        .show(ui, |ui| {
                            ScrollArea::vertical().max_height(84.0).show(ui, |ui| {
                                if self.comp_inputs.is_empty() {
                                    ui.label(
                                        RichText::new("尚未选择文件或文件夹").color(p.text_muted),
                                    );
                                }
                                let mut rm = None;
                                for (i, item) in self.comp_inputs.iter().enumerate() {
                                    ui.horizontal(|ui| {
                                        if ui.small_button("×").clicked() {
                                            rm = Some(i);
                                        }
                                        ui.label(item.display().to_string());
                                    });
                                }
                                if let Some(i) = rm {
                                    self.comp_inputs.remove(i);
                                }
                            });
                        });

                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label("格式:");
                        let prev = self.comp_format;
                        ComboBox::from_id_salt("fmt_cb")
                            .selected_text(self.comp_format.short_label())
                            .width(120.0)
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
                            self.refresh_comp_ext();
                        }
                        ui.add_space(12.0);
                        ui.label("等级:");
                        for (lvl, lbl) in [(1u8, "快速"), (6, "标准"), (9, "极限")] {
                            if ui.selectable_label(self.comp_level == lvl, lbl).clicked() {
                                self.comp_level = lvl;
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("输出:");
                        ui.add(TextEdit::singleline(&mut self.comp_output).desired_width(290.0));
                        if ui.button("浏览...").clicked() {
                            if let Some(save) = rfd::FileDialog::new()
                                .set_directory(self.dialog_seed_dir())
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
                    if self.comp_format.supports_encryption() {
                        ui.horizontal(|ui| {
                            ui.label("密码(可选):");
                            ui.add(
                                TextEdit::singleline(&mut self.comp_password)
                                    .password(true)
                                    .desired_width(210.0),
                            );
                        });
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
                                .fill(Color32::from_rgb(2, 132, 199))
                                .stroke(Stroke::NONE),
                            )
                            .clicked()
                        {
                            let opts = CompressOptions {
                                format: Some(self.comp_format),
                                level: self.comp_level,
                                password: non_empty(&self.comp_password),
                                ..Default::default()
                            };
                            let inputs = self.comp_inputs.clone();
                            let out = PathBuf::from(self.comp_output.trim());
                            self.set_status(format!("正在压缩至: {}", out.display()), false);
                            self.job = Some(start_compress(ctx.clone(), inputs, out, opts));
                            comp_close = true;
                        }
                        if ui.button("取消").clicked() {
                            comp_close = true;
                        }
                    });
                });
        }
        self.compress_open = comp_open && !comp_close;

        // 3. Password Prompt
        let mut pw_open = self.password_open;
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
                        if ui.button("解锁").clicked() {
                            let pw = self.pw_input.clone();
                            if let Some(pending) = self.pw_pending.take() {
                                match pending {
                                    PendingPasswordAction::OpenArchive(path) => {
                                        self.open_archive(ctx, path, Some(pw));
                                    }
                                    PendingPasswordAction::ExtractAll {
                                        archive,
                                        dest,
                                        mut options,
                                        open_folder,
                                    } => {
                                        options.password = Some(pw);
                                        self.job = Some(start_extract(
                                            ctx.clone(),
                                            archive,
                                            dest,
                                            options,
                                            open_folder,
                                        ));
                                    }
                                    PendingPasswordAction::Test(archive) => {
                                        self.job = Some(start_test(ctx.clone(), archive, Some(pw)));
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
        self.password_open = pw_open && !pw_close;
    }

    fn render_drag_overlay(&self, ctx: &egui::Context) {
        if !ctx.input(|i| !i.raw.hovered_files.is_empty()) {
            return;
        }
        let p = self.palette;
        egui::Area::new(egui::Id::unique("drop_overlay"))
            .fixed_pos(egui::Pos2::ZERO)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                let rect = ctx.content_rect();
                ui.painter().rect_filled(rect, 0.0, p.drop_overlay);
                ui.painter().rect_stroke(
                    rect.shrink(20.0),
                    CornerRadius::same(14),
                    Stroke::new(2.5, p.accent),
                    egui::StrokeKind::Inside,
                );
                ui.painter().text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    "松开打开压缩包或创建新压缩",
                    egui::FontId::proportional(20.0),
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
        self.render_toolbar(ui, &ctx);
        self.render_status_bar(ui);
        if self.current_archive.is_some() {
            self.render_explorer(ui, &ctx);
        } else {
            self.render_home(ui, &ctx);
        }
        self.render_modals(&ctx);
        self.render_drag_overlay(&ctx);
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
        && (ArchiveFormat::from_path(path).is_some() || ArchiveFormat::detect(path).is_some())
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

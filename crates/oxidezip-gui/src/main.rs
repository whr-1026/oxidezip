#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod config;
mod icon;
mod theme;
mod tree;
mod widgets;
mod win_assoc;
mod worker;

use app::OxideZipApp;
use config::AppMode;
use egui::{FontData, FontDefinitions, FontFamily, ViewportBuilder};
use oxidezip_core::{
    compress, default_extract_dir, extract, fallback_user_dir, resolve_volume_to_temp,
    strip_verbatim_prefix, ArchiveFormat, CancelToken, CompressOptions, ExtractOptions,
    OverwritePolicy, OxideError,
};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Load crisp system CJK fonts directly from OS font storage so zero embedded font bloat is shipped.
fn configure_system_fonts(ctx: &egui::Context) {
    let candidates: &[&str] = &[
        r"C:\Windows\Fonts\msyh.ttc",
        r"C:\Windows\Fonts\msyh.ttf",
        r"C:\Windows\Fonts\Deng.ttf",
        r"C:\Windows\Fonts\simhei.ttf",
        r"C:\Windows\Fonts\segoeui.ttf",
        "/System/Library/Fonts/PingFang.ttc",
        "/System/Library/Fonts/STHeiti Light.ttc",
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    ];

    for path in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            let mut fonts = FontDefinitions::empty();
            fonts
                .font_data
                .insert("sys".to_owned(), Arc::new(FontData::from_owned(bytes)));
            fonts
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .push("sys".to_owned());
            fonts
                .families
                .entry(FontFamily::Monospace)
                .or_default()
                .push("sys".to_owned());
            ctx.set_fonts(fonts);
            return;
        }
    }
}

enum HeadlessAction {
    SmartExtract(Vec<PathBuf>),
    QuickCompress(ArchiveFormat, Vec<PathBuf>),
    RegisterDefault,
}

fn parse_args() -> (
    Option<HeadlessAction>,
    Vec<PathBuf>,
    bool,
    bool,
    Option<AppMode>,
    Option<bool>,
) {
    let mut no_reveal = false;
    let mut open_settings = false;
    let mut mode: Option<&'static str> = None;
    let mut mode_override: Option<AppMode> = None;
    let mut theme_override: Option<bool> = None;
    let mut paths: Vec<PathBuf> = Vec::new();

    let mut args = std::env::args_os().skip(1);
    while let Some(raw) = args.next() {
        let s = raw.to_string_lossy();
        match s.as_ref() {
            "--no-reveal" => no_reveal = true,
            "--open-settings" => open_settings = true,
            "--register-default" => mode = Some("register-default"),
            "--smart-extract" => mode = Some("smart-extract"),
            "--quick-zip" => mode = Some("quick-zip"),
            "--quick-7z" => mode = Some("quick-7z"),
            "--quick-oxz" => mode = Some("quick-oxz"),
            "--customer" => mode_override = Some(AppMode::Customer),
            "--dev" => mode_override = Some(AppMode::Developer),
            "--mode" => {
                if let Some(val) = args.next() {
                    mode_override = AppMode::parse(&val.to_string_lossy());
                }
            }
            "--theme" => {
                if let Some(val) = args.next() {
                    match val.to_string_lossy().to_ascii_lowercase().as_str() {
                        "dark" => theme_override = Some(true),
                        "light" => theme_override = Some(false),
                        _ => {}
                    }
                }
            }
            _ => paths.push(strip_verbatim_prefix(&PathBuf::from(raw))),
        }
    }

    let action = match mode {
        Some("smart-extract") if !paths.is_empty() => {
            Some(HeadlessAction::SmartExtract(paths.clone()))
        }
        Some("quick-zip") if !paths.is_empty() => Some(HeadlessAction::QuickCompress(
            ArchiveFormat::Zip,
            paths.clone(),
        )),
        Some("quick-7z") if !paths.is_empty() => Some(HeadlessAction::QuickCompress(
            ArchiveFormat::SevenZ,
            paths.clone(),
        )),
        Some("quick-oxz") if !paths.is_empty() => Some(HeadlessAction::QuickCompress(
            ArchiveFormat::Oxz,
            paths.clone(),
        )),
        Some("register-default") => Some(HeadlessAction::RegisterDefault),
        _ => None,
    };
    (
        action,
        paths,
        no_reveal,
        open_settings,
        mode_override,
        theme_override,
    )
}

fn unique_archive_path(parent: &Path, stem: &str, ext: &str) -> PathBuf {
    let first = parent.join(format!("{stem}.{ext}"));
    if !first.exists() {
        return first;
    }
    for i in 2..=9999u32 {
        let candidate = parent.join(format!("{stem} ({i}).{ext}"));
        if !candidate.exists() {
            return candidate;
        }
    }
    first
}

fn reveal_path(target: &Path, select_file: bool) {
    if !target.exists() {
        return;
    }
    #[cfg(windows)]
    {
        let mut cmd = std::process::Command::new("explorer");
        if select_file {
            cmd.arg(format!("/select,{}", target.display()));
        } else {
            cmd.arg(target);
        }
        let _ = cmd.spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let mut cmd = std::process::Command::new("open");
        if select_file {
            cmd.arg("-R").arg(target);
        } else {
            cmd.arg(target);
        }
        let _ = cmd.spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let p = if select_file {
            target.parent().unwrap_or(target)
        } else {
            target
        };
        let _ = std::process::Command::new("xdg-open").arg(p).spawn();
    }
}

/// Execute instant 1-click Explorer actions without initializing OpenGL.
/// Returns `None` on success (exit 0), or `Some((paths, notice))` to fall back into GUI.
fn run_headless(action: HeadlessAction, no_reveal: bool) -> Option<(Vec<PathBuf>, Option<String>)> {
    let cancel = CancelToken::new();
    match action {
        HeadlessAction::SmartExtract(archives) => {
            let mut last_out: Option<PathBuf> = None;
            for arc in &archives {
                if !arc.is_file() {
                    return Some((
                        archives.clone(),
                        Some(format!("找不到压缩包: {}", arc.display())),
                    ));
                }
                let joined_tmp = match resolve_volume_to_temp(arc, &cancel) {
                    Ok(v) => v,
                    Err(e) => {
                        return Some((vec![arc.clone()], Some(e.to_string())));
                    }
                };
                let backing = joined_tmp.as_deref().unwrap_or(arc.as_path());
                let dest = default_extract_dir(arc);
                let opts = ExtractOptions {
                    smart_extract: true,
                    overwrite: OverwritePolicy::Overwrite,
                    ..Default::default()
                };
                let res = extract(backing, &dest, &opts, None, &cancel);
                if let Some(ref tmp_file) = joined_tmp {
                    if let Some(dir) = tmp_file.parent() {
                        let _ = std::fs::remove_dir_all(dir);
                    }
                }
                match res {
                    Ok(summary) => {
                        last_out = Some(PathBuf::from(summary.output_path));
                    }
                    Err(OxideError::PasswordRequired) | Err(OxideError::InvalidPassword) => {
                        return Some((
                            vec![arc.clone()],
                            Some("该压缩包已加密，请输入密码后继续解压".to_string()),
                        ));
                    }
                    Err(e) => {
                        return Some((vec![arc.clone()], Some(format!("解压失败: {e}"))));
                    }
                }
            }
            if !no_reveal {
                if let Some(ref dir) = last_out {
                    reveal_path(dir, false);
                }
            }
            None
        }
        HeadlessAction::QuickCompress(fmt, inputs) => {
            let existing: Vec<PathBuf> = inputs.into_iter().filter(|p| p.exists()).collect();
            let Some(first) = existing.first() else {
                return Some((Vec::new(), Some("未找到可压缩的文件或文件夹".to_string())));
            };
            let parent = first
                .parent()
                .filter(|d| !d.as_os_str().is_empty() && d.is_dir())
                .map(Path::to_path_buf)
                .unwrap_or_else(fallback_user_dir);
            let stem = if existing.len() == 1 {
                first
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| "archive".to_string())
            } else {
                parent
                    .file_name()
                    .map(|s| s.to_string_lossy().into_owned())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| "archive".to_string())
            };
            let output = unique_archive_path(&parent, &stem, fmt.default_extension());
            let opts = CompressOptions {
                format: Some(fmt),
                level: 6,
                auto_store_incompressible: true,
                ..Default::default()
            };
            match compress(&existing, &output, &opts, None, &cancel) {
                Ok(_) => {
                    if !no_reveal {
                        reveal_path(&output, true);
                    }
                    None
                }
                Err(e) => Some((existing, Some(format!("快速压缩失败: {e}")))),
            }
        }
        HeadlessAction::RegisterDefault => match win_assoc::register_as_default() {
            Ok(_) => None,
            Err(e) => Some((Vec::new(), Some(format!("设置默认程序失败: {e}")))),
        },
    }
}

fn main() -> eframe::Result<()> {
    let (headless, parsed_paths, no_reveal, open_settings, mode_override, theme_override) =
        parse_args();
    let (startup_paths, startup_notice) = if let Some(action) = headless {
        match run_headless(action, no_reveal) {
            None => return Ok(()),
            Some((fallback_paths, notice)) => (fallback_paths, notice),
        }
    } else {
        (parsed_paths, None)
    };

    let icon = Arc::new(icon::build_app_icon());
    let native_options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title("OxideZip")
            .with_decorations(false)
            .with_transparent(false)
            .with_inner_size([920.0, 590.0])
            .with_min_inner_size([680.0, 440.0])
            .with_drag_and_drop(true)
            .with_icon(icon),
        ..Default::default()
    };

    eframe::run_native(
        "OxideZip",
        native_options,
        Box::new(move |cc| {
            configure_system_fonts(&cc.egui_ctx);
            Ok(Box::new(OxideZipApp::new(
                cc,
                startup_paths,
                startup_notice,
                open_settings,
                mode_override,
                theme_override,
            )))
        }),
    )
}

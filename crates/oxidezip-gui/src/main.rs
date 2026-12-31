#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod i18n;
mod icon;
mod theme;
mod tree;
mod worker;

use app::OxideZipApp;
use egui::{FontData, FontDefinitions, FontFamily, ViewportBuilder};
use std::path::PathBuf;
use std::sync::Arc;

/// Load a crisp system CJK font so Chinese and English render cleanly on Windows/macOS/Linux.
fn configure_cjk_fonts(ctx: &egui::Context) {
    let candidates: &[&str] = &[
        r"C:\Windows\Fonts\msyh.ttc",
        r"C:\Windows\Fonts\msyh.ttf",
        r"C:\Windows\Fonts\Deng.ttf",
        r"C:\Windows\Fonts\simhei.ttf",
        "/System/Library/Fonts/PingFang.ttc",
        "/System/Library/Fonts/STHeiti Light.ttc",
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc",
    ];

    for path in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            let mut fonts = FontDefinitions::default();
            fonts
                .font_data
                .insert("cjk".to_owned(), Arc::new(FontData::from_owned(bytes)));
            fonts
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .insert(0, "cjk".to_owned());
            fonts
                .families
                .entry(FontFamily::Monospace)
                .or_default()
                .push("cjk".to_owned());
            ctx.set_fonts(fonts);
            return;
        }
    }
}

fn main() -> eframe::Result<()> {
    let initial_archive = std::env::args_os().nth(1).map(PathBuf::from);
    let icon = Arc::new(icon::build_app_icon());

    let native_options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title("OxideZip — Rust 压缩与解压客户端")
            .with_inner_size([1180.0, 740.0])
            .with_min_inner_size([860.0, 560.0])
            .with_drag_and_drop(true)
            .with_icon(icon),
        ..Default::default()
    };

    eframe::run_native(
        "OxideZip",
        native_options,
        Box::new(move |cc| {
            configure_cjk_fonts(&cc.egui_ctx);
            Ok(Box::new(OxideZipApp::new(cc, initial_archive)))
        }),
    )
}

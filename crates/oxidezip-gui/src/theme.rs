//! Windows 11 Fluent neutral utility palettes (Light default, optional Dark) inspired by NanaZip / 7-Zip.

use egui::{Color32, CornerRadius, Stroke, Visuals};

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub is_dark: bool,
    pub bg_chrome: Color32,
    pub bg_surface: Color32,
    pub bg_stripe: Color32,
    pub bg_hover: Color32,
    pub bg_selected: Color32,
    pub border: Color32,
    pub accent: Color32,
    pub text_primary: Color32,
    pub text_muted: Color32,
    pub success: Color32,
    pub warning: Color32,
    pub danger: Color32,
    pub drop_overlay: Color32,
}

impl Palette {
    /// Quiet, high-contrast neutral Light theme (default, Windows 11 Fluent utility style).
    pub fn light() -> Self {
        Self {
            is_dark: false,
            bg_chrome: Color32::from_rgb(243, 243, 243),
            bg_surface: Color32::from_rgb(255, 255, 255),
            bg_stripe: Color32::from_rgb(249, 249, 249),
            bg_hover: Color32::from_rgb(240, 244, 248),
            bg_selected: Color32::from_rgb(229, 241, 251),
            border: Color32::from_rgb(220, 220, 220),
            accent: Color32::from_rgb(0, 103, 192),
            text_primary: Color32::from_rgb(26, 26, 26),
            text_muted: Color32::from_rgb(97, 97, 97),
            success: Color32::from_rgb(16, 124, 16),
            warning: Color32::from_rgb(157, 93, 0),
            danger: Color32::from_rgb(196, 43, 28),
            drop_overlay: Color32::from_rgba_unmultiplied(243, 243, 243, 225),
        }
    }

    /// Quiet neutral Dark theme (no neon saturation).
    pub fn dark() -> Self {
        Self {
            is_dark: true,
            bg_chrome: Color32::from_rgb(32, 32, 32),
            bg_surface: Color32::from_rgb(25, 25, 25),
            bg_stripe: Color32::from_rgb(30, 30, 30),
            bg_hover: Color32::from_rgb(44, 44, 44),
            bg_selected: Color32::from_rgb(38, 56, 73),
            border: Color32::from_rgb(56, 56, 56),
            accent: Color32::from_rgb(76, 194, 255),
            text_primary: Color32::from_rgb(236, 236, 236),
            text_muted: Color32::from_rgb(158, 158, 158),
            success: Color32::from_rgb(108, 203, 95),
            warning: Color32::from_rgb(252, 225, 0),
            danger: Color32::from_rgb(255, 153, 164),
            drop_overlay: Color32::from_rgba_unmultiplied(25, 25, 25, 220),
        }
    }

    pub fn apply(&self, ctx: &egui::Context) {
        let mut visuals = if self.is_dark {
            Visuals::dark()
        } else {
            Visuals::light()
        };
        visuals.dark_mode = self.is_dark;
        visuals.panel_fill = self.bg_surface;
        visuals.window_fill = self.bg_chrome;
        visuals.extreme_bg_color = self.bg_surface;
        visuals.text_edit_bg_color = Some(self.bg_surface);
        visuals.override_text_color = Some(self.text_primary);
        visuals.faint_bg_color = self.bg_stripe;
        visuals.window_stroke = Stroke::new(1.0, self.border);
        visuals.window_corner_radius = CornerRadius::same(6);

        let btn_radius = CornerRadius::same(3);
        visuals.widgets.noninteractive.bg_fill = self.bg_chrome;
        visuals.widgets.noninteractive.weak_bg_fill = self.bg_chrome;
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, self.border);
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, self.text_primary);
        visuals.widgets.noninteractive.corner_radius = btn_radius;

        visuals.widgets.inactive.bg_fill = self.bg_surface;
        visuals.widgets.inactive.weak_bg_fill = if self.is_dark {
            Color32::from_rgb(42, 42, 42)
        } else {
            Color32::from_rgb(250, 250, 250)
        };
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, self.border);
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, self.text_primary);
        visuals.widgets.inactive.corner_radius = btn_radius;

        visuals.widgets.hovered.bg_fill = self.bg_hover;
        visuals.widgets.hovered.weak_bg_fill = self.bg_hover;
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, self.accent);
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, self.text_primary);
        visuals.widgets.hovered.corner_radius = btn_radius;

        visuals.widgets.active.bg_fill = self.bg_selected;
        visuals.widgets.active.weak_bg_fill = self.bg_selected;
        visuals.widgets.active.bg_stroke = Stroke::new(1.0, self.accent);
        visuals.widgets.active.fg_stroke = Stroke::new(1.0, self.text_primary);
        visuals.widgets.active.corner_radius = btn_radius;

        visuals.selection.bg_fill = self.bg_selected;
        visuals.selection.stroke = Stroke::new(1.0, self.accent);

        let theme = if self.is_dark {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        };
        ctx.set_theme(theme);
        ctx.set_visuals_of(theme, visuals.clone());
        ctx.set_visuals(visuals);
    }
}

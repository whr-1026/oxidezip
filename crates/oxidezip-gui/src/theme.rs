//! Tactile Windows 11 / warm-obsidian dual theme palettes with animated hover & press states.

use egui::epaint::Shadow;
use egui::{Color32, CornerRadius, Stroke, Vec2, Visuals};

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub is_dark: bool,
    pub bg_chrome: Color32,
    pub bg_surface: Color32,
    pub bg_stripe: Color32,
    pub bg_hover: Color32,
    pub bg_active: Color32,
    pub bg_selected: Color32,
    pub bg_capsule: Color32,
    pub bg_capsule_active: Color32,
    pub border: Color32,
    pub border_hover: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub accent_active: Color32,
    pub danger: Color32,
    pub danger_active: Color32,
    pub text_primary: Color32,
    pub text_muted: Color32,
    pub success: Color32,
    pub warning: Color32,
    pub drop_overlay: Color32,
    pub modal_shadow: Color32,
}

impl Palette {
    /// Quiet, crisp neutral Light theme (default) with unmistakable pill hover feedback.
    pub fn light() -> Self {
        Self {
            is_dark: false,
            bg_chrome: Color32::from_rgb(244, 245, 247),
            bg_surface: Color32::from_rgb(255, 255, 255),
            bg_stripe: Color32::from_rgb(249, 250, 252),
            bg_hover: Color32::from_rgb(232, 240, 250),
            bg_active: Color32::from_rgb(214, 229, 247),
            bg_selected: Color32::from_rgb(219, 236, 252),
            bg_capsule: Color32::from_rgb(232, 235, 240),
            bg_capsule_active: Color32::from_rgb(255, 255, 255),
            border: Color32::from_rgb(222, 226, 232),
            border_hover: Color32::from_rgb(176, 194, 216),
            accent: Color32::from_rgb(0, 103, 192),
            accent_hover: Color32::from_rgb(18, 122, 214),
            accent_active: Color32::from_rgb(0, 82, 155),
            danger: Color32::from_rgb(201, 47, 34),
            danger_active: Color32::from_rgb(168, 34, 24),
            text_primary: Color32::from_rgb(24, 26, 30),
            text_muted: Color32::from_rgb(102, 108, 118),
            success: Color32::from_rgb(16, 124, 16),
            warning: Color32::from_rgb(173, 108, 10),
            drop_overlay: Color32::from_rgba_unmultiplied(244, 245, 247, 230),
            modal_shadow: Color32::from_rgba_unmultiplied(0, 0, 0, 42),
        }
    }

    /// Warm obsidian Dark theme inspired by modern rounded pill desktop chrome.
    pub fn dark() -> Self {
        Self {
            is_dark: true,
            bg_chrome: Color32::from_rgb(28, 25, 25),
            bg_surface: Color32::from_rgb(22, 20, 20),
            bg_stripe: Color32::from_rgb(27, 24, 24),
            bg_hover: Color32::from_rgb(49, 43, 43),
            bg_active: Color32::from_rgb(64, 56, 56),
            bg_selected: Color32::from_rgb(40, 58, 76),
            bg_capsule: Color32::from_rgb(38, 34, 34),
            bg_capsule_active: Color32::from_rgb(76, 62, 58),
            border: Color32::from_rgb(54, 48, 48),
            border_hover: Color32::from_rgb(90, 79, 78),
            accent: Color32::from_rgb(76, 194, 255),
            accent_hover: Color32::from_rgb(112, 210, 255),
            accent_active: Color32::from_rgb(50, 168, 232),
            danger: Color32::from_rgb(206, 50, 38),
            danger_active: Color32::from_rgb(174, 36, 26),
            text_primary: Color32::from_rgb(242, 238, 236),
            text_muted: Color32::from_rgb(164, 156, 154),
            success: Color32::from_rgb(108, 203, 95),
            warning: Color32::from_rgb(245, 196, 81),
            drop_overlay: Color32::from_rgba_unmultiplied(22, 20, 20, 228),
            modal_shadow: Color32::from_rgba_unmultiplied(0, 0, 0, 140),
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
        visuals.window_corner_radius = CornerRadius::same(10);
        visuals.window_shadow = Shadow {
            offset: [0, 8],
            blur: 24,
            spread: 0,
            color: self.modal_shadow,
        };

        let btn_radius = CornerRadius::same(7);
        visuals.widgets.noninteractive.bg_fill = self.bg_chrome;
        visuals.widgets.noninteractive.weak_bg_fill = self.bg_chrome;
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, self.border);
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, self.text_primary);
        visuals.widgets.noninteractive.corner_radius = btn_radius;

        visuals.widgets.inactive.bg_fill = self.bg_surface;
        visuals.widgets.inactive.weak_bg_fill = if self.is_dark {
            Color32::from_rgb(38, 34, 34)
        } else {
            Color32::from_rgb(248, 249, 251)
        };
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, self.border);
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, self.text_primary);
        visuals.widgets.inactive.corner_radius = btn_radius;

        visuals.widgets.hovered.bg_fill = self.bg_hover;
        visuals.widgets.hovered.weak_bg_fill = self.bg_hover;
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, self.border_hover);
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, self.text_primary);
        visuals.widgets.hovered.corner_radius = btn_radius;

        visuals.widgets.active.bg_fill = self.bg_active;
        visuals.widgets.active.weak_bg_fill = self.bg_active;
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

        ctx.all_styles_mut(|style| {
            style.animation_time = 0.14;
            style.spacing.button_padding = Vec2::new(10.0, 5.0);
            style.interaction.tooltip_delay = 0.28;
        });
    }
}

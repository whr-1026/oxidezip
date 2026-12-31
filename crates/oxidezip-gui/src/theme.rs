//! Polished Dark (default) and Light slate-indigo themes for the OxideZip desktop client.

use egui::{Color32, CornerRadius, Stroke, Visuals};

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub is_dark: bool,
    pub bg_app: Color32,
    pub bg_panel: Color32,
    pub bg_card: Color32,
    pub bg_toolbar: Color32,
    pub bg_hover: Color32,
    pub border: Color32,
    pub accent: Color32,
    pub accent_soft: Color32,
    pub success: Color32,
    pub warning: Color32,
    pub danger: Color32,
    pub text_primary: Color32,
    pub text_muted: Color32,
    pub drop_overlay: Color32,
}

impl Palette {
    pub fn dark() -> Self {
        Self {
            is_dark: true,
            bg_app: Color32::from_rgb(15, 20, 30),
            bg_panel: Color32::from_rgb(20, 26, 39),
            bg_card: Color32::from_rgb(26, 34, 50),
            bg_toolbar: Color32::from_rgb(18, 24, 36),
            bg_hover: Color32::from_rgb(38, 49, 71),
            border: Color32::from_rgb(47, 60, 86),
            accent: Color32::from_rgb(56, 189, 248),
            accent_soft: Color32::from_rgba_unmultiplied(56, 189, 248, 34),
            success: Color32::from_rgb(52, 211, 153),
            warning: Color32::from_rgb(251, 191, 36),
            danger: Color32::from_rgb(248, 113, 113),
            text_primary: Color32::from_rgb(236, 242, 250),
            text_muted: Color32::from_rgb(148, 163, 184),
            drop_overlay: Color32::from_rgba_unmultiplied(15, 23, 42, 215),
        }
    }

    pub fn light() -> Self {
        Self {
            is_dark: false,
            bg_app: Color32::from_rgb(244, 246, 251),
            bg_panel: Color32::from_rgb(252, 253, 255),
            bg_card: Color32::from_rgb(255, 255, 255),
            bg_toolbar: Color32::from_rgb(248, 250, 253),
            bg_hover: Color32::from_rgb(228, 235, 248),
            border: Color32::from_rgb(212, 220, 234),
            accent: Color32::from_rgb(2, 132, 199),
            accent_soft: Color32::from_rgba_unmultiplied(2, 132, 199, 28),
            success: Color32::from_rgb(5, 150, 105),
            warning: Color32::from_rgb(217, 119, 6),
            danger: Color32::from_rgb(220, 38, 38),
            text_primary: Color32::from_rgb(22, 30, 46),
            text_muted: Color32::from_rgb(100, 116, 139),
            drop_overlay: Color32::from_rgba_unmultiplied(241, 245, 249, 228),
        }
    }

    pub fn apply(&self, ctx: &egui::Context) {
        let mut visuals = if self.is_dark {
            Visuals::dark()
        } else {
            Visuals::light()
        };
        visuals.dark_mode = self.is_dark;
        visuals.panel_fill = self.bg_app;
        visuals.window_fill = self.bg_card;
        visuals.extreme_bg_color = self.bg_card;
        visuals.text_edit_bg_color = Some(self.bg_card);
        visuals.override_text_color = Some(self.text_primary);
        visuals.faint_bg_color = if self.is_dark {
            Color32::from_rgb(22, 29, 43)
        } else {
            Color32::from_rgb(236, 241, 249)
        };
        visuals.window_stroke = Stroke::new(1.0, self.border);
        visuals.window_corner_radius = CornerRadius::same(10);
        visuals.widgets.noninteractive.bg_fill = self.bg_panel;
        visuals.widgets.noninteractive.weak_bg_fill = self.bg_panel;
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, self.border);
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, self.text_primary);
        visuals.widgets.inactive.bg_fill = self.bg_card;
        visuals.widgets.inactive.weak_bg_fill = self.bg_card;
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, self.border);
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, self.text_primary);
        visuals.widgets.inactive.corner_radius = CornerRadius::same(6);
        visuals.widgets.hovered.bg_fill = self.bg_hover;
        visuals.widgets.hovered.weak_bg_fill = self.bg_hover;
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, self.accent);
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, self.text_primary);
        visuals.widgets.hovered.corner_radius = CornerRadius::same(6);
        visuals.widgets.active.bg_fill = self.accent_soft;
        visuals.widgets.active.weak_bg_fill = self.accent_soft;
        visuals.widgets.active.bg_stroke = Stroke::new(1.5, self.accent);
        visuals.widgets.active.fg_stroke = Stroke::new(1.0, self.text_primary);
        visuals.widgets.active.corner_radius = CornerRadius::same(6);
        visuals.selection.bg_fill = if self.is_dark {
            Color32::from_rgba_unmultiplied(14, 165, 233, 62)
        } else {
            Color32::from_rgba_unmultiplied(2, 132, 199, 38)
        };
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

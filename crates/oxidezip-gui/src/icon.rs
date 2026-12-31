//! Embedded flagship OxideZip 1.0 icon (48×48 RGBA stored deflate-compressed for < 5 MB binary budget).

use egui::{ColorImage, IconData};
use flate2::read::DeflateDecoder;
use std::io::Read;

pub const ICON_SIZE: usize = 48;
const EXPECTED_RGBA_LEN: usize = ICON_SIZE * ICON_SIZE * 4;
const ICON_DEFLATE: &[u8] = include_bytes!("../assets/icon_48.deflate");

fn decode_icon_rgba() -> Vec<u8> {
    let mut decoder = DeflateDecoder::new(ICON_DEFLATE);
    let mut rgba = Vec::with_capacity(EXPECTED_RGBA_LEN);
    if decoder.read_to_end(&mut rgba).is_ok() && rgba.len() == EXPECTED_RGBA_LEN {
        rgba
    } else {
        vec![0u8; EXPECTED_RGBA_LEN]
    }
}

/// Build the window/taskbar `IconData` from the embedded 48×48 flagship emblem.
pub fn build_app_icon() -> IconData {
    IconData {
        rgba: decode_icon_rgba(),
        width: ICON_SIZE as u32,
        height: ICON_SIZE as u32,
    }
}

/// Build an `egui::ColorImage` texture for crisp titlebar and welcome-screen rendering.
pub fn build_logo_color_image() -> ColorImage {
    ColorImage::from_rgba_unmultiplied([ICON_SIZE, ICON_SIZE], &decode_icon_rgba())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_icon_decodes_to_exact_rgba_with_visible_pixels() {
        let icon = build_app_icon();
        assert_eq!(icon.width, ICON_SIZE as u32);
        assert_eq!(icon.height, ICON_SIZE as u32);
        assert_eq!(icon.rgba.len(), EXPECTED_RGBA_LEN);
        let opaque_pixels = icon
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[3] > 200)
            .count();
        assert!(
            opaque_pixels > ICON_SIZE * ICON_SIZE / 2,
            "expected >50% opaque icon pixels, got {opaque_pixels}"
        );
        let transparent_corners = [
            icon.rgba[3],
            icon.rgba[(ICON_SIZE - 1) * 4 + 3],
            icon.rgba[(ICON_SIZE * (ICON_SIZE - 1)) * 4 + 3],
            icon.rgba[(ICON_SIZE * ICON_SIZE - 1) * 4 + 3],
        ];
        assert!(
            transparent_corners.iter().all(|&a| a < 16),
            "expected transparent squircle corners, got {transparent_corners:?}"
        );
    }
}

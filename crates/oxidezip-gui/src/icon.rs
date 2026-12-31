//! Procedural crisp 64×64 RGBA application icon for OxideZip window titlebar and taskbar.

use egui::IconData;

/// Build the OxideZip geometric emblem icon (rounded indigo-cyan gradient badge with a crisp zipper glyph).
pub fn build_app_icon() -> IconData {
    const SIZE: usize = 64;
    let mut rgba = vec![0u8; SIZE * SIZE * 4];

    for y in 0..SIZE {
        for x in 0..SIZE {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;
            let half = SIZE as f32 * 0.5;

            // Signed distance to rounded rectangle (radius 14).
            let dx = (fx - half).abs() - (half - 14.0 - 2.0);
            let dy = (fy - half).abs() - (half - 14.0 - 2.0);
            let outside = (dx.max(0.0).hypot(dy.max(0.0))) + dx.max(dy).min(0.0) - 14.0;

            let alpha = (0.5 - outside).clamp(0.0, 1.0);
            if alpha <= 0.0 {
                continue;
            }

            // Diagonal indigo -> electric cyan background gradient.
            let t = ((fx + fy) / (SIZE as f32 * 2.0)).clamp(0.0, 1.0);
            let mut r = 49.0 * (1.0 - t) + 14.0 * t;
            let mut g = 60.0 * (1.0 - t) + 165.0 * t;
            let mut b = 195.0 * (1.0 - t) + 233.0 * t;

            // Subtle inner highlight border.
            if outside > -2.2 && outside < -0.5 {
                r = r * 0.65 + 255.0 * 0.35;
                g = g * 0.65 + 255.0 * 0.35;
                b = b * 0.65 + 255.0 * 0.35;
            }

            // White archive box silhouette & zipper teeth centered horizontally.
            let cx = fx - half;
            let in_box = cx.abs() <= 17.0 && (13.0..=51.0).contains(&fy);
            let in_box_inner = cx.abs() <= 13.0 && (17.0..=47.0).contains(&fy);
            if in_box && !in_box_inner {
                r = 248.0;
                g = 250.0;
                b = 252.0;
            }

            // Zipper teeth along center line.
            let tooth_y = fy as i32;
            if (17..=36).contains(&tooth_y) && tooth_y % 6 < 3 {
                let left_side = (tooth_y / 6) % 2 == 0;
                if (left_side && (-5.0..=0.5).contains(&cx))
                    || (!left_side && (-0.5..=5.0).contains(&cx))
                {
                    r = 248.0;
                    g = 250.0;
                    b = 252.0;
                }
            }

            // Zipper pull handle.
            let in_pull = cx.abs() <= 6.5 && (37.0..=46.0).contains(&fy);
            let in_pull_hole = cx.abs() <= 2.6 && (40.0..=43.5).contains(&fy);
            if in_pull && !in_pull_hole {
                r = 254.0;
                g = 240.0;
                b = 138.0;
            }

            let idx = (y * SIZE + x) * 4;
            rgba[idx] = r.round().clamp(0.0, 255.0) as u8;
            rgba[idx + 1] = g.round().clamp(0.0, 255.0) as u8;
            rgba[idx + 2] = b.round().clamp(0.0, 255.0) as u8;
            rgba[idx + 3] = (alpha * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    }

    IconData {
        rgba,
        width: SIZE as u32,
        height: SIZE as u32,
    }
}

//! Simple flat directory listing and search filter for the single-pane explorer.

use oxidezip_core::ArchiveEntry;
use std::collections::BTreeMap;

#[derive(Debug, Clone)]
pub struct DisplayRow {
    pub full_path: String,
    pub display_name: String,
    pub is_dir: bool,
    pub size: u64,
    pub ratio_pct: f64,
    pub encrypted: bool,
}

/// Build direct children rows inside `current_dir` (or recursive matches when `search` is non-empty).
pub fn build_rows(entries: &[ArchiveEntry], current_dir: &str, search: &str) -> Vec<DisplayRow> {
    let query = search.trim().to_ascii_lowercase();
    let mut rows: Vec<DisplayRow> = Vec::new();

    if !query.is_empty() {
        for e in entries {
            let p = e.path.trim_matches('/');
            if !p.is_empty() && p.to_ascii_lowercase().contains(&query) {
                rows.push(DisplayRow {
                    full_path: p.to_string(),
                    display_name: p.to_string(),
                    is_dir: e.is_dir,
                    size: e.size,
                    ratio_pct: e.ratio_saved_pct(),
                    encrypted: e.encrypted,
                });
            }
        }
    } else {
        let prefix = if current_dir.is_empty() {
            String::new()
        } else {
            format!("{}/", current_dir.trim_matches('/'))
        };

        let mut folders: BTreeMap<String, (u64, u64, bool)> = BTreeMap::new();
        for e in entries {
            let p = e.path.trim_matches('/');
            if p.is_empty() {
                continue;
            }
            let Some(rest) = p.strip_prefix(&prefix) else {
                continue;
            };
            if rest.is_empty() {
                continue;
            }
            if let Some((first, _)) = rest.split_once('/') {
                let agg = folders.entry(first.to_string()).or_insert((0, 0, false));
                if !e.is_dir {
                    agg.0 = agg.0.saturating_add(e.size);
                    agg.1 = agg.1.saturating_add(e.compressed_size);
                }
                agg.2 |= e.encrypted;
            } else if e.is_dir {
                folders
                    .entry(rest.to_string())
                    .or_insert((0, 0, e.encrypted));
            } else {
                rows.push(DisplayRow {
                    full_path: p.to_string(),
                    display_name: rest.to_string(),
                    is_dir: false,
                    size: e.size,
                    ratio_pct: e.ratio_saved_pct(),
                    encrypted: e.encrypted,
                });
            }
        }

        for (name, (size, packed, encrypted)) in folders {
            let full_path = if prefix.is_empty() {
                name.clone()
            } else {
                format!("{prefix}{name}")
            };
            let ratio_pct = if size == 0 {
                0.0
            } else {
                (1.0 - (packed as f64 / size as f64)) * 100.0
            };
            rows.push(DisplayRow {
                full_path,
                display_name: name,
                is_dir: true,
                size,
                ratio_pct,
                encrypted,
            });
        }
    }

    rows.sort_by(|a, b| match (a.is_dir, b.is_dir) {
        (true, false) => std::cmp::Ordering::Less,
        (false, true) => std::cmp::Ordering::Greater,
        _ => a
            .display_name
            .to_ascii_lowercase()
            .cmp(&b.display_name.to_ascii_lowercase()),
    });

    rows
}

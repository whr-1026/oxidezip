//! Flat directory listing, live filter, and multi-column sorting for the archive table.

use oxidezip_core::ArchiveEntry;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortColumn {
    Name,
    Size,
    Packed,
    Ratio,
    Modified,
    Method,
}

#[derive(Debug, Clone)]
pub struct DisplayRow {
    pub full_path: String,
    pub display_name: String,
    pub is_dir: bool,
    pub size: u64,
    pub compressed_size: u64,
    pub ratio_pct: f64,
    pub modified: Option<i64>,
    pub encrypted: bool,
    pub method: String,
}

/// Build direct children rows inside `current_dir` (or recursive matches when `filter` is non-empty).
pub fn build_rows(
    entries: &[ArchiveEntry],
    current_dir: &str,
    filter: &str,
    sort_col: SortColumn,
    ascending: bool,
) -> Vec<DisplayRow> {
    let query = filter.trim().to_ascii_lowercase();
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
                    compressed_size: e.compressed_size,
                    ratio_pct: e.ratio_saved_pct(),
                    modified: e.modified,
                    encrypted: e.encrypted,
                    method: e.method.clone(),
                });
            }
        }
    } else {
        let prefix = if current_dir.is_empty() {
            String::new()
        } else {
            format!("{}/", current_dir.trim_matches('/'))
        };

        let mut folders: BTreeMap<String, (u64, u64, Option<i64>, bool)> = BTreeMap::new();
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
                let agg = folders
                    .entry(first.to_string())
                    .or_insert((0, 0, None, false));
                if !e.is_dir {
                    agg.0 = agg.0.saturating_add(e.size);
                    agg.1 = agg.1.saturating_add(e.compressed_size);
                }
                if let Some(m) = e.modified {
                    agg.2 = Some(agg.2.map_or(m, |cur| cur.max(m)));
                }
                agg.3 |= e.encrypted;
            } else if e.is_dir {
                folders
                    .entry(rest.to_string())
                    .or_insert((0, 0, e.modified, e.encrypted));
            } else {
                rows.push(DisplayRow {
                    full_path: p.to_string(),
                    display_name: rest.to_string(),
                    is_dir: false,
                    size: e.size,
                    compressed_size: e.compressed_size,
                    ratio_pct: e.ratio_saved_pct(),
                    modified: e.modified,
                    encrypted: e.encrypted,
                    method: e.method.clone(),
                });
            }
        }

        for (name, (size, packed, modified, encrypted)) in folders {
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
                compressed_size: packed,
                ratio_pct,
                modified,
                encrypted,
                method: String::new(),
            });
        }
    }

    rows.sort_by(|a, b| {
        match (a.is_dir, b.is_dir) {
            (true, false) => return std::cmp::Ordering::Less,
            (false, true) => return std::cmp::Ordering::Greater,
            _ => {}
        }
        let ord = match sort_col {
            SortColumn::Name => a
                .display_name
                .to_ascii_lowercase()
                .cmp(&b.display_name.to_ascii_lowercase()),
            SortColumn::Size => a.size.cmp(&b.size),
            SortColumn::Packed => a.compressed_size.cmp(&b.compressed_size),
            SortColumn::Ratio => a
                .ratio_pct
                .partial_cmp(&b.ratio_pct)
                .unwrap_or(std::cmp::Ordering::Equal),
            SortColumn::Modified => a.modified.cmp(&b.modified),
            SortColumn::Method => a.method.cmp(&b.method),
        };
        if ascending {
            ord
        } else {
            ord.reverse()
        }
    });

    rows
}

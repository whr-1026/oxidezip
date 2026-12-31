//! Virtual directory tree, breadcrumb parsing, search filtering, and sortable table rows.

use oxidezip_core::ArchiveEntry;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortColumn {
    Name,
    Size,
    Packed,
    Ratio,
    Modified,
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
}

/// Collect sorted unique folder paths for the left navigation tree (empty string = root).
pub fn collect_folders(entries: &[ArchiveEntry]) -> Vec<String> {
    let mut set = BTreeSet::new();
    set.insert(String::new());
    for e in entries {
        let trimmed = e.path.trim_matches('/');
        if trimmed.is_empty() {
            continue;
        }
        let parts: Vec<&str> = trimmed.split('/').collect();
        let depth = if e.is_dir {
            parts.len()
        } else {
            parts.len().saturating_sub(1)
        };
        let mut accum = String::new();
        for p in parts.iter().take(depth) {
            if !accum.is_empty() {
                accum.push('/');
            }
            accum.push_str(p);
            set.insert(accum.clone());
        }
    }
    set.into_iter().collect()
}

/// Build direct children rows inside `current_dir` (or recursive matches when `search` is non-empty).
pub fn build_rows(
    entries: &[ArchiveEntry],
    current_dir: &str,
    search: &str,
    sort_col: SortColumn,
    ascending: bool,
) -> Vec<DisplayRow> {
    let query = search.trim().to_ascii_lowercase();
    let mut rows: Vec<DisplayRow> = Vec::new();

    if !query.is_empty() {
        for e in entries {
            let p = e.path.trim_matches('/');
            if p.is_empty() {
                continue;
            }
            if p.to_ascii_lowercase().contains(&query) {
                rows.push(DisplayRow {
                    full_path: p.to_string(),
                    display_name: p.to_string(),
                    is_dir: e.is_dir,
                    size: e.size,
                    compressed_size: e.compressed_size,
                    ratio_pct: e.ratio_saved_pct(),
                    modified: e.modified,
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
                agg.3 |= e.encrypted;
                if let Some(m) = e.modified {
                    agg.2 = Some(agg.2.map_or(m, |cur| cur.max(m)));
                }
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
            });
        }
    }

    rows.sort_by(|a, b| {
        // Keep folders grouped before files.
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
        };
        if ascending {
            ord
        } else {
            ord.reverse()
        }
    });

    rows
}

/// Format a file extension badge label for clean visual scanning in the table.
pub fn file_badge(name: &str, is_dir: bool) -> &'static str {
    if is_dir {
        return "DIR";
    }
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".rs")
        || lower.ends_with(".py")
        || lower.ends_with(".js")
        || lower.ends_with(".ts")
    {
        "CODE"
    } else if lower.ends_with(".md") || lower.ends_with(".txt") || lower.ends_with(".log") {
        "TXT"
    } else if lower.ends_with(".json")
        || lower.ends_with(".toml")
        || lower.ends_with(".yaml")
        || lower.ends_with(".yml")
        || lower.ends_with(".xml")
    {
        "CFG"
    } else if lower.ends_with(".png")
        || lower.ends_with(".jpg")
        || lower.ends_with(".jpeg")
        || lower.ends_with(".webp")
        || lower.ends_with(".svg")
    {
        "IMG"
    } else if lower.ends_with(".zip")
        || lower.ends_with(".7z")
        || lower.ends_with(".oxz")
        || lower.ends_with(".gz")
        || lower.ends_with(".zst")
    {
        "ARC"
    } else if lower.ends_with(".exe") || lower.ends_with(".dll") || lower.ends_with(".bin") {
        "BIN"
    } else {
        "FILE"
    }
}

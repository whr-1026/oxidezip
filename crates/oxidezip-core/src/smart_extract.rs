use crate::format::ArchiveFormat;
use crate::security::normalize_entry_path;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// Decide the effective extraction root directory.
///
/// When `smart` is enabled:
/// - If all entries share at most 1 top-level path segment (already wrapped in a folder, or a single file),
///   extract directly into `dest` to avoid creating `folder/folder/`.
/// - If entries have 2 or more distinct top-level segments, create `dest/<archive_stem>/` automatically
///   to avoid polluting the destination directory.
pub fn determine_extract_root(
    dest: &Path,
    archive_path: &Path,
    entry_paths: &[String],
    smart: bool,
) -> PathBuf {
    if !smart {
        return dest.to_path_buf();
    }

    let mut top_levels = BTreeSet::new();
    for raw in entry_paths {
        let norm = normalize_entry_path(raw);
        if norm.is_empty() {
            continue;
        }
        if let Some(first) = norm.split('/').next() {
            if !first.is_empty() && first != "." {
                top_levels.insert(first.to_string());
                if top_levels.len() > 1 {
                    let stem = ArchiveFormat::strip_archive_extension(archive_path);
                    return dest.join(stem);
                }
            }
        }
    }

    dest.to_path_buf()
}

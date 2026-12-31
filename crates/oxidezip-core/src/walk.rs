use crate::error::Result;
use globset::{Glob, GlobSet, GlobSetBuilder};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;
use walkdir::WalkDir;

/// A single filesystem file or directory queued for archiving.
#[derive(Debug, Clone)]
pub struct InputEntry {
    pub disk_path: PathBuf,
    pub archive_path: String,
    pub is_dir: bool,
    pub size: u64,
    pub modified: Option<i64>,
}

fn build_exclude_set(patterns: &[String]) -> Result<Option<GlobSet>> {
    if patterns.is_empty() {
        return Ok(None);
    }
    let mut builder = GlobSetBuilder::new();
    for pat in patterns {
        let trimmed = pat.trim();
        if trimmed.is_empty() {
            continue;
        }
        let glob = Glob::new(trimmed).map_err(|e| {
            crate::error::OxideError::Archive(format!("Invalid glob '{trimmed}': {e}"))
        })?;
        builder.add(glob);
    }
    let set = builder.build().map_err(|e| {
        crate::error::OxideError::Archive(format!("Failed to build exclude set: {e}"))
    })?;
    Ok(Some(set))
}

fn is_excluded(set: &Option<GlobSet>, archive_path: &str) -> bool {
    let Some(gs) = set else {
        return false;
    };
    if gs.is_match(archive_path) {
        return true;
    }
    if let Some(name) = Path::new(archive_path).file_name() {
        if gs.is_match(name) {
            return true;
        }
    }
    false
}

fn modified_unix(meta: &std::fs::Metadata) -> Option<i64> {
    meta.modified().ok().and_then(|t| {
        t.duration_since(UNIX_EPOCH)
            .ok()
            .map(|d| d.as_secs() as i64)
    })
}

/// Recursively collect files and directories to compress, applying exclude globs and
/// normalizing all archive paths to forward slashes (`/`).
pub fn collect_inputs(
    inputs: &[PathBuf],
    exclude_patterns: &[String],
    preserve_root_dir: bool,
    follow_symlinks: bool,
) -> Result<Vec<InputEntry>> {
    let excludes = build_exclude_set(exclude_patterns)?;
    let mut entries = Vec::new();

    for input in inputs {
        if !input.exists() {
            return Err(crate::error::OxideError::Io(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                format!("Input path not found: {}", input.display()),
            )));
        }

        let meta = std::fs::metadata(input)?;
        if meta.is_file() {
            let name = input
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "file".to_string());
            if !is_excluded(&excludes, &name) {
                entries.push(InputEntry {
                    disk_path: input.clone(),
                    archive_path: name,
                    is_dir: false,
                    size: meta.len(),
                    modified: modified_unix(&meta),
                });
            }
            continue;
        }

        let root_name = input
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .filter(|s| !s.is_empty());

        for item in WalkDir::new(input)
            .follow_links(follow_symlinks)
            .sort_by_file_name()
        {
            let dent = item
                .map_err(|e| crate::error::OxideError::Io(std::io::Error::other(e.to_string())))?;
            let path = dent.path();
            let rel = path.strip_prefix(input).unwrap_or(path);
            let rel_str = rel
                .components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/");

            let archive_path = match (&root_name, preserve_root_dir, rel_str.is_empty()) {
                (Some(root), true, true) => root.clone(),
                (Some(root), true, false) => format!("{root}/{rel_str}"),
                (_, false, true) => continue,
                (_, false, false) => rel_str,
                (None, true, true) => continue,
                (None, true, false) => rel_str,
            };

            if is_excluded(&excludes, &archive_path) {
                continue;
            }

            let dmeta = if follow_symlinks {
                std::fs::metadata(path)?
            } else {
                std::fs::symlink_metadata(path)?
            };
            entries.push(InputEntry {
                disk_path: path.to_path_buf(),
                archive_path,
                is_dir: dmeta.is_dir(),
                size: if dmeta.is_dir() { 0 } else { dmeta.len() },
                modified: modified_unix(&dmeta),
            });
        }
    }

    Ok(entries)
}

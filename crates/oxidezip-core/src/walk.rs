use crate::error::Result;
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

/// Minimal pure-Rust glob matcher supporting `*`, `?`, and `**` (case-sensitive ASCII/UTF-8).
fn glob_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let mut star_p: Option<usize> = None;
    let mut star_t = 0usize;
    let mut star_is_double = false;

    while ti < t.len() {
        if pi < p.len() && p[pi] == '*' {
            let is_double = pi + 1 < p.len() && p[pi + 1] == '*';
            star_p = Some(if is_double { pi + 2 } else { pi + 1 });
            star_t = ti;
            star_is_double = is_double;
            pi = if is_double { pi + 2 } else { pi + 1 };
        } else if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if let Some(sp) = star_p {
            // Single `*` does not match path separator `/`; `**` matches anything.
            if !star_is_double && t[star_t] == '/' {
                return false;
            }
            star_t += 1;
            ti = star_t;
            pi = sp;
        } else {
            return false;
        }
    }

    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

fn is_excluded(patterns: &[String], archive_path: &str) -> bool {
    if patterns.is_empty() {
        return false;
    }
    let norm = archive_path.replace('\\', "/");
    let file_name = Path::new(&norm)
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();

    for raw in patterns {
        let pat = raw.trim().replace('\\', "/");
        if pat.is_empty() {
            continue;
        }
        if glob_match(&pat, &norm) || (!file_name.is_empty() && glob_match(&pat, &file_name)) {
            return true;
        }
    }
    false
}

fn modified_unix(modified: Option<std::time::SystemTime>) -> Option<i64> {
    modified.and_then(|t| {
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
            if !is_excluded(exclude_patterns, &name) {
                entries.push(InputEntry {
                    disk_path: input.clone(),
                    archive_path: name,
                    is_dir: false,
                    size: meta.len(),
                    modified: modified_unix(meta.modified().ok()),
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

            if is_excluded(exclude_patterns, &archive_path) {
                continue;
            }

            let dmeta = dent
                .metadata()
                .map_err(|e| crate::error::OxideError::Io(std::io::Error::other(e.to_string())))?;
            entries.push(InputEntry {
                disk_path: path.to_path_buf(),
                archive_path,
                is_dir: dmeta.is_dir(),
                size: if dmeta.is_dir() { 0 } else { dmeta.len() },
                modified: modified_unix(dmeta.modified().ok()),
            });
        }
    }

    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glob_matcher_basic_and_double_star() {
        assert!(glob_match("*.tmp", "cache.tmp"));
        assert!(!glob_match("*.tmp", "a/b/cache.tmp"));
        assert!(glob_match("target/**", "target/release/app.exe"));
        assert!(glob_match("file?.rs", "file1.rs"));
        assert!(!glob_match("file?.rs", "file12.rs"));
        assert!(is_excluded(&["*.tmp".to_string()], "nested/dir/foo.tmp"));
        assert!(!is_excluded(&["*.tmp".to_string()], "nested/dir/foo.rs"));
    }
}

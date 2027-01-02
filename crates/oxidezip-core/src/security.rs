use crate::error::{OxideError, Result};
use crate::options::{CancelToken, OverwritePolicy};
use std::collections::HashSet;
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

/// Normalize an archive entry path to forward slashes and strip redundant `./`.
pub fn normalize_entry_path(raw: &str) -> String {
    let mut s = raw.replace('\\', "/");
    while s.starts_with("./") {
        s = s[2..].to_string();
    }
    s.trim_end_matches('/').to_string()
}

/// Return true if a path segment is a reserved Windows DOS device name (`CON`, `PRN`, `AUX`, `NUL`,
/// `COM1`..`COM9`, `LPT1`..`LPT9`), optionally followed by spaces, dots, or an extension.
fn is_windows_reserved_name(segment: &str) -> bool {
    let trimmed = segment.trim_end_matches(['.', ' ']);
    let stem = trimmed.split('.').next().unwrap_or(trimmed);
    let upper = stem.to_ascii_uppercase();
    matches!(
        upper.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

/// Strictly validate and sanitize an archive entry path to prevent Zip Slip, NTFS ADS,
/// and Windows reserved device name attacks.
///
/// Rejects NUL bytes, Windows drive prefixes, rooted paths, `..` parent traversal,
/// colons inside path segments (NTFS Alternate Data Streams), and reserved DOS device names.
pub fn sanitize_archive_path(raw: &str) -> Result<PathBuf> {
    if raw.contains('\0') {
        return Err(OxideError::PathTraversal(raw.to_string()));
    }

    let replaced = raw.replace('\\', "/");
    // Reject obvious Windows drive letters like `C:/foo` or `C:foo` even on Unix hosts.
    let bytes = replaced.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return Err(OxideError::PathTraversal(raw.to_string()));
    }
    if replaced.starts_with('/') {
        return Err(OxideError::PathTraversal(raw.to_string()));
    }

    let mut clean = PathBuf::new();
    for comp in Path::new(&replaced).components() {
        match comp {
            Component::Normal(seg) => {
                let s = seg.to_string_lossy();
                if s.contains('\0') || s.contains(':') || is_windows_reserved_name(&s) {
                    return Err(OxideError::PathTraversal(raw.to_string()));
                }
                clean.push(seg);
            }
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(OxideError::PathTraversal(raw.to_string()));
            }
        }
    }

    Ok(clean)
}

/// Strip `count` leading normal components from a sanitized relative path.
pub fn strip_leading_components(rel: &Path, count: usize) -> Option<PathBuf> {
    if count == 0 {
        return Some(rel.to_path_buf());
    }
    let mut parts = rel.components();
    for _ in 0..count {
        parts.next()?;
    }
    let stripped: PathBuf = parts.collect();
    if stripped.as_os_str().is_empty() {
        None
    } else {
        Some(stripped)
    }
}

/// Join a relative sanitized path onto `root` using a pre-canonicalized `canon_root`
/// and ensure no existing ancestor symlink escapes `root`.
pub fn resolve_safe_destination_with_canon(
    root: &Path,
    canon_root: &Path,
    rel: &Path,
) -> Result<PathBuf> {
    let target = root.join(rel);
    if !root.exists() {
        return Ok(target);
    }

    let mut ancestor = target.as_path();
    while !ancestor.exists() {
        match ancestor.parent() {
            Some(p) => ancestor = p,
            None => break,
        }
    }

    if ancestor.exists() {
        if ancestor == root {
            return Ok(target);
        }
        let canon_ancestor = std::fs::canonicalize(ancestor)?;
        if !canon_ancestor.starts_with(canon_root) {
            return Err(OxideError::PathTraversal(format!(
                "symlink escape detected for {}",
                rel.display()
            )));
        }
    }

    Ok(target)
}

/// Join a relative sanitized path onto `root` and ensure no existing ancestor symlink escapes `root`.
pub fn resolve_safe_destination(root: &Path, rel: &Path) -> Result<PathBuf> {
    let target = root.join(rel);
    if !root.exists() {
        return Ok(target);
    }
    let canon_root = std::fs::canonicalize(root)?;
    resolve_safe_destination_with_canon(root, &canon_root, rel)
}

/// Fast path-safety and overwrite cache eliminating redundant NTFS `canonicalize`/`exists`
/// syscalls during extraction while keeping full symlink-escape protection.
pub struct SafePathCache {
    root: PathBuf,
    canon_root: PathBuf,
    root_is_fresh: bool,
    verified_dirs: HashSet<PathBuf>,
    seen_files: HashSet<PathBuf>,
}

impl SafePathCache {
    /// Create a cache for extraction root `root`.
    /// Callers MUST capture `let root_is_fresh = !root.exists();` *before* calling `create_dir_all(&root)`.
    pub fn new(root: &Path, root_is_fresh: bool) -> Result<Self> {
        let canon_root = std::fs::canonicalize(root)?;
        let mut verified_dirs = HashSet::new();
        verified_dirs.insert(root.to_path_buf());
        Ok(Self {
            root: root.to_path_buf(),
            canon_root,
            root_is_fresh,
            verified_dirs,
            seen_files: HashSet::new(),
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Resolve a pre-sanitized relative path safely within `root`.
    pub fn resolve_safe(&mut self, rel: &Path) -> Result<PathBuf> {
        if self.root_is_fresh {
            return Ok(self.root.join(rel));
        }
        let target = self.root.join(rel);
        if !target.exists() {
            if let Some(parent) = target.parent() {
                if self.verified_dirs.contains(parent) {
                    return Ok(target);
                }
            }
        }
        let resolved = resolve_safe_destination_with_canon(&self.root, &self.canon_root, rel)?;
        if let Some(parent) = resolved.parent() {
            if parent.exists() {
                self.verified_dirs.insert(parent.to_path_buf());
            }
        }
        Ok(resolved)
    }

    /// Apply overwrite policy using the fresh-root fast path when no duplicate entry exists.
    pub fn resolve_overwrite(
        &mut self,
        target: &Path,
        policy: OverwritePolicy,
    ) -> Result<Option<PathBuf>> {
        if self.root_is_fresh && self.seen_files.insert(target.to_path_buf()) {
            return Ok(Some(target.to_path_buf()));
        }
        resolve_overwrite_path(target, policy)
    }
}

/// Apply the configured overwrite policy to a destination file path.
/// Returns `Ok(None)` when the file should be skipped.
pub fn resolve_overwrite_path(path: &Path, policy: OverwritePolicy) -> Result<Option<PathBuf>> {
    if !path.exists() {
        return Ok(Some(path.to_path_buf()));
    }
    match policy {
        OverwritePolicy::Overwrite => {
            if path.is_file() {
                if let Ok(meta) = std::fs::metadata(path) {
                    let mut perms = meta.permissions();
                    if perms.readonly() {
                        #[cfg(windows)]
                        #[allow(clippy::permissions_set_readonly_false)]
                        {
                            perms.set_readonly(false);
                        }
                        #[cfg(unix)]
                        {
                            use std::os::unix::fs::PermissionsExt;
                            perms.set_mode(perms.mode() | 0o200);
                        }
                        let _ = std::fs::set_permissions(path, perms);
                    }
                }
            }
            Ok(Some(path.to_path_buf()))
        }
        OverwritePolicy::Skip => Ok(None),
        OverwritePolicy::Fail => Err(OxideError::FileExists(path.to_path_buf())),
        OverwritePolicy::Rename => {
            let parent = path.parent().unwrap_or_else(|| Path::new("."));
            let stem = path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            let ext = path
                .extension()
                .map(|e| format!(".{}", e.to_string_lossy()))
                .unwrap_or_default();
            for n in 1..=100_000u32 {
                let candidate = parent.join(format!("{stem} ({n}){ext}"));
                if !candidate.exists() {
                    return Ok(Some(candidate));
                }
            }
            Err(OxideError::FileExists(path.to_path_buf()))
        }
    }
}

/// Shared cumulative extraction byte budget (anti Zip-Bomb guard).
#[derive(Debug, Clone)]
pub struct BudgetTracker {
    limit: u64,
    used: Arc<AtomicU64>,
}

impl BudgetTracker {
    pub fn new(limit: u64) -> Self {
        Self {
            limit,
            used: Arc::new(AtomicU64::new(0)),
        }
    }

    pub fn consume(&self, amount: u64) -> Result<u64> {
        loop {
            let current = self.used.load(Ordering::Relaxed);
            let next = current.saturating_add(amount);
            if next > self.limit {
                return Err(OxideError::ZipBombDetected {
                    limit: self.limit,
                    attempted: next,
                });
            }
            if self
                .used
                .compare_exchange_weak(current, next, Ordering::SeqCst, Ordering::Relaxed)
                .is_ok()
            {
                return Ok(next);
            }
        }
    }

    pub fn total_used(&self) -> u64 {
        self.used.load(Ordering::Relaxed)
    }

    pub fn limit(&self) -> u64 {
        self.limit
    }
}

/// Writer wrapper that enforces the global Zip-Bomb byte limit and cooperative cancellation.
pub struct LimitedWriter<W: Write> {
    inner: W,
    budget: BudgetTracker,
    cancel: CancelToken,
    local_written: u64,
}

impl<W: Write> LimitedWriter<W> {
    pub fn new(inner: W, budget: BudgetTracker, cancel: CancelToken) -> Self {
        Self {
            inner,
            budget,
            cancel,
            local_written: 0,
        }
    }

    pub fn bytes_written(&self) -> u64 {
        self.local_written
    }

    pub fn into_inner(self) -> W {
        self.inner
    }
}

impl<W: Write> Write for LimitedWriter<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.cancel.is_cancelled() {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                OxideError::Cancelled,
            ));
        }
        self.budget
            .consume(buf.len() as u64)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        let n = self.inner.write(buf)?;
        self.local_written = self.local_written.saturating_add(n as u64);
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

/// Convert an `io::Error` wrapping an `OxideError` back into the strongly typed `OxideError`.
pub fn unwrap_io_oxide_error(err: io::Error) -> OxideError {
    if let Some(inner) = err.get_ref().and_then(|e| e.downcast_ref::<OxideError>()) {
        match inner {
            OxideError::Cancelled => return OxideError::Cancelled,
            OxideError::ZipBombDetected { limit, attempted } => {
                return OxideError::ZipBombDetected {
                    limit: *limit,
                    attempted: *attempted,
                };
            }
            OxideError::PathTraversal(p) => return OxideError::PathTraversal(p.clone()),
            _ => {}
        }
    }
    OxideError::Io(err)
}

/// Copy from `reader` to `writer` reusing a caller-provided buffer while enforcing budget and cancellation limits.
pub fn copy_limited_with_buf<R: io::Read + ?Sized, W: Write>(
    reader: &mut R,
    writer: &mut W,
    buf: &mut [u8],
    budget: &BudgetTracker,
    cancel: &CancelToken,
) -> Result<u64> {
    let mut total = 0u64;
    loop {
        cancel.check()?;
        let n = reader.read(buf)?;
        if n == 0 {
            break;
        }
        budget.consume(n as u64)?;
        writer.write_all(&buf[..n])?;
        total = total.saturating_add(n as u64);
    }
    Ok(total)
}

/// Copy from `reader` to `writer` using a 64 KiB buffer while enforcing budget and cancellation limits.
pub fn copy_limited<R: io::Read + ?Sized, W: Write>(
    reader: &mut R,
    writer: &mut W,
    budget: &BudgetTracker,
    cancel: &CancelToken,
) -> Result<u64> {
    let mut buf = vec![0u8; 64 * 1024];
    copy_limited_with_buf(reader, writer, &mut buf, budget, cancel)
}

/// Strip Windows verbatim path prefixes (`\\?\UNC\` / `\\?\`) so canonicalized paths stay readable.
pub fn strip_verbatim_prefix(path: &Path) -> PathBuf {
    let s = path.to_string_lossy();
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{rest}"))
    } else if let Some(rest) = s.strip_prefix(r"\\?\") {
        PathBuf::from(rest)
    } else {
        path.to_path_buf()
    }
}

/// Return a guaranteed-existing user directory fallback (`Downloads` -> `Desktop` -> `HOME` -> `cwd` -> `temp`).
pub fn fallback_user_dir() -> PathBuf {
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from);
    if let Some(ref h) = home {
        let downloads = h.join("Downloads");
        if downloads.is_dir() {
            return downloads;
        }
        let desktop = h.join("Desktop");
        if desktop.is_dir() {
            return desktop;
        }
        if h.is_dir() {
            return h.clone();
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        if cwd.is_dir() {
            return cwd;
        }
    }
    std::env::temp_dir()
}

/// Resolve a guaranteed-existing default extraction directory for `archive`.
/// Prefers the archive's real parent directory; falls back to `Downloads`/`Desktop`/etc. if missing.
pub fn default_extract_dir(archive: &Path) -> PathBuf {
    let resolved = if archive.exists() {
        std::fs::canonicalize(archive)
            .map(|p| strip_verbatim_prefix(&p))
            .unwrap_or_else(|_| archive.to_path_buf())
    } else {
        strip_verbatim_prefix(archive)
    };
    if let Some(parent) = resolved.parent() {
        if !parent.as_os_str().is_empty() && parent.is_dir() {
            return parent.to_path_buf();
        }
    }
    fallback_user_dir()
}

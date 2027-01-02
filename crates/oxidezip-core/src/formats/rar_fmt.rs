//! Pure-MIT, full-security RAR (RAR4 & RAR5) read-only support via native OS `bsdtar` (libarchive).
//!
//! Never lets `bsdtar` write directly to disk. Instead, streams `bsdtar -cf - --format=pax @<archive>`
//! into OxideZip's own `tar_fmt` helpers so every entry receives full Zip Slip, NTFS ADS,
//! reserved DOS name, symlink-skip, overwrite-policy, and Zip Bomb protection.

use crate::error::{OxideError, Result};
use crate::format::ArchiveFormat;
use crate::formats::tar_fmt;
use crate::options::{
    ArchiveEntry, CancelToken, ExtractOptions, OperationSummary, ProgressCallback, TestResult,
};
use crate::smart_extract::determine_extract_root;
use std::ffi::OsString;
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{ChildStdout, Command, Stdio};
use std::sync::OnceLock;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn apply_no_window(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    {
        let _ = cmd;
    }
}

fn is_bsdtar(bin: &Path) -> bool {
    let mut cmd = Command::new(bin);
    cmd.arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    apply_no_window(&mut cmd);

    let Ok(out) = cmd.output() else {
        return false;
    };
    if !out.status.success() {
        return false;
    }
    let stdout = String::from_utf8_lossy(&out.stdout).to_ascii_lowercase();
    let stderr = String::from_utf8_lossy(&out.stderr).to_ascii_lowercase();
    stdout.contains("bsdtar")
        || stdout.contains("libarchive")
        || stderr.contains("bsdtar")
        || stderr.contains("libarchive")
}

/// Locate a libarchive-backed `bsdtar` executable on the host system (cached once per process).
pub fn find_bsdtar() -> Result<&'static Path> {
    static CACHED: OnceLock<Option<PathBuf>> = OnceLock::new();
    let found = CACHED.get_or_init(|| {
        #[cfg(windows)]
        let candidates: Vec<PathBuf> = {
            let sys_root = std::env::var_os("SystemRoot")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
            vec![
                sys_root.join(r"System32\tar.exe"),
                PathBuf::from("bsdtar"),
                PathBuf::from("tar"),
            ]
        };

        #[cfg(not(windows))]
        let candidates: Vec<PathBuf> = vec![PathBuf::from("bsdtar"), PathBuf::from("tar")];

        candidates.into_iter().find(|p| is_bsdtar(p))
    });

    found.as_deref().ok_or_else(|| {
        #[cfg(windows)]
        let msg = "RAR decoding requires Windows built-in tar.exe (libarchive) or bsdtar in PATH";
        #[cfg(not(windows))]
        let msg =
            "RAR decoding requires bsdtar (install libarchive-tools on Linux; built-in on macOS)";
        OxideError::UnsupportedFormat(msg.to_string())
    })
}

fn with_bsdtar_pax_stream<T, F>(archive: &Path, allow_early_stop: bool, f: F) -> Result<T>
where
    F: FnOnce(BufReader<ChildStdout>) -> Result<T>,
{
    // Verify the file exists and is readable first so callers receive standard OxideError::Io.
    drop(File::open(archive)?);
    let bsdtar = find_bsdtar()?;

    let mut at_arg = OsString::from("@");
    at_arg.push(archive.as_os_str());

    let mut cmd = Command::new(bsdtar);
    cmd.args(["-cf", "-", "--format=pax"])
        .arg(&at_arg)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    apply_no_window(&mut cmd);

    let mut child = cmd
        .spawn()
        .map_err(|e| OxideError::Archive(format!("Failed to launch bsdtar for RAR decode: {e}")))?;

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| OxideError::Archive("Failed to capture bsdtar stdout pipe".to_string()))?;
    let mut stderr = child
        .stderr
        .take()
        .ok_or_else(|| OxideError::Archive("Failed to capture bsdtar stderr pipe".to_string()))?;

    let stderr_handle = std::thread::spawn(move || {
        let mut buf = String::new();
        let _ = stderr.read_to_string(&mut buf);
        buf
    });

    let op_res = {
        let reader = BufReader::with_capacity(256 * 1024, stdout);
        f(reader)
    };

    // Preserve security / cancellation errors before inspecting child exit status.
    if matches!(
        &op_res,
        Err(OxideError::PathTraversal(_)
            | OxideError::ZipBombDetected { .. }
            | OxideError::TooManyEntries { .. }
            | OxideError::Cancelled
            | OxideError::FileExists(_))
    ) {
        let _ = child.kill();
        let _ = child.wait();
        let _ = stderr_handle.join();
        return op_res;
    }

    if allow_early_stop && op_res.is_ok() {
        let _ = child.kill();
        let _ = child.wait();
        let _ = stderr_handle.join();
        return op_res;
    }

    let status = child.wait()?;
    let stderr_text = stderr_handle.join().unwrap_or_default();

    if !status.success() {
        let lower = stderr_text.to_ascii_lowercase();
        if lower.contains("passphrase") || lower.contains("encrypted") || lower.contains("password")
        {
            return Err(OxideError::PasswordRequired);
        }
        let detail = stderr_text.trim();
        return Err(OxideError::Archive(if detail.is_empty() {
            format!("RAR decode failed (exit {status})")
        } else {
            format!("RAR decode failed: {detail}")
        }));
    }

    op_res
}

pub fn list(archive: &Path) -> Result<Vec<ArchiveEntry>> {
    with_bsdtar_pax_stream(archive, false, |r| {
        tar_fmt::list_from_reader(ArchiveFormat::Rar, r)
    })
}

#[allow(clippy::too_many_arguments)]
pub fn extract_selected(
    archive: &Path,
    selected: Option<&[String]>,
    flatten: bool,
    dest: &Path,
    options: &ExtractOptions,
    progress: Option<ProgressCallback>,
    cancel: &CancelToken,
) -> Result<OperationSummary> {
    let root = if selected.is_none() && options.smart_extract {
        let listed = list(archive)?;
        let paths: Vec<String> = listed.into_iter().map(|e| e.path).collect();
        determine_extract_root(dest, archive, &paths, true)
    } else {
        dest.to_path_buf()
    };
    with_bsdtar_pax_stream(archive, false, |r| {
        tar_fmt::extract_selected_from_reader(
            ArchiveFormat::Rar,
            archive,
            &root,
            r,
            selected,
            flatten,
            options,
            progress,
            cancel,
        )
    })
}

pub fn extract(
    archive: &Path,
    dest: &Path,
    options: &ExtractOptions,
    progress: Option<ProgressCallback>,
    cancel: &CancelToken,
) -> Result<OperationSummary> {
    extract_selected(archive, None, false, dest, options, progress, cancel)
}

pub fn test_archive(archive: &Path, cancel: &CancelToken) -> Result<TestResult> {
    with_bsdtar_pax_stream(archive, false, |r| {
        tar_fmt::test_from_reader(ArchiveFormat::Rar, r, cancel)
    })
}

pub fn read_entry_bytes(archive: &Path, entry_path: &str, max_bytes: usize) -> Result<Vec<u8>> {
    with_bsdtar_pax_stream(archive, true, |r| {
        tar_fmt::read_entry_from_reader(r, entry_path, max_bytes)
    })
}

# Changelog

All notable changes to OxideZip are documented in this file.

## [0.4.0] - 2026-12-31

### Performance & Competitive Advantages
- **Multi-core parallel ZIP compression & extraction** (`ZipFileBuilder` + `PreparedZipFile` bounded batching for unencrypted ZIP; `par_chunks` bounded worker pool with up to 8 threads for parallel ZIP extraction).
- **SIMD `zlib-rs` backend** for `flate2` and `zip` (`opt-level = 2` on `zlib-rs` while keeping global `opt-level = "z"` so `oxidezip-gui.exe` stays strictly `< 5 MB` at **`4.65 MiB / 4,878,848 B`**).
- **High-Speed Archiving (Auto-Store incompressible extensions)**: automatically stores known media/archive formats (`.jpg/.png/.mp4/.webp/.zip/.7z/.rar/.gz/.zst/...`), enabled by default in Core, CLI (`--no-auto-store` to opt out), and GUI Compress dialog.
- **Cross-file parallel chunk batching for `.oxz`** + `BufWriter` + non-overlapping `extend_from_within` match copy acceleration + O(1) `list()` (skips whole-archive hash scan while keeping per-chunk BLAKE3 verification on extract and full-archive check on `test_archive`).
- **Cached canonical root check & reusable 64 KiB `copy_limited_with_buf` buffer** eliminating redundant NTFS syscalls and per-file allocations across ZIP, OXZ, 7Z, and TAR.
- **Measured speedup on 32-core Windows 11 PC**:
  - Mixed 36.78 MiB corpus: `.zip Deflate L6` compress **390.3 ms → 92.5 ms (4.2× faster than v0.3.0, 3.29× faster than Bandizip 7.42)**; `.zip Zstd L3` compress **77.1 ms (477.3 MB/s, 3.95× faster than Bandizip 7.42)**.
  - Pure text/source 25.07 MiB corpus (zero auto-store): `.zip Deflate L6` compress **54.1 ms (463.5 MB/s, 3.74× faster than Bandizip 7.42)**, extract **242.1 ms** (faster than Bandizip 7.42's 247.8 ms).

### Functional Completeness & Usability
- **Single-pass streaming selective extraction** (`extract_entries` & `extract_single_entry` rewritten to stream directly through each format handler, removing the O(N×M) reopen loop and 512 MiB RAM limit).
- **1-click headless Explorer actions** (`oxidezip-gui.exe --smart-extract`, `--quick-zip`, `--quick-oxz`, plus `--no-reveal` for testing) registered via `scripts/install-context-menu.ps1` (`OxideZipSmartExtract` on 16 archive extensions, `OxideZipQuickZip` on files & directories).
- **Batch multi-archive drop**: dropping multiple archives onto OxideZip triggers automatic batch smart-extraction.
- **Safe "用默认程序打开"**: extracts non-executable files to a tracked temp dir (blocks `.exe/.bat/.cmd/.ps1/.js/.msi/...`) and cleans up temp directories on archive switch / exit (`Drop`).
- **Read-only overwrite fix**: `OverwritePolicy::Overwrite` clears read-only attributes on existing destination files cleanly.
- **Keyboard polish**: added `Enter` (open folder / preview file) and `Escape` (close active modal / clear filter).

## [0.3.0] - 2026-12-31

### Added & Redesigned
- **Utilitarian Minimalist UI (NanaZip / 7-Zip / Bandizip style)**:
  - Default **Windows 11 Fluent Neutral Light** theme (`#F3F3F3` chrome, `#FFFFFF` file list, `#0067C0` restrained accent) + optional neutral Dark theme.
  - Replaced empty marketing card with a clean functional workspace, flat 38px toolbar (`打开`, `新建压缩`, `追加`, `解压`, `智能解压`, `测试`, `删除`, `转换`, `信息/哈希`), clickable breadcrumb address bar, and dense fixed-width sortable multi-select file table.
  - Added keyboard shortcuts: `Ctrl+O`, `Ctrl+N`, `Ctrl+E`, `Ctrl+T`, `Ctrl+A`, `Backspace`, `F3`, `Delete`.
- **Complete Archiver Feature Set (`oxidezip-core`, `oxidezip-cli`, `oxidezip-gui`)**:
  - Multi-selection & **Selective Extraction** (`extract_entries`).
  - Atomic **Append Files/Folders** (`add_entries`) and **Delete Entries** (`delete_entries`).
  - **Format Conversion** (`convert_archive`: e.g. `.zip` ↔ `.oxz` ↔ `.7z` ↔ `.tar.zst`).
  - **Split Volumes & Auto-Join** (`.001/.002/...` via `split_file`, `detect_volume_set`, `join_volumes`, transparent opening in GUI, and `--split-mb` in CLI).
  - **Hash Calculator & Verifier** (`CRC32`, `SHA-256`, `BLAKE3` single-pass streaming + paste-to-verify UI).
  - **Quick View Modal (`F3`)** for UTF-8 text and binary hex preview.
  - Optional `serde` feature on `oxidezip-core` disabled by `oxidezip-gui` to stay strictly `< 5 MB` (**`4.57 MiB`**).
  - Added `.001` split-volume extension to `scripts/install-context-menu.ps1`.

## [0.2.0] - 2026-12-31
- Shrunk `oxidezip-gui.exe` from 17.88 MiB → 4.49 MiB (`glow`-only + `opt-level = "z"` + `lto = "fat"` + `panic = "abort"` + `strip`).
- Fixed default extract path fallback (`Downloads` → `Desktop` → `USERPROFILE` → `cwd` → `temp`) and upgraded HKCU Windows "打开方式" registration.

## [0.1.0] - 2026-12-30
- Initial release of `oxidezip-core`, `oxidezip-cli`, and `oxidezip-gui` (12 formats, pure-Rust `.oxz` engine, AES-256, GBK legacy ZIP decoding, Zip Slip / Zip Bomb guards).

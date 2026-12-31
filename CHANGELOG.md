# Changelog

All notable changes to OxideZip are documented in this file.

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

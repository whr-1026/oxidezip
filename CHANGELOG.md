# Changelog

All notable changes to OxideZip are documented in this file.

## [0.2.0] - 2026-12-31

### Changed & Improved
- **74.9% Binary Size Reduction**: `oxidezip-gui.exe` shrunk from **17.88 MiB → 4.49 MiB (`4,703,232` bytes)** and `oxidezip.exe` from **4.65 MiB → 1.89 MiB (`1,980,928` bytes)** via:
  - Switching `eframe` to `glow`-only with `default-features = false` (dropped `wgpu`, `naga`, `ash`, `epaint_default_fonts`, `accesskit`, `fontique`, `egui_extras`).
  - Removing `globset`/`regex`, `chrono`, `zopfli`, duplicate `zlib-rs`, and replacing Windows `encoding_rs` lookup tables with native OS `MultiByteToWideChar(936)`.
  - Size-optimized release profile: `opt-level = "z"`, `lto = "fat"`, `codegen-units = 1`, `panic = "abort"`, `strip = true`.
- **Minimalist Single-Pane Frontend**: Streamlined `oxidezip-gui` to 4 top toolbar actions (`打开`, `新建压缩`, `解压`, `校验`), a clean drop home, a single-pane aligned file table with inline `进入`/`提取` buttons, 3 focused dialogs, and an optional "解压完成后打开目标文件夹" toggle.
- **Default Extract Path Fixes**: Added `strip_verbatim_prefix`, `fallback_user_dir` (`Downloads` → `Desktop` → `USERPROFILE` → `cwd` → `temp`), and `default_extract_dir`; `extract()` auto-resolves empty destination paths and creates missing nested folders automatically.
- **Native Windows "打开方式" & Default Apps Registration**: Upgraded `scripts/install-context-menu.ps1` (pure `HKCU`) to register `Applications\oxidezip-gui.exe`, `OxideZip.Archive` ProgID, `OpenWithProgids`, `Capabilities\FileAssociations`, and `RegisteredApplications` across 15 archive extensions, fixing PowerShell `*` wildcard handling and quoted `%1` paths for filenames with spaces.

## [0.1.0] - 2026-12-30

### Added
- Initial release of `oxidezip-core`, `oxidezip-cli`, and `oxidezip-gui` with 12 supported formats, pure-Rust parallel `.oxz` engine (`LZSS + Canonical Huffman + BLAKE3`), AES-256 encryption, GBK legacy ZIP decoding, Smart Extract, and Zip Slip / Zip Bomb security guards.

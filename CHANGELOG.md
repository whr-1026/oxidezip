# Changelog

All notable changes to OxideZip are documented in this file.

## [1.3.0] - 2027-01-02

### Pure-MIT RAR4/RAR5 Read-Only Support & All-Platform Green CI
- **Pure-MIT, full-security `.rar` (RAR4 & RAR5) support (`rar_fmt.rs`, `tar_fmt.rs`, `format.rs`, `lib.rs`, `ops.rs`)**:
  - Added `ArchiveFormat::Rar` (`.rar` / `.cbr`) with RAR4 (`Rar!\x1A\x07\x00`) and RAR5 (`Rar!\x1A\x07\x01\x00`) magic detection and read-only enforcement (`supports_compress() == false`).
  - Streams native OS `bsdtar` (`libarchive`) output (`bsdtar -cf - --format=pax @<archive>`) with `CREATE_NO_WINDOW` directly into shared `tar_fmt` helpers (`list_from_reader`, `extract_selected_from_reader`, `test_from_reader`, `read_entry_from_reader`). Never lets `bsdtar` write directly to disk — every RAR entry receives full Zip Slip, NTFS ADS, reserved DOS name, symlink-skip, overwrite-policy, and Zip Bomb protection.
  - Supports browsing, full/smart/selective/flat extraction, integrity testing, `F3` preview, and converting `.rar` → `.zip`/`.7z`/`.oxz`/…; maps encrypted/password stderr cleanly to `OxideError::PasswordRequired` and preserves errors on empty/failed streams.
  - Never bundles RARLAB's non-MIT C++ `UnRAR` code; encrypted RAR5 headers are unsupported by system `libarchive`, and creating `.rar`/`.rev` remains exclusive to WinRAR.
- **17-format Windows default archiver & GUI/CLI updates (`win_assoc.rs`, `app.rs`, `cli/main.rs`, `install-context-menu.ps1`)**:
  - Added `.rar` (`OxideZip.rar`) to Windows default association pills (now **17 formats**), open-file dialog filter, and Explorer scripts.
  - Filtered `RAR` out of Compress and Convert target dropdowns and disabled modify actions on read-only archives.
  - Added `WRITE` column to `oxidezip formats` and updated `supports_multithread()` to reflect v1.2.0 multi-core `GZ/BZ2/XZ` support.
- **Cross-platform GitHub Actions CI fixes (`ci.yml`, `win_assoc.rs`, `integration_tests.rs`)**:
  - Canonicalized both sides of `extract_handles_empty_and_nonexistent_nested_dest` to fix Windows CI 8.3 short-path mismatch (`runneradmin` vs `RUNNER~1`).
  - Gated `LEGACY_PROG_ID` and `prog_id_for_ext` with `#[cfg(any(windows, test))]` to resolve `dead_code` clippy errors on Ubuntu and macOS.
  - Added `libarchive-tools` to Ubuntu CI dependencies so `bsdtar` runs real `.rar` tests on all 3 OSes.
- **Tests & binary sizes**:
  - Added pure-Rust `build_stored_rar4` integration test (`rar_detect_list_extract_preview_convert_and_security`) covering RAR5 magic detection, RAR4 round-trip, smart/selective/flat extraction, conversion to `.zip`, read-only rejection, Zip Slip blocking, and corrupt-stream error propagation.
  - **36/36 tests PASS**, `clippy -D warnings` 0 warnings.
  - **`oxidezip-gui.exe` = `4.61 MiB (4,835,328 B)`** (`164,672 B` under `5 MB`); **`oxidezip.exe` = `1.90 MiB (1,989,120 B)`**.

## [1.2.0] - 2027-01-02

### Hyper-Speed Edition — Sweeping Bandizip 7.42 in Both Compression & Extraction
- **Decoupled high-speed extraction pipeline (`zip_fmt.rs`, `sevenz_fmt.rs`, `oxz.rs`, `tar_fmt.rs`)**:
  - Eliminated NTFS directory-lock contention by decompressing in parallel (reading compact `<= 64 MiB` archives once into RAM) and streaming payloads over bounded `mpsc::sync_channel(16)` to a single dedicated sequential disk writer performing one `File::create` + `write_all` per file.
  - Added `SafePathCache` (`security.rs`) eliminating redundant per-file `canonicalize`/`exists` syscalls while keeping full symlink-escape and duplicate-entry overwrite protection.
  - Parallelized `test_archive` across workers for `.zip` and multi-block `.7z`.
- **Compression acceleration across all 8 formats**:
  - Multi-member parallel `ParallelMemberWriter` for `.tar.gz`/`.gz` (`MultiGzDecoder` reader) and `.tar.bz2`/`.bz2` (`single_fmt.rs`, `tar_fmt.rs`).
  - Reused global Rayon pool via `run_in_pool()` (`options.rs`) and tuned `map_zstd_level()` (`3..=5 → 3`, `6 → 5`) for high-throughput Zstd defaults.
  - Switched `WalkDir` traversal to cached `dent.metadata()` (`walk.rs`), upgraded `hash.rs` to `256 KiB` buffer + direct hex nibble lookup, and added `512 KiB` buffered writers across formats.
  - `7z` (`sevenz_fmt.rs`): up to 32 parallel solid blocks, `fs::read` fast path for `<= 4 MiB` files, and `L5`/`L6` tuned to `(preset 2, 4 MiB max dict)` with exact power-of-two `quantize_dict_size()`.
  - `OXZ` (`lzss_huffman.rs`, `oxz.rs`): const `LEN_TABLE` lookup, O(1) `encode_dist`, 8-byte `u64` match scanning, and thread-reused `LzssScratch` buffers.
- **Smaller binary (`-199 KiB` vs v1.1.0)**:
  - Unified `ZipSource`, `SzSource`, and `OxzSource` enums to collapse duplicate generic decoder monomorphizations, added `log/release_max_level_off` to `oxidezip-gui`, enabled `zstd/thin`, and boosted `blake3` & `crc32fast` to `opt-level = 3` alongside `zlib-rs`/`lzma-rust2` at `opt-level = 2`.
  - **`oxidezip-gui.exe` = `4.58 MiB (4,800,000 B)`** (`200,000 B` under `5 MB`); **`oxidezip.exe` = `1.81 MiB (1,896,960 B)`**.
- **Verified 32-core benchmarks (final shipped binary, median of 3)**:
  - Built-in 8 formats: `7Z` **`2.0 → 109.4 / 89.2 MB/s` (↑ 54.7×, 98.0%)**; `TAR.XZ` **`1.8 → 43.6 / 82.7 MB/s` (↑ 24.2×)**; `ZIP Deflate` **`235.2 / 93.7 MB/s`**; `ZIP Zstd` **`165.5 / 95.8 MB/s`**; `TAR.GZ` **`140.2 / 120.6 MB/s`**; `TAR.ZST` **`84.1 / 95.5 MB/s`**.
  - Mixed `69.89 MiB` vs Bandizip 7.42: `.7z L5` **`127.0 ms (550.2 MB/s)` C (33.5× faster)** / **`253.5 ms` E (1.31× faster)**; `.zip Zstd L3` **`78.3 ms (892.4 MB/s)` C (6.28× faster & 1.73× smaller)** / **`266.8 ms` E (1.38× faster)**; `.zip Deflate L6` **`99.5 ms (702.2 MB/s)` C (4.94× faster)** / **`258.4 ms` E (1.42× faster)**.
  - Pure source `58.17 MiB` vs Bandizip 7.42: `.7z L5` **`200.1 ms` C (19.8× faster)** / **`264.6 ms` E (1.18× faster)**; `.zip Zstd L3` **`80.5 ms (722.5 MB/s)` C (4.82× faster & 1/10 size)** / **`246.5 ms` E (1.31× faster)**.
- **Quality & Interop**: **35/35 tests PASS**, `clippy -D warnings` 0 warnings, and all 7 cross-tool checks (`bz.exe t -y` on `.7z/.zip/.tar.gz/.tar.bz2`, `tar -tzf`, `oxidezip test` on Bandizip `.7z/.zip`) exit `0`.

## [1.1.0] - 2027-01-02

### Performance & Reliability — Turbo Multi-Core Solid `.7z` & Multi-Threaded `.tar.xz`
- **Rewritten `.7z` engine (`sevenz_fmt.rs`)**:
  - Multi-core parallel solid block compression via Rayon + `sevenz_rust2::prepare_block()` / `push_prepared_block()` in memory-bounded `64 MiB` waves.
  - Solid sorting by `(extension, path)` for optimal cross-file LZMA2 compression ratio.
  - High-Speed Archiving: incompressible media extensions route to `EncoderMethod::COPY` when `auto_store_incompressible` is enabled (or all files at `level == 0`).
  - Fixed coder ordering to `[AesEncoderOptions, codec]` so encrypted `.7z` archives compress **before** AES-256 encryption.
  - Fixed critical `dist overflow` bug at L5/L6 (`preset 3`) by adding `quantize_dict_size()` rounding LZMA2 dictionary size up to an exact power of two so `sevenz-rust2`'s 6-bit property header encodes the dictionary losslessly.
  - Parallel multi-block `.7z` extraction via `BlockDecoder::new(1, block_idx, ...)` + multi-threaded single-block decode while preserving all Zip Slip / ADS / reserved name / Zip Bomb guards.
- **Multi-threaded `.tar.xz` / `.xz` (`single_fmt.rs`)**: upgraded `make_stream_writer` to `lzma_rust2::XzWriterMt` (4 MiB block size, up to 16 threads) with smart preset mapping.
- **Headless 1-click `.7z` (`oxidezip-gui/src/main.rs`)**: added `--quick-7z` quick action.
- **8-format built-in benchmark (`bench.rs`, `app.rs`)**: added `ZIP (Zstd MT)` and renamed `7Z (LZMA2 Solid MT)` and `TAR.XZ (LZMA2 MT)`.
- **Strict `< 5 MB` size gate preserved with `lzma-rust2 opt-level = 2`**: stripped unused default `zstd` C features (`legacy`, `arrays`, `zdict_builder`) in `Cargo.toml` — `oxidezip-gui.exe` = **`4.77 MiB (4,999,168 B)`**, `oxidezip.exe` = **`2.00 MiB (2,097,664 B)`**.
- **Measured 32-core speedups**:
  - Built-in ~2 MiB benchmark: `7Z` **`2.0 → 97.3 MB/s (48.7×)`**, `TAR.XZ` **`1.8 → 45.5 MB/s (25.3×)`**.
  - Mixed `54.17 MiB` vs Bandizip 7.42: `.7z L5` **`224.6 ms (241.2 MB/s)` vs `3,190.9 ms (17.0 MB/s)` (14.21× faster)**; `.zip Deflate L6` **`102.2 ms (529.8 MB/s)` (3.40× faster)**; `.zip Zstd L3` **`103.0 ms (525.7 MB/s)` (3.37× faster & smaller)**.
  - Pure source `42.45 MiB` vs Bandizip 7.42: `.7z L5` **`147.3 ms (288.1 MB/s)` vs `2,611.3 ms (16.3 MB/s)` (17.73× faster)**; `.zip Zstd L3` **`73.5 ms (577.2 MB/s)` (3.55× faster & ~½ size)**.
- **Tests & Interop**: **33/33 tests PASS** (including `parallel_solid_7z_mixed_and_encrypted_roundtrip` and `sevenz_non_power_of_two_dict_and_bench_smoke`), `clippy -D warnings` 0 warnings, and exhaustive `L0`–`L9` + mixed/source `.7z` & `.zip` pass Bandizip `bz.exe t -y` (`exit 0`).

### Documentation — Language-Selectable READMEs
- Replaced interleaved bilingual `README.md` with pure-Chinese **`README.md`** and pure-English **`README.en.md`** connected by a top language switcher (`简体中文 | English`), sharpening selling points and positioning as an open-source Bandizip alternative.

## [1.0.1] - 2026-12-31

### Improved — Smart Official Win32 Default Archiver Association
- **Accurate OS-level detection (`win_assoc.rs`)**: replaced legacy `.zip\UserChoice`-only lookup with `Shlwapi.dll`'s `AssocQueryStringW`, accurately detecting Windows 11 24H2/26H2 `UserChoiceLatest` across all 16 archive extensions.
- **Complete per-extension registration**: registers dedicated ProgIDs (`OxideZip.zip`, `OxideZip.7z`, …), `Capabilities\ApplicationIcon`, and `App Paths\oxidezip-gui.exe`, removing legacy shared `OxideZip.Archive` to avoid Open-With duplicates.
- **Direct Win11 Settings & native 1-tap `SHOpenWithDialog`**: switched Default Apps deep-link to Win32 `ShellExecuteW`, and added **16 interactive format status pills** in Settings (`app.rs`) — green chips indicate active OxideZip ownership; clicking any gray chip pops Windows' native `SHOpenWithDialog` ("Always") and auto-refreshes green on completion.
- **Synced PowerShell script**: updated `scripts/install-context-menu.ps1` to match per-extension ProgIDs and safe cleanup.
- **Compact PE icon (`oxidezip_pe.ico`)**: embedded `16/32/48` frames (`9,948 B`, saving `9,860 B`) while keeping full `16/32/48/64` `oxidezip.ico` beside the binary.
- **Verified**: `fmt` / `clippy -D warnings` 0 warnings, **31/31 tests PASS**, `oxidezip-gui.exe` = **`4.77 MiB (4,997,120 B)`** (`< 5,000,000 B`).

## [1.0.0] - 2026-12-31

### Flagship 1.0 Release — Custom Icon, Security Hardening & Bilingual Showcase
- **Flagship OxideZip 1.0 Icon**:
  - Designed custom forged obsidian-titanium squircle icon featuring a copper-orange hexagonal compression vault bisected by a brushed silver zipper seam.
  - Exported transparent `512×512` README hero (`docs/images/logo.png`), multi-resolution `16/32/48/64` PNG-in-ICO (`crates/oxidezip-gui/assets/oxidezip.ico`, `19,808 B`), and embedded deflate-compressed `48×48` RGBA texture (`assets/icon_48.deflate`, `5,710 B`).
  - Added cross-platform-safe `crates/oxidezip-gui/build.rs` that embeds `oxidezip.ico` directly into `oxidezip-gui.exe` Win32 PE resources when `rc.exe` is available (gracefully skipping on Linux/macOS CI).
  - Rendered the new emblem live in the custom borderless titlebar and both Customer/Developer welcome screens (`icon.rs`, `app.rs`).
- **Security Hardening Audit (5 fixes + regression tests)**:
  - `security.rs`: blocked NTFS Alternate Data Streams (`:` in path segments) and Windows reserved DOS device names (`CON`, `PRN`, `AUX`, `NUL`, `COM1`–`COM9`, `LPT1`–`LPT9`, including trailing dots/spaces/extensions).
  - `formats/oxz.rs`: enforced strict pre-allocation index bounds (`chunk_count`, `entry_count`, `MAX_CHUNK_RAW_BYTES = 64 MiB`, `MAX_CHUNK_PACKED_BYTES = 64 MiB`) and checked slice access (`.get(s..e)` with `checked_add`) to prevent crafted `.oxz` OOM or panic attacks.
  - `formats/single_fmt.rs`: switched extraction destination resolution to `resolve_safe_destination(dest, &safe_rel)?` to prevent symlink escapes.
  - `ops.rs`: disabled symlink traversal (`follow_links(false)`) and skipped symlinks when appending directories.
  - `worker.rs`: hardened `is_dangerous_executable` against NTFS ADS (`:`) and trailing dot/space extension bypasses (`trick.exe. `), and expanded the dangerous-extension blocklist to 40+ formats (`.jar`, `.iso`, `.chm`, `.cpl`, `.msc`, `.sh`, `.py`, `.vhd`, etc.).
- **Bilingual README & 1.0 Screenshots**:
  - Rewrote `README.md` with compelling Chinese/English documentation, hero logo, 4 freshly captured DPI-aware `1380×885` screenshots, benchmarks, security architecture, size evolution, and quick start.
- **Verification**:
  - `cargo fmt --all -- --check` PASS; `cargo clippy --workspace --all-targets -- -D warnings` 0 warnings/errors; **`cargo test --workspace` 31/31 PASS**.
  - **Strict `< 5 MB` size gate**: `oxidezip-gui.exe` = **`4.76 MiB (4,993,024 B)`** (`6,976 B` headroom under `5,000,000 B`); `oxidezip.exe` = **`2.00 MiB (2,095,616 B)`**.
  - 0 secrets/personal paths found in tracked files; all `unsafe` blocks strictly audited (`zip_fmt.rs` CP936 + `win_assoc.rs` Win32 Registry/Shell).

## [0.7.0] - 2026-12-31

### Added — 1-Click Default System Archiver in Settings
- **Native Win32 per-user association module (`crates/oxidezip-gui/src/win_assoc.rs`)**:
  - Added pure-Rust HKCU registration via `windows-sys 0.61.2` (`RegCreateKeyExW`, `RegSetValueExW`, `RegQueryValueExW`, `RegDeleteTreeW`, `RegDeleteValueW`, `SHChangeNotify`) — zero UAC prompt, zero console flash, works standalone from `oxidezip-gui.exe`.
  - Registers `OxideZip.Archive` ProgID, `Applications\oxidezip-gui.exe` Open-With, `Capabilities` / `RegisteredApplications`, immediate HKCU defaults for all 16 archive extensions (`.zip`, `.7z`, `.oxz`, `.tar`, `.gz`, `.tgz`, `.zst`, `.tzst`, `.xz`, `.txz`, `.bz2`, `.tbz2`, `.cbz`, `.whl`, `.jar`, `.001`), and Explorer right-click quick actions.
  - Strictly respects Windows 10/11 `UserChoice` protection (read-only status detection; never modifies/spoofs hashes). When another app owns `.zip`, launches Microsoft's official `ms-settings:defaultapps?registeredAppUser=OxideZip` deep link for 1-click user confirmation.
  - Safe `unregister_default()` cleans all OxideZip keys and clears `HKCU\Software\Classes\<ext>` `(Default)` only when it equals `OxideZip.Archive`.
- **Settings dialog UI (`app.rs`, `main.rs`)**:
  - Added **`系统默认解压途径`** section (visible in both Customer Mode and Developer Mode) with live color-coded status, **`一键设为本机默认解压程序`**, **`系统默认应用`**, **`刷新`**, and **`取消关联`** buttons, plus automatic status refresh when the window regains focus.
  - Added `--register-default` (headless Win32 registration) and `--open-settings` CLI flags.
- **Synced script (`scripts/install-context-menu.ps1`)**: also sets/safely cleans `HKCU\Software\Classes\<ext>` `(Default)` to match `win_assoc.rs`.
- **Tests & size gate**: **27/27 tests PASS** (including 4 new `win_assoc` unit tests), `oxidezip-gui.exe` = **`4.73 MiB (4,963,840 B)`** (`36,160 B` headroom under `5,000,000 B`).

## [0.6.0] - 2026-12-31

### Added & Redesigned — Tactile Borderless Chrome & Hover Feedback
- **Custom borderless window chrome (`main.rs`, `widgets.rs`, `app.rs`)**:
  - Disabled clunky OS titlebar (`with_decorations(false)`) in favor of a sleek 38px draggable header with double-click maximize and invisible 8-direction edge/corner resize handles (`BeginResize`).
  - Added recessed **`客户 | 开发` segmented capsule pill** switcher directly in the top bar, Sun/Moon theme icon button, sliders Settings icon button, crisp Minimize/Maximize/Restore controls, and a **vivid crimson rounded-pill Close button (`×`) on hover**.
- **Smooth animated micro-interactions everywhere**:
  - Created `widgets.rs` (`ghost_button`, `icon_button`, `primary_button`, `danger_button`, `secondary_button`, `segmented_mode_pill`, `show_modal`) powered by `ctx.animate_bool_responsive` (140ms easing) and `CursorIcon::PointingHand`.
  - Every toolbar action, modal button, breadcrumb segment, sort header, and rounded file card row animates smoothly on hover/press; selected rows display a crisp 3px left accent indicator bar.
  - Replaced plain text tags (`[文件夹]`/`[文件]`/`[D]`/`[F]`) with crisp DPI-independent monochrome vector icons drawn via `egui::Painter` (including closed crescent moon, folder, document, bolt, trash, gauge, sliders, and search icons).
- **Warm Obsidian Dark theme (`theme.rs`)**: redesigned dark mode palette inspired by modern rounded-pill dark desktop apps (`#1C1919` chrome, `#161414` canvas, `#312B2B` hover pill, `#CE3226` danger hover), plus session CLI override `--theme dark|light`.
- **Custom tactile modal chrome**: upgraded all 9 dialogs to rounded frameless cards with soft shadow and crimson rounded-pill `×` close button.
- **Size gate kept strictly `< 5 MB`**: `oxidezip-gui.exe` = **`4.72 MiB (4,948,480 B)`** (`51,520 B` headroom under `5,000,000 B`).

## [0.5.0] - 2026-12-31

### Added — Dual Mode (Customer Default + Developer Mode)
- **Zero-dependency persistent settings (`config.rs`)**: stores `mode`, `dark_theme`, `open_folder_after_extract`, `smart_extract_default`, and `auto_store_incompressible` in `%APPDATA%\OxideZip\settings.ini`. Defaults safely to **Customer Mode** + neutral **Light** theme.
- **Customer Mode (default, plain-language & minimal)**:
  - Clean 4-button toolbar (`打开` / `压缩` / `解压` / `一键解压`) + right-aligned `设置`.
  - Friendly welcome workspace with prominent `打开压缩包` & `压缩文件 / 文件夹` buttons.
  - 3-column table (`名称` / `大小` / `修改时间`) with `[文件夹]` / `[文件]` labels; double-click opens files with OS default app (dangerous executables still blocked).
  - Simplified Compress dialog with 3 plain presets (`推荐（通用 .zip）`, `体积更小（.7z）`, `仅打包（不压缩）`) and collapsible password option.
  - Simplified Extract dialog hiding overwrite-policy jargon; drag-dropping non-archive files always opens Compress (never silently mutates an open archive).
- **Developer Mode (switchable in Settings)**:
  - Unlocks full pro toolbar (`追加`, `智能解压`, `测试`, `删除`, `转换`, `信息/哈希`, `测速`), 6-column technical table, 12-format/thread/split/exclude compression options, overwrite-policy selector, `F3` text/Hex preview on double-click, drag-drop append, and **built-in 7-format Benchmark dialog (`测速`)**.
- **Session CLI overrides**: added `--mode customer` / `--customer` and `--mode developer` / `--dev` flags to `oxidezip-gui.exe` (without overwriting saved user preference).
- **Settings dialog & status bar indicator**: accessible in both modes; clickable `客户模式` / `开发模式` label in the bottom-right corner opens Settings immediately.
- **Size gate kept strictly `< 5 MB`**: `oxidezip-gui.exe` = **`4.69 MiB (4,913,152 B)`** (`86,848 B` headroom under `5,000,000 B`).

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

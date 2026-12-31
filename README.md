<div align="center">

<img src="docs/images/logo.png" width="128" height="128" alt="OxideZip v1.0.0 Logo" />

# OxideZip

**Blazing-Fast, Ultra-Light (`< 5 MB`), Dual-Mode Desktop Archiver Written in Rust**

**极致轻快 · 不足 5 MB · 零广告零弹窗 · 双模式多核 Rust 压缩与解压客户端**

[![Release](https://img.shields.io/badge/Release-v1.0.1-ea580c?style=flat-square&logo=github)](https://github.com/whr-1026/oxidezip/releases/tag/v1.0.1)
[![Rust](https://img.shields.io/badge/Rust-1.101%2B-orange?style=flat-square&logo=rust)](https://www.rust-lang.org/)
[![GUI Size](https://img.shields.io/badge/GUI%20Size-4.77%20MiB%20(%3C%205%20MB)-107c10?style=flat-square)](#binary-size-evolution--体积演进)
[![Speed vs Bandizip](https://img.shields.io/badge/ZIP%20Compress-3.7%C3%97%20Faster%20vs%20Bandizip-0067c0?style=flat-square)](#benchmarks--性能实测与横向对比)
[![Formats](https://img.shields.io/badge/Formats-12%20%2B%20Split%20.001-0067c0?style=flat-square)](#supported-formats--支持格式)
[![License](https://img.shields.io/badge/License-MIT-555555?style=flat-square)](LICENSE)
[![CI](https://github.com/whr-1026/oxidezip/actions/workflows/ci.yml/badge.svg)](https://github.com/whr-1026/oxidezip/actions)

[Download v1.0.1 / 下载便携版](https://github.com/whr-1026/oxidezip/releases/tag/v1.0.1) ·
[Highlights / 核心亮点](#highlights--核心亮点) ·
[Visual Tour / 界面预览](#visual-tour--界面与交互预览) ·
[Benchmarks / 性能实测](#benchmarks--性能实测与横向对比) ·
[Security / 安全架构](#security-architecture--安全架构) ·
[Quick Start / 快速开始](#quick-start--快速开始)

<br />

<img src="docs/images/gui-showcase.png" width="820" alt="OxideZip v1.0.0 — Customer Mode (Light Theme)" />

</div>

---

<a id="highlights--核心亮点"></a>
## Highlights / 核心亮点

| | English | 中文 |
| :---: | :--- | :--- |
| **Speed** | **3.29×–3.95× faster** ZIP compression than Bandizip 7.42 using multi-core Rayon + SIMD `zlib-rs` (AVX2/SSE4.2) + High-Speed Archiving (auto-store 50+ incompressible media types). | 基于多核 Rayon + SIMD `zlib-rs`（AVX2/SSE4.2）与默认开启的高速归档（50+ 媒体格式免重复压缩），实测 ZIP 压缩速度达 Bandizip 7.42 的 **3.29×–3.95×**。 |
| **`< 5 MB`** | Portable single-file **`oxidezip-gui.exe` = 4.77 MiB** (`4,997,120 B`) — no installer, no runtime bloat, native PE multi-res icon embedded. | 单文件便携客户端仅 **4.77 MiB**（`4,997,120 B`，严格 `< 5 MB`），免安装、零广告、零弹窗，原生内嵌多分辨率高清图标。 |
| **Dual Mode** | Switch instantly via the top **`客户 \| 开发` capsule pill**: **Customer Mode** (clean 4-button UX for everyone) and **Developer Mode** (full 12-format pro toolkit, hashes & benchmark). | 顶栏 **`客户 \| 开发` 分段胶囊**一键切换：**客户模式（默认）**极简直观人人会用；**开发模式**解锁全套专业工具、三合一哈希与 7 格式测速面板。 |
| **1-Click Default** | Register 16 archive extensions & Explorer right-click quick actions **inside Settings with zero UAC prompt**, strictly honoring Windows 10/11 `UserChoice` protection. | 设置内提供 **「一键设为本机默认解压程序」**，零管理员弹窗注册 **16 种常见格式**与资源管理器右键快捷解压，完全遵循 Windows 10/11 `UserChoice` 安全机制。 |

---

<a id="visual-tour--界面与交互预览"></a>
## Visual Tour / 界面与交互预览

### Developer Mode (Warm Obsidian Dark Theme) · 开发模式（暖黑深色主题）
Full technical workspace with 10-button toolbar (`打开` / `新建压缩` / `追加` / `解压` / `智能解压` / `测试` / `删除` / `转换` / `哈希` / `测速`), 6-column table with compression ratios, `F3` text/Hex preview, and smooth 140ms animated hover feedback.

<p align="center">
  <img src="docs/images/gui-developer.png" width="820" alt="OxideZip v1.0.0 — Developer Mode (Warm Obsidian Dark Theme)" />
</p>

### Smart Default System Archiver in Settings · 设置内智能默认格式管理
Powered by `AssocQueryStringW` (accurately detects Windows 11 24H2/26H2 `UserChoiceLatest`), dedicated per-extension ProgIDs (`OxideZip.zip`, `OxideZip.7z`, …), `ShellExecuteW` deep-link to Windows Default Apps, and **16 interactive format pills** (click any gray chip to pop Windows' native `SHOpenWithDialog` → **"Always"**).

<p align="center">
  <img src="docs/images/gui-settings.png" width="800" alt="OxideZip v1.0.1 — Smart 16-Format Default Archiver Pills" />
</p>

### Welcome Workspace (Customer Mode) · 客户模式欢迎首页
Custom borderless 38px draggable titlebar, centered flagship squircle emblem, crisp rounded-pill buttons with animated hover states, and drag-and-drop batch extraction for multiple archives at once.

<p align="center">
  <img src="docs/images/gui-welcome.png" width="800" alt="OxideZip v1.0.0 — Welcome Screen with Flagship Icon" />
</p>

---

<a id="benchmarks--性能实测与横向对比"></a>
## Benchmarks & Comparison / 性能实测与横向对比

### Feature Comparison · 综合能力对比

| Dimension / 维度 | **OxideZip v1.0.1** | **Bandizip 7.42** | **WinRAR** |
| :--- | :--- | :--- | :--- |
| **Client Size / 客户端体积** | **4.77 MiB** portable single `.exe` | ~23.13 MiB installed | Separate installer + shell DLLs |
| **License & Ads / 授权与广告** | **MIT Open-Source · Zero Ads · Zero Popups** | Ad-supported free / paid Pro | 40-day nag screen / paid |
| **UI & UX / 界面与交互** | **Borderless tactile pills · Dual Mode · Light/Dark** | Classic Win32 UI | Classic Win32 UI |
| **Multi-Core / 多核并行** | ✅ ZIP (Deflate/Zstd), OXZ, 7Z, TAR.ZST | ✅ ZIP / 7Z | ✅ RAR / ZIP |
| **SIMD Deflate** | ✅ `zlib-rs` (AVX2/SSE4.2) | ✅ Native C/ASM | ✅ Native C/ASM |
| **High-Speed Archiving / 高速归档** | ✅ On by default (50+ media extensions) | ✅ Free tier | — |
| **1-Click Default in Settings** | ✅ Native Win32 HKCU (zero UAC) | ✅ Installer / Settings | ✅ Installer / Settings |
| **Built-in Hash & Benchmark** | ✅ CRC32 + SHA-256 + BLAKE3 + 7-format bench | Partial / Pro | Basic checksum |
| **Proprietary Limits / 诚实边界** | ❌ No closed-source `.rar5` / `.rev` / SFX | ✅ Extract RAR | ✅ Exclusive `.rar5` & `.rev` |

### Measured Throughput (Windows 11 · 32 Logical Cores · Median of 3 Runs)

#### Corpus 1: Mixed Project (`36.78 MiB` · 120 files: 100 `.rs` + 20 incompressible `.jpg/.png/.mp4/.webp`)

| Tool / Format | **Compress Time / Speed** | vs Bandizip | **Extract Time / Speed** | Output Size |
| :--- | ---: | :---: | ---: | ---: |
| **OxideZip (`.zip` Zstd L3)** | **77.1 ms (477.3 MB/s)** | **3.95× faster** | **306.5 ms (120.0 MB/s)** | **11.78 MiB** |
| **OxideZip (`.zip` Deflate L6)** | **92.5 ms (397.8 MB/s)** | **3.29× faster** | **271.1 ms (135.7 MB/s)** | 11.96 MiB |
| **OxideZip (`.tar.zst` L3)** | **114.1 ms (322.3 MB/s)** | **2.67× faster** | **326.0 ms (112.8 MB/s)** | **11.74 MiB** |
| **OxideZip (`.oxz` L5)** | **135.4 ms (271.6 MB/s)** | **2.25× faster** | **292.1 ms (125.9 MB/s)** | 11.97 MiB |
| **Bandizip 7.42 (`.zip` L5)** | 304.2 ms (120.9 MB/s) | baseline | 261.7 ms (140.5 MB/s) | 11.90 MiB |
| **Win11 `tar.exe` (`.zip`)** | 391.4 ms (94.0 MB/s) | — | 169.9 ms (216.6 MB/s) | 11.90 MiB |
| **Bandizip 7.42 (`.7z` L5)** | 783.3 ms (47.0 MB/s) | — | 295.4 ms (124.5 MB/s) | 11.73 MiB |
| **OxideZip (`.7z` L5)** | 5486.0 ms (6.7 MB/s) | pure-Rust LZMA2 | 556.7 ms (66.1 MB/s) | 11.77 MiB |

#### Corpus 2: Pure Source Code (`25.07 MiB` · 100 `.rs` files · zero media)

| Tool / Format | **Compress Time / Speed** | vs Bandizip | **Extract Time / Speed** | Output Size |
| :--- | ---: | :---: | ---: | ---: |
| **OxideZip (`.zip` Deflate L6)** | **54.1 ms (463.5 MB/s)** | **3.74× faster** | **242.1 ms (103.5 MB/s)** | 0.24 MiB |
| **OxideZip (`.zip` Zstd L3)** | **64.0 ms (391.6 MB/s)** | **3.16× faster** | 254.9 ms (98.3 MB/s) | **0.05 MiB** |
| **OxideZip (`.tar.zst` L3)** | **87.1 ms (287.7 MB/s)** | **2.32× faster** | 264.5 ms (94.8 MB/s) | **0.01 MiB** |
| **OxideZip (`.oxz` L5)** | **109.6 ms (228.7 MB/s)** | **1.84× faster** | **243.8 ms (102.8 MB/s)** | 0.24 MiB |
| **Bandizip 7.42 (`.zip` L5)** | 202.1 ms (124.0 MB/s) | baseline | 247.8 ms (101.1 MB/s) | 0.17 MiB |
| **Win11 `tar.exe` (`.zip`)** | 159.7 ms (156.9 MB/s) | — | 142.9 ms (175.4 MB/s) | 0.17 MiB |

---

## Dual-Mode Feature Matrix / 双模式功能清单

| Feature / 功能 | Customer Mode (Default / 默认) | Developer Mode (Pro / 专业) |
| :--- | :---: | :---: |
| Open, browse, sort & search archives | ✅ | ✅ |
| Simple compress presets (ZIP / 7Z / Store) | ✅ | Full 12 formats, levels, threads, `.001` split, excludes |
| 1-click Smart Extract & batch multi-archive drop | ✅ | ✅ |
| Selective extraction (files & folders) | ✅ | ✅ |
| AES-256 encrypted archives | ✅ (collapsible toggle) | ✅ (AES-256 + 7z header encryption) |
| Double-click open with OS default app (safe blocklist) | ✅ (default double-click) | ✅ (context menu) |
| 1-click default system archiver in Settings | ✅ | ✅ |
| Light / Warm Obsidian Dark theme + INI persistence | ✅ | ✅ |
| Append / delete entries & format conversion | — | ✅ |
| `F3` UTF-8 / Hex instant preview | Context menu | ✅ (default double-click & `F3`) |
| Overwrite policies (`Overwrite`/`Skip`/`Rename`/`Fail`) | Auto overwrite | ✅ |
| CRC32 + SHA-256 + BLAKE3 hash & comparison | — | ✅ |
| Built-in 7-format benchmark panel | — | ✅ |

---

<a id="supported-formats--支持格式"></a>
## Supported Formats / 支持格式

| Format | Extensions | Multi-File | AES-256 | Parallel | Engine |
| :--- | :--- | :---: | :---: | :---: | :--- |
| **OXZ** | `.oxz` | ✅ | — | ✅ | Clean-room pure-Rust LZSS + Canonical Huffman + BLAKE3 |
| **ZIP** | `.zip/.cbz/.whl/.jar` | ✅ | ✅ | ✅ | `zip` + `zlib-rs` SIMD (parallel + High-Speed + GBK fallback) |
| **7-Zip** | `.7z` | ✅ | ✅ | ✅ | `sevenz-rust2` (pure-Rust LZMA2 MT + header encryption) |
| **TAR.ZST** | `.tar.zst/.tzst` | ✅ | — | ✅ | `tar` + `zstdmt` |
| **TAR.GZ / XZ / BZ2 / TAR** | `.tar.gz/.tar.xz/.tar.bz2/.tar` | ✅ | — | — | `tar` + `flate2` / `lzma-rust2` / `bzip2` |
| **GZ / ZST / XZ / BZ2** | `.gz/.zst/.xz/.bz2` | Single | — | Zstd | Streaming codecs |
| **Split Volumes** | `.001/.002/...` | ✅ | — | — | Auto-detect & streaming reassembly |

---

<a id="security-architecture--安全架构"></a>
## Security Architecture / 安全架构

Hardened and audited for the **v1.0.0** release (**31/31 tests passing**, 0 clippy warnings, 0 leaked secrets):

- **Zip Slip & Symlink Escape Defense**: every entry path across ZIP, 7Z, TAR, OXZ, and single-file codecs passes `sanitize_archive_path` + `resolve_safe_destination` (canonical root check); TAR symlinks/hardlinks/device nodes are skipped; folder append disables symlink following (`follow_links(false)`).
- **NTFS ADS & Windows Reserved Device Blocking**: rejects colons inside archive path segments (e.g. `doc.txt:evil.exe`) and reserved DOS names (`CON`, `PRN`, `AUX`, `NUL`, `COM1`–`COM9`, `LPT1`–`LPT9`, with or without extensions/trailing spaces).
- **Zip Bomb & Crafted Index Limits**: atomic `BudgetTracker` enforces extraction byte & entry-count caps; `.oxz` validates index section bounds, `chunk_count`, `entry_count`, and per-chunk size limits (`≤ 64 MiB`) before memory allocation, plus whole-archive and per-chunk **BLAKE3** verification.
- **Safe Double-Click Execution Blocklist**: refuses to directly launch 40+ dangerous executable/script/shortcut extensions (`.exe`, `.msi`, `.bat`, `.ps1`, `.lnk`, `.jar`, `.iso`, `.chm`, etc.) and normalizes trailing dots/spaces (`trick.exe. `) and NTFS ADS tricks.
- **Windows `UserChoice` Compliance**: 1-click default archiver uses only documented HKCU Win32 APIs and Microsoft's official `ms-settings:defaultapps?registeredAppUser=OxideZip` deep link — never spoofs or bypasses `UserChoice` hashes.
- **Minimal Audited `unsafe`**: strictly confined to Win32 `MultiByteToWideChar(936)` for legacy GBK ZIP names (`zip_fmt.rs`) and Win32 Registry / `SHChangeNotify` FFI (`win_assoc.rs`).

---

<a id="binary-size-evolution--体积演进"></a>
## Binary Size Evolution / 体积演进

| Artifact | v0.1.0 | v0.2.0 | v0.5.0 | v0.6.0 | v0.7.0 | v1.0.0 | **v1.0.1** |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| **`oxidezip-gui.exe`** | 17.88 MiB | 4.49 MiB | 4.69 MiB | 4.72 MiB | 4.73 MiB | 4.76 MiB | **4.77 MiB (`4,997,120 B`)** |
| **`oxidezip.exe`** | 4.65 MiB | 1.89 MiB | 2.00 MiB | 2.00 MiB | 2.00 MiB | 2.00 MiB | **2.00 MiB (`2,095,616 B`)** |

---

<a id="quick-start--快速开始"></a>
## Quick Start / 快速开始

### 1. Portable Windows Client / 便携版下载
Download **`OxideZip-v1.0.1-windows-x86_64.zip`** from [Releases v1.0.1](https://github.com/whr-1026/oxidezip/releases/tag/v1.0.1), unzip anywhere, and double-click `oxidezip-gui.exe`.  
To make OxideZip your default archiver, open **Settings (`设置`) → System Default Archiver (`系统默认解压途径`) → One-Click Set Default (`一键设为本机默认解压程序`)**.

### 2. CLI & Session Flags / 命令行与无窗快捷参数
```powershell
# GUI session overrides (do not overwrite saved settings.ini)
oxidezip-gui.exe --customer --theme light
oxidezip-gui.exe --dev --theme dark
oxidezip-gui.exe --open-settings

# Instant headless Explorer actions
oxidezip-gui.exe --smart-extract archive.zip
oxidezip-gui.exe --quick-zip .\my_folder
oxidezip-gui.exe --register-default

# Standalone CLI (JSON output, hashing, conversion, benchmarks)
oxidezip.exe list archive.zip --json
oxidezip.exe hash archive.zip
oxidezip.exe bench
```

### 3. Optional PowerShell Context-Menu Script / 可选右键脚本
```powershell
powershell -ExecutionPolicy Bypass -File .\scripts\install-context-menu.ps1
# Remove all OxideZip HKCU associations cleanly:
powershell -ExecutionPolicy Bypass -File .\scripts\install-context-menu.ps1 -Uninstall
```

### 4. Build from Source / 源码构建
```powershell
git clone https://github.com/whr-1026/oxidezip.git
cd oxidezip
cargo test --workspace
cargo build --release --workspace
```

---

<div align="center">

**[MIT License](LICENSE)** · **[CHANGELOG](CHANGELOG.md)** · **Made with Rust by [whr-1026](https://github.com/whr-1026)**

</div>

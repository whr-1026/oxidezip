<div align="center">

<img src="docs/images/logo.png" width="128" height="128" alt="OxideZip Logo" />

# OxideZip

**`4.61 MiB` Hyper-Speed Rust Archiver · RAR4/RAR5 Extraction · Faster Than Bandizip**

[简体中文](README.md) | **English**

[![CI](https://github.com/whr-1026/oxidezip/actions/workflows/ci.yml/badge.svg)](https://github.com/whr-1026/oxidezip/actions/workflows/ci.yml)
[![Release](https://img.shields.io/badge/Release-v1.3.0-ea580c?style=flat-square&logo=github)](https://github.com/whr-1026/oxidezip/releases/tag/v1.3.0)
[![GUI Size](https://img.shields.io/badge/GUI%20Size-4.61%20MiB%20(%3C%205%20MB)-107c10?style=flat-square)](#binary-size-evolution)
[![7Z Speed](https://img.shields.io/badge/7Z%20Compress-33.5%C3%97%20vs%20Bandizip-0067c0?style=flat-square)](#benchmarks)
[![ZIP Speed](https://img.shields.io/badge/ZIP%20Compress-6.28%C3%97%20%7C%20892%20MB%2Fs-0067c0?style=flat-square)](#benchmarks)
[![Extract Speed](https://img.shields.io/badge/Extract-1.18%C3%97%E2%80%931.42%C3%97%20vs%20Bandizip-0067c0?style=flat-square)](#benchmarks)
[![License](https://img.shields.io/badge/License-MIT%20%C2%B7%20Zero%20Ads-555555?style=flat-square)](LICENSE)

[Download v1.3.0](https://github.com/whr-1026/oxidezip/releases/tag/v1.3.0) ·
[Why OxideZip](#why-oxidezip) ·
[Benchmarks](#benchmarks) ·
[Visual Tour](#visual-tour) ·
[Security](#security-architecture) ·
[Quick Start](#quick-start)

<br />

<img src="docs/images/gui-showcase.png" width="820" alt="OxideZip Customer Mode (Light Theme)" />

</div>

---

<a id="why-oxidezip"></a>
## Why Choose OxideZip Over Bandizip / WinRAR?

**OxideZip v1.3.0** pairs a multi-core Rust compression core with a **decoupled parallel-decompress → dedicated sequential NTFS writer pipeline**, adds **pure-MIT, zero-bloat `.rar` (RAR4 / RAR5) read-only support**, and ships **100% green CI across Windows, Linux, and macOS**:

1. **Sweeps Bandizip 7.42 in Both Compression & Extraction — 100% Interoperable**
   - **Turbo Multi-Core Solid `.7z`**: up to **`550.2 MB/s`** compress (**`33.5×` faster** on mixed projects, **`19.8×` faster** on pure source), **`1.18×–1.31×` faster** extract, and **`54.7×` faster** than `v1.0.1` in the built-in benchmark (`2.0 → 109.4 MB/s`, `27.65 KiB` / `98.0%` saved).
   - **SIMD + Zstd Multi-Core `.zip`**: ZIP(Zstd) hits **`892.4 MB/s`** (**`6.28×` faster** & smaller than Bandizip), ZIP(Deflate) hits **`702.2 MB/s`** (**`4.94×` faster**), and extraction beats Bandizip by **`1.27×–1.42×`**.
   - **Multi-Core `.tar.gz`, `.tar.bz2`, `.tar.xz`**: parallel multi-member RFC 1952 Gzip & Bzip2 plus `XzWriterMt` (**`24.2×` faster** than `v1.0.1`). All 7 cross-tool checks (`bz.exe t`, `tar -tzf`, `oxidezip test`) pass with exit code `0`.
2. **Ultra-Compact: `4.61 MiB` (`4,835,328 B`) Portable Executable**
   - Over **80% smaller** than Bandizip (`~23.13 MiB` installed). Zero installer, zero background services, zero runtime bloat; standalone CLI is just **`1.90 MiB` (`1,989,120 B`)**.
3. **Zero Ads, Zero Popups, Zero Paywalls (MIT Open-Source)**
   - High-Speed Archiving (50+ incompressible media formats), AES-256 encryption (`.7z` compresses **before** encrypting), CRC32/SHA-256/BLAKE3 hashing, and the 8-format live benchmark are all free and built in.
4. **Dual-Mode Workspace for Everyone**
   - Toggle instantly via the top **`Customer | Developer` capsule pill**: **Customer Mode** (default) keeps everyday tasks clean with 4 actions; **Developer Mode** unlocks all **13 formats** (including RAR4/RAR5 browsing, extraction, and conversion), `.001` split volumes, append/delete/convert, `F3` text/Hex preview, and the benchmark suite. Borderless tactile window chrome with Light / Warm Obsidian Dark themes.
5. **Smart 17-Format Default Archiver & Hardened Security**
   - Zero-UAC HKCU registration with **17 interactive `AssocQueryStringW` status pills** (including `.rar`). Backed by **36/36 automated tests**, blocking Zip Slip (including RAR traversal), NTFS ADS, Windows reserved DOS names, Zip bombs, and risky double-click executables.

### Feature Comparison

| Dimension | **OxideZip v1.3.0** | **Bandizip 7.42** | **WinRAR** |
| :--- | :--- | :--- | :--- |
| **Client Size** | **4.61 MiB portable `.exe`** | ~23.13 MiB installed | Installer + shell DLLs |
| **License & Cleanliness** | **MIT · Zero Ads · Zero Popups** | Ad-supported / paid Pro | Nag screen / paid |
| **ZIP Compress (Measured)** | **702.2–892.4 MB/s (4.0×–6.3× faster)** | 142.1–150.0 MB/s | — |
| **ZIP Extract (Measured)** | **229.1–270.4 MB/s (1.27×–1.42× faster)** | 179.7–190.2 MB/s | — |
| **7Z Compress (Measured)** | **290.6–550.2 MB/s (19.8×–33.5× faster)** | 14.7–16.4 MB/s | — |
| **7Z Extract (Measured)** | **219.8–275.6 MB/s (1.18×–1.31× faster)** | 186.6–210.7 MB/s | — |
| **Full Multi-Core (GZ/BZ2/XZ/7Z/ZIP/OXZ)** | ✅ Built in | Partial | Partial |
| **Dual Mode & Modern UI** | ✅ Borderless pills · Light/Dark | Classic Win32 UI | Classic Win32 UI |
| **1-Click Default in Settings** | ✅ 17 native HKCU pills (zero UAC) | ✅ Installer / Settings | ✅ Installer / Settings |
| **`.rar` Support & Honest Boundary** | ✅ Browse / Extract / Preview / Convert **RAR4 & RAR5** (native OS `libarchive`, pure MIT, zero bloat); proprietary `.rar5` / `.rev` creation & SFX remain WinRAR-exclusive | ✅ Extract RAR | ✅ Exclusive `.rar5` / `.rev` |

---

<a id="benchmarks"></a>
## 32-Core Head-to-Head Benchmarks

Test machine: Windows 11 · 32 logical cores · median of 3 consecutive runs comparing the final shipped `oxidezip.exe` (`v1.2.0`) vs `bz.exe` (Bandizip 7.42).

### 1. Built-In 8-Format Benchmark Evolution (`v1.0.1 → v1.2.0`, ~2 MiB mixed code/JSON/log corpus)

| Format | Packed Size | Saved | `v1.0.1` C / D | `v1.1.0` C / D | **`v1.2.0` Compress / Decompress** |
| :--- | ---: | ---: | ---: | ---: | ---: |
| **`7Z (LZMA2 Solid MT)`** | **27.65 KiB** | **98.0%** | 2.0 / 65.7 MB/s | 97.3 / 77.1 MB/s | **109.4 (↑ 54.7×) / 89.2 MB/s** |
| **`TAR.XZ (LZMA2 MT)`** | **28.87 KiB** | **97.9%** | 1.8 / 56.4 MB/s | 45.5 / 61.6 MB/s | **43.6 (↑ 24.2×) / 82.7 MB/s** |
| **`ZIP (Deflate SIMD)`** | 90.54 KiB | 93.3% | 161.0 / 96.1 MB/s | 167.8 / 85.8 MB/s | **235.2 / 93.7 MB/s** |
| **`ZIP (Zstd MT)`** | 58.52 KiB | 95.7% | — | 70.2 / 72.9 MB/s | **165.5 (↑ 2.36×) / 95.8 MB/s** |
| **`TAR.GZ (Gzip MT)`** | 93.22 KiB | 93.1% | 119.2 / 104.1 MB/s | 146.6 / 96.3 MB/s | **140.2 / 120.6 MB/s** |
| **`OXZ (Pure-Rust MT)`** | 90.56 KiB | 93.3% | 131.0 / 102.5 MB/s | 102.4 / 88.0 MB/s | **120.1 / 90.7 MB/s** |
| **`TAR.ZST (Zstd MT)`** | 58.32 KiB | 95.7% | 42.0 / 70.7 MB/s | 42.6 / 84.9 MB/s | **84.1 (↑ 2.00×) / 95.5 MB/s** |
| **`TAR.BZ2 (Bzip2 MT)`** | 48.59 KiB | 96.4% | 10.1 / 48.2 MB/s | 10.2 / 48.1 MB/s | **12.7 / 58.8 MB/s** |

### 2. Mixed Project Corpus (`69.89 MiB` · 120 files: 100 `.rs` + 20 `.jpg/.png/.mp4/.webp`)

| Tool / Format | **Compress Time (Speed)** | vs Bandizip | **Extract Time (Speed)** | vs Bandizip | Output Size |
| :--- | ---: | :---: | ---: | :---: | ---: |
| **OxideZip `.zip` Zstd L3** | **78.3 ms (892.4 MB/s)** | **6.28× faster** | **266.8 ms (262.0 MB/s)** | **1.38× faster** | **12.66 MiB** |
| **OxideZip `.zip` Deflate L6** | **99.5 ms (702.2 MB/s)** | **4.94× faster** | **258.4 ms (270.4 MB/s)** | **1.42× faster** | **21.53 MiB** |
| **OxideZip `.tar.zst` L3** | **118.8 ms (588.3 MB/s)** | 4.14× vs zip | **269.3 ms (259.5 MB/s)** | 1.36× vs zip | **11.75 MiB** |
| **OxideZip `.7z` L5** | **127.0 ms (550.2 MB/s)** | **33.5× faster** | **253.5 ms (275.6 MB/s)** | **1.31× faster** | 12.01 MiB |
| **OxideZip `.oxz` L5** | **174.1 ms (401.4 MB/s)** | 2.82× vs zip | **278.5 ms (250.9 MB/s)** | 1.32× vs zip | 22.42 MiB |
| **OxideZip `.tar.gz` L5** | **193.3 ms (361.6 MB/s)** | 2.54× vs zip | **282.4 ms (247.4 MB/s)** | 1.30× vs zip | 21.56 MiB |
| **OxideZip `.tar.bz2` L5** | 1,082.4 ms (64.6 MB/s) | — | 1,272.7 ms (54.9 MB/s) | — | 13.33 MiB |
| Bandizip 7.42 `.zip` L5 | 491.8 ms (142.1 MB/s) | baseline | 367.5 ms (190.2 MB/s) | baseline | 21.90 MiB |
| Bandizip 7.42 `.7z` L5 | 4,254.9 ms (16.4 MB/s) | baseline | 331.7 ms (210.7 MB/s) | baseline | **11.75 MiB** |

### 3. Pure Source Corpus (`58.17 MiB` · 100 `.rs` files · zero media)

| Tool / Format | **Compress Time (Speed)** | vs Bandizip | **Extract Time (Speed)** | vs Bandizip | Output Size |
| :--- | ---: | :---: | ---: | :---: | ---: |
| **OxideZip `.zip` Zstd L3** | **80.5 ms (722.5 MB/s)** | **4.82× faster · 1/10 size** | **246.5 ms (236.0 MB/s)** | **1.31× faster** | **0.94 MiB** |
| **OxideZip `.zip` Deflate L6** | **96.7 ms (601.6 MB/s)** | **4.01× faster** | **253.9 ms (229.1 MB/s)** | **1.27× faster** | **9.80 MiB** |
| **OxideZip `.tar.zst` L3** | **124.9 ms (465.7 MB/s)** | 3.11× vs zip | **254.7 ms (228.4 MB/s)** | 1.27× vs zip | **0.02 MiB** |
| **OxideZip `.7z` L5** | **200.1 ms (290.6 MB/s)** | **19.8× faster** | **264.6 ms (219.8 MB/s)** | **1.18× faster** | 0.29 MiB |
| Bandizip 7.42 `.zip` L5 | 387.9 ms (150.0 MB/s) | baseline | 323.7 ms (179.7 MB/s) | baseline | 10.18 MiB |
| Bandizip 7.42 `.7z` L5 | 3,964.6 ms (14.7 MB/s) | baseline | 311.6 ms (186.6 MB/s) | baseline | **0.02 MiB** |

> **7/7 Cross-Tool Verification Passing**: `bz.exe t -y` on `.7z`, `.zip`, `.tar.gz`, `.tar.bz2`, `tar.exe -tzf` on `.tar.gz`, and `oxidezip test` on Bandizip `.7z` & `.zip` all exit `0`.

---

<a id="visual-tour"></a>
## Visual Tour

### Developer Mode (Warm Obsidian Dark Theme)
<p align="center">
  <img src="docs/images/gui-developer.png" width="820" alt="OxideZip Developer Mode (Warm Obsidian Dark Theme)" />
</p>

### Smart Default Archiver in Settings (Now 17 Formats incl. `.rar`)
<p align="center">
  <img src="docs/images/gui-settings.png" width="800" alt="OxideZip Smart Default Archiver Pills" />
</p>

### Customer Mode Welcome Screen
<p align="center">
  <img src="docs/images/gui-welcome.png" width="800" alt="OxideZip Welcome Workspace" />
</p>

---

## Dual-Mode Feature Matrix

| Feature | Customer Mode (Default) | Developer Mode (Pro) |
| :--- | :---: | :---: |
| Open, browse, sort & search archives | ✅ | ✅ |
| Simple compress presets (`.zip` / `.7z` / Store) | ✅ | All 13 formats (RAR read-only), levels, threads, `.001` split, excludes |
| 1-click Smart Extract & batch drop | ✅ | ✅ |
| Selective file/folder extraction | ✅ | ✅ |
| AES-256 encrypted archives (`.7z` compresses before AES) | ✅ (collapsible toggle) | ✅ (with `.7z` header encryption) |
| Open with OS default app (safe blocklist) | ✅ (double-click) | ✅ (context menu) |
| 1-click system default archiver in Settings | ✅ | ✅ |
| Light / Warm Obsidian Dark theme + INI persistence | ✅ | ✅ |
| Append / delete entries & format conversion | — | ✅ |
| `F3` UTF-8 / Hex preview | Context menu | ✅ (double-click & `F3`) |
| Overwrite policies (`Overwrite`/`Skip`/`Rename`/`Fail`) | Auto overwrite | ✅ |
| CRC32 + SHA-256 + BLAKE3 hash & compare | — | ✅ |
| Built-in 8-format benchmark panel | — | ✅ |

---

## Supported Formats

| Format | Extensions | Multi-File | AES-256 | Parallel | Engine |
| :--- | :--- | :---: | :---: | :---: | :--- |
| **OXZ** | `.oxz` | ✅ | — | ✅ | Pure-Rust table LZSS + Canonical Huffman + BLAKE3 |
| **ZIP** | `.zip/.cbz/.whl/.jar` | ✅ | ✅ | ✅ | `zip` + `zlib-rs` SIMD + Zstd MT + GBK fallback |
| **7-Zip** | `.7z` | ✅ | ✅ | ✅ | `sevenz-rust2` (parallel solid LZMA2 + header encryption) |
| **RAR (Read-Only)** | `.rar/.cbr` | ✅ | — | — | Native OS `bsdtar` / `libarchive` PAX stream (pure MIT, zero UnRAR); unencrypted RAR4/RAR5 browse, extract, preview & convert |
| **TAR.ZST** | `.tar.zst/.tzst` | ✅ | — | ✅ | `tar` + `zstdmt` (async writer pipeline) |
| **TAR.GZ** | `.tar.gz/.tgz` | ✅ | — | ✅ | `tar` + parallel multi-member RFC 1952 Gzip |
| **TAR.BZ2** | `.tar.bz2/.tbz2` | ✅ | — | ✅ | `tar` + parallel multi-member Bzip2 |
| **TAR.XZ** | `.tar.xz/.txz` | ✅ | — | ✅ | `tar` + `XzWriterMt` (multi-threaded LZMA2) |
| **GZ / ZST / XZ / BZ2** | `.gz/.zst/.xz/.bz2` | Single | — | All MT | Streaming multi-member codecs |
| **Split Volumes** | `.001/.002/...` | ✅ | — | — | Auto-detect & streaming reassembly |

> **RAR Honest Boundary**: OxideZip never bundles RARLAB's non-MIT `UnRAR` code; it streams native OS `bsdtar` (built into Windows 11 23H2+ and macOS; `libarchive-tools` on Linux) through OxideZip's own security checks. Encrypted RAR5 headers are unsupported by system `libarchive`, and creating `.rar` / `.rev` remains exclusive to WinRAR.

---

<a id="security-architecture"></a>
## Security Architecture

Verified across **36/36 automated tests** and `cargo clippy --workspace --all-targets -- -D warnings` (0 warnings):

- **Zip Slip & Symlink Escape Defense**: every extracted entry passes `sanitize_archive_path` + `SafePathCache` (canonical root check + zero-syscall fresh-root fast path); TAR skips symlinks, hardlinks, and device nodes; directory append disables symlink following.
- **NTFS ADS & Windows Reserved Names**: rejects `:` in path segments and reserved DOS names (`CON`, `PRN`, `AUX`, `NUL`, `COM1`–`COM9`, `LPT1`–`LPT9`).
- **Zip Bomb & Crafted Index Limits**: `BudgetTracker` enforces extracted byte and entry caps; `.oxz` validates header bounds and per-chunk limits (`≤ 64 MiB`) with BLAKE3 integrity verification.
- **Dangerous Executable Blocklist**: prevents directly launching 40+ risky extensions (`.exe`, `.msi`, `.bat`, `.ps1`, `.lnk`, `.jar`, `.iso`, etc.), normalizing trailing dots/spaces and ADS tricks.
- **Windows `UserChoice` Compliance**: uses only documented HKCU APIs, `AssocQueryStringW`, `SHOpenWithDialog`, and Microsoft's official Default Apps deep link — never spoofs or bypasses `UserChoice` hashes.

---

<a id="binary-size-evolution"></a>
## Binary Size Evolution

| Artifact | v0.1.0 | v0.2.0 | v0.5.0 | v0.7.0 | v1.0.1 | v1.2.0 | **v1.3.0** |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| **`oxidezip-gui.exe`** | 17.88 MiB | 4.49 MiB | 4.69 MiB | 4.73 MiB | 4.77 MiB | 4.58 MiB | **4.61 MiB (`4,835,328 B`)** |
| **`oxidezip.exe`** | 4.65 MiB | 1.89 MiB | 2.00 MiB | 2.00 MiB | 2.00 MiB | 1.81 MiB | **1.90 MiB (`1,989,120 B`)** |

> `v1.3.0` adds full-security `.rar` (RAR4 / RAR5) read-only support for just `~34 KiB`, staying **`164,672 B` below the `5,000,000 B` ceiling**.

---

<a id="quick-start"></a>
## Quick Start

### 1. Portable Windows Build
Download **`OxideZip-v1.3.0-windows-x86_64.zip`** from [Releases v1.3.0](https://github.com/whr-1026/oxidezip/releases/tag/v1.3.0), unzip anywhere, and launch `oxidezip-gui.exe`.  
To set OxideZip as your default archiver, open **Settings → System Default Archiver → One-Click Set Default**.

### 2. GUI Flags & CLI
```powershell
# Session overrides (do not overwrite saved settings.ini)
oxidezip-gui.exe --customer --theme light
oxidezip-gui.exe --dev --theme dark
oxidezip-gui.exe --open-settings

# Headless Explorer quick actions
oxidezip-gui.exe --smart-extract archive.7z
oxidezip-gui.exe --quick-zip .\my_folder
oxidezip-gui.exe --quick-7z .\my_folder
oxidezip-gui.exe --register-default

# Standalone CLI (JSON output, hashing, 8-format benchmark)
oxidezip.exe list archive.zip --json
oxidezip.exe hash archive.7z
oxidezip.exe bench
```

### 3. Optional Context-Menu Script & Build from Source
```powershell
powershell -ExecutionPolicy Bypass -File .\scripts\install-context-menu.ps1
# Cleanly remove all OxideZip HKCU associations:
powershell -ExecutionPolicy Bypass -File .\scripts\install-context-menu.ps1 -Uninstall

# Build from source
git clone https://github.com/whr-1026/oxidezip.git
cd oxidezip
cargo test --workspace
cargo build --release --workspace
```

---

<div align="center">

**[MIT License](LICENSE)** · **[CHANGELOG](CHANGELOG.md)** · **[简体中文 README](README.md)** · **Made with Rust by [whr-1026](https://github.com/whr-1026)**

</div>

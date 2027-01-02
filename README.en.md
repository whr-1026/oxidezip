<div align="center">

<img src="docs/images/logo.png" width="128" height="128" alt="OxideZip Logo" />

# OxideZip

**Sub-5 MB Multi-Core Rust Archiver · Open-Source Alternative to Bandizip**

[简体中文](README.md) | **English**

[![Release](https://img.shields.io/badge/Release-v1.1.0-ea580c?style=flat-square&logo=github)](https://github.com/whr-1026/oxidezip/releases/tag/v1.1.0)
[![GUI Size](https://img.shields.io/badge/GUI%20Size-4.77%20MiB%20(%3C%205%20MB)-107c10?style=flat-square)](#binary-size-evolution)
[![7Z Speed](https://img.shields.io/badge/7Z%20Compress-14%E2%80%9317.7%C3%97%20Faster%20vs%20Bandizip-0067c0?style=flat-square)](#benchmarks)
[![ZIP Speed](https://img.shields.io/badge/ZIP%20Compress-3.4%E2%80%933.5%C3%97%20Faster%20vs%20Bandizip-0067c0?style=flat-square)](#benchmarks)
[![License](https://img.shields.io/badge/License-MIT%20%C2%B7%20Zero%20Ads-555555?style=flat-square)](LICENSE)
[![CI](https://github.com/whr-1026/oxidezip/actions/workflows/ci.yml/badge.svg)](https://github.com/whr-1026/oxidezip/actions)

[Download v1.1.0](https://github.com/whr-1026/oxidezip/releases/tag/v1.1.0) ·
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

**OxideZip v1.1.0** is engineered from scratch in Rust to outperform legacy desktop archivers in speed, footprint, cleanliness, and usability:

1. **Outpaces Bandizip in Both ZIP & 7Z — 100% Interoperable**
   - **Rewritten Turbo Multi-Core Solid `.7z` Engine**: solid sorting by `(extension, path)`, Rayon parallel blocks (`prepare_block` / `push_prepared_block`), High-Speed Archiving (`EncoderMethod::COPY` for incompressible media), and corrected coder ordering (compress **before** AES-256). Beats Bandizip 7.42 by **14.2×–17.7×** on `.7z` compression, jumps **48.7×** over v1.0.1 in the built-in benchmark (`2.0 → 97.3 MB/s`), accelerates `.tar.xz` by **25.3×** (`1.8 → 45.5 MB/s`), and passes Bandizip's `bz.exe t` verification with exit code `0`.
   - **SIMD + Zstd Multi-Core `.zip`**: dual `zlib-rs` (AVX2/SSE4.2) and Zstd MT backends deliver up to **3.55× faster** ZIP compression than Bandizip 7.42, often with smaller output files.
2. **Only `4.77 MiB` (`< 5 MB`) Portable Single Executable**
   - Roughly **1/5 the size** of Bandizip (`~23.13 MiB` installed). Zero installer, zero background services, zero runtime bloat, and an embedded multi-resolution PE icon.
3. **Zero Ads, Zero Popups, Zero Paywalls (MIT Open-Source)**
   - No ad-supported free tier and no 40-day nag screens. High-Speed Archiving, AES-256 encryption, CRC32/SHA-256/BLAKE3 hashing, and the 8-format benchmark suite are all free and built in.
4. **Dual-Mode Workspace for Everyone**
   - Toggle instantly via the top **`Customer | Developer` capsule pill**: **Customer Mode** (default) keeps everyday tasks clean with 4 actions; **Developer Mode** unlocks all 12 formats, `.001` split volumes, append/delete/convert, `F3` text/Hex preview, and the 8-format benchmark panel. Borderless tactile window chrome with 140ms animated hover states and Light / Warm Obsidian Dark themes.
5. **Smart 16-Format Default Archiver & Hardened Security**
   - Zero-UAC HKCU registration with 16 interactive `AssocQueryStringW` status pills (click any gray chip to launch Windows' native `SHOpenWithDialog` → "Always"). Backed by **33/33 automated tests**, blocking Zip Slip, NTFS ADS, Windows reserved DOS names, Zip bombs, and dangerous double-click executables.

### Feature Comparison

| Dimension | **OxideZip v1.1.0** | **Bandizip 7.42** | **WinRAR** |
| :--- | :--- | :--- | :--- |
| **Client Size** | **4.77 MiB portable `.exe`** | ~23.13 MiB installed | Installer + shell DLLs |
| **License & Cleanliness** | **MIT · Zero Ads · Zero Popups** | Ad-supported / paid Pro | Nag screen / paid |
| **ZIP Compress (Measured)** | **525.7–577.2 MB/s (3.4×–3.5× faster)** | 155.9–162.5 MB/s | — |
| **7Z Compress (Measured)** | **241.2–288.1 MB/s (14.2×–17.7× faster)** | 16.3–17.0 MB/s | — |
| **High-Speed Archiving** | ✅ On by default (50+ media types) | ✅ Free tier | — |
| **Parallel Solid `.7z` / `.tar.xz`** | ✅ Built in | ✅ 7Z / partial | — |
| **Dual Mode & Modern UI** | ✅ Borderless pills · Light/Dark | Classic Win32 UI | Classic Win32 UI |
| **1-Click Default in Settings** | ✅ 16 native HKCU pills (zero UAC) | ✅ Installer / Settings | ✅ Installer / Settings |
| **Hashing & Live Benchmark** | ✅ CRC32 / SHA-256 / BLAKE3 + 8 formats | Partial / Pro | Basic checksum |
| **Honest Boundary** | ❌ No proprietary `.rar5` / `.rev` / SFX | ✅ Extract RAR | ✅ Exclusive `.rar5` / `.rev` |

---

<a id="benchmarks"></a>
## 32-Core Head-to-Head Benchmarks

Test machine: Windows 11 · 32 logical cores · median of 3 consecutive runs comparing `oxidezip.exe` vs `bz.exe` (Bandizip 7.42).

### 1. Built-In 8-Format Benchmark Leap (v1.0.1 → v1.1.0, ~2 MiB mixed code/JSON/log corpus)

| Format | Packed Size | Saved | v1.0.1 Compress | **v1.1.0 Compress** | **Decompress** |
| :--- | ---: | ---: | ---: | ---: | ---: |
| **`7Z (LZMA2 Solid MT)`** | **28.94 KiB** | **97.9%** | 2.0 MB/s | **97.3 MB/s (↑ 48.7×)** | **77.1 MB/s** |
| **`TAR.XZ (LZMA2 MT)`** | **28.86 KiB** | **97.9%** | 1.8 MB/s | **45.5 MB/s (↑ 25.3×)** | **61.6 MB/s** |
| `ZIP (Deflate SIMD)` | 90.54 KiB | 93.3% | 161.0 MB/s | **167.8 MB/s** | 85.8 MB/s |
| `TAR.GZ (Gzip)` | 93.11 KiB | 93.1% | 119.2 MB/s | **146.6 MB/s** | 96.3 MB/s |
| `OXZ (Pure-Rust MT)` | 90.56 KiB | 93.3% | 131.0 MB/s | 102.4 MB/s | 88.0 MB/s |
| `ZIP (Zstd MT)` | 46.30 KiB | 96.6% | — | **70.2 MB/s** | 72.9 MB/s |
| `TAR.ZST (Zstd MT)` | 45.70 KiB | 96.6% | 42.0 MB/s | 42.6 MB/s | 84.9 MB/s |
| `TAR.BZ2 (Bzip2)` | 49.58 KiB | 96.3% | 10.1 MB/s | 10.2 MB/s | 48.1 MB/s |

### 2. Mixed Project Corpus (`54.17 MiB` · 120 files: 100 `.rs` + 20 `.jpg/.png/.mp4/.webp`)

| Tool / Format | **Compress Time (Speed)** | vs Bandizip | Extract Time (Speed) | Output Size |
| :--- | ---: | :---: | ---: | ---: |
| **OxideZip `.zip` Deflate L6** | **102.2 ms (529.8 MB/s)** | **3.40× faster** | 296.4 ms (182.8 MB/s) | 15.02 MiB |
| **OxideZip `.zip` Zstd L3** | **103.0 ms (525.7 MB/s)** | **3.37× faster & smaller** | 305.5 ms (177.3 MB/s) | **12.49 MiB** |
| **OxideZip `.tar.zst` L3** | **136.0 ms (398.3 MB/s)** | 2.55× faster (vs zip) | 362.0 ms (149.6 MB/s) | **11.76 MiB** |
| **OxideZip `.oxz` L5** | **167.8 ms (322.9 MB/s)** | 2.07× faster (vs zip) | 323.4 ms (167.5 MB/s) | 13.90 MiB |
| **OxideZip `.7z` L5** | **224.6 ms (241.2 MB/s)** | **14.21× faster** | 319.6 ms (169.5 MB/s) | 11.84 MiB |
| Bandizip 7.42 `.zip` L5 | 347.4 ms (155.9 MB/s) | baseline | **270.6 ms (200.2 MB/s)** | 13.24 MiB |
| Bandizip 7.42 `.7z` L5 | 3,190.9 ms (17.0 MB/s) | baseline | **274.8 ms (197.1 MB/s)** | 11.73 MiB |

### 3. Pure Source Corpus (`42.45 MiB` · 100 `.rs` files · zero media)

| Tool / Format | **Compress Time (Speed)** | vs Bandizip | Extract Time (Speed) | Output Size |
| :--- | ---: | :---: | ---: | ---: |
| **OxideZip `.zip` Zstd L3** | **73.5 ms (577.2 MB/s)** | **3.55× faster · ~½ size** | 256.3 ms (165.6 MB/s) | **0.77 MiB** |
| **OxideZip `.zip` Deflate L6** | **90.3 ms (470.1 MB/s)** | **2.89× faster** | 257.2 ms (165.1 MB/s) | 3.30 MiB |
| **OxideZip `.tar.zst` L3** | **96.0 ms (442.1 MB/s)** | 2.72× faster (vs zip) | 266.7 ms (159.2 MB/s) | **0.01 MiB** |
| **OxideZip `.7z` L5** | **147.3 ms (288.1 MB/s)** | **17.73× faster** | 327.3 ms (129.7 MB/s) | 0.13 MiB |
| Bandizip 7.42 `.zip` L5 | 261.2 ms (162.5 MB/s) | baseline | **248.8 ms (170.6 MB/s)** | 1.51 MiB |
| Bandizip 7.42 `.7z` L5 | 2,611.3 ms (16.3 MB/s) | baseline | **231.4 ms (183.4 MB/s)** | **0.01 MiB** |

> **Full Cross-Tool Verification**: `m_ox.7z`, `m_ox.zip`, `s_ox.7z`, and exhaustive `L0`–`L9` non-power-of-two `.7z` archives all pass Bandizip `bz.exe t -y` (`exit 0`), and Bandizip-created `.7z` archives pass `oxidezip test` (`exit 0`). For full transparency, Bandizip edges ahead slightly in single-archive extraction speed and pure-source `.7z` final ratio, while OxideZip dominates in **compression throughput (`14×–17.7×` on `.7z`, `3.4×–3.5×` on `.zip`), `< 5 MB` footprint, zero-ad MIT licensing, and dual-mode UX**.

---

<a id="visual-tour"></a>
## Visual Tour

### Developer Mode (Warm Obsidian Dark Theme)
10-button pro toolbar, 6-column file table with compression ratios, `F3` text/Hex quick preview, and responsive animated hover states.

<p align="center">
  <img src="docs/images/gui-developer.png" width="820" alt="OxideZip Developer Mode (Warm Obsidian Dark Theme)" />
</p>

### Smart 16-Format Default Archiver in Settings
Powered by `AssocQueryStringW` (accurately reads Windows 11 24H2/26H2 `UserChoiceLatest`), dedicated per-extension ProgIDs, and 16 clickable status pills that launch Windows' native `SHOpenWithDialog` ("Always").

<p align="center">
  <img src="docs/images/gui-settings.png" width="800" alt="OxideZip Smart 16-Format Default Archiver Pills" />
</p>

### Customer Mode Welcome Screen
Custom 38px borderless draggable titlebar, flagship squircle emblem, tactile rounded-pill buttons, and drag-and-drop multi-archive batch extraction.

<p align="center">
  <img src="docs/images/gui-welcome.png" width="800" alt="OxideZip Welcome Workspace" />
</p>

---

## Dual-Mode Feature Matrix

| Feature | Customer Mode (Default) | Developer Mode (Pro) |
| :--- | :---: | :---: |
| Open, browse, sort & search archives | ✅ | ✅ |
| Simple compress presets (`.zip` / `.7z` / Store) | ✅ | All 12 formats, levels, threads, `.001` split, excludes |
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
| **OXZ** | `.oxz` | ✅ | — | ✅ | Pure-Rust LZSS + Canonical Huffman + BLAKE3 |
| **ZIP** | `.zip/.cbz/.whl/.jar` | ✅ | ✅ | ✅ | `zip` + `zlib-rs` SIMD + Zstd MT + GBK fallback |
| **7-Zip** | `.7z` | ✅ | ✅ | ✅ | `sevenz-rust2` (parallel solid LZMA2 + header encryption) |
| **TAR.ZST** | `.tar.zst/.tzst` | ✅ | — | ✅ | `tar` + `zstdmt` |
| **TAR.XZ** | `.tar.xz/.txz` | ✅ | — | ✅ | `tar` + `XzWriterMt` (multi-threaded LZMA2) |
| **TAR.GZ / BZ2 / TAR** | `.tar.gz/.tar.bz2/.tar` | ✅ | — | — | `tar` + `flate2` / `bzip2` |
| **GZ / ZST / XZ / BZ2** | `.gz/.zst/.xz/.bz2` | Single | — | Zstd / XZ | Streaming codecs |
| **Split Volumes** | `.001/.002/...` | ✅ | — | — | Auto-detect & streaming reassembly |

---

<a id="security-architecture"></a>
## Security Architecture

Verified across **33/33 automated tests** and `cargo clippy --workspace --all-targets -- -D warnings` (0 warnings):

- **Zip Slip & Symlink Escape Defense**: every extracted entry passes `sanitize_archive_path` + `resolve_safe_destination_with_canon`; TAR skips symlinks, hardlinks, and device nodes; directory append disables symlink following.
- **NTFS ADS & Windows Reserved Names**: rejects `:` in path segments and reserved DOS names (`CON`, `PRN`, `AUX`, `NUL`, `COM1`–`COM9`, `LPT1`–`LPT9`).
- **Zip Bomb & Crafted Index Limits**: `BudgetTracker` enforces extracted byte and entry caps; `.oxz` validates header bounds and per-chunk limits (`≤ 64 MiB`) with BLAKE3 integrity verification.
- **Dangerous Executable Blocklist**: prevents directly launching 40+ risky extensions (`.exe`, `.msi`, `.bat`, `.ps1`, `.lnk`, `.jar`, `.iso`, etc.), normalizing trailing dots/spaces and ADS tricks.
- **Windows `UserChoice` Compliance**: uses only documented HKCU APIs, `AssocQueryStringW`, `SHOpenWithDialog`, and Microsoft's official Default Apps deep link — never spoofs or bypasses `UserChoice` hashes.
- **Minimal Audited `unsafe`**: strictly confined to `zip_fmt.rs` CP936 GBK decoding and `win_assoc.rs` Win32 Registry/Shell FFI.

---

<a id="binary-size-evolution"></a>
## Binary Size Evolution

| Artifact | v0.1.0 | v0.2.0 | v0.5.0 | v0.6.0 | v0.7.0 | v1.0.0 | v1.0.1 | **v1.1.0** |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| **`oxidezip-gui.exe`** | 17.88 MiB | 4.49 MiB | 4.69 MiB | 4.72 MiB | 4.73 MiB | 4.76 MiB | 4.77 MiB | **4.77 MiB (`4,999,168 B`)** |
| **`oxidezip.exe`** | 4.65 MiB | 1.89 MiB | 2.00 MiB | 2.00 MiB | 2.00 MiB | 2.00 MiB | 2.00 MiB | **2.00 MiB (`2,097,664 B`)** |

> In `v1.1.0`, stripping unused default C features from `zstd` (`legacy`, `arrays`, `zdict_builder`) reclaimed enough space to enable `lzma-rust2 opt-level = 2` and `XzWriterMt` while staying strictly below **`5,000,000` bytes**.

---

<a id="quick-start"></a>
## Quick Start

### 1. Portable Windows Build
Download **`OxideZip-v1.1.0-windows-x86_64.zip`** from [Releases v1.1.0](https://github.com/whr-1026/oxidezip/releases/tag/v1.1.0), unzip anywhere, and launch `oxidezip-gui.exe`.  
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

### 3. Optional Context-Menu Script
```powershell
powershell -ExecutionPolicy Bypass -File .\scripts\install-context-menu.ps1
# Cleanly remove all OxideZip HKCU associations:
powershell -ExecutionPolicy Bypass -File .\scripts\install-context-menu.ps1 -Uninstall
```

### 4. Build from Source
```powershell
git clone https://github.com/whr-1026/oxidezip.git
cd oxidezip
cargo test --workspace
cargo build --release --workspace
```

---

<div align="center">

**[MIT License](LICENSE)** · **[CHANGELOG](CHANGELOG.md)** · **[简体中文 README](README.md)** · **Made with Rust by [whr-1026](https://github.com/whr-1026)**

</div>

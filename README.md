<div align="center">

# OxideZip

**极速多核 · `< 5 MB` 纯 Rust 极简压缩与解压客户端（v0.4.0）**

**A fast multi-core, utilitarian, full-featured compression & decompression suite written in Rust — `4.65 MiB` desktop client, CLI, and pure-Rust parallel `.oxz` engine.**

[![Rust](https://img.shields.io/badge/Rust-1.101%2B-orange?logo=rust)](https://www.rust-lang.org/)
[![Client Size](https://img.shields.io/badge/GUI%20Size-4.65%20MiB-107c10)](#体积对比)
[![Speed vs Bandizip](https://img.shields.io/badge/ZIP%20Compress-3.7%C3%97%20vs%20Bandizip-0067c0)](#横向对比与实测基准)
[![Formats](https://img.shields.io/badge/Formats-12%20%2B%20Split%20.001-0067c0)](#支持格式)
[![License](https://img.shields.io/badge/License-MIT-555555)](LICENSE)
[![CI](https://github.com/whr-1026/oxidezip/actions/workflows/ci.yml/badge.svg)](https://github.com/whr-1026/oxidezip/actions)

[界面预览](#界面预览) · [横向对比与实测基准](#横向对比与实测基准) · [功能清单](#功能清单) · [支持格式](#支持格式) · [快速开始](#快速开始) · [下载 v0.4.0](https://github.com/whr-1026/oxidezip/releases/latest)

<br />

<img src="docs/images/gui-showcase.png" width="800" alt="OxideZip v0.4.0 — Windows 11 极简中性浅色实用界面" />

</div>

---

<a id="界面预览"></a>
## 界面预览 / Screenshots

<p align="center">
  <img src="docs/images/gui-welcome.png" width="760" alt="OxideZip v0.4.0 空闲工作区" />
</p>

---

<a id="横向对比与实测基准"></a>
## 横向对比与实测基准：OxideZip vs WinRAR vs Bandizip

### 综合能力与竞争优势对比

| 维度 | **OxideZip v0.4.0** | **Bandizip 7.42** | **WinRAR** |
| :--- | :--- | :--- | :--- |
| **客户端体积 / 安装占用** | **4.65 MiB** 单文件便携（免安装） | ~23.13 MiB（本机实测安装目录） | 独立安装包 + 注册组件 |
| **授权 / 广告 / 弹窗** | **MIT 开源免费 · 零广告 · 零弹窗** | 免费版含广告，专业版付费 | 40 天试用弹窗，付费授权 |
| **多核并行压缩** | ✅ **ZIP（Deflate/Zstd）/ OXZ / 7Z / TAR.ZST** 全多核 | ✅ ZIP / 7Z 多核 | ✅ RAR / ZIP 多核 |
| **SIMD 加速 Deflate** | ✅ **`zlib-rs`（AVX2/SSE4.2）** | ✅ 原生 C/ASM | ✅ 原生 C/ASM |
| **高速归档（媒体免重复压缩）** | ✅ **内置且默认开启**（50+ 扩展名） | ✅ 免费版支持 | — |
| **资源管理器一键无窗操作** | ✅ `--smart-extract` / `--quick-zip`（零 OpenGL 冷启动） | ✅ 完整右键集成 | ✅ 完整右键集成 |
| **拖放多包批量智能解压** | ✅ 拖入多个压缩包自动批量解压 | ✅ 右键支持 | ✅ 右键支持 |
| **内建三合一哈希校验** | ✅ **单次流式 CRC32 + SHA-256 + BLAKE3 + 自动比对** | 付费/部分格式 | 仅基础校验 |
| **安全默认防护** | ✅ **默认拦截 Zip Slip / 逃逸软链 / Zip Bomb + 禁直接运行包内可执行文件** | 基础防护 | 基础防护（历史曾有路径漏洞） |
| **现代格式（Zstd / OXZ）** | ✅ **ZIP-Zstd / TAR.ZST / 自研并行 `.oxz`** | 部分解压 | 仅有限支持 |
| **专有格式边界（诚实标注）** | ❌ **不包含闭源 `.rar5` / `.rev` 恢复记录 / SFX 自解压** | ✅ 解压 RAR | ✅ 独家 `.rar5` 与 `.rev` 恢复记录 |

### 实测基准（Windows 11 · 32 逻辑核心 · 各取 3 次中位数）

#### 语料 1：混合项目（36.78 MiB · 120 文件：100 个 `.rs` 源码 + 20 个 `.jpg/.png/.mp4/.webp` 随机媒体）

| 工具 / 格式 | v0.3.0 压缩 | **v0.4.0 压缩** | 对比 Bandizip | v0.3.0 解压 | **v0.4.0 解压** | 产物大小 |
| :--- | ---: | ---: | :---: | ---: | ---: | ---: |
| **OxideZip (.zip Zstd L3)** | 187.0 ms | **77.1 ms (477.3 MB/s)** | **快 3.95×** | 443.9 ms | **306.5 ms (120.0 MB/s)** | **11.78 MiB** |
| **OxideZip (.zip Deflate L6)** | 390.3 ms | **92.5 ms (397.8 MB/s)** | **快 3.29×** | 438.0 ms | **271.1 ms (135.7 MB/s)** | 11.96 MiB |
| **OxideZip (.tar.zst L3)** | 148.1 ms | **114.1 ms (322.3 MB/s)** | **快 2.67×** | 438.2 ms | **326.0 ms (112.8 MB/s)** | **11.74 MiB** |
| **OxideZip (.oxz L5)** | 412.0 ms | **135.4 ms (271.6 MB/s)** | **快 2.25×** | 482.8 ms | **292.1 ms (125.9 MB/s)** | 11.97 MiB |
| **Bandizip 7.42 (.zip L5)** | — | 304.2 ms (120.9 MB/s) | 基准 | — | 261.7 ms (140.5 MB/s) | 11.90 MiB |
| **Win11 `tar.exe` (.zip)** | — | 391.4 ms (94.0 MB/s) | — | — | 169.9 ms (216.6 MB/s) | 11.90 MiB |
| **Bandizip 7.42 (.7z L5)** | — | 783.3 ms (47.0 MB/s) | — | — | 295.4 ms (124.5 MB/s) | 11.73 MiB |
| **OxideZip (.7z L5)** | 5734.2 ms | 5486.0 ms (6.7 MB/s) | 纯 Rust LZMA2 较慢 | 561.2 ms | 556.7 ms (66.1 MB/s) | 11.77 MiB |

#### 语料 2：纯源码文本（25.07 MiB · 100 个 `.rs` 文件 · 零媒体文件，无高速归档加成）

| 工具 / 格式 | **压缩耗时 / 吞吐** | 对比 Bandizip | **解压耗时 / 吞吐** | 产物大小 |
| :--- | ---: | :---: | ---: | ---: |
| **OxideZip v0.4.0 (.zip Deflate L6)** | **54.1 ms (463.5 MB/s)** | **快 3.74×** | **242.1 ms (103.5 MB/s)** | 0.24 MiB |
| **OxideZip v0.4.0 (.zip Zstd L3)** | **64.0 ms (391.6 MB/s)** | **快 3.16×** | 254.9 ms (98.3 MB/s) | **0.05 MiB** |
| **OxideZip v0.4.0 (.tar.zst L3)** | **87.1 ms (287.7 MB/s)** | **快 2.32×** | 264.5 ms (94.8 MB/s) | **0.01 MiB** |
| **OxideZip v0.4.0 (.oxz L5)** | **109.6 ms (228.7 MB/s)** | **快 1.84×** | **243.8 ms (102.8 MB/s)** | 0.24 MiB |
| **Bandizip 7.42 (.zip L5)** | 202.1 ms (124.0 MB/s) | 基准 | 247.8 ms (101.1 MB/s) | 0.17 MiB |
| **Win11 `tar.exe` (.zip)** | 159.7 ms (156.9 MB/s) | — | 142.9 ms (175.4 MB/s) | 0.17 MiB |

> **诚实说明**：本机未安装 WinRAR，因此实测数据对比对象为本机已安装的 **Bandizip 7.42** 与 **Windows 11 内置 `tar.exe`**；同时纯 Rust `sevenz-rust2` 的 `.7z` LZMA2 压缩目前仍慢于 C/ASM 编写的 Bandizip，日常高速归档推荐首选 **`.zip (Deflate/Zstd)`、`.tar.zst` 或 `.oxz`**。

---

<a id="功能清单"></a>
## 功能清单（v0.4.0 完备升级）

- **多核极速引擎（v0.4.0）**
  - **多核并行 ZIP 压缩与解压**：基于 `ZipFileBuilder` + `PreparedZipFile` 有界批处理并行压缩，`par_chunks` 限流并行解压（最多 8 线程）
  - **SIMD `zlib-rs`**：切换 `flate2` / `zip` 到 AVX2/SSE4.2 加速的 `zlib-rs` 后端
  - **高速归档（Auto-Store）**：默认自动以 `Stored` 方式存入 `.jpg/.png/.mp4/.webp/.zip/.7z/.rar/.gz/.zst` 等不可压缩扩展名（GUI 可勾选，CLI 可传 `--no-auto-store`）
  - **`.oxz` 跨文件分块并行批处理** + 缓冲 I/O + 非重叠匹配 `extend_from_within` 加速
  - **单趟流式选择性解压**：重构 `extract_entries` 与 `extract_single_entry`，彻底消除重复扫描与 512 MiB 内存上限
- **更方便的日常工作流**
  - **资源管理器一键无窗动作**：右键 `OxideZip 智能解压到此处`（`--smart-extract`）与 `OxideZip 快速压缩为 .zip`（`--quick-zip`），跳过 OpenGL 初始化毫秒级完成并自动定位结果；加密包自动无缝拉起密码窗口
  - **多包拖放批量智能解压**：一次拖入多个压缩包自动逐个智能解压
  - **安全「用默认程序打开」**：包内文件右键支持临时提取并用系统默认程序打开（自动拦截 `.exe/.bat/.ps1/.js/.msi` 等危险可执行后缀，退出自动清理临时目录）
  - **只读文件覆盖修复**：Windows 上 `Overwrite` 策略自动清除目标文件只读属性后安全覆盖
- **完整管理与极简界面**
  - Windows 11 Fluent 中性浅色（默认）/ 中性深色，38px 扁平工具栏 + 可点击面包屑 + 实时筛选 + 可排序多选表格
  - 支持追加、删除、格式转换、`.001` 分卷切片与透明打开、`F3` 文本/Hex 快速查看、单次流式 `CRC32 / SHA-256 / BLAKE3` 哈希比对
  - 快捷键：`Ctrl+O` / `Ctrl+N` / `Ctrl+E` / `Ctrl+T` / `Ctrl+A` / `Enter` / `Esc` / `Backspace` / `F3` / `Delete`

<a id="体积对比"></a>
## 体积对比

| 产物 | v0.1.0 | v0.2.0 | v0.3.0 | **v0.4.0（多核极速版）** |
| :--- | ---: | ---: | ---: | ---: |
| `oxidezip-gui.exe`（桌面客户端） | 17.88 MiB | 4.49 MiB | 4.57 MiB | **4.65 MiB (`4,878,848 B`)** |
| `oxidezip.exe`（命令行工具） | 4.65 MiB | 1.89 MiB | 1.93 MiB | **2.00 MiB (`2,094,592 B`)** |

<a id="支持格式"></a>
## 支持格式

| 格式 | 扩展名 | 多文件 | AES-256 | 多线程 | 引擎 |
| :--- | :--- | :---: | :---: | :---: | :--- |
| **OXZ** | `.oxz` | ✅ | — | ✅ | 自研纯 Rust LZSS + Canonical Huffman + BLAKE3（跨文件并行） |
| **ZIP** | `.zip/.cbz/.whl/.jar` | ✅ | ✅ | ✅ | `zip` + `zlib-rs` SIMD（并行压缩/解压 + 高速归档 + GBK 回退） |
| **7-Zip** | `.7z` | ✅ | ✅ | ✅ | `sevenz-rust2`（纯 Rust LZMA2 多线程 + 头加密） |
| **TAR.ZST** | `.tar.zst/.tzst` | ✅ | — | ✅ | `tar` + `zstdmt` |
| **TAR.GZ / XZ / BZ2 / TAR** | `.tar.gz/.tar.xz/.tar.bz2/.tar` | ✅ | — | — | `tar` + `flate2 (zlib-rs)` / `lzma-rust2` / `bzip2` |
| **GZ / ZST / XZ / BZ2** | `.gz/.zst/.xz/.bz2` | 单文件 | — | Zstd | 对应流式引擎 |
| **分卷包** | `.001/.002/...` | ✅ | — | — | 自动检测序列并流式合并 |

<a id="快速开始"></a>
## 快速开始

1. 下载 [OxideZip-v0.4.0-windows-x86_64.zip](https://github.com/whr-1026/oxidezip/releases/latest)，解压后双击 `oxidezip-gui.exe`。
2. （可选）注册 Windows 右键 **「打开方式」**、**默认应用** 与 **一键智能解压 / 快速压缩为 .zip**：
   ```powershell
   powershell -ExecutionPolicy Bypass -File .\scripts\install-context-menu.ps1
   # 卸载：
   powershell -ExecutionPolicy Bypass -File .\scripts\install-context-menu.ps1 -Uninstall
   ```
3. 常用 CLI 指令（`oxidezip`）：
   ```powershell
   oxidezip c out.zip .\folder -l 6                 # 多核 SIMD + 高速归档
   oxidezip c out.zip .\folder --no-auto-store      # 强制压缩所有文件
   oxidezip c out.oxz .\folder -l 6 --split-mb 50   # 多线程 + 50MB 分卷
   oxidezip add out.zip .\extra.txt --subdir docs   # 追加文件
   oxidezip delete out.zip old.txt                  # 删除条目
   oxidezip convert out.zip out.tar.zst             # 格式转换
   oxidezip hash out.zip                            # CRC32 / SHA-256 / BLAKE3
   oxidezip x out.zip -o .\dest --smart             # 智能安全解压
   ```

- 开源协议：[MIT License](LICENSE)
- 更新日志：[CHANGELOG.md](CHANGELOG.md)

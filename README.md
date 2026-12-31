<div align="center">

# OxideZip

**面向每个人的极简双模式压缩工具 · 默认客户模式开箱即用，设置可切开发模式（4.69 MiB）**

**A customer-first, dual-mode, multi-core compression & decompression suite written in Rust — `4.69 MiB` desktop client with simple Customer Mode (default) and full Developer Mode.**

[![Rust](https://img.shields.io/badge/Rust-1.101%2B-orange?logo=rust)](https://www.rust-lang.org/)
[![Client Size](https://img.shields.io/badge/GUI%20Size-4.69%20MiB-107c10)](#体积对比)
[![Speed vs Bandizip](https://img.shields.io/badge/ZIP%20Compress-3.7%C3%97%20vs%20Bandizip-0067c0)](#横向对比与实测基准)
[![Formats](https://img.shields.io/badge/Formats-12%20%2B%20Split%20.001-0067c0)](#支持格式)
[![License](https://img.shields.io/badge/License-MIT-555555)](LICENSE)
[![CI](https://github.com/whr-1026/oxidezip/actions/workflows/ci.yml/badge.svg)](https://github.com/whr-1026/oxidezip/actions)

[双模式预览](#双模式预览) · [横向对比与实测基准](#横向对比与实测基准) · [功能清单](#功能清单) · [支持格式](#支持格式) · [快速开始](#快速开始) · [下载 v0.5.0](https://github.com/whr-1026/oxidezip/releases/latest)

<br />

<img src="docs/images/gui-showcase.png" width="800" alt="OxideZip v0.5.0 — 客户模式（默认，简洁易懂）" />

</div>

---

<a id="双模式预览"></a>
## 双模式预览 / Dual Mode UI

打开软件默认进入**客户模式**，去掉所有专业术语与低频按钮，让普通用户一眼就会用；点击右上角 **「设置」**（或右下角模式文字）即可随时切换到 **开发模式** 并自动记忆配置（`%APPDATA%\OxideZip\settings.ini`）。

### 1. 客户模式（默认 · 简洁易用）
- 顶部仅保留 4 个核心按钮：`打开` / `压缩` / `解压` / `一键解压`
- 首页直接提供两大操作按钮：**打开压缩包** 与 **压缩文件 / 文件夹**
- 列表仅显示 3 列：`名称` / `大小` / `修改时间`（双击文件直接用系统默认程序打开）
- 压缩弹窗提供 3 个通俗预设：**推荐（通用 .zip）**、**体积更小（.7z）**、**仅打包（不压缩）**

<p align="center">
  <img src="docs/images/gui-welcome.png" width="760" alt="OxideZip v0.5.0 客户模式欢迎首页" />
</p>

### 2. 开发模式（设置内切换 · 专业完整功能）
- 解锁全部高级工具：`追加`、`智能解压`、`测试`、`删除`、`转换`、`信息/哈希`、`测速`
- 完整 6 列技术视图：`名称` / `大小` / `压缩后` / `压缩率` / `修改时间` / `方式`
- 完整压缩参数：12 种格式、ZIP 算法、0/1/3/6/9 等级、多线程、`.001` 分卷切片、排除规则、高速归档、自动校验、AES-256
- 拖放非压缩包文件到已打开压缩包直接追加；双击文件直接 `F3` 文本 / Hex 预览

<p align="center">
  <img src="docs/images/gui-developer.png" width="760" alt="OxideZip v0.5.0 开发模式完整视图" />
</p>

---

<a id="横向对比与实测基准"></a>
## 横向对比与实测基准：OxideZip vs WinRAR vs Bandizip

### 综合能力与竞争优势对比

| 维度 | **OxideZip v0.5.0** | **Bandizip 7.42** | **WinRAR** |
| :--- | :--- | :--- | :--- |
| **客户端体积 / 安装占用** | **4.69 MiB** 单文件便携（免安装） | ~23.13 MiB（本机实测安装目录） | 独立安装包 + 注册组件 |
| **上手门槛 / 双模式** | **默认客户模式极简易懂 + 设置切开发模式** | 单一专业界面 | 单一传统界面 |
| **授权 / 广告 / 弹窗** | **MIT 开源免费 · 零广告 · 零弹窗** | 免费版含广告，专业版付费 | 40 天试用弹窗，付费授权 |
| **多核并行压缩** | ✅ **ZIP（Deflate/Zstd）/ OXZ / 7Z / TAR.ZST** 全多核 | ✅ ZIP / 7Z 多核 | ✅ RAR / ZIP 多核 |
| **SIMD 加速 Deflate** | ✅ **`zlib-rs`（AVX2/SSE4.2）** | ✅ 原生 C/ASM | ✅ 原生 C/ASM |
| **高速归档（媒体免重复压缩）** | ✅ **内置且默认开启**（50+ 扩展名） | ✅ 免费版支持 | — |
| **资源管理器一键无窗操作** | ✅ `--smart-extract` / `--quick-zip` | ✅ 完整右键集成 | ✅ 完整右键集成 |
| **内建三合一哈希校验** | ✅ **开发模式：CRC32 + SHA-256 + BLAKE3** | 付费/部分格式 | 仅基础校验 |
| **内置基准测速** | ✅ **开发模式一键测速 7 种格式** | — | 仅基准测试 |
| **专有格式边界（诚实标注）** | ❌ **不包含闭源 `.rar5` / `.rev` 恢复记录 / SFX 自解压** | ✅ 解压 RAR | ✅ 独家 `.rar5` 与 `.rev` |

### 实测基准（Windows 11 · 32 逻辑核心 · 各取 3 次中位数 · v0.4.0 同款核心引擎实测）

#### 语料 1：混合项目（36.78 MiB · 120 文件：100 个 `.rs` 源码 + 20 个 `.jpg/.png/.mp4/.webp` 随机媒体）

| 工具 / 格式 | **压缩耗时 / 吞吐** | 对比 Bandizip | **解压耗时 / 吞吐** | 产物大小 |
| :--- | ---: | :---: | ---: | ---: |
| **OxideZip (.zip Zstd L3)** | **77.1 ms (477.3 MB/s)** | **快 3.95×** | **306.5 ms (120.0 MB/s)** | **11.78 MiB** |
| **OxideZip (.zip Deflate L6)** | **92.5 ms (397.8 MB/s)** | **快 3.29×** | **271.1 ms (135.7 MB/s)** | 11.96 MiB |
| **OxideZip (.tar.zst L3)** | **114.1 ms (322.3 MB/s)** | **快 2.67×** | **326.0 ms (112.8 MB/s)** | **11.74 MiB** |
| **OxideZip (.oxz L5)** | **135.4 ms (271.6 MB/s)** | **快 2.25×** | **292.1 ms (125.9 MB/s)** | 11.97 MiB |
| **Bandizip 7.42 (.zip L5)** | 304.2 ms (120.9 MB/s) | 基准 | 261.7 ms (140.5 MB/s) | 11.90 MiB |
| **Win11 `tar.exe` (.zip)** | 391.4 ms (94.0 MB/s) | — | 169.9 ms (216.6 MB/s) | 11.90 MiB |
| **Bandizip 7.42 (.7z L5)** | 783.3 ms (47.0 MB/s) | — | 295.4 ms (124.5 MB/s) | 11.73 MiB |
| **OxideZip (.7z L5)** | 5486.0 ms (6.7 MB/s) | 纯 Rust LZMA2 较慢 | 556.7 ms (66.1 MB/s) | 11.77 MiB |

#### 语料 2：纯源码文本（25.07 MiB · 100 个 `.rs` 文件 · 零媒体文件）

| 工具 / 格式 | **压缩耗时 / 吞吐** | 对比 Bandizip | **解压耗时 / 吞吐** | 产物大小 |
| :--- | ---: | :---: | ---: | ---: |
| **OxideZip (.zip Deflate L6)** | **54.1 ms (463.5 MB/s)** | **快 3.74×** | **242.1 ms (103.5 MB/s)** | 0.24 MiB |
| **OxideZip (.zip Zstd L3)** | **64.0 ms (391.6 MB/s)** | **快 3.16×** | 254.9 ms (98.3 MB/s) | **0.05 MiB** |
| **OxideZip (.tar.zst L3)** | **87.1 ms (287.7 MB/s)** | **快 2.32×** | 264.5 ms (94.8 MB/s) | **0.01 MiB** |
| **OxideZip (.oxz L5)** | **109.6 ms (228.7 MB/s)** | **快 1.84×** | **243.8 ms (102.8 MB/s)** | 0.24 MiB |
| **Bandizip 7.42 (.zip L5)** | 202.1 ms (124.0 MB/s) | 基准 | 247.8 ms (101.1 MB/s) | 0.17 MiB |
| **Win11 `tar.exe` (.zip)** | 159.7 ms (156.9 MB/s) | — | 142.9 ms (175.4 MB/s) | 0.17 MiB |

---

<a id="功能清单"></a>
## 功能清单对比（客户模式 vs 开发模式）

| 功能 | 客户模式（默认） | 开发模式（设置切换） |
| :--- | :---: | :---: |
| 打开 / 浏览 / 搜索压缩包 | ✅ | ✅ |
| 极简压缩（推荐 ZIP / 更小 7Z / 仅打包） | ✅ | 完整 12 格式 + 算法/等级/线程/分卷/排除 |
| 一键智能解压 & 多包拖放批量解压 | ✅ | ✅ |
| 选择性解压选中文件 | ✅ | ✅ |
| 密码保护 / 加密解压 | ✅（可折叠） | ✅（AES-256 + 头加密） |
| 双击文件用系统默认程序打开（拦截危险后缀） | ✅（默认双击） | ✅（右键菜单） |
| 浅色 / 深色主题与设置持久化 | ✅ | ✅ |
| 包内追加 / 删除 / 格式转换 | — | ✅ |
| `F3` 文本 / Hex 快速预览 | 右键「预览内容」 | ✅（默认双击 & `F3`） |
| 同名冲突策略（覆盖/跳过/重命名/报错） | 自动覆盖 | ✅ |
| 三合一哈希计算与官方值比对（CRC32/SHA-256/BLAKE3） | — | ✅ |
| 内置 7 格式性能测速面板 | — | ✅ |

<a id="体积对比"></a>
## 体积对比

| 产物 | v0.1.0 | v0.2.0 | v0.3.0 | v0.4.0 | **v0.5.0（双模式）** |
| :--- | ---: | ---: | ---: | ---: | ---: |
| `oxidezip-gui.exe`（桌面客户端） | 17.88 MiB | 4.49 MiB | 4.57 MiB | 4.65 MiB | **4.69 MiB (`4,913,152 B`)** |
| `oxidezip.exe`（命令行工具） | 4.65 MiB | 1.89 MiB | 1.93 MiB | 2.00 MiB | **2.00 MiB (`2,094,592 B`)** |

<a id="支持格式"></a>
## 支持格式

| 格式 | 扩展名 | 多文件 | AES-256 | 多线程 | 引擎 |
| :--- | :--- | :---: | :---: | :---: | :--- |
| **OXZ** | `.oxz` | ✅ | — | ✅ | 自研纯 Rust LZSS + Canonical Huffman + BLAKE3 |
| **ZIP** | `.zip/.cbz/.whl/.jar` | ✅ | ✅ | ✅ | `zip` + `zlib-rs` SIMD（并行压缩/解压 + 高速归档 + GBK 回退） |
| **7-Zip** | `.7z` | ✅ | ✅ | ✅ | `sevenz-rust2`（纯 Rust LZMA2 多线程 + 头加密） |
| **TAR.ZST** | `.tar.zst/.tzst` | ✅ | — | ✅ | `tar` + `zstdmt` |
| **TAR.GZ / XZ / BZ2 / TAR** | `.tar.gz/.tar.xz/.tar.bz2/.tar` | ✅ | — | — | `tar` + `flate2 (zlib-rs)` / `lzma-rust2` / `bzip2` |
| **GZ / ZST / XZ / BZ2** | `.gz/.zst/.xz/.bz2` | 单文件 | — | Zstd | 对应流式引擎 |
| **分卷包** | `.001/.002/...` | ✅ | — | — | 自动检测序列并流式合并 |

<a id="快速开始"></a>
## 快速开始

1. 下载 [OxideZip-v0.5.0-windows-x86_64.zip](https://github.com/whr-1026/oxidezip/releases/latest)，解压后双击 `oxidezip-gui.exe`（默认**客户模式**，点右上角「设置」可随时切换**开发模式**）。
2. 启动参数（可选，仅本次会话生效）：
   ```powershell
   oxidezip-gui.exe --mode customer   # 以客户模式启动
   oxidezip-gui.exe --mode developer  # 以开发模式启动
   oxidezip-gui.exe --smart-extract a.zip   # 无窗口智能解压
   oxidezip-gui.exe --quick-zip .\folder    # 无窗口快速压缩为 .zip
   ```
3. （可选）注册 Windows 右键 **「打开方式」**、**默认应用** 与 **一键智能解压 / 快速压缩为 .zip**：
   ```powershell
   powershell -ExecutionPolicy Bypass -File .\scripts\install-context-menu.ps1
   # 卸载：
   powershell -ExecutionPolicy Bypass -File .\scripts\install-context-menu.ps1 -Uninstall
   ```

- 开源协议：[MIT License](LICENSE)
- 更新日志：[CHANGELOG.md](CHANGELOG.md)

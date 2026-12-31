<div align="center">

# OxideZip

**基于 Rust 编写的现代跨平台压缩与解压套件（桌面客户端 · CLI · 核心库）**

**A fast, safe, clean-room compression & decompression suite written in Rust — Desktop Client, CLI, and pure-Rust parallel `.oxz` engine.**

[![Rust](https://img.shields.io/badge/Rust-1.101%2B-orange?logo=rust)](https://www.rust-lang.org/)
[![Platform](https://img.shields.io/badge/Platform-Windows%20%7C%20macOS%20%7C%20Linux-0ea5e9)](#快速开始)
[![Formats](https://img.shields.io/badge/Formats-12%20Supported-10b981)](#支持格式矩阵)
[![License](https://img.shields.io/badge/License-MIT-3b82f6)](LICENSE)
[![CI](https://github.com/whr-1026/oxidezip/actions/workflows/ci.yml/badge.svg)](https://github.com/whr-1026/oxidezip/actions)

[简体中文](#简体中文) · [English](#english) · [界面预览](#界面预览) · [性能基准](#性能基准) · [下载客户端](https://github.com/whr-1026/oxidezip/releases/latest)

<br />

<img src="docs/images/gui-showcase.png" width="900" alt="OxideZip 桌面客户端主界面 — 三栏浏览与免解压实时预览" />

</div>

---

<a id="界面预览"></a>
## 界面预览 / Screenshots

### 欢迎页 · 拖放秒开与 12 格式徽章（Welcome Dashboard）
<p align="center">
  <img src="docs/images/gui-welcome.png" width="880" alt="OxideZip 欢迎页与拖放区域" />
</p>

---

<a id="简体中文"></a>
## 简体中文

**OxideZip** 是一套从零设计的开源压缩与解压软件，主打 **桌面客户端（`oxidezip-gui`）** 开箱即用体验，同时提供脚本友好的命令行工具（`oxidezip`）与可复用的 Rust 核心库（`oxidezip-core`）。

### 核心亮点

- **精致原生桌面客户端（`oxidezip-gui`）**
  - 默认简体中文界面，顶部栏一键切换 **中文 / EN** 与 **深色 / 浅色** 主题。
  - 启动即加载系统中文字体（微软雅黑 / 等线 / 黑体 / 苹方 / Noto Sans CJK），告别乱码与豆腐块。
  - **三栏资源管理器**：左侧虚拟目录树与压缩包摘要卡片、中间面包屑导航 + 实时搜索 + 可排序表格（支持双击进入目录、右键「预览 / 仅解压此项 / 复制路径」）、右侧 **免解压快速预览面板**（UTF-8 文本/代码/Markdown/JSON 或二进制十六进制 Hex 视图）。
  - **全局拖放**：拖入压缩包秒开浏览，拖入文件或文件夹直接弹出新建压缩对话框。
  - 独立后台线程执行压缩/解压/校验/基准测试，实时显示进度条、MB/s 吞吐量与取消按钮，UI 全程保持流畅响应。
- **自研纯 Rust 并行 `.oxz` 引擎**：采用从零实现的 LZSS（32 KiB 滑动窗口 + 哈希链 + Lazy 匹配）与长度受限规范 Huffman 编码（严格满足 Kraft 不等式与 15-bit 上界），配合 `rayon` 分块多线程并行压缩/解压、BLAKE3 分块与整包完整性校验以及 O(1) 随机访问单文件预览。
- **老式中文 ZIP 完美兼容**：读取 ZIP 文件名时优先严格 UTF-8 解码，遇到未置位 UTF-8 标志的老式 Windows 中文 ZIP 自动回退 **GBK** 解码，彻底消除乱码。
- **默认安全加固**
  - **Zip Slip 防护**：严格拦截 `..` 路径穿越、绝对路径、Windows 盘符路径、NUL 字节及逃逸符号链接。
  - **Zip Bomb 防护**：全局累计解压字节预算限制（`max_total_size`，默认 16 GiB）与最大条目数上限（默认 1,000,000）。
  - **AES-256 加密/解密**：完整支持 WinZip AES-256（`.zip`）与 7-Zip AES-256（`.7z`，含文件头加密）。
- **智能解压（Smart Extract）**：单根目录压缩包直接解压避免 `foo/foo/` 套娃；多根目录散装压缩包自动创建 `<包名>/` 子目录防止污染桌面或下载目录。

<a id="支持格式矩阵"></a>
### 支持格式矩阵

| 格式 | 扩展名 | 多文件 | AES-256 加密 | 多线程 | 引擎实现 |
| :--- | :--- | :---: | :---: | :---: | :--- |
| **OXZ** | `.oxz` | ✅ | — | ✅ | **自研纯 Rust LZSS + Canonical Huffman + BLAKE3** |
| **ZIP** | `.zip` / `.cbz` / `.whl` / `.jar` | ✅ | ✅ | — | `zip`（Deflate / Zstd / Bzip2 / Stored + GBK 回退） |
| **7-Zip** | `.7z` | ✅ | ✅ | ✅ | `sevenz-rust2`（纯 Rust LZMA2 多线程 + 文件头加密） |
| **TAR.ZST** | `.tar.zst` / `.tzst` | ✅ | — | ✅ | `tar` + `zstdmt` |
| **TAR.GZ** | `.tar.gz` / `.tgz` | ✅ | — | — | `tar` + `flate2` |
| **TAR.XZ** | `.tar.xz` / `.txz` | ✅ | — | — | `tar` + `lzma-rust2`（纯 Rust） |
| **TAR.BZ2** | `.tar.bz2` / `.tbz2` | ✅ | — | — | `tar` + `bzip2` |
| **TAR** | `.tar` | ✅ | — | — | `tar`（安全遍历解包） |
| **ZSTD** | `.zst` | 单文件 | — | ✅ | `zstdmt` |
| **GZIP** | `.gz` | 单文件 | — | — | `flate2` |
| **XZ** | `.xz` | 单文件 | — | — | `lzma-rust2`（纯 Rust） |
| **BZIP2** | `.bz2` | 单文件 | — | — | `bzip2` |

<a id="性能基准"></a>
### 实测性能基准（Benchmark）

以下数据由 `oxidezip bench -l 6` 在 Windows 10/11（Release 构建）实测得出：

#### 内置 ~2 MiB 混合语料（Rust 源码 + JSON + 日志）

| 引擎 / 格式 | 压缩后体积 | 节省率 | 压缩速度 (MB/s) | 解压速度 (MB/s) |
| :--- | ---: | ---: | ---: | ---: |
| **OXZ (Pure-Rust MT)** | **90.56 KiB** | **93.3%** | **85.5** | **60.5** |
| ZIP (Deflate) | 90.54 KiB | 93.3% | 159.5 | 58.3 |
| TAR.ZST (Zstd MT) | 45.70 KiB | 96.6% | 68.8 | 69.5 |
| 7Z (LZMA2 MT) | 30.59 KiB | 97.7% | 4.8 | 48.7 |
| TAR.GZ (Gzip) | 93.11 KiB | 93.1% | 135.9 | 71.3 |
| TAR.BZ2 (Bzip2) | 49.60 KiB | 96.3% | 16.9 | 45.6 |
| TAR.XZ (LZMA2) | 31.56 KiB | 97.7% | 5.0 | 52.7 |

#### 真实源码目录（`crates/oxidezip-core/src`）

| 引擎 / 格式 | 压缩后体积 | 节省率 | 压缩速度 (MB/s) | 解压速度 (MB/s) |
| :--- | ---: | ---: | ---: | ---: |
| **OXZ (Pure-Rust MT)** | **42.41 KiB** | **68.3%** | **6.4** | **2.5** |
| ZIP (Deflate) | 39.08 KiB | 70.8% | 10.5 | 2.9 |
| TAR.ZST (Zstd MT) | 28.31 KiB | 78.8% | 6.8 | 3.2 |
| 7Z (LZMA2 MT) | 37.19 KiB | 72.2% | 1.5 | 2.7 |
| TAR.GZ (Gzip) | 29.40 KiB | 78.0% | 12.4 | 3.1 |
| TAR.BZ2 (Bzip2) | 24.66 KiB | 81.6% | 7.6 | 3.0 |
| TAR.XZ (LZMA2) | 25.70 KiB | 80.8% | 3.1 | 2.9 |

<a id="快速开始"></a>
### 快速开始

#### 方式一：直接下载 Windows 便携版客户端
前往 [Releases](https://github.com/whr-1026/oxidezip/releases/latest) 下载 `OxideZip-v0.1.0-windows-x86_64.zip`，解压后直接双击 `oxidezip-gui.exe` 即可使用（内含 `oxidezip.exe` 命令行工具与可选右键菜单脚本 `scripts/install-context-menu.ps1`）。

#### 方式二：从源码构建
```powershell
git clone https://github.com/whr-1026/oxidezip.git
cd oxidezip
cargo build --workspace --release
# 启动桌面客户端
.\target\release\oxidezip-gui.exe
# 或直接打开指定压缩包
.\target\release\oxidezip-gui.exe path\to\archive.zip
```

#### 命令行常用指令（`oxidezip`）
```powershell
oxidezip c archive.oxz .\my_folder -l 6            # 多线程 .oxz 压缩
oxidezip c secret.zip .\docs -p "MyStrongPass"     # AES-256 加密 ZIP
oxidezip c backup.tar.zst .\project -j 0           # 自动多线程 Zstd 打包
oxidezip l archive.zip                             # 列出条目（自动解码 GBK 中文）
oxidezip t archive.oxz                             # 校验 BLAKE3 与流完整性
oxidezip x archive.zip -o .\out --smart            # 智能安全解压
oxidezip cat archive.oxz src/main.rs               # 免解压输出单文件内容
oxidezip bench                                     # 运行 7 引擎横向性能基准
oxidezip formats                                   # 查看全部支持格式能力
```

所有主要子命令均支持 `--json` 参数输出结构化结果，便于脚本或自动化集成。

#### 可选：安装 Windows 资源管理器右键菜单（仅写入当前用户 `HKCU`）
```powershell
powershell -ExecutionPolicy Bypass -File .\scripts\install-context-menu.ps1
# 如需卸载：
powershell -ExecutionPolicy Bypass -File .\scripts\install-context-menu.ps1 -Uninstall
```

---

<a id="english"></a>
## English

**OxideZip** is a clean-room, open-source compression & decompression suite built in Rust, featuring a polished native **desktop client (`oxidezip-gui`)**, a scriptable **CLI (`oxidezip`)**, and a reusable core engine (**`oxidezip-core`**).

### Highlights

- **Native Desktop Client (`oxidezip-gui`)**: Bilingual **中文 / EN** switcher, Dark & Light themes, crisp system CJK font loading, Welcome drop-zone dashboard, 3-pane explorer (virtual folder tree + summary card, breadcrumb & searchable sortable table with right-click single-file extract, and collapsible in-memory **Quick Preview** supporting UTF-8 text and hex dump), full-window drag & drop, and non-blocking async jobs with MB/s progress and cancel.
- **From-Scratch Pure-Rust `.oxz` Engine**: Custom parallel multi-block container powered by LZSS (32 KiB window + hash chains + lazy matching) and length-limited Canonical Huffman coding (`<= 15` bits, Kraft-validated), parallelized with `rayon`, checksummed per chunk and per archive with `BLAKE3`, and supporting O(1) random-access preview.
- **12 Formats Supported**: `.zip` (Deflate / Zstd / Bzip2 / Stored + WinZip AES-256 + UTF-8/GBK filename decoding), `.7z` (pure-Rust LZMA2 MT + AES-256 with header encryption), `.oxz`, `.tar`, `.tar.gz`, `.tar.zst` (MT), `.tar.xz` (pure-Rust), `.tar.bz2`, `.gz`, `.zst`, `.xz`, `.bz2`.
- **Security Hardened by Default**: Blocks Zip Slip path traversal (`..`, absolute paths, drive letters, NUL bytes, escaping symlinks) across every format and enforces a global cumulative anti-Zip-Bomb extraction cap (`16 GiB` default).
- **Smart Extract**: Extracts single-root archives directly without duplicating folders, while automatically wrapping multi-root archives inside `<archive_stem>/`.

### Architecture & License

- See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for workspace structure, the `.oxz` binary specification, and security design.
- Released under the [MIT License](LICENSE).

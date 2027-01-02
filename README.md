<div align="center">

<img src="docs/images/logo.png" width="128" height="128" alt="OxideZip 图标" />

# OxideZip

**仅 `4.61 MiB` 的 Rust 极速压缩神器 · 支持 RAR4/RAR5 解压 · 压缩解压全面反超 Bandizip**

**简体中文** | [English](README.en.md)

[![CI](https://github.com/whr-1026/oxidezip/actions/workflows/ci.yml/badge.svg)](https://github.com/whr-1026/oxidezip/actions/workflows/ci.yml)
[![Release](https://img.shields.io/badge/Release-v1.3.0-ea580c?style=flat-square&logo=github)](https://github.com/whr-1026/oxidezip/releases/tag/v1.3.0)
[![GUI 体积](https://img.shields.io/badge/GUI%20%E4%BD%93%E7%A7%AF-4.61%20MiB%20(%3C%205%20MB)-107c10?style=flat-square)](#体积演进)
[![7Z 速度](https://img.shields.io/badge/7Z%20%E5%8E%8B%E7%BC%A9-33.5%C3%97%20vs%20Bandizip-0067c0?style=flat-square)](#32-核同场实测对比)
[![ZIP 速度](https://img.shields.io/badge/ZIP%20%E5%8E%8B%E7%BC%A9-6.28%C3%97%20%7C%20892%20MB%2Fs-0067c0?style=flat-square)](#32-核同场实测对比)
[![解压速度](https://img.shields.io/badge/%E8%A7%A3%E5%8E%8B%E9%80%9F%E5%BA%A6-1.18%C3%97%E2%80%931.42%C3%97%20vs%20Bandizip-0067c0?style=flat-square)](#32-核同场实测对比)
[![开源协议](https://img.shields.io/badge/%E5%8D%8F%E8%AE%AE-MIT%20%E9%9B%B6%E5%B9%BF%E5%91%8A-555555?style=flat-square)](LICENSE)

[下载 v1.3.0 便携版](https://github.com/whr-1026/oxidezip/releases/tag/v1.3.0) ·
[核心卖点](#核心卖点) ·
[32 核实测](#32-核同场实测对比) ·
[界面预览](#界面预览) ·
[安全防线](#安全架构) ·
[快速开始](#快速开始)

<br />

<img src="docs/images/gui-showcase.png" width="820" alt="OxideZip 客户模式（浅色主题）" />

</div>

---

<a id="核心卖点"></a>
## 为什么选择 OxideZip 替代 Bandizip / WinRAR？

**OxideZip v1.3.0** 用纯 Rust 重写底层多核压缩引擎，全系落地 **「内存并行解压 → 单线程顺序直写 NTFS」解耦流水线**，并新增 **纯 MIT 合规、零体积膨胀的 `.rar`（RAR4 / RAR5）只读支持**，同时实现 **Windows / Linux / macOS 三平台 CI 全绿**：

1. **压缩与解压全线双杀 Bandizip 7.42，100% 双向互通**
   - **`.7z` 多核固实引擎**：压缩最高达 **`550.2 MB/s`**（混合语料比 Bandizip 快 **`33.5×`**，纯源码快 **`19.8×`**），解压快 **`1.18×–1.31×`**；内置测速 `.7z` 相比 `v1.0.1` 暴涨 **`54.7×`**（`2.0 → 109.4 MB/s`），压缩率更高（`27.65 KiB` / `98.0%`）。
   - **`.zip` SIMD + Zstd 多核双引擎**：ZIP(Zstd) 压缩飙至 **`892.4 MB/s`**（比 Bandizip 快 **`6.28×`** 且体积更小），ZIP(Deflate) 压缩达 **`702.2 MB/s`**（快 **`4.94×`**），解压均快 **`1.27×–1.42×`**。
   - **`.tar.gz` / `.tar.bz2` / `.tar.xz` 全系多核化**：Gzip 与 Bzip2 新增标准多成员并行编码，XZ 采用 `XzWriterMt`（内置测速较 `v1.0.1` 提速 **`24.2×`**）。7 项跨工具校验（`bz.exe t`、`tar -tzf`、`oxidezip test`）**全部退出码 0**。
2. **极致小巧：仅 `4.61 MiB`（`4,835,328 B`）单文件免安装**
   - 比 Bandizip（约 `23.13 MiB`）小 **80%+**，无安装器、无后台常驻、无运行时依赖，拷进 U 盘双击即用；独立 CLI 也仅 **`1.90 MiB`（`1,989,120 B`）**。
3. **永远零广告、零弹窗、零付费墙（MIT 开源）**
   - 高速归档（50+ 媒体格式免重复压缩）、AES-256 加密（`.7z` 先压后加密）、CRC32/SHA-256/BLAKE3 三合一哈希与 8 格式实时测速**全部免费内置**。
4. **客户 / 开发双模式，小白极客都顺手**
   - 顶栏 **`客户 | 开发` 分段胶囊**一键秒切：默认**客户模式**极简 4 按钮；**开发模式**解锁全套 **13 种格式**（含 RAR4/RAR5 浏览/解压/转换）、分卷 `.001`、追加/删除/转换、`F3` 文本/Hex 预览与测速面板。无边框窗体 + 140ms 丝滑悬停反馈，浅色/暖黑深色双主题。
5. **17 格式智能默认 + 工业级安全防线**
   - 设置内零管理员弹窗注册 **17 种格式**（含 `.rar`）与右键快捷操作（含 `--quick-7z` / `--smart-extract`）；内置 17 枚原生 `AssocQueryStringW` 状态胶囊，点击灰色标签直呼 Windows 原生「始终」弹窗。通过 **36/36 自动化测试**，全链路防御 Zip Slip（含 RAR 逃逸）、NTFS ADS、Windows 保留设备名、Zip 炸弹与高危可执行文件双击风险。

### 综合能力横向对比

| 对比维度 | **OxideZip v1.3.0** | **Bandizip 7.42** | **WinRAR** |
| :--- | :--- | :--- | :--- |
| **客户端体积** | **4.61 MiB 单文件便携** | 约 23.13 MiB（需安装） | 安装包 + 多枚壳 DLL |
| **授权与纯净度** | **MIT 开源 · 零广告 · 零弹窗** | 免费版含广告 / 专业版付费 | 试用弹窗 / 付费授权 |
| **ZIP 压缩（实测）** | **702.2–892.4 MB/s（快 4.0×–6.3×）** | 142.1–150.0 MB/s | — |
| **ZIP 解压（实测）** | **229.1–270.4 MB/s（快 1.27×–1.42×）** | 179.7–190.2 MB/s | — |
| **7Z 压缩（实测）** | **290.6–550.2 MB/s（快 19.8×–33.5×）** | 14.7–16.4 MB/s | — |
| **7Z 解压（实测）** | **219.8–275.6 MB/s（快 1.18×–1.31×）** | 186.6–210.7 MB/s | — |
| **全系多核（含 GZ/BZ2/XZ/7Z/ZIP/OXZ）** | ✅ 全系内置 | 部分 | 部分 |
| **双模式 & 现代交互** | ✅ 无边框胶囊 · 浅/暖黑双主题 | 传统 Win32 界面 | 传统 Win32 界面 |
| **设置内一键默认关联** | ✅ 17 格式零 UAC 原生胶囊 | ✅ 安装器/设置 | ✅ 安装器/设置 |
| **`.rar` 支持与诚实边界** | ✅ 浏览 / 解压 / 预览 / 转换 **RAR4 & RAR5**（原生系统 `libarchive`，纯 MIT 零增肥）；仅闭源压缩 `.rar5` / `.rev` / SFX 属 WinRAR 独占 | ✅ 解压 RAR | ✅ 独占 `.rar5` / `.rev` |

---

<a id="32-核同场实测对比"></a>
## 32 核同场实测对比

测试环境：Windows 11 · 32 逻辑核心 · `oxidezip.exe`（`v1.2.0` 最终发布版）与 `bz.exe`（Bandizip 7.42）同机连续 3 次取中位数。

### 1. 内置 8 格式测速演进（`v1.0.1 → v1.2.0`，~2 MiB 混合代码/JSON/日志语料）

| 格式 | 压缩后体积 | 节省率 | `v1.0.1` 压 / 解 | `v1.1.0` 压 / 解 | **`v1.2.0` 压缩 / 解压** |
| :--- | ---: | ---: | ---: | ---: | ---: |
| **`7Z (LZMA2 Solid MT)`** | **27.65 KiB** | **98.0%** | 2.0 / 65.7 MB/s | 97.3 / 77.1 MB/s | **109.4（↑ 54.7×）/ 89.2 MB/s** |
| **`TAR.XZ (LZMA2 MT)`** | **28.87 KiB** | **97.9%** | 1.8 / 56.4 MB/s | 45.5 / 61.6 MB/s | **43.6（↑ 24.2×）/ 82.7 MB/s** |
| **`ZIP (Deflate SIMD)`** | 90.54 KiB | 93.3% | 161.0 / 96.1 MB/s | 167.8 / 85.8 MB/s | **235.2 / 93.7 MB/s** |
| **`ZIP (Zstd MT)`** | 58.52 KiB | 95.7% | — | 70.2 / 72.9 MB/s | **165.5（↑ 2.36×）/ 95.8 MB/s** |
| **`TAR.GZ (Gzip MT)`** | 93.22 KiB | 93.1% | 119.2 / 104.1 MB/s | 146.6 / 96.3 MB/s | **140.2 / 120.6 MB/s** |
| **`OXZ (Pure-Rust MT)`** | 90.56 KiB | 93.3% | 131.0 / 102.5 MB/s | 102.4 / 88.0 MB/s | **120.1 / 90.7 MB/s** |
| **`TAR.ZST (Zstd MT)`** | 58.32 KiB | 95.7% | 42.0 / 70.7 MB/s | 42.6 / 84.9 MB/s | **84.1（↑ 2.00×）/ 95.5 MB/s** |
| **`TAR.BZ2 (Bzip2 MT)`** | 48.59 KiB | 96.4% | 10.1 / 48.2 MB/s | 10.2 / 48.1 MB/s | **12.7 / 58.8 MB/s** |

### 2. 混合项目语料（`69.89 MiB` · 120 个文件：100 个 `.rs` 源码 + 20 个 `.jpg/.png/.mp4/.webp` 媒体）

| 工具 / 格式 | **压缩耗时（吞吐）** | 压缩对比 Bandizip | **解压耗时（吞吐）** | 解压对比 Bandizip | 产物体积 |
| :--- | ---: | :---: | ---: | :---: | ---: |
| **OxideZip `.zip` Zstd L3** | **78.3 ms（892.4 MB/s）** | **快 6.28×** | **266.8 ms（262.0 MB/s）** | **快 1.38×** | **12.66 MiB** |
| **OxideZip `.zip` Deflate L6** | **99.5 ms（702.2 MB/s）** | **快 4.94×** | **258.4 ms（270.4 MB/s）** | **快 1.42×** | **21.53 MiB** |
| **OxideZip `.tar.zst` L3** | **118.8 ms（588.3 MB/s）** | 快 4.14×（vs zip） | **269.3 ms（259.5 MB/s）** | 快 1.36×（vs zip） | **11.75 MiB** |
| **OxideZip `.7z` L5** | **127.0 ms（550.2 MB/s）** | **快 33.5×** | **253.5 ms（275.6 MB/s）** | **快 1.31×** | 12.01 MiB |
| **OxideZip `.oxz` L5** | **174.1 ms（401.4 MB/s）** | 快 2.82×（vs zip） | **278.5 ms（250.9 MB/s）** | 快 1.32×（vs zip） | 22.42 MiB |
| **OxideZip `.tar.gz` L5** | **193.3 ms（361.6 MB/s）** | 快 2.54×（vs zip） | **282.4 ms（247.4 MB/s）** | 快 1.30×（vs zip） | 21.56 MiB |
| **OxideZip `.tar.bz2` L5** | 1,082.4 ms（64.6 MB/s） | — | 1,272.7 ms（54.9 MB/s） | — | 13.33 MiB |
| Bandizip 7.42 `.zip` L5 | 491.8 ms（142.1 MB/s） | 基准 | 367.5 ms（190.2 MB/s） | 基准 | 21.90 MiB |
| Bandizip 7.42 `.7z` L5 | 4,254.9 ms（16.4 MB/s） | 基准 | 331.7 ms（210.7 MB/s） | 基准 | **11.75 MiB** |

### 3. 纯源码语料（`58.17 MiB` · 100 个 `.rs` 文件 · 零媒体文件）

| 工具 / 格式 | **压缩耗时（吞吐）** | 压缩对比 Bandizip | **解压耗时（吞吐）** | 解压对比 Bandizip | 产物体积 |
| :--- | ---: | :---: | ---: | :---: | ---: |
| **OxideZip `.zip` Zstd L3** | **80.5 ms（722.5 MB/s）** | **快 4.82× · 体积 1/10** | **246.5 ms（236.0 MB/s）** | **快 1.31×** | **0.94 MiB** |
| **OxideZip `.zip` Deflate L6** | **96.7 ms（601.6 MB/s）** | **快 4.01×** | **253.9 ms（229.1 MB/s）** | **快 1.27×** | **9.80 MiB** |
| **OxideZip `.tar.zst` L3** | **124.9 ms（465.7 MB/s）** | 快 3.11×（vs zip） | **254.7 ms（228.4 MB/s）** | 快 1.27×（vs zip） | **0.02 MiB** |
| **OxideZip `.7z` L5** | **200.1 ms（290.6 MB/s）** | **快 19.8×** | **264.6 ms（219.8 MB/s）** | **快 1.18×** | 0.29 MiB |
| Bandizip 7.42 `.zip` L5 | 387.9 ms（150.0 MB/s） | 基准 | 323.7 ms（179.7 MB/s） | 基准 | 10.18 MiB |
| Bandizip 7.42 `.7z` L5 | 3,964.6 ms（14.7 MB/s） | 基准 | 311.6 ms（186.6 MB/s） | 基准 | **0.02 MiB** |

> **7 项双向互通校验全部通过**：`bz.exe t -y` 校验 `.7z` / `.zip` / `.tar.gz` / `.tar.bz2`、`tar.exe -tzf` 校验 `.tar.gz`、`oxidezip test` 校验 Bandizip 生成的 `.7z` 与 `.zip`，**全部退出码 `0`**。

---

<a id="界面预览"></a>
## 界面预览

### 开发模式（暖黑深色主题）
<p align="center">
  <img src="docs/images/gui-developer.png" width="820" alt="OxideZip 开发模式（暖黑深色主题）" />
</p>

### 设置内智能默认格式管理（现已扩展至 17 种格式，含 `.rar`）
<p align="center">
  <img src="docs/images/gui-settings.png" width="800" alt="OxideZip 设置内智能默认格式状态胶囊" />
</p>

### 客户模式欢迎首页
<p align="center">
  <img src="docs/images/gui-welcome.png" width="800" alt="OxideZip 客户模式欢迎首页" />
</p>

---

## 双模式功能矩阵

| 功能 | 客户模式（默认） | 开发模式（专业） |
| :--- | :---: | :---: |
| 打开、浏览、排序与搜索压缩包 | ✅ | ✅ |
| 极简压缩预设（通用 `.zip` / 更小 `.7z` / 仅打包） | ✅ | 全部 13 格式（RAR 只读）、等级、线程、分卷 `.001`、排除规则 |
| 一键智能解压 & 多包拖入批量解压 | ✅ | ✅ |
| 勾选部分文件/文件夹定向解压 | ✅ | ✅ |
| AES-256 加密压缩包（`.7z` 先压后加密） | ✅（折叠开关） | ✅（含 `.7z` 文件头加密） |
| 双击用系统默认程序打开（含安全黑名单） | ✅（默认双击） | ✅（右键菜单） |
| 设置内一键设为系统默认解压途径 | ✅ | ✅ |
| 浅色 / 暖黑深色双主题 + INI 记忆 | ✅ | ✅ |
| 追加 / 删除条目与跨格式无损转换 | — | ✅ |
| `F3` UTF-8 / Hex 快速预览 | 右键菜单 | ✅（默认双击 & `F3`） |
| 覆盖策略（覆盖 / 跳过 / 重命名 / 报错） | 自动覆盖 | ✅ |
| CRC32 + SHA-256 + BLAKE3 哈希计算与比对 | — | ✅ |
| 内置 8 格式实时性能测速面板 | — | ✅ |

---

## 支持格式

| 格式 | 扩展名 | 多文件 | AES-256 | 多核并行 | 底层引擎 |
| :--- | :--- | :---: | :---: | :---: | :--- |
| **OXZ** | `.oxz` | ✅ | — | ✅ | 纯 Rust 自研查表 LZSS + 范式霍夫曼 + BLAKE3 |
| **ZIP** | `.zip/.cbz/.whl/.jar` | ✅ | ✅ | ✅ | `zip` + `zlib-rs` SIMD + Zstd MT + GBK 兼容 |
| **7-Zip** | `.7z` | ✅ | ✅ | ✅ | `sevenz-rust2`（多核固实 LZMA2 + 文件头加密） |
| **RAR（只读）** | `.rar/.cbr` | ✅ | — | — | 原生系统 `bsdtar` / `libarchive` PAX 流式管线（纯 MIT，无 UnRAR）；支持未加密 RAR4/RAR5 浏览、解压、预览与转码 |
| **TAR.ZST** | `.tar.zst/.tzst` | ✅ | — | ✅ | `tar` + `zstdmt`（异步写盘流水线） |
| **TAR.GZ** | `.tar.gz/.tgz` | ✅ | — | ✅ | `tar` + 多成员并行 RFC 1952 Gzip |
| **TAR.BZ2** | `.tar.bz2/.tbz2` | ✅ | — | ✅ | `tar` + 多成员并行 Bzip2 |
| **TAR.XZ** | `.tar.xz/.txz` | ✅ | — | ✅ | `tar` + `XzWriterMt`（多核 LZMA2） |
| **GZ / ZST / XZ / BZ2** | `.gz/.zst/.xz/.bz2` | 单文件 | — | 全系 MT | 流式多成员编解码器 |
| **分卷压缩** | `.001/.002/...` | ✅ | — | — | 自动识别并流式拼合 |

> **RAR 诚实边界**：因闭源许可限制，OxideZip 不捆绑 RARLAB `UnRAR` 代码；调用系统原生 `bsdtar`（Windows 11 23H2+ 内置、macOS 内置、Linux 安装 `libarchive-tools`）并通过管道导入 OxideZip 自有安全检查。系统 `libarchive` 不支持加密 RAR5 文件头，创建 `.rar` / `.rev` 仍属 WinRAR 独占。

---

<a id="安全架构"></a>
## 安全架构

全工作区通过 **36/36 自动化测试**、`cargo clippy --workspace --all-targets -- -D warnings` 零警告，无任何泄露密钥：

- **Zip Slip 与符号链接逃逸防护**：全部格式均经过 `sanitize_archive_path` + `SafePathCache`（规范化根目录校验 + 新建空目录零重复系统调用加速）；TAR 跳过符号链接、硬链接与设备节点；追加目录关闭符号链接跟随。
- **NTFS 备用数据流（ADS）与保留设备名拦截**：拒绝含 `:` 的路径段以及 `CON`、`PRN`、`AUX`、`NUL`、`COM1`–`COM9`、`LPT1`–`LPT9` 等 DOS 保留名称。
- **Zip 炸弹与恶意索引防护**：`BudgetTracker` 强制限制解压总字节与条目数；`.oxz` 预校验块数、条目数与分块大小上限（`≤ 64 MiB`），解压与测试均做 BLAKE3 完整性校验。
- **危险可执行文件双击拦截**：拒绝直接运行 40+ 类高危扩展名（`.exe`、`.msi`、`.bat`、`.ps1`、`.lnk`、`.jar`、`.iso` 等），并归一化尾随点号/空格绕过。
- **合规 Win32 默认关联**：仅使用微软公开 HKCU 注册表 API、`AssocQueryStringW`、`SHOpenWithDialog` 与官方设置页深链，绝不伪造或绕过 `UserChoice` 哈希。

---

<a id="体积演进"></a>
## 体积演进

| 产物 | v0.1.0 | v0.2.0 | v0.5.0 | v0.7.0 | v1.0.1 | v1.2.0 | **v1.3.0** |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| **`oxidezip-gui.exe`** | 17.88 MiB | 4.49 MiB | 4.69 MiB | 4.73 MiB | 4.77 MiB | 4.58 MiB | **4.61 MiB（`4,835,328 B`）** |
| **`oxidezip.exe`** | 4.65 MiB | 1.89 MiB | 2.00 MiB | 2.00 MiB | 2.00 MiB | 1.81 MiB | **1.90 MiB（`1,989,120 B`）** |

> `v1.3.0` 新增完整 `.rar`（RAR4 / RAR5）只读支持与全安全校验管线，GUI 仅增加 `~34 KiB`，仍稳居 **`< 5,000,000 B`** 体积红线以下 `164,672 B`！

---

<a id="快速开始"></a>
## 快速开始

### 1. 下载便携版
前往 [Releases v1.3.0](https://github.com/whr-1026/oxidezip/releases/tag/v1.3.0) 下载 **`OxideZip-v1.3.0-windows-x86_64.zip`**，解压后双击 `oxidezip-gui.exe` 即可使用。  
如需设为默认解压软件，打开 **设置 → 系统默认解压途径 → 一键设为本机默认解压程序**。

### 2. 快捷启动与命令行参数
```powershell
# 会话级模式 / 主题覆盖（不改写用户已保存的 settings.ini）
oxidezip-gui.exe --customer --theme light
oxidezip-gui.exe --dev --theme dark
oxidezip-gui.exe --open-settings

# 无窗快捷操作（适合资源管理器右键与自动化脚本）
oxidezip-gui.exe --smart-extract archive.7z
oxidezip-gui.exe --quick-zip .\my_folder
oxidezip-gui.exe --quick-7z .\my_folder
oxidezip-gui.exe --register-default

# 独立 CLI（支持 JSON 输出、三合一哈希与 8 格式测速）
oxidezip.exe list archive.zip --json
oxidezip.exe hash archive.7z
oxidezip.exe bench
```

### 3. 可选右键脚本 & 源码构建
```powershell
powershell -ExecutionPolicy Bypass -File .\scripts\install-context-menu.ps1
# 卸载 HKCU 关联：
powershell -ExecutionPolicy Bypass -File .\scripts\install-context-menu.ps1 -Uninstall

# 源码构建
git clone https://github.com/whr-1026/oxidezip.git
cd oxidezip
cargo test --workspace
cargo build --release --workspace
```

---

<div align="center">

**[MIT 开源协议](LICENSE)** · **[更新日志](CHANGELOG.md)** · **[English README](README.en.md)** · **由 [whr-1026](https://github.com/whr-1026) 使用 Rust 构建**

</div>

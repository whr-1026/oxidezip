<div align="center">

<img src="docs/images/logo.png" width="128" height="128" alt="OxideZip 图标" />

# OxideZip

**不到 5 MB 的 Rust 极速压缩神器 · 真正的 Bandizip 开源上位替代**

**简体中文** | [English](README.en.md)

[![Release](https://img.shields.io/badge/Release-v1.1.0-ea580c?style=flat-square&logo=github)](https://github.com/whr-1026/oxidezip/releases/tag/v1.1.0)
[![GUI 体积](https://img.shields.io/badge/GUI%20%E4%BD%93%E7%A7%AF-4.77%20MiB%20(%3C%205%20MB)-107c10?style=flat-square)](#体积演进)
[![7Z 速度](https://img.shields.io/badge/7Z%20%E5%8E%8B%E7%BC%A9-%E5%BF%AB%E8%BF%87%20Bandizip%2014%E2%80%9317.7%C3%97-0067c0?style=flat-square)](#32-核同场实测对比)
[![ZIP 速度](https://img.shields.io/badge/ZIP%20%E5%8E%8B%E7%BC%A9-%E5%BF%AB%E8%BF%87%20Bandizip%203.4%E2%80%933.5%C3%97-0067c0?style=flat-square)](#32-核同场实测对比)
[![开源协议](https://img.shields.io/badge/%E5%8D%8F%E8%AE%AE-MIT%20%E9%9B%B6%E5%B9%BF%E5%91%8A-555555?style=flat-square)](LICENSE)
[![CI](https://github.com/whr-1026/oxidezip/actions/workflows/ci.yml/badge.svg)](https://github.com/whr-1026/oxidezip/actions)

[下载 v1.1.0 便携版](https://github.com/whr-1026/oxidezip/releases/tag/v1.1.0) ·
[核心卖点](#核心卖点) ·
[性能实测](#32-核同场实测对比) ·
[界面预览](#界面预览) ·
[安全防线](#安全架构) ·
[快速开始](#快速开始)

<br />

<img src="docs/images/gui-showcase.png" width="820" alt="OxideZip 客户模式（浅色主题）" />

</div>

---

<a id="核心卖点"></a>
## 为什么选择 OxideZip 替代 Bandizip / WinRAR？

受够了压缩软件弹广告、装完几十兆、压个 `.7z` 像蜗牛爬？**OxideZip v1.1.0** 用纯 Rust 重写底层多核压缩引擎，把速度、体积、纯净度和交互体验一次拉满：

1. **ZIP 与 7Z 双线碾压 Bandizip，且 100% 互通**
   - **`.7z` 多核固实引擎全面重写**：按扩展名固实排序 + Rayon 多块并行 + 高速归档（媒体文件直接 `COPY` 不浪费算力）+ 修正加密顺序（先压缩再 AES-256 加密）。32 核同场实测 `.7z` 压缩比 Bandizip 7.42 快 **14.2×–17.7×**，内置测速 `.7z` 相比旧版暴涨 **48.7×**（`2.0 → 97.3 MB/s`），`.tar.xz` 多核提速 **25.3×**（`1.8 → 45.5 MB/s`），并 **100% 通过 Bandizip 官方 `bz.exe t` 校验**。
   - **`.zip` SIMD 多核飙车**：`zlib-rs`（AVX2/SSE4.2）+ Zstd 多核双后端，ZIP 压缩速度最高达 Bandizip 7.42 的 **3.55×**，ZIP(Zstd) 体积更小。
2. **仅 `4.77 MiB`（严格 `< 5 MB`），单文件免安装**
   - 体积约为 Bandizip（约 `23.13 MiB`）的 **1/5**，无安装器、无后台常驻、无运行时依赖，拷进 U 盘双击即用，内嵌高清多分辨率图标。
3. **永远零广告、零弹窗、零付费墙（MIT 开源）**
   - 没有 Bandizip 免费版广告，没有 WinRAR 付费弹窗；高速归档、AES-256 加密、三合一哈希校验（CRC32 / SHA-256 / BLAKE3）与 8 格式实时测速**全部免费内置**。
4. **客户 / 开发双模式，小白极客都顺手**
   - 顶栏 **`客户 | 开发` 分段胶囊**一键秒切：默认**客户模式**极简 4 按钮，打开就能用；**开发模式**解锁全套 12 格式参数、分卷 `.001`、追加/删除/转换、`F3` 文本/Hex 预览与 8 格式测速面板。无边框窗体 + 140ms 丝滑悬停反馈，支持浅色与暖黑深色双主题。
5. **16 格式智能默认 + 工业级安全防线**
   - 设置内零管理员弹窗注册 16 种格式与资源管理器右键快捷操作（含一键 `quick-7z` / `smart-extract`）；内置 16 枚原生 `AssocQueryStringW` 状态胶囊，点击灰色标签直呼 Windows 原生「始终」弹窗。通过 **33/33 自动化测试**，全链路防御 Zip Slip、NTFS ADS、Windows 保留设备名、Zip 炸弹与危险可执行文件双击风险。

### 综合能力横向对比

| 对比维度 | **OxideZip v1.1.0** | **Bandizip 7.42** | **WinRAR** |
| :--- | :--- | :--- | :--- |
| **客户端体积** | **4.77 MiB 单文件便携** | 约 23.13 MiB（需安装） | 安装包 + 多枚壳 DLL |
| **授权与纯净度** | **MIT 开源 · 零广告 · 零弹窗** | 免费版含广告 / 专业版付费 | 试用弹窗 / 付费授权 |
| **ZIP 压缩速度（实测）** | **525.7–577.2 MB/s（快 3.4×–3.5×）** | 155.9–162.5 MB/s | — |
| **7Z 压缩速度（实测）** | **241.2–288.1 MB/s（快 14.2×–17.7×）** | 16.3–17.0 MB/s | — |
| **高速归档（媒体免重复压）** | ✅ 默认开启（50+ 媒体格式） | ✅ 免费版支持 | — |
| **多核固实 `.7z` / 多核 `.tar.xz`** | ✅ 全系内置 | ✅ 7Z / 部分 | — |
| **双模式 & 现代交互** | ✅ 无边框胶囊 · 浅/暖黑双主题 | 传统 Win32 界面 | 传统 Win32 界面 |
| **设置内一键默认关联** | ✅ 16 格式零 UAC 原生胶囊 | ✅ 安装器/设置 | ✅ 安装器/设置 |
| **三合一哈希 & 内置测速** | ✅ CRC32 / SHA-256 / BLAKE3 + 8 格式 | 部分 / 专业版 | 基础校验 |
| **诚实边界说明** | ❌ 不支持闭源 `.rar5` / `.rev` / SFX | ✅ 解压 RAR | ✅ 独占 `.rar5` / `.rev` |

---

<a id="32-核同场实测对比"></a>
## 32 核同场实测对比

测试环境：Windows 11 · 32 逻辑核心 · `oxidezip.exe` / `bz.exe`（Bandizip 7.42）同机连续 3 次取中位数。

### 1. 内置 8 格式测速飞跃（v1.0.1 → v1.1.0，~2 MiB 混合代码/JSON/日志语料）

| 格式 | 压缩后体积 | 节省率 | 旧版压缩速度 | **v1.1.0 压缩速度** | **解压速度** |
| :--- | ---: | ---: | ---: | ---: | ---: |
| **`7Z (LZMA2 Solid MT)`** | **28.94 KiB** | **97.9%** | 2.0 MB/s | **97.3 MB/s（↑ 48.7×）** | **77.1 MB/s** |
| **`TAR.XZ (LZMA2 MT)`** | **28.86 KiB** | **97.9%** | 1.8 MB/s | **45.5 MB/s（↑ 25.3×）** | **61.6 MB/s** |
| `ZIP (Deflate SIMD)` | 90.54 KiB | 93.3% | 161.0 MB/s | **167.8 MB/s** | 85.8 MB/s |
| `TAR.GZ (Gzip)` | 93.11 KiB | 93.1% | 119.2 MB/s | **146.6 MB/s** | 96.3 MB/s |
| `OXZ (Pure-Rust MT)` | 90.56 KiB | 93.3% | 131.0 MB/s | 102.4 MB/s | 88.0 MB/s |
| `ZIP (Zstd MT)` | 46.30 KiB | 96.6% | — | **70.2 MB/s** | 72.9 MB/s |
| `TAR.ZST (Zstd MT)` | 45.70 KiB | 96.6% | 42.0 MB/s | 42.6 MB/s | 84.9 MB/s |
| `TAR.BZ2 (Bzip2)` | 49.58 KiB | 96.3% | 10.1 MB/s | 10.2 MB/s | 48.1 MB/s |

### 2. 混合项目语料（`54.17 MiB` · 120 个文件：100 个 `.rs` 源码 + 20 个 `.jpg/.png/.mp4/.webp` 媒体）

| 工具 / 格式 | **压缩耗时（吞吐）** | 对比 Bandizip 同格式 | 解压耗时（吞吐） | 产物体积 |
| :--- | ---: | :---: | ---: | ---: |
| **OxideZip `.zip` Deflate L6** | **102.2 ms（529.8 MB/s）** | **快 3.40×** | 296.4 ms（182.8 MB/s） | 15.02 MiB |
| **OxideZip `.zip` Zstd L3** | **103.0 ms（525.7 MB/s）** | **快 3.37× 且更小** | 305.5 ms（177.3 MB/s） | **12.49 MiB** |
| **OxideZip `.tar.zst` L3** | **136.0 ms（398.3 MB/s）** | 快 2.55×（vs zip） | 362.0 ms（149.6 MB/s） | **11.76 MiB** |
| **OxideZip `.oxz` L5** | **167.8 ms（322.9 MB/s）** | 快 2.07×（vs zip） | 323.4 ms（167.5 MB/s） | 13.90 MiB |
| **OxideZip `.7z` L5** | **224.6 ms（241.2 MB/s）** | **快 14.21×** | 319.6 ms（169.5 MB/s） | 11.84 MiB |
| Bandizip 7.42 `.zip` L5 | 347.4 ms（155.9 MB/s） | 基准 | **270.6 ms（200.2 MB/s）** | 13.24 MiB |
| Bandizip 7.42 `.7z` L5 | 3,190.9 ms（17.0 MB/s） | 基准 | **274.8 ms（197.1 MB/s）** | 11.73 MiB |

### 3. 纯源码语料（`42.45 MiB` · 100 个 `.rs` 文件 · 零媒体文件）

| 工具 / 格式 | **压缩耗时（吞吐）** | 对比 Bandizip 同格式 | 解压耗时（吞吐） | 产物体积 |
| :--- | ---: | :---: | ---: | ---: |
| **OxideZip `.zip` Zstd L3** | **73.5 ms（577.2 MB/s）** | **快 3.55× · 体积近减半** | 256.3 ms（165.6 MB/s） | **0.77 MiB** |
| **OxideZip `.zip` Deflate L6** | **90.3 ms（470.1 MB/s）** | **快 2.89×** | 257.2 ms（165.1 MB/s） | 3.30 MiB |
| **OxideZip `.tar.zst` L3** | **96.0 ms（442.1 MB/s）** | 快 2.72×（vs zip） | 266.7 ms（159.2 MB/s） | **0.01 MiB** |
| **OxideZip `.7z` L5** | **147.3 ms（288.1 MB/s）** | **快 17.73×** | 327.3 ms（129.7 MB/s） | 0.13 MiB |
| Bandizip 7.42 `.zip` L5 | 261.2 ms（162.5 MB/s） | 基准 | **248.8 ms（170.6 MB/s）** | 1.51 MiB |
| Bandizip 7.42 `.7z` L5 | 2,611.3 ms（16.3 MB/s） | 基准 | **231.4 ms（183.4 MB/s）** | **0.01 MiB** |

> **双向互通与严格校验**：`m_ox.7z`、`m_ox.zip`、`s_ox.7z` 以及非 2 的幂文件 `L0`–`L9` 全档位均通过 Bandizip `bz.exe t -y` 校验（退出码 `0`）；Bandizip 生成的 `.7z` 亦通过 `oxidezip test` 校验（退出码 `0`）。客观而言，Bandizip 在单文件解压吞吐与纯源码 `.7z` 极致压缩率上仍有小幅领先，OxideZip 在**压缩速度（尤其多核 `.7z` 快 14×–17× 与 `.zip` 快 3.4×–3.5×）、客户端体积、开源零广告与双模式体验**上大幅领先。

---

<a id="界面预览"></a>
## 界面预览

### 开发模式（暖黑深色主题）
解锁 10 按钮专业工具栏（`打开` / `新建压缩` / `追加` / `解压` / `智能解压` / `测试` / `删除` / `转换` / `信息/哈希` / `测速`）、6 列压缩率明细表、`F3` 文本/Hex 预览与丝滑悬停反馈。

<p align="center">
  <img src="docs/images/gui-developer.png" width="820" alt="OxideZip 开发模式（暖黑深色主题）" />
</p>

### 设置内智能默认格式管理（16 种格式状态胶囊）
通过 `AssocQueryStringW` 实时检测系统真实默认归属（完整兼容 Windows 11 24H2/26H2 `UserChoiceLatest`），为每种格式注册独立 ProgID 并提供 16 枚交互式胶囊——点击任意灰色标签直接呼出系统原生 `SHOpenWithDialog`，选 **「始终」** 即可自动变绿。

<p align="center">
  <img src="docs/images/gui-settings.png" width="800" alt="OxideZip 设置内 16 格式智能默认胶囊" />
</p>

### 客户模式欢迎首页
38px 无边框可拖拽标题栏、旗舰铸黑钛金橙六边形徽标、圆角胶囊按钮与拖拽多包批量智能解压。

<p align="center">
  <img src="docs/images/gui-welcome.png" width="800" alt="OxideZip 客户模式欢迎首页" />
</p>

---

## 双模式功能矩阵

| 功能 | 客户模式（默认） | 开发模式（专业） |
| :--- | :---: | :---: |
| 打开、浏览、排序与搜索压缩包 | ✅ | ✅ |
| 极简压缩预设（通用 `.zip` / 更小 `.7z` / 仅打包） | ✅ | 全部 12 格式、等级、线程、分卷 `.001`、排除规则 |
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
| **OXZ** | `.oxz` | ✅ | — | ✅ | 纯 Rust 自研 LZSS + 范式霍夫曼 + BLAKE3 |
| **ZIP** | `.zip/.cbz/.whl/.jar` | ✅ | ✅ | ✅ | `zip` + `zlib-rs` SIMD + Zstd MT + GBK 兼容 |
| **7-Zip** | `.7z` | ✅ | ✅ | ✅ | `sevenz-rust2`（多核固实 LZMA2 + 文件头加密） |
| **TAR.ZST** | `.tar.zst/.tzst` | ✅ | — | ✅ | `tar` + `zstdmt` |
| **TAR.XZ** | `.tar.xz/.txz` | ✅ | — | ✅ | `tar` + `XzWriterMt`（多核 LZMA2） |
| **TAR.GZ / BZ2 / TAR** | `.tar.gz/.tar.bz2/.tar` | ✅ | — | — | `tar` + `flate2` / `bzip2` |
| **GZ / ZST / XZ / BZ2** | `.gz/.zst/.xz/.bz2` | 单文件 | — | Zstd / XZ | 流式编解码器 |
| **分卷压缩** | `.001/.002/...` | ✅ | — | — | 自动识别并流式拼合 |

---

<a id="安全架构"></a>
## 安全架构

全工作区通过 **33/33 自动化测试**、`cargo clippy --workspace --all-targets -- -D warnings` 零警告，无任何泄露密钥：

- **Zip Slip 与符号链接逃逸防护**：全部格式均经过 `sanitize_archive_path` + `resolve_safe_destination_with_canon` 规范化根目录校验；TAR 跳过符号链接、硬链接与设备节点；追加目录关闭符号链接跟随。
- **NTFS 备用数据流（ADS）与保留设备名拦截**：拒绝含 `:` 的路径段以及 `CON`、`PRN`、`AUX`、`NUL`、`COM1`–`COM9`、`LPT1`–`LPT9` 等 DOS 保留名称。
- **Zip 炸弹与恶意索引防护**：`BudgetTracker` 强制限制解压总字节与条目数；`.oxz` 预校验块数、条目数与分块大小上限（`≤ 64 MiB`），解压与测试均做 BLAKE3 完整性校验。
- **危险可执行文件双击拦截**：拒绝直接运行 40+ 类高危扩展名（`.exe`、`.msi`、`.bat`、`.ps1`、`.lnk`、`.jar`、`.iso` 等），并归一化尾随点号/空格绕过。
- **合规 Win32 默认关联**：仅使用微软公开 HKCU 注册表 API、`AssocQueryStringW`、`SHOpenWithDialog` 与官方设置页深链，绝不伪造或绕过 `UserChoice` 哈希。
- **最小化 `unsafe` 审计**：仅限 `zip_fmt.rs` 旧版 GBK 文件名 `MultiByteToWideChar(936)` 与 `win_assoc.rs` Win32 Registry/Shell FFI。

---

<a id="体积演进"></a>
## 体积演进

| 产物 | v0.1.0 | v0.2.0 | v0.5.0 | v0.6.0 | v0.7.0 | v1.0.0 | v1.0.1 | **v1.1.0** |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| **`oxidezip-gui.exe`** | 17.88 MiB | 4.49 MiB | 4.69 MiB | 4.72 MiB | 4.73 MiB | 4.76 MiB | 4.77 MiB | **4.77 MiB（`4,999,168 B`）** |
| **`oxidezip.exe`** | 4.65 MiB | 1.89 MiB | 2.00 MiB | 2.00 MiB | 2.00 MiB | 2.00 MiB | 2.00 MiB | **2.00 MiB（`2,097,664 B`）** |

> `v1.1.0` 通过移除 `zstd` 未使用的默认 C 特性（`legacy`、`arrays`、`zdict_builder`），在启用 `lzma-rust2 opt-level = 2` 和多核 `XzWriterMt` 的同时，依然严格守住 **`< 5,000,000 B`** 体积红线。

---

<a id="快速开始"></a>
## 快速开始

### 1. 下载便携版
前往 [Releases v1.1.0](https://github.com/whr-1026/oxidezip/releases/tag/v1.1.0) 下载 **`OxideZip-v1.1.0-windows-x86_64.zip`**，解压后双击 `oxidezip-gui.exe` 即可使用。  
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

### 3. 可选右键脚本
```powershell
powershell -ExecutionPolicy Bypass -File .\scripts\install-context-menu.ps1
# 干净卸载全部 HKCU 关联：
powershell -ExecutionPolicy Bypass -File .\scripts\install-context-menu.ps1 -Uninstall
```

### 4. 从源码构建
```powershell
git clone https://github.com/whr-1026/oxidezip.git
cd oxidezip
cargo test --workspace
cargo build --release --workspace
```

---

<div align="center">

**[MIT 开源协议](LICENSE)** · **[更新日志](CHANGELOG.md)** · **[English README](README.en.md)** · **由 [whr-1026](https://github.com/whr-1026) 使用 Rust 构建**

</div>

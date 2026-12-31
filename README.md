<div align="center">

# OxideZip

**轻量极简的纯 Rust 跨平台压缩与解压客户端（< 5 MB · 12 种格式 · Windows 原生「打开方式」）**

**A lightweight, minimalist compression & decompression suite written in Rust — `< 5 MB` desktop client, CLI, and pure-Rust parallel `.oxz` engine.**

[![Rust](https://img.shields.io/badge/Rust-1.101%2B-orange?logo=rust)](https://www.rust-lang.org/)
[![Client Size](https://img.shields.io/badge/GUI%20Size-4.49%20MiB-10b981)](#体积优化对比)
[![Formats](https://img.shields.io/badge/Formats-12%20Supported-0ea5e9)](#支持格式矩阵)
[![License](https://img.shields.io/badge/License-MIT-3b82f6)](LICENSE)
[![CI](https://github.com/whr-1026/oxidezip/actions/workflows/ci.yml/badge.svg)](https://github.com/whr-1026/oxidezip/actions)

[界面预览](#界面预览) · [体积优化对比](#体积优化对比) · [支持格式矩阵](#支持格式矩阵) · [快速开始](#快速开始) · [下载 v0.2.0](https://github.com/whr-1026/oxidezip/releases/latest)

<br />

<img src="docs/images/gui-showcase.png" width="760" alt="OxideZip v0.2.0 极简单栏浏览界面" />

</div>

---

<a id="界面预览"></a>
## 界面预览 / Screenshots

<p align="center">
  <img src="docs/images/gui-welcome.png" width="720" alt="OxideZip v0.2.0 极简拖放首页" />
</p>

---

<a id="体积优化对比"></a>
## v0.2.0 优化亮点

1. **客户端瘦身 74.9%（17.88 MiB → 4.49 MiB）**
   - 切换为纯 OpenGL (`glow`) 渲染，移除 `wgpu`/`naga`/`ash`/`egui_extras`/内嵌默认字体/`globset`/`chrono`/`zopfli`/`zlib-rs`，Windows 上通过系统 `MultiByteToWideChar(936)` 零体积实现 GBK 解码，并开启 `opt-level = "z"` + `lto = "fat"` + `panic = "abort"` + `strip = true`。
   - | 二进制 | v0.1.0 | v0.2.0 | 变化 |
     | :--- | ---: | ---: | ---: |
     | `oxidezip-gui.exe`（桌面客户端） | 17.88 MiB | **4.49 MiB** | **-74.9%** |
     | `oxidezip.exe`（命令行工具） | 4.65 MiB | **1.89 MiB** | **-59.4%** |
2. **极简前端交互**：顶部仅保留 **打开 / 新建压缩 / 解压 / 校验** 四个高频操作，首页双按钮 + 全局拖放，单栏文件列表支持搜索、双击进目录、行内一键提取与右键菜单，解压完成可选自动打开目标文件夹。
3. **默认路径修复**：自动解析真实存在的父目录作为默认解压/保存位置；若父目录不存在或为空，自动回退到 `Downloads` → `Desktop` → `USERPROFILE` → 临时目录，并自动递归创建多级新文件夹。
4. **Windows 原生「打开方式」与默认应用注册**：运行 `scripts/install-context-menu.ps1`（纯 `HKCU`，无需管理员权限）即可让 **OxideZip** 出现在右键 **「打开方式」** 与 **Windows 设置 → 默认应用** 中，覆盖 15 种常见压缩扩展名（`.zip/.7z/.oxz/.tar/.gz/.tgz/.zst/.tzst/.xz/.txz/.bz2/.tbz2/.cbz/.whl/.jar`）。

<a id="支持格式矩阵"></a>
## 支持格式矩阵

| 格式 | 扩展名 | 多文件 | AES-256 | 多线程 | 引擎 |
| :--- | :--- | :---: | :---: | :---: | :--- |
| **OXZ** | `.oxz` | ✅ | — | ✅ | 自研纯 Rust LZSS + Canonical Huffman + BLAKE3 |
| **ZIP** | `.zip` / `.cbz` / `.whl` / `.jar` | ✅ | ✅ | — | `zip`（Deflate/Zstd/Bzip2/Stored + GBK 回退） |
| **7-Zip** | `.7z` | ✅ | ✅ | ✅ | `sevenz-rust2`（纯 Rust LZMA2 多线程 + 头加密） |
| **TAR.ZST** | `.tar.zst` / `.tzst` | ✅ | — | ✅ | `tar` + `zstdmt` |
| **TAR.GZ** | `.tar.gz` / `.tgz` | ✅ | — | — | `tar` + `flate2` |
| **TAR.XZ** | `.tar.xz` / `.txz` | ✅ | — | — | `tar` + `lzma-rust2`（纯 Rust） |
| **TAR.BZ2** | `.tar.bz2` / `.tbz2` | ✅ | — | — | `tar` + `bzip2` |
| **TAR** | `.tar` | ✅ | — | — | `tar`（安全解包） |
| **ZSTD / GZIP / XZ / BZIP2** | `.zst/.gz/.xz/.bz2` | 单文件 | — | Zstd | 对应流式引擎 |

<a id="快速开始"></a>
## 快速开始

### 1. 直接下载 Windows 便携版
前往 [Releases](https://github.com/whr-1026/oxidezip/releases/latest) 下载 `OxideZip-v0.2.0-windows-x86_64.zip`，解压后双击 `oxidezip-gui.exe` 即可使用。

### 2. 注册 Windows 右键「打开方式」与默认应用（可选，免管理员）
```powershell
powershell -ExecutionPolicy Bypass -File .\scripts\install-context-menu.ps1
# 卸载：
powershell -ExecutionPolicy Bypass -File .\scripts\install-context-menu.ps1 -Uninstall
```

### 3. 从源码构建
```powershell
git clone https://github.com/whr-1026/oxidezip.git
cd oxidezip
cargo build --workspace --release
```

### 4. 命令行示例（`oxidezip`）
```powershell
oxidezip c archive.oxz .\folder -l 6            # 多线程 .oxz 压缩
oxidezip c secret.zip .\docs -p "StrongPass"    # AES-256 加密 ZIP
oxidezip l archive.zip                          # 列出内容（GBK 中文兼容）
oxidezip t archive.oxz                          # 校验完整性
oxidezip x archive.zip -o .\out --smart         # 智能安全解压
oxidezip bench                                  # 性能基准对比
```

- 架构说明：[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)
- 更新日志：[CHANGELOG.md](CHANGELOG.md)
- 开源协议：[MIT License](LICENSE)

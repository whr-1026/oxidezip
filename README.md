<div align="center">

# OxideZip

**参考 NanaZip / 7-Zip 的纯 Rust 极简实用压缩与解压客户端（4.57 MiB · 功能完备）**

**A utilitarian, minimalist, full-featured compression & decompression suite written in Rust — `< 5 MB` desktop client, CLI, and pure-Rust parallel `.oxz` engine.**

[![Rust](https://img.shields.io/badge/Rust-1.101%2B-orange?logo=rust)](https://www.rust-lang.org/)
[![Client Size](https://img.shields.io/badge/GUI%20Size-4.57%20MiB-107c10)](#体积对比)
[![Formats](https://img.shields.io/badge/Formats-12%20%2B%20Split%20.001-0067c0)](#支持格式)
[![License](https://img.shields.io/badge/License-MIT-555555)](LICENSE)
[![CI](https://github.com/whr-1026/oxidezip/actions/workflows/ci.yml/badge.svg)](https://github.com/whr-1026/oxidezip/actions)

[界面预览](#界面预览) · [功能清单](#功能清单) · [支持格式](#支持格式) · [快速开始](#快速开始) · [下载 v0.3.0](https://github.com/whr-1026/oxidezip/releases/latest)

<br />

<img src="docs/images/gui-showcase.png" width="800" alt="OxideZip v0.3.0 — Windows 11 极简中性浅色实用界面" />

</div>

---

<a id="界面预览"></a>
## 界面预览 / Screenshots

<p align="center">
  <img src="docs/images/gui-welcome.png" width="760" alt="OxideZip v0.3.0 空闲工作区" />
</p>

---

<a id="功能清单"></a>
## 功能清单（NanaZip / 7-Zip / Bandizip 级别完备）

**设计原则**：工具软件优先清晰、紧凑、高信息密度，默认采用 **Windows 11 Fluent 中性浅色**（一键切换中性深色），无广告、无多余装饰卡片。

- **完整浏览与多选管理**
  - 扁平单行工具栏：`打开` / `新建压缩` / `追加` / `解压` / `智能解压` / `测试` / `删除` / `转换` / `信息/哈希`
  - 可点击面包屑路径栏 + `↑` 返回上级 + 实时筛选框
  - 高密度可排序表格（勾选框、名称、大小、压缩后、压缩率、修改时间、压缩方式），支持 `..` 上级行、多选与 **仅解压选中项**
  - 常用快捷键：`Ctrl+O` 打开、`Ctrl+N` 新建、`Ctrl+E` 解压、`Ctrl+T` 测试、`Ctrl+A` 全选、`Backspace` 返回上级、`F3` 快速查看、`Delete` 删除选中项
- **包内编辑与高级操作**
  - **追加文件 / 文件夹**（支持直接拖放到已打开压缩包内，原子临时重写并校验）
  - **删除条目**（带确认对话框，原子安全重写）
  - **格式转换**（如 `.zip` ↔ `.oxz` ↔ `.7z` ↔ `.tar.zst`）
  - **分卷切片与自动合并**（创建 `.001/.002/...` 分卷，并可直接打开/提取 `.001` 分卷包）
  - **快速查看（`F3` / 双击文件）**：免解压弹窗预览 UTF-8 文本或二进制十六进制 Hex
  - **信息与哈希校验**：单次流式计算 `CRC32` / `SHA-256` / `BLAKE3`，支持粘贴官方哈希自动比对（`✓ 一致` / `✗ 不一致`）
- **专业压缩与解压参数**
  - 压缩弹窗：12 种格式、ZIP 算法（Deflate/Zstd/Bzip2/Stored）、等级（`0/1/3/6/9`）、线程数（`自动/1/2/4/8/16`）、分卷大小（`不分卷/10MB/50MB/100MB/500MB/1GB`）、AES-256 密码（可切换显示）、排除规则、压缩后自动校验
  - 解压弹窗：可靠默认路径（自动回退到真实存在目录）、范围（全部 / 仅选中 N 项）、同名冲突策略（覆盖/跳过/自动重命名/报错）、智能解压、解压后自动打开文件夹
- **Windows 原生集成与安全加固**
  - 免管理员 `HKCU` 注册右键 **「打开方式」**、**默认应用** 与资源管理器菜单（支持含空格路径与 `.001` 分卷）
  - 老式中文 Windows **GBK** ZIP 文件名自动解码（Windows 复用系统 `MultiByteToWideChar(936)`，零额外体积）
  - 默认拦截 **Zip Slip** 路径穿越、逃逸符号链接与 **Zip Bomb** 体积炸弹

<a id="体积对比"></a>
## 体积对比

| 产物 | v0.1.0 | v0.2.0 | v0.3.0（全功能） |
| :--- | ---: | ---: | ---: |
| `oxidezip-gui.exe`（桌面客户端） | 17.88 MiB | 4.49 MiB | **4.57 MiB (`4,792,832 B`)** |
| `oxidezip.exe`（命令行工具） | 4.65 MiB | 1.89 MiB | **1.93 MiB (`2,027,008 B`)** |

<a id="支持格式"></a>
## 支持格式

| 格式 | 扩展名 | 多文件 | AES-256 | 多线程 | 引擎 |
| :--- | :--- | :---: | :---: | :---: | :--- |
| **OXZ** | `.oxz` | ✅ | — | ✅ | 自研纯 Rust LZSS + Canonical Huffman + BLAKE3 |
| **ZIP** | `.zip/.cbz/.whl/.jar` | ✅ | ✅ | — | `zip`（Deflate/Zstd/Bzip2/Stored + GBK 回退） |
| **7-Zip** | `.7z` | ✅ | ✅ | ✅ | `sevenz-rust2`（纯 Rust LZMA2 多线程 + 头加密） |
| **TAR.ZST** | `.tar.zst/.tzst` | ✅ | — | ✅ | `tar` + `zstdmt` |
| **TAR.GZ / XZ / BZ2 / TAR** | `.tar.gz/.tar.xz/.tar.bz2/.tar` | ✅ | — | — | `tar` + `flate2` / `lzma-rust2` / `bzip2` |
| **GZ / ZST / XZ / BZ2** | `.gz/.zst/.xz/.bz2` | 单文件 | — | Zstd | 对应流式引擎 |
| **分卷包** | `.001/.002/...` | ✅ | — | — | 自动检测序列并流式合并 |

<a id="快速开始"></a>
## 快速开始

1. 下载 [OxideZip-v0.3.0-windows-x86_64.zip](https://github.com/whr-1026/oxidezip/releases/latest)，解压后双击 `oxidezip-gui.exe`。
2. （可选）注册 Windows 右键 **「打开方式」** 与默认应用：
   ```powershell
   powershell -ExecutionPolicy Bypass -File .\scripts\install-context-menu.ps1
   # 卸载：
   powershell -ExecutionPolicy Bypass -File .\scripts\install-context-menu.ps1 -Uninstall
   ```
3. 常用 CLI 指令（`oxidezip`）：
   ```powershell
   oxidezip c out.oxz .\folder -l 6 --split-mb 50   # 多线程 + 50MB 分卷
   oxidezip add out.zip .\extra.txt --subdir docs   # 追加文件
   oxidezip delete out.zip old.txt                  # 删除条目
   oxidezip convert out.zip out.tar.zst             # 格式转换
   oxidezip hash out.zip                            # CRC32 / SHA-256 / BLAKE3
   oxidezip split big.bin --size-mb 100             # 切片分卷
   oxidezip join big.bin.001 -o big.bin             # 合并分卷
   oxidezip x out.zip -o .\dest --smart             # 智能安全解压
   ```

- 开源协议：[MIT License](LICENSE)
- 更新日志：[CHANGELOG.md](CHANGELOG.md)

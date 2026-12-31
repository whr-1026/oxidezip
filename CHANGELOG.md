# Changelog

All notable changes to OxideZip are documented in this file.

## [0.1.0] - 2026-12-30

### Added
- **`oxidezip-core`**:
  - Clean-room pure-Rust LZSS + length-limited Canonical Huffman codec (`codec::lzss_huffman`).
  - Parallel multi-block `.oxz` container format with BLAKE3 chunk & archive checksums and O(1) entry preview.
  - Support for 12 formats: `.zip`, `.7z`, `.oxz`, `.tar`, `.tar.gz`, `.tar.zst`, `.tar.xz`, `.tar.bz2`, `.gz`, `.zst`, `.xz`, `.bz2`.
  - AES-256 encryption & decryption for `.zip` and `.7z` (with header encryption for `.7z`).
  - Smart UTF-8 with GBK fallback filename decoding for legacy Windows Chinese ZIP archives.
  - Security hardening: Zip Slip traversal blocker, symlink escape check, TAR special-entry filter, global anti-Zip-Bomb budget (`16 GiB` default).
  - Smart Extract (`single-root` avoids duplicate nesting, `multi-root` auto-wraps in `<archive_stem>/`).
  - Single-entry extraction (`extract_single_entry`) and comparative 7-engine benchmark suite (`run_benchmark`).
- **`oxidezip-cli` (`oxidezip`)**:
  - Subcommands: `compress` (`c`), `extract` (`x`), `list` (`l`), `test` (`t`), `info` (`i`), `cat`, `bench` (`b`), `formats`.
  - Structured `--json` output, progress bars, overwrite policy, exclude globs, and Smart Extract flags.
- **`oxidezip-gui` (`oxidezip-gui`)**:
  - Native desktop client with procedural 64×64 RGBA icon, bilingual `简体中文` / `English` UI, and Dark / Light themes.
  - Welcome drag-and-drop dashboard with 4 quick action cards and 12-format badge strip.
  - 3-pane explorer: virtual folder tree & summary card, breadcrumb/searchable/sortable file table with right-click menu (`Preview`, `Extract This File`, `Copy Path`), and collapsible in-memory Quick Preview (UTF-8 text & hex dump).
  - Full-window Drag & Drop overlay, Compress / Extract / Password / Benchmark modals, and live progress/throughput/cancel status bar.
- **Tooling & CI**:
  - Cross-platform GitHub Actions workflow (`windows-latest`, `ubuntu-latest`, `macos-latest`).
  - Optional HKCU Windows Explorer right-click menu script (`scripts/install-context-menu.ps1`).

# OxideZip Architecture

OxideZip is structured as a clean 3-crate Cargo workspace:

```text
oxidezip/
├── crates/
│   ├── oxidezip-core/   # Core engine, security guards, 12 formats, pure-Rust OXZ codec & benchmark
│   ├── oxidezip-cli/    # Scriptable CLI binary (`oxidezip`) with progress bars & JSON output
│   └── oxidezip-gui/    # Native desktop client (`oxidezip-gui`) built with eframe / egui 0.38
├── docs/
│   ├── ARCHITECTURE.md
│   └── images/          # Retina desktop client screenshots
├── scripts/
│   └── install-context-menu.ps1
└── .github/workflows/
    └── ci.yml           # Cross-platform CI (Windows, Linux, macOS)
```

## 1. Pure-Rust `.oxz` Container Specification (v1)

The `.oxz` format is designed for multi-core compression throughput, cryptographic integrity verification, and O(1) random-access entry preview without scanning preceding files.

### Binary Layout

1. **Header (16 bytes, little-endian)**
   - `magic`: `b"OXZ\0"` (4 bytes)
   - `version`: `u16` (`1`)
   - `flags`: `u16` (`0`)
   - `chunk_size`: `u32` (`262_144` = 256 KiB)
   - `entry_count`: `u32`
2. **Compressed Chunk Payloads**
   - Files are split into 256 KiB blocks and compressed in parallel via `rayon`.
   - Each block uses `oxidezip_core::codec::lzss_huffman`:
     - Byte `0 == 0`: Stored raw block (automatic fallback when compression does not shrink the block).
     - Byte `0 == 1`: `litlen_count: u16`, `dist_count: u8`, literal/length code lengths (`0..=15`), distance code lengths (`0..=15`), followed by an LSB-first canonical Huffman bitstream terminated by symbol `256` (End-of-Block).
3. **Index Table (written at `index_offset`)**
   - `chunk_count: u32`, followed by chunk records (`offset: u64`, `raw_len: u32`, `packed_len: u32`, `blake3_hash: [u8; 32]`).
   - `entry_count: u32`, followed by entry records (UTF-8 path, flags, raw size, packed size, optional unix mtime, `chunk_start`, `chunk_count`).
4. **Trailer (44 bytes)**
   - `index_offset: u64`
   - `magic`: `b"OXZE"` (4 bytes)
   - `archive_blake3`: `[u8; 32]` (BLAKE3 digest over header + chunks + index)

### Integrity Guarantees

- Opening an `.oxz` archive validates the magic, version, index offset bounds, and whole-archive BLAKE3 digest.
- Decompressing any chunk validates both the expected output length and that chunk's BLAKE3 digest, catching bit-flips and truncation immediately.

## 2. Security Architecture

Every multi-file archive extractor (`.zip`, `.7z`, `.oxz`, `.tar*`) passes through `oxidezip_core::security`:

- **`sanitize_archive_path`**: Normalizes `\` to `/`, rejects NUL bytes, rooted paths, Windows drive prefixes (`C:\`), and `..` parent traversal segments.
- **`resolve_safe_destination`**: Canonicalizes the destination root and deepest existing ancestor to ensure symlinks cannot redirect writes outside the target directory.
- **TAR special entry filtering**: Symlinks, hardlinks, FIFOs, and device nodes are skipped during extraction.
- **`BudgetTracker` & `LimitedWriter`**: Enforces a shared cumulative byte limit across every entry in an archive (`max_total_size`, default 16 GiB) and polls `CancelToken` on every write chunk.

## 3. Desktop Client (`oxidezip-gui`)

- Built with `eframe`/`egui 0.38` + `egui_extras` + `rfd`.
- Background worker threads (`worker.rs`) execute archive listing, compression, extraction, single-file extraction, integrity testing, preview loading, and benchmarking without blocking the UI thread.
- System CJK fonts are loaded dynamically at startup (`msyh.ttc`, `Deng.ttf`, `simhei.ttf`, `PingFang.ttc`, `NotoSansCJK`).
- Windows Explorer theme leakage is prevented by explicitly calling both `ctx.set_theme(...)` and `ctx.set_visuals_of(...)` when applying Dark/Light palettes.

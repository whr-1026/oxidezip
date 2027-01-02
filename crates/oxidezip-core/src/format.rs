use std::fs::File;
use std::io::Read;
use std::path::Path;

/// All archive and compression formats supported by OxideZip.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "lowercase"))]
pub enum ArchiveFormat {
    Zip,
    SevenZ,
    Rar,
    Oxz,
    Tar,
    TarGz,
    TarZst,
    TarXz,
    TarBz2,
    Gz,
    Zst,
    Xz,
    Bz2,
}

impl ArchiveFormat {
    /// Returns every supported format in recommended UI order.
    pub const ALL: &'static [ArchiveFormat] = &[
        ArchiveFormat::Zip,
        ArchiveFormat::SevenZ,
        ArchiveFormat::Rar,
        ArchiveFormat::Oxz,
        ArchiveFormat::TarZst,
        ArchiveFormat::TarGz,
        ArchiveFormat::TarXz,
        ArchiveFormat::TarBz2,
        ArchiveFormat::Tar,
        ArchiveFormat::Zst,
        ArchiveFormat::Gz,
        ArchiveFormat::Xz,
        ArchiveFormat::Bz2,
    ];

    /// Infer format from a file path's extension (checking compound `.tar.*` extensions first).
    pub fn from_path(path: &Path) -> Option<Self> {
        let name = path.file_name()?.to_string_lossy().to_ascii_lowercase();
        if name.ends_with(".tar.gz") || name.ends_with(".tgz") {
            Some(Self::TarGz)
        } else if name.ends_with(".tar.zst") || name.ends_with(".tzst") {
            Some(Self::TarZst)
        } else if name.ends_with(".tar.xz") || name.ends_with(".txz") {
            Some(Self::TarXz)
        } else if name.ends_with(".tar.bz2") || name.ends_with(".tbz2") || name.ends_with(".tbz") {
            Some(Self::TarBz2)
        } else if name.ends_with(".zip")
            || name.ends_with(".cbz")
            || name.ends_with(".whl")
            || name.ends_with(".jar")
            || name.ends_with(".epub")
        {
            Some(Self::Zip)
        } else if name.ends_with(".7z") {
            Some(Self::SevenZ)
        } else if name.ends_with(".rar") || name.ends_with(".cbr") {
            Some(Self::Rar)
        } else if name.ends_with(".oxz") {
            Some(Self::Oxz)
        } else if name.ends_with(".tar") {
            Some(Self::Tar)
        } else if name.ends_with(".gz") || name.ends_with(".gzip") {
            Some(Self::Gz)
        } else if name.ends_with(".zst") || name.ends_with(".zstd") {
            Some(Self::Zst)
        } else if name.ends_with(".xz") {
            Some(Self::Xz)
        } else if name.ends_with(".bz2") || name.ends_with(".bzip2") {
            Some(Self::Bz2)
        } else {
            None
        }
    }

    /// Parse a short CLI format identifier such as `zip`, `7z`, `oxz`, `tar.zst`, `tgz`.
    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().trim_start_matches('.') {
            "zip" => Some(Self::Zip),
            "7z" | "sevenz" | "7zip" => Some(Self::SevenZ),
            "rar" | "cbr" => Some(Self::Rar),
            "oxz" => Some(Self::Oxz),
            "tar" => Some(Self::Tar),
            "tar.gz" | "tgz" | "targz" => Some(Self::TarGz),
            "tar.zst" | "tzst" | "tarzst" => Some(Self::TarZst),
            "tar.xz" | "txz" | "tarxz" => Some(Self::TarXz),
            "tar.bz2" | "tbz2" | "tbz" | "tarbz2" => Some(Self::TarBz2),
            "gz" | "gzip" => Some(Self::Gz),
            "zst" | "zstd" => Some(Self::Zst),
            "xz" => Some(Self::Xz),
            "bz2" | "bzip2" => Some(Self::Bz2),
            _ => None,
        }
    }

    /// Detect format using magic bytes first, falling back to extension to disambiguate
    /// compressed tarballs (e.g. `.tar.gz`) from single-file compressed streams (`.gz`).
    pub fn detect(path: &Path) -> Option<Self> {
        let ext_fmt = Self::from_path(path);
        let mut header = [0u8; 512];
        let n = File::open(path)
            .and_then(|mut f| {
                let mut total = 0;
                while total < header.len() {
                    let read = f.read(&mut header[total..])?;
                    if read == 0 {
                        break;
                    }
                    total += read;
                }
                Ok(total)
            })
            .unwrap_or(0);

        let bytes = &header[..n];
        if bytes.len() >= 4 && &bytes[..4] == b"OXZ\0" {
            return Some(Self::Oxz);
        }
        if bytes.len() >= 4
            && (&bytes[..4] == b"PK\x03\x04"
                || &bytes[..4] == b"PK\x05\x06"
                || &bytes[..4] == b"PK\x07\x08")
        {
            return Some(Self::Zip);
        }
        if bytes.len() >= 6 && bytes[..6] == [0x37, 0x7A, 0xBC, 0xAF, 0x27, 0x1C] {
            return Some(Self::SevenZ);
        }
        if (bytes.len() >= 8 && bytes[..8] == [0x52, 0x61, 0x72, 0x21, 0x1A, 0x07, 0x01, 0x00])
            || (bytes.len() >= 7 && bytes[..7] == [0x52, 0x61, 0x72, 0x21, 0x1A, 0x07, 0x00])
        {
            return Some(Self::Rar);
        }
        if bytes.len() >= 2 && bytes[0] == 0x1F && bytes[1] == 0x8B {
            return match ext_fmt {
                Some(Self::TarGz) => Some(Self::TarGz),
                _ => Some(Self::Gz),
            };
        }
        if bytes.len() >= 4 && bytes[..4] == [0x28, 0xB5, 0x2F, 0xFD] {
            return match ext_fmt {
                Some(Self::TarZst) => Some(Self::TarZst),
                _ => Some(Self::Zst),
            };
        }
        if bytes.len() >= 6 && bytes[..6] == [0xFD, 0x37, 0x7A, 0x58, 0x5A, 0x00] {
            return match ext_fmt {
                Some(Self::TarXz) => Some(Self::TarXz),
                _ => Some(Self::Xz),
            };
        }
        if bytes.len() >= 3 && &bytes[..3] == b"BZh" {
            return match ext_fmt {
                Some(Self::TarBz2) => Some(Self::TarBz2),
                _ => Some(Self::Bz2),
            };
        }
        if bytes.len() >= 262 && &bytes[257..262] == b"ustar" {
            return Some(Self::Tar);
        }

        ext_fmt
    }

    pub fn supports_compress(self) -> bool {
        !matches!(self, Self::Rar)
    }

    pub fn supports_encryption(self) -> bool {
        matches!(self, Self::Zip | Self::SevenZ)
    }

    pub fn supports_multiple_files(self) -> bool {
        !matches!(self, Self::Gz | Self::Zst | Self::Xz | Self::Bz2)
    }

    pub fn supports_multithread(self) -> bool {
        matches!(
            self,
            Self::Zip
                | Self::SevenZ
                | Self::Oxz
                | Self::TarGz
                | Self::TarZst
                | Self::TarXz
                | Self::TarBz2
                | Self::Gz
                | Self::Zst
                | Self::Xz
                | Self::Bz2
        )
    }

    pub fn default_extension(self) -> &'static str {
        match self {
            Self::Zip => "zip",
            Self::SevenZ => "7z",
            Self::Rar => "rar",
            Self::Oxz => "oxz",
            Self::Tar => "tar",
            Self::TarGz => "tar.gz",
            Self::TarZst => "tar.zst",
            Self::TarXz => "tar.xz",
            Self::TarBz2 => "tar.bz2",
            Self::Gz => "gz",
            Self::Zst => "zst",
            Self::Xz => "xz",
            Self::Bz2 => "bz2",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Zip => "ZIP (Deflate / AES-256)",
            Self::SevenZ => "7-Zip (LZMA2 / AES-256)",
            Self::Rar => "RAR (RAR4 / RAR5 Read-Only)",
            Self::Oxz => "OXZ (Pure-Rust LZSS+Huffman)",
            Self::Tar => "TAR (Uncompressed)",
            Self::TarGz => "TAR.GZ (Gzip)",
            Self::TarZst => "TAR.ZST (Zstandard)",
            Self::TarXz => "TAR.XZ (XZ / LZMA2)",
            Self::TarBz2 => "TAR.BZ2 (Bzip2)",
            Self::Gz => "GZIP (Single File)",
            Self::Zst => "ZSTD (Single File)",
            Self::Xz => "XZ (Single File)",
            Self::Bz2 => "BZIP2 (Single File)",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::Zip => "ZIP",
            Self::SevenZ => "7Z",
            Self::Rar => "RAR",
            Self::Oxz => "OXZ",
            Self::Tar => "TAR",
            Self::TarGz => "TAR.GZ",
            Self::TarZst => "TAR.ZST",
            Self::TarXz => "TAR.XZ",
            Self::TarBz2 => "TAR.BZ2",
            Self::Gz => "GZ",
            Self::Zst => "ZST",
            Self::Xz => "XZ",
            Self::Bz2 => "BZ2",
        }
    }

    /// Strip archive extensions (including compound `.tar.*` extensions) to obtain a clean stem.
    pub fn strip_archive_extension(path: &Path) -> String {
        let name = path
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "extracted".to_string());
        let lower = name.to_ascii_lowercase();
        for ext in &[
            ".tar.gz",
            ".tar.zst",
            ".tar.xz",
            ".tar.bz2",
            ".tar.zstd",
            ".tgz",
            ".tzst",
            ".txz",
            ".tbz2",
            ".tbz",
            ".zip",
            ".7z",
            ".rar",
            ".cbr",
            ".oxz",
            ".tar",
            ".gzip",
            ".gz",
            ".zstd",
            ".zst",
            ".xz",
            ".bzip2",
            ".bz2",
        ] {
            if lower.ends_with(ext) && name.len() > ext.len() {
                return name[..name.len() - ext.len()].to_string();
            }
        }
        path.file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "extracted".to_string())
    }
}

impl std::fmt::Display for ArchiveFormat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.short_label())
    }
}

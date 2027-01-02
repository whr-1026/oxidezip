use encoding_rs::GBK;
use oxidezip_core::{
    archive_info, compress, extract, extract_single_entry, list, read_entry_bytes, test_archive,
    ArchiveFormat, CancelToken, CompressOptions, ExtractOptions, OxideError, ZipMethod,
};
use std::fs::{self, File};
use std::io::Write;
use std::path::Path;
use tempfile::TempDir;

fn build_fixture(dir: &Path) {
    fs::create_dir_all(dir.join("root/nested/empty_dir")).unwrap();
    fs::create_dir_all(dir.join("root/中文目录")).unwrap();
    fs::write(
        dir.join("root/hello.txt"),
        "Hello OxideZip! Rust compression suite.\n".repeat(200),
    )
    .unwrap();
    fs::write(
        dir.join("root/中文目录/说明文档.md"),
        "# OxideZip 中文测试\n支持 UTF-8 与 GBK 文件名自动解码。\n".repeat(40),
    )
    .unwrap();
    fs::write(dir.join("root/nested/empty.bin"), []).unwrap();
    // Larger payload > 256 KiB to exercise multi-chunk parallel .oxz compression!
    let mut big = Vec::with_capacity(600_000);
    for i in 0..10_000u32 {
        big.extend_from_slice(
            format!("chunk-data-row-{i:05}-abcdefghijklmnopqrstuvwxyz\n").as_bytes(),
        );
    }
    fs::write(dir.join("root/nested/multi_chunk.log"), &big).unwrap();
}

fn assert_dir_equal(expected: &Path, actual: &Path) {
    for entry in walkdir::WalkDir::new(expected) {
        let entry = entry.unwrap();
        let rel = entry.path().strip_prefix(expected).unwrap();
        let other = actual.join(rel);
        if entry.file_type().is_dir() {
            assert!(other.is_dir(), "Missing dir: {}", other.display());
        } else {
            assert!(other.is_file(), "Missing file: {}", other.display());
            assert_eq!(
                fs::read(entry.path()).unwrap(),
                fs::read(&other).unwrap(),
                "Content mismatch: {}",
                rel.display()
            );
        }
    }
}

#[test]
fn roundtrip_all_multi_file_formats() {
    let tmp = TempDir::new().unwrap();
    build_fixture(tmp.path());
    let src_root = tmp.path().join("root");
    let cancel = CancelToken::new();

    let formats = [
        ArchiveFormat::Zip,
        ArchiveFormat::SevenZ,
        ArchiveFormat::Oxz,
        ArchiveFormat::Tar,
        ArchiveFormat::TarGz,
        ArchiveFormat::TarZst,
        ArchiveFormat::TarXz,
        ArchiveFormat::TarBz2,
    ];

    for fmt in formats {
        let archive = tmp
            .path()
            .join(format!("test_out.{}", fmt.default_extension()));
        let ext_dir = tmp
            .path()
            .join(format!("ext_{}", fmt.default_extension().replace('.', "_")));

        let c_opts = CompressOptions {
            format: Some(fmt),
            level: 6,
            threads: 2,
            ..Default::default()
        };
        let summary = compress(
            std::slice::from_ref(&src_root),
            &archive,
            &c_opts,
            None,
            &cancel,
        )
        .unwrap_or_else(|e| panic!("compress failed for {fmt}: {e}"));
        assert!(summary.bytes_out > 0);

        let entries = list(&archive, None).unwrap_or_else(|e| panic!("list failed for {fmt}: {e}"));
        assert!(
            entries.iter().any(|e| e.path.contains("说明文档.md")),
            "Chinese entry missing in {fmt}: {:?}",
            entries.iter().map(|e| &e.path).collect::<Vec<_>>()
        );

        let info = archive_info(&archive, None).unwrap();
        assert_eq!(info.format, fmt);

        let test_res = test_archive(&archive, None, None, &cancel)
            .unwrap_or_else(|e| panic!("test failed for {fmt}: {e}"));
        assert!(test_res.ok);

        let preview = read_entry_bytes(&archive, "root/hello.txt", None, 64)
            .unwrap_or_else(|e| panic!("preview failed for {fmt}: {e}"));
        assert!(std::str::from_utf8(&preview)
            .unwrap()
            .starts_with("Hello OxideZip!"));

        extract(
            &archive,
            &ext_dir,
            &ExtractOptions::default(),
            None,
            &cancel,
        )
        .unwrap_or_else(|e| panic!("extract failed for {fmt}: {e}"));
        assert_dir_equal(&src_root, &ext_dir.join("root"));

        // Single-entry extract check
        let single_dir = tmp.path().join(format!(
            "single_{}",
            fmt.default_extension().replace('.', "_")
        ));
        extract_single_entry(
            &archive,
            "root/中文目录/说明文档.md",
            &single_dir,
            &ExtractOptions::default(),
        )
        .unwrap_or_else(|e| panic!("extract_single_entry failed for {fmt}: {e}"));
        assert_eq!(
            fs::read(single_dir.join("说明文档.md")).unwrap(),
            fs::read(src_root.join("中文目录/说明文档.md")).unwrap()
        );
    }
}

#[test]
fn roundtrip_zip_alt_methods() {
    let tmp = TempDir::new().unwrap();
    let sample = tmp.path().join("sample.txt");
    let data = "Rust ZIP alternate compression test!\n".repeat(300);
    fs::write(&sample, &data).unwrap();
    let cancel = CancelToken::new();

    for method in [ZipMethod::Stored, ZipMethod::Zstd, ZipMethod::Bzip2] {
        let out = tmp.path().join(format!("m_{method:?}.zip"));
        let opts = CompressOptions {
            zip_method: method,
            level: 5,
            ..Default::default()
        };
        compress(std::slice::from_ref(&sample), &out, &opts, None, &cancel).unwrap();
        let ext = tmp.path().join(format!("e_{method:?}"));
        extract(&out, &ext, &ExtractOptions::default(), None, &cancel).unwrap();
        assert_eq!(fs::read_to_string(ext.join("sample.txt")).unwrap(), data);
    }
}

#[test]
fn roundtrip_single_file_formats() {
    let tmp = TempDir::new().unwrap();
    let sample = tmp.path().join("notes.txt");
    let content = "Single-file stream compression check — OxideZip!\n".repeat(500);
    fs::write(&sample, &content).unwrap();
    let cancel = CancelToken::new();

    for fmt in [
        ArchiveFormat::Gz,
        ArchiveFormat::Zst,
        ArchiveFormat::Xz,
        ArchiveFormat::Bz2,
    ] {
        let archive = tmp
            .path()
            .join(format!("notes.txt.{}", fmt.default_extension()));
        let ext_dir = tmp
            .path()
            .join(format!("ext_s_{}", fmt.default_extension()));
        compress(
            std::slice::from_ref(&sample),
            &archive,
            &CompressOptions {
                format: Some(fmt),
                level: 5,
                threads: 2,
                ..Default::default()
            },
            None,
            &cancel,
        )
        .unwrap();
        let res = test_archive(&archive, None, None, &cancel).unwrap();
        assert!(res.ok);
        extract(
            &archive,
            &ext_dir,
            &ExtractOptions::default(),
            None,
            &cancel,
        )
        .unwrap();
        assert_eq!(
            fs::read_to_string(ext_dir.join("notes.txt")).unwrap(),
            content
        );
    }
}

#[test]
fn encrypted_zip_and_7z_password_checks() {
    let tmp = TempDir::new().unwrap();
    let secret_file = tmp.path().join("secret.txt");
    let payload = "Top secret payload 机密数据 123456".repeat(20);
    fs::write(&secret_file, &payload).unwrap();
    let cancel = CancelToken::new();

    for fmt in [ArchiveFormat::Zip, ArchiveFormat::SevenZ] {
        let archive = tmp.path().join(format!("enc.{}", fmt.default_extension()));
        compress(
            std::slice::from_ref(&secret_file),
            &archive,
            &CompressOptions {
                format: Some(fmt),
                password: Some("Oxide!2026".to_string()),
                ..Default::default()
            },
            None,
            &cancel,
        )
        .unwrap();

        // Missing password must fail.
        let no_pw_err = extract(
            &archive,
            &tmp.path().join(format!("nopw_{}", fmt.default_extension())),
            &ExtractOptions::default(),
            None,
            &cancel,
        )
        .unwrap_err();
        assert!(
            matches!(
                no_pw_err,
                OxideError::PasswordRequired | OxideError::InvalidPassword
            ),
            "Unexpected error for {fmt} without password: {no_pw_err:?}"
        );

        // Wrong password must fail.
        let wrong_pw_err = extract(
            &archive,
            &tmp.path()
                .join(format!("badpw_{}", fmt.default_extension())),
            &ExtractOptions {
                password: Some("wrong-pw".to_string()),
                ..Default::default()
            },
            None,
            &cancel,
        )
        .unwrap_err();
        assert!(
            matches!(
                wrong_pw_err,
                OxideError::InvalidPassword | OxideError::PasswordRequired
            ),
            "Unexpected error for {fmt} with wrong password: {wrong_pw_err:?}"
        );

        // Correct password succeeds byte-for-byte.
        let ok_dir = tmp.path().join(format!("ok_{}", fmt.default_extension()));
        extract(
            &archive,
            &ok_dir,
            &ExtractOptions {
                password: Some("Oxide!2026".to_string()),
                ..Default::default()
            },
            None,
            &cancel,
        )
        .unwrap();
        assert_eq!(
            fs::read_to_string(ok_dir.join("secret.txt")).unwrap(),
            payload
        );
    }
}

#[test]
fn smart_extract_single_vs_multi_root() {
    let tmp = TempDir::new().unwrap();
    let cancel = CancelToken::new();

    // Multi-root archive (a.txt and b.txt at top level).
    let a = tmp.path().join("a.txt");
    let b = tmp.path().join("b.txt");
    fs::write(&a, "aaa").unwrap();
    fs::write(&b, "bbb").unwrap();
    let multi_zip = tmp.path().join("bundle.zip");
    compress(
        &[a, b],
        &multi_zip,
        &CompressOptions::default(),
        None,
        &cancel,
    )
    .unwrap();

    let multi_dest = tmp.path().join("multi_out");
    extract(
        &multi_zip,
        &multi_dest,
        &ExtractOptions {
            smart_extract: true,
            ..Default::default()
        },
        None,
        &cancel,
    )
    .unwrap();
    assert!(multi_dest.join("bundle/a.txt").is_file());
    assert!(multi_dest.join("bundle/b.txt").is_file());

    // Single-root archive extracts directly without duplicating folder name.
    let single_src = tmp.path().join("myproj");
    fs::create_dir_all(&single_src).unwrap();
    fs::write(single_src.join("readme.md"), "hi").unwrap();
    let single_zip = tmp.path().join("myproj.zip");
    compress(
        &[single_src],
        &single_zip,
        &CompressOptions::default(),
        None,
        &cancel,
    )
    .unwrap();
    let single_dest = tmp.path().join("single_out");
    extract(
        &single_zip,
        &single_dest,
        &ExtractOptions {
            smart_extract: true,
            ..Default::default()
        },
        None,
        &cancel,
    )
    .unwrap();
    assert!(single_dest.join("myproj/readme.md").is_file());
    assert!(!single_dest.join("myproj/myproj").exists());
}

#[test]
fn decodes_legacy_gbk_zip_filename() {
    let tmp = TempDir::new().unwrap();
    let gbk_name = "测试报告.txt";
    let (raw_name, _, _) = GBK.encode(gbk_name);
    let content = b"Legacy Windows GBK ZIP content";

    // Build a minimal stored ZIP with general-purpose bit flag = 0 (NOT UTF-8).
    let mut crc_hasher = crc32_simple(content);
    let mut buf = Vec::new();
    let local_offset = 0u32;
    // Local file header
    buf.extend_from_slice(&0x04034b50u32.to_le_bytes());
    buf.extend_from_slice(&20u16.to_le_bytes()); // version
    buf.extend_from_slice(&0u16.to_le_bytes()); // flags (UTF-8 bit cleared!)
    buf.extend_from_slice(&0u16.to_le_bytes()); // method = stored
    buf.extend_from_slice(&0u16.to_le_bytes()); // mod time
    buf.extend_from_slice(&0u16.to_le_bytes()); // mod date
    buf.extend_from_slice(&crc_hasher.to_le_bytes());
    buf.extend_from_slice(&(content.len() as u32).to_le_bytes());
    buf.extend_from_slice(&(content.len() as u32).to_le_bytes());
    buf.extend_from_slice(&(raw_name.len() as u16).to_le_bytes());
    buf.extend_from_slice(&0u16.to_le_bytes()); // extra len
    buf.extend_from_slice(&raw_name);
    buf.extend_from_slice(content);

    // Central directory header
    let cd_offset = buf.len() as u32;
    buf.extend_from_slice(&0x02014b50u32.to_le_bytes());
    buf.extend_from_slice(&20u16.to_le_bytes()); // version made by
    buf.extend_from_slice(&20u16.to_le_bytes()); // version needed
    buf.extend_from_slice(&0u16.to_le_bytes()); // flags
    buf.extend_from_slice(&0u16.to_le_bytes()); // method
    buf.extend_from_slice(&0u16.to_le_bytes()); // mod time
    buf.extend_from_slice(&0u16.to_le_bytes()); // mod date
    buf.extend_from_slice(&crc_hasher.to_le_bytes());
    buf.extend_from_slice(&(content.len() as u32).to_le_bytes());
    buf.extend_from_slice(&(content.len() as u32).to_le_bytes());
    buf.extend_from_slice(&(raw_name.len() as u16).to_le_bytes());
    buf.extend_from_slice(&0u16.to_le_bytes()); // extra len
    buf.extend_from_slice(&0u16.to_le_bytes()); // comment len
    buf.extend_from_slice(&0u16.to_le_bytes()); // disk start
    buf.extend_from_slice(&0u16.to_le_bytes()); // int attrs
    buf.extend_from_slice(&0u32.to_le_bytes()); // ext attrs
    buf.extend_from_slice(&local_offset.to_le_bytes());
    buf.extend_from_slice(&raw_name);
    let cd_size = (buf.len() as u32) - cd_offset;

    // EOCD
    buf.extend_from_slice(&0x06054b50u32.to_le_bytes());
    buf.extend_from_slice(&0u16.to_le_bytes());
    buf.extend_from_slice(&0u16.to_le_bytes());
    buf.extend_from_slice(&1u16.to_le_bytes());
    buf.extend_from_slice(&1u16.to_le_bytes());
    buf.extend_from_slice(&cd_size.to_le_bytes());
    buf.extend_from_slice(&cd_offset.to_le_bytes());
    buf.extend_from_slice(&0u16.to_le_bytes());
    let _ = &mut crc_hasher;

    let gbk_zip = tmp.path().join("legacy_gbk.zip");
    fs::write(&gbk_zip, &buf).unwrap();

    let entries = list(&gbk_zip, None).unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].path, gbk_name);

    let ext = tmp.path().join("gbk_out");
    extract(
        &gbk_zip,
        &ext,
        &ExtractOptions::default(),
        None,
        &CancelToken::new(),
    )
    .unwrap();
    assert_eq!(fs::read(ext.join(gbk_name)).unwrap(), content);
}

fn crc32_simple(data: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

#[test]
fn security_blocks_zip_slip_zip_and_tar() {
    let tmp = TempDir::new().unwrap();
    let cancel = CancelToken::new();

    // Craft malicious ZIP with `../../evil.txt`.
    let evil_zip = tmp.path().join("evil.zip");
    {
        let f = File::create(&evil_zip).unwrap();
        let mut w = zip::ZipWriter::new(f);
        w.start_file("../../evil.txt", zip::write::SimpleFileOptions::default())
            .unwrap();
        w.write_all(b"pwned").unwrap();
        w.finish().unwrap();
    }
    let err = extract(
        &evil_zip,
        &tmp.path().join("safe_dest_zip"),
        &ExtractOptions::default(),
        None,
        &cancel,
    )
    .unwrap_err();
    assert!(matches!(err, OxideError::PathTraversal(_)));
    assert!(!tmp.path().join("evil.txt").exists());

    // Craft raw malicious TAR with `../escape.txt` directly (bypassing tar::Builder's safety check).
    let evil_tar = tmp.path().join("evil.tar");
    {
        let payload = b"escaped";
        let mut hdr = [0u8; 512];
        let name = b"../escape.txt";
        hdr[..name.len()].copy_from_slice(name);
        hdr[100..108].copy_from_slice(b"0000644\0"); // mode
        hdr[108..116].copy_from_slice(b"0000000\0"); // uid
        hdr[116..124].copy_from_slice(b"0000000\0"); // gid
        let size_oct = format!("{:011o}\0", payload.len());
        hdr[124..136].copy_from_slice(size_oct.as_bytes());
        hdr[136..148].copy_from_slice(b"00000000000\0"); // mtime
        hdr[148..156].copy_from_slice(b"        "); // checksum placeholder
        hdr[156] = b'0'; // regular file
        hdr[257..263].copy_from_slice(b"ustar\0");
        hdr[263..265].copy_from_slice(b"00");
        let cksum: u32 = hdr.iter().map(|&b| b as u32).sum();
        let cksum_oct = format!("{cksum:06o}\0 ");
        hdr[148..156].copy_from_slice(cksum_oct.as_bytes());

        let mut tar_bytes = Vec::with_capacity(2048);
        tar_bytes.extend_from_slice(&hdr);
        let mut data_blk = [0u8; 512];
        data_blk[..payload.len()].copy_from_slice(payload);
        tar_bytes.extend_from_slice(&data_blk);
        tar_bytes.extend_from_slice(&[0u8; 1024]); // end-of-archive blocks
        fs::write(&evil_tar, &tar_bytes).unwrap();
    }
    let err_tar = extract(
        &evil_tar,
        &tmp.path().join("safe_dest_tar"),
        &ExtractOptions::default(),
        None,
        &cancel,
    )
    .unwrap_err();
    assert!(matches!(err_tar, OxideError::PathTraversal(_)));
}

#[test]
fn security_blocks_zip_bomb_and_corrupted_oxz() {
    let tmp = TempDir::new().unwrap();
    let cancel = CancelToken::new();

    // Highly compressible 2 MiB file extracted with 64 KiB cap -> ZipBombDetected!
    let zeros = tmp.path().join("zeros.bin");
    fs::write(&zeros, vec![0u8; 2 * 1024 * 1024]).unwrap();
    let bomb_zip = tmp.path().join("bomb.zip");
    compress(
        std::slice::from_ref(&zeros),
        &bomb_zip,
        &CompressOptions::default(),
        None,
        &cancel,
    )
    .unwrap();
    let bomb_err = extract(
        &bomb_zip,
        &tmp.path().join("bomb_out"),
        &ExtractOptions {
            max_total_size: 64 * 1024,
            ..Default::default()
        },
        None,
        &cancel,
    )
    .unwrap_err();
    assert!(matches!(bomb_err, OxideError::ZipBombDetected { .. }));

    // Flip a byte inside an .oxz archive -> CorruptedArchive!
    let oxz = tmp.path().join("sample.oxz");
    compress(
        std::slice::from_ref(&zeros),
        &oxz,
        &CompressOptions {
            format: Some(ArchiveFormat::Oxz),
            ..Default::default()
        },
        None,
        &cancel,
    )
    .unwrap();
    let mut raw = fs::read(&oxz).unwrap();
    let mid = raw.len() / 2;
    raw[mid] ^= 0x55;
    fs::write(&oxz, &raw).unwrap();
    let cor_err = test_archive(&oxz, None, None, &cancel).unwrap_err();
    assert!(matches!(cor_err, OxideError::CorruptedArchive(_)));
}

#[test]
fn default_extract_dir_handles_relative_and_missing_parents() {
    let rel = oxidezip_core::default_extract_dir(Path::new("demo.zip"));
    assert!(
        rel.is_dir(),
        "Relative archive fallback must exist: {rel:?}"
    );

    let missing =
        oxidezip_core::default_extract_dir(Path::new(r"Z:\nonexistent_oxidezip_dir_999\demo.zip"));
    assert!(
        missing.is_dir(),
        "Missing parent fallback must exist: {missing:?}"
    );
}

#[test]
fn extract_handles_empty_and_nonexistent_nested_dest() {
    let tmp = TempDir::new().unwrap();
    let sample = tmp.path().join("hello_path.txt");
    fs::write(&sample, "default path verification ok").unwrap();
    let archive = tmp.path().join("path_test.zip");
    let cancel = CancelToken::new();
    compress(
        std::slice::from_ref(&sample),
        &archive,
        &CompressOptions::default(),
        None,
        &cancel,
    )
    .unwrap();

    // 1. Empty destination falls back to archive's parent directory.
    fs::remove_file(&sample).unwrap();
    let sum_empty = extract(
        &archive,
        Path::new(""),
        &ExtractOptions::default(),
        None,
        &cancel,
    )
    .unwrap();
    assert_eq!(
        fs::canonicalize(&sum_empty.output_path).unwrap(),
        fs::canonicalize(tmp.path()).unwrap()
    );
    assert_eq!(
        fs::read_to_string(tmp.path().join("hello_path.txt")).unwrap(),
        "default path verification ok"
    );

    // 2. Non-existent deeply nested destination is automatically created.
    let nested = tmp.path().join("a/b/new_folder");
    assert!(!nested.exists());
    extract(&archive, &nested, &ExtractOptions::default(), None, &cancel).unwrap();
    assert_eq!(
        fs::read_to_string(nested.join("hello_path.txt")).unwrap(),
        "default path verification ok"
    );
}

#[test]
fn compute_file_hashes_matches_known_values() {
    let tmp = TempDir::new().unwrap();
    let f = tmp.path().join("hash_sample.txt");
    fs::write(&f, b"hello oxidezip").unwrap();
    let h = oxidezip_core::compute_file_hashes(&f, None, &CancelToken::new()).unwrap();
    assert_eq!(h.file_size, 14);
    assert_eq!(h.crc32.len(), 8);
    assert_eq!(h.sha256.len(), 64);
    assert_eq!(h.blake3.len(), 64);
    assert_eq!(
        h.blake3,
        blake3::hash(b"hello oxidezip").to_hex().to_string()
    );
    let mut expected_crc = crc32fast::Hasher::new();
    expected_crc.update(b"hello oxidezip");
    assert_eq!(h.crc32, format!("{:08x}", expected_crc.finalize()));
}

#[test]
fn split_and_join_volumes_roundtrip() {
    let tmp = TempDir::new().unwrap();
    let src = tmp.path().join("big.bin");
    let data: Vec<u8> = (0..200_000u32)
        .map(|i| (i.wrapping_mul(37) % 251) as u8)
        .collect();
    fs::write(&src, &data).unwrap();

    let parts = oxidezip_core::split_file(&src, 64 * 1024, false).unwrap();
    assert!(parts.len() >= 4);
    assert!(parts[0].to_string_lossy().ends_with(".001"));

    let detected = oxidezip_core::detect_volume_set(&parts[1]).unwrap();
    assert_eq!(detected.len(), parts.len());

    let joined = tmp.path().join("joined.bin");
    let n = oxidezip_core::join_volumes(&parts[0], &joined, &CancelToken::new()).unwrap();
    assert_eq!(n, data.len() as u64);
    assert_eq!(fs::read(&joined).unwrap(), data);
}

#[test]
fn selective_extract_entries_files_and_folders() {
    let tmp = TempDir::new().unwrap();
    build_fixture(tmp.path());
    let src_root = tmp.path().join("root");
    let cancel = CancelToken::new();

    for fmt in [
        ArchiveFormat::Zip,
        ArchiveFormat::Oxz,
        ArchiveFormat::SevenZ,
        ArchiveFormat::TarZst,
    ] {
        let arc = tmp.path().join(format!("sel.{}", fmt.default_extension()));
        compress(
            std::slice::from_ref(&src_root),
            &arc,
            &CompressOptions {
                format: Some(fmt),
                ..Default::default()
            },
            None,
            &cancel,
        )
        .unwrap();

        let dest = tmp.path().join(format!(
            "sel_out_{}",
            fmt.default_extension().replace('.', "_")
        ));
        oxidezip_core::extract_entries(
            &arc,
            &["root/hello.txt".to_string(), "root/中文目录".to_string()],
            &dest,
            &ExtractOptions::default(),
            None,
            &cancel,
        )
        .unwrap();
        assert!(dest.join("root/hello.txt").is_file());
        assert!(dest.join("root/中文目录/说明文档.md").is_file());
        assert!(!dest.join("root/nested/multi_chunk.log").exists());
    }
}

#[test]
fn add_delete_and_convert_archive_entries() {
    let tmp = TempDir::new().unwrap();
    let f1 = tmp.path().join("one.txt");
    let f2 = tmp.path().join("two.txt");
    let f3 = tmp.path().join("three.txt");
    fs::write(&f1, "one content").unwrap();
    fs::write(&f2, "two content").unwrap();
    fs::write(&f3, "three content").unwrap();
    let cancel = CancelToken::new();

    for fmt in [ArchiveFormat::Zip, ArchiveFormat::Oxz] {
        let arc = tmp.path().join(format!("mod.{}", fmt.default_extension()));
        compress(
            &[f1.clone(), f2.clone()],
            &arc,
            &CompressOptions {
                format: Some(fmt),
                ..Default::default()
            },
            None,
            &cancel,
        )
        .unwrap();

        // Append `three.txt` into `extra/`
        oxidezip_core::add_entries(
            &arc,
            std::slice::from_ref(&f3),
            "extra",
            &CompressOptions::default(),
            None,
            &cancel,
        )
        .unwrap();
        let after_add = list(&arc, None).unwrap();
        assert!(after_add.iter().any(|e| e.path == "extra/three.txt"));

        // Delete `two.txt`
        oxidezip_core::delete_entries(&arc, &["two.txt".to_string()], None, &cancel).unwrap();
        let after_del = list(&arc, None).unwrap();
        assert!(after_del.iter().any(|e| e.path == "one.txt"));
        assert!(after_del.iter().any(|e| e.path == "extra/three.txt"));
        assert!(!after_del.iter().any(|e| e.path == "two.txt"));
    }

    // Convert `.zip` -> `.oxz` -> `.tar.zst`
    let zip_arc = tmp.path().join("mod.zip");
    let oxz_cvt = tmp.path().join("cvt.oxz");
    let tzst_cvt = tmp.path().join("cvt.tar.zst");
    oxidezip_core::convert_archive(
        &zip_arc,
        &oxz_cvt,
        None,
        &CompressOptions {
            format: Some(ArchiveFormat::Oxz),
            ..Default::default()
        },
        None,
        &cancel,
    )
    .unwrap();
    oxidezip_core::convert_archive(
        &oxz_cvt,
        &tzst_cvt,
        None,
        &CompressOptions {
            format: Some(ArchiveFormat::TarZst),
            ..Default::default()
        },
        None,
        &cancel,
    )
    .unwrap();
    let final_entries = list(&tzst_cvt, None).unwrap();
    assert!(final_entries.iter().any(|e| e.path == "one.txt"));
    assert!(final_entries.iter().any(|e| e.path == "extra/three.txt"));
    assert!(!final_entries.iter().any(|e| e.path == "two.txt"));
}

#[test]
fn parallel_zip_and_oxz_multi_file_and_auto_store() {
    let tmp = TempDir::new().unwrap();
    let src = tmp.path().join("mixed");
    fs::create_dir_all(src.join("code")).unwrap();
    fs::create_dir_all(src.join("media")).unwrap();
    for i in 0..24u32 {
        fs::write(
            src.join(format!("code/mod_{i}.rs")),
            format!("pub fn f_{i}() -> u32 {{ {i} }}\n").repeat(200),
        )
        .unwrap();
    }
    let pseudo_media: Vec<u8> = (0..64_000u32)
        .map(|i| (i.wrapping_mul(1103515245).wrapping_add(12345) >> 16) as u8)
        .collect();
    for name in ["pic_0.jpg", "clip_1.mp4", "icon_2.png", "song_3.mp3"] {
        fs::write(src.join("media").join(name), &pseudo_media).unwrap();
    }

    let cancel = CancelToken::new();

    // 1. Auto-store ON (default): media files stored without wasting CPU
    let zip_auto = tmp.path().join("auto.zip");
    compress(
        std::slice::from_ref(&src),
        &zip_auto,
        &CompressOptions {
            format: Some(ArchiveFormat::Zip),
            auto_store_incompressible: true,
            threads: 4,
            ..Default::default()
        },
        None,
        &cancel,
    )
    .unwrap();
    let entries_auto = list(&zip_auto, None).unwrap();
    let jpg_auto = entries_auto
        .iter()
        .find(|e| e.path.ends_with("pic_0.jpg"))
        .unwrap();
    let rs_auto = entries_auto
        .iter()
        .find(|e| e.path.ends_with("mod_0.rs"))
        .unwrap();
    assert_eq!(jpg_auto.method, "Stored");
    assert_eq!(rs_auto.method, "Deflated");

    let ext_auto = tmp.path().join("ext_auto");
    extract(
        &zip_auto,
        &ext_auto,
        &ExtractOptions::default(),
        None,
        &cancel,
    )
    .unwrap();
    assert_dir_equal(&src, &ext_auto.join("mixed"));

    // 2. Auto-store OFF: media files compressed with Deflated
    let zip_force = tmp.path().join("force.zip");
    compress(
        std::slice::from_ref(&src),
        &zip_force,
        &CompressOptions {
            format: Some(ArchiveFormat::Zip),
            auto_store_incompressible: false,
            threads: 4,
            ..Default::default()
        },
        None,
        &cancel,
    )
    .unwrap();
    let entries_force = list(&zip_force, None).unwrap();
    let jpg_force = entries_force
        .iter()
        .find(|e| e.path.ends_with("pic_0.jpg"))
        .unwrap();
    assert_eq!(jpg_force.method, "Deflated");

    // 3. OXZ cross-file parallel batching roundtrip & test
    let oxz_mixed = tmp.path().join("mixed.oxz");
    compress(
        std::slice::from_ref(&src),
        &oxz_mixed,
        &CompressOptions {
            format: Some(ArchiveFormat::Oxz),
            auto_store_incompressible: true,
            threads: 4,
            ..Default::default()
        },
        None,
        &cancel,
    )
    .unwrap();
    assert!(test_archive(&oxz_mixed, None, None, &cancel).unwrap().ok);
    let ext_oxz = tmp.path().join("ext_oxz");
    extract(
        &oxz_mixed,
        &ext_oxz,
        &ExtractOptions::default(),
        None,
        &cancel,
    )
    .unwrap();
    assert_dir_equal(&src, &ext_oxz.join("mixed"));
}

#[test]
fn overwrite_readonly_file_succeeds() {
    let tmp = TempDir::new().unwrap();
    let src = tmp.path().join("doc.txt");
    fs::write(&src, "new updated content").unwrap();
    let arc = tmp.path().join("ro.zip");
    let cancel = CancelToken::new();
    compress(
        std::slice::from_ref(&src),
        &arc,
        &CompressOptions::default(),
        None,
        &cancel,
    )
    .unwrap();

    let dest = tmp.path().join("out");
    fs::create_dir_all(&dest).unwrap();
    let existing = dest.join("doc.txt");
    fs::write(&existing, "old readonly content").unwrap();
    let mut perms = fs::metadata(&existing).unwrap().permissions();
    perms.set_readonly(true);
    fs::set_permissions(&existing, perms).unwrap();

    extract(
        &arc,
        &dest,
        &ExtractOptions {
            overwrite: oxidezip_core::OverwritePolicy::Overwrite,
            ..Default::default()
        },
        None,
        &cancel,
    )
    .unwrap();
    assert_eq!(
        fs::read_to_string(&existing).unwrap(),
        "new updated content"
    );
}

#[test]
fn security_blocks_ntfs_ads_and_windows_reserved_names() {
    for bad in [
        "doc.txt:evil.exe",
        "dir/a:b",
        "CON",
        "NUL.txt",
        "com1.log",
        "LPT9",
        "aux.",
        "prn ",
        "nested/CON.rs",
    ] {
        assert!(
            matches!(
                oxidezip_core::security::sanitize_archive_path(bad),
                Err(OxideError::PathTraversal(_))
            ),
            "expected PathTraversal for {bad}"
        );
    }
    for ok in [
        "console.txt",
        "my_aux/file.rs",
        "normal/com10.log",
        "docs/notes.md",
    ] {
        assert!(
            oxidezip_core::security::sanitize_archive_path(ok).is_ok(),
            "expected allowed path for {ok}"
        );
    }
}

#[test]
fn security_blocks_crafted_malicious_oxz_index_bounds() {
    let tmp = TempDir::new().unwrap();
    let cancel = CancelToken::new();

    // Case 1: Inflated chunk_count far exceeding index section size.
    let bad_count = tmp.path().join("bad_count.oxz");
    {
        let mut buf = Vec::new();
        buf.extend_from_slice(b"OXZ\0");
        buf.extend_from_slice(&1u16.to_le_bytes()); // version
        buf.extend_from_slice(&0u16.to_le_bytes()); // flags
        buf.extend_from_slice(&(256 * 1024u32).to_le_bytes()); // chunk_size
        buf.extend_from_slice(&1u32.to_le_bytes()); // entry_count
        let index_offset = buf.len() as u64;
        buf.extend_from_slice(&1_000_000u32.to_le_bytes()); // wildly inflated chunk_count
        buf.extend_from_slice(&0u32.to_le_bytes()); // padding
                                                    // Trailer
        buf.extend_from_slice(&index_offset.to_le_bytes());
        buf.extend_from_slice(b"OXZE");
        buf.extend_from_slice(&[0u8; 32]);
        fs::write(&bad_count, &buf).unwrap();
    }
    assert!(matches!(
        list(&bad_count, None),
        Err(OxideError::CorruptedArchive(_))
    ));
    assert!(matches!(
        extract(
            &bad_count,
            &tmp.path().join("out1"),
            &ExtractOptions::default(),
            None,
            &cancel
        ),
        Err(OxideError::CorruptedArchive(_))
    ));

    // Case 2: Valid index byte length but raw_len exceeds MAX_CHUNK_RAW_BYTES (64 MiB).
    let bad_raw = tmp.path().join("bad_raw.oxz");
    {
        let mut buf = Vec::new();
        buf.extend_from_slice(b"OXZ\0");
        buf.extend_from_slice(&1u16.to_le_bytes());
        buf.extend_from_slice(&0u16.to_le_bytes());
        buf.extend_from_slice(&(256 * 1024u32).to_le_bytes());
        buf.extend_from_slice(&0u32.to_le_bytes());
        let index_offset = buf.len() as u64;
        buf.extend_from_slice(&1u32.to_le_bytes()); // chunk_count = 1
        buf.extend_from_slice(&16u64.to_le_bytes()); // offset
        buf.extend_from_slice(&(128 * 1024 * 1024u32).to_le_bytes()); // raw_len = 128 MiB > 64 MiB
        buf.extend_from_slice(&0u32.to_le_bytes()); // packed_len
        buf.extend_from_slice(&[0u8; 32]); // hash
        buf.extend_from_slice(&0u32.to_le_bytes()); // entry_count = 0
        buf.extend_from_slice(&index_offset.to_le_bytes());
        buf.extend_from_slice(b"OXZE");
        buf.extend_from_slice(&[0u8; 32]);
        fs::write(&bad_raw, &buf).unwrap();
    }
    assert!(matches!(
        list(&bad_raw, None),
        Err(OxideError::CorruptedArchive(_))
    ));
}

#[test]
fn parallel_solid_7z_mixed_and_encrypted_roundtrip() {
    let tmp = TempDir::new().unwrap();
    let cancel = CancelToken::new();
    let src = tmp.path().join("mixed7z");
    fs::create_dir_all(&src).unwrap();

    // Compressible source files across multiple extensions + sizes to trigger parallel solid blocks.
    let code_body =
        "pub fn oxide_fast_7z(x: usize) -> usize { x.wrapping_mul(2654435761) }\n".repeat(1200);
    let txt_body =
        "OxideZip solid 7z multi-core compression verification text line.\n".repeat(1500);
    for i in 0..16 {
        fs::write(src.join(format!("mod_{i:02}.rs")), code_body.as_bytes()).unwrap();
        fs::write(src.join(format!("doc_{i:02}.txt")), txt_body.as_bytes()).unwrap();
    }
    // Incompressible pseudo-random media files routed to High-Speed COPY bucket.
    let mut rng_state = 0x1234_5678_9ABC_DEF0u64;
    let mut media = vec![0u8; 64 * 1024];
    for b in &mut media {
        rng_state ^= rng_state << 13;
        rng_state ^= rng_state >> 7;
        rng_state ^= rng_state << 17;
        *b = (rng_state & 0xFF) as u8;
    }
    for i in 0..4 {
        fs::write(src.join(format!("pic_{i}.jpg")), &media).unwrap();
    }
    fs::write(src.join("empty.txt"), b"").unwrap();

    // 1. Plain parallel solid .7z with auto-store COPY bucket
    let out_7z = tmp.path().join("solid_mixed.7z");
    let opts = CompressOptions {
        format: Some(ArchiveFormat::SevenZ),
        level: 5,
        threads: 4,
        auto_store_incompressible: true,
        ..Default::default()
    };
    compress(std::slice::from_ref(&src), &out_7z, &opts, None, &cancel).unwrap();
    assert!(test_archive(&out_7z, None, None, &cancel).unwrap().ok);
    let ext_dir = tmp.path().join("ext_solid");
    extract(&out_7z, &ext_dir, &ExtractOptions::default(), None, &cancel).unwrap();
    assert_dir_equal(&src, &ext_dir.join("mixed7z"));

    // 2. Encrypted parallel solid .7z (LZMA2 BEFORE AES-256 + header encryption)
    let enc_7z = tmp.path().join("solid_enc.7z");
    let enc_opts = CompressOptions {
        format: Some(ArchiveFormat::SevenZ),
        level: 5,
        threads: 4,
        password: Some("OxideSecret!2027".to_string()),
        auto_store_incompressible: true,
        ..Default::default()
    };
    compress(
        std::slice::from_ref(&src),
        &enc_7z,
        &enc_opts,
        None,
        &cancel,
    )
    .unwrap();
    // Must compress text significantly BEFORE encrypting (not stay ~raw size!).
    let raw_size: u64 = 16 * (code_body.len() + txt_body.len()) as u64 + 4 * media.len() as u64;
    let enc_size = fs::metadata(&enc_7z).unwrap().len();
    assert!(
        enc_size < raw_size / 2,
        "Expected encrypted 7z to compress before AES: enc_size={enc_size}, raw_size={raw_size}"
    );
    assert!(matches!(
        list(&enc_7z, None),
        Err(OxideError::PasswordRequired)
    ));
    assert!(matches!(
        test_archive(&enc_7z, Some("wrong"), None, &cancel),
        Err(OxideError::InvalidPassword)
    ));
    assert!(
        test_archive(&enc_7z, Some("OxideSecret!2027"), None, &cancel)
            .unwrap()
            .ok
    );
    let ext_enc = tmp.path().join("ext_enc");
    extract(
        &enc_7z,
        &ext_enc,
        &ExtractOptions {
            password: Some("OxideSecret!2027".to_string()),
            ..Default::default()
        },
        None,
        &cancel,
    )
    .unwrap();
    assert_dir_equal(&src, &ext_enc.join("mixed7z"));
}

#[test]
fn sevenz_non_power_of_two_dict_and_bench_smoke() {
    let cancel = CancelToken::new();
    let results = oxidezip_core::run_benchmark(None, 6, 0, &cancel).unwrap();
    assert_eq!(results.len(), 8);
    for r in &results {
        assert!(r.compressed_bytes > 0, "empty output for {}", r.label);
    }

    // Explicitly guard non-power-of-two single-file 7z compression at preset 3 (L5/L6)
    let tmp = TempDir::new().unwrap();
    let mut log = String::new();
    for i in 0..3_000u32 {
        log.push_str(&format!(
            "2026-12-30T23:00:00Z INFO oxidezip::engine chunk={i} packed={} saved=72.4%\n",
            i * 37
        ));
    }
    let log_path = tmp.path().join("engine.log");
    fs::write(&log_path, log.as_bytes()).unwrap();
    let out_7z = tmp.path().join("non_pow2.7z");
    for lvl in [5u8, 6u8] {
        compress(
            std::slice::from_ref(&log_path),
            &out_7z,
            &CompressOptions {
                format: Some(ArchiveFormat::SevenZ),
                level: lvl,
                threads: 4,
                ..Default::default()
            },
            None,
            &cancel,
        )
        .unwrap();
        assert!(test_archive(&out_7z, None, None, &cancel).unwrap().ok);
    }
}

#[test]
fn parallel_multi_member_gz_bz2_and_safe_path_cache() {
    let tmp = TempDir::new().unwrap();
    let cancel = CancelToken::new();

    // > 3 MiB input forces multiple 1 MiB parallel members for Gzip & Bzip2!
    let mut big = Vec::with_capacity(3_400_000);
    for i in 0..50_000u32 {
        big.extend_from_slice(
            format!("parallel-member-row-{i:05}-oxidezip-hyper-speed-payload-abcdef\n").as_bytes(),
        );
    }
    let src_dir = tmp.path().join("pmem");
    fs::create_dir_all(&src_dir).unwrap();
    let big_file = src_dir.join("large.log");
    fs::write(&big_file, &big).unwrap();

    for fmt in [ArchiveFormat::TarGz, ArchiveFormat::TarBz2] {
        let arc = tmp.path().join(format!("mt.{}", fmt.default_extension()));
        compress(
            std::slice::from_ref(&src_dir),
            &arc,
            &CompressOptions {
                format: Some(fmt),
                level: 5,
                threads: 4,
                ..Default::default()
            },
            None,
            &cancel,
        )
        .unwrap();
        assert!(test_archive(&arc, None, None, &cancel).unwrap().ok);
        let ext = tmp
            .path()
            .join(format!("ext_{}", fmt.default_extension().replace('.', "_")));
        extract(&arc, &ext, &ExtractOptions::default(), None, &cancel).unwrap();
        assert_eq!(fs::read(ext.join("pmem/large.log")).unwrap(), big);
    }

    // Single-file multi-member .gz & .bz2
    for fmt in [ArchiveFormat::Gz, ArchiveFormat::Bz2] {
        let arc = tmp
            .path()
            .join(format!("large.log.{}", fmt.default_extension()));
        compress(
            std::slice::from_ref(&big_file),
            &arc,
            &CompressOptions {
                format: Some(fmt),
                level: 5,
                threads: 4,
                ..Default::default()
            },
            None,
            &cancel,
        )
        .unwrap();
        assert!(test_archive(&arc, None, None, &cancel).unwrap().ok);
        let ext = tmp.path().join(format!("s_{}", fmt.default_extension()));
        extract(&arc, &ext, &ExtractOptions::default(), None, &cancel).unwrap();
        assert_eq!(fs::read(ext.join("large.log")).unwrap(), big);
    }

    // Verify SafePathCache fresh-root fast path handles duplicate Skip policy properly
    let fresh = tmp.path().join("fresh_root");
    let is_fresh = !fresh.exists();
    assert!(is_fresh);
    fs::create_dir_all(&fresh).unwrap();
    let mut cache = oxidezip_core::security::SafePathCache::new(&fresh, is_fresh).unwrap();
    let p1 = cache.resolve_safe(Path::new("sub/a.txt")).unwrap();
    assert_eq!(p1, fresh.join("sub/a.txt"));
    assert!(cache
        .resolve_overwrite(&p1, oxidezip_core::OverwritePolicy::Skip)
        .unwrap()
        .is_some());
    fs::create_dir_all(p1.parent().unwrap()).unwrap();
    fs::write(&p1, b"exists").unwrap();
    // Duplicate entry must fall back to real overwrite policy check!
    assert!(cache
        .resolve_overwrite(&p1, oxidezip_core::OverwritePolicy::Skip)
        .unwrap()
        .is_none());
}

fn build_stored_rar4(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = Vec::new();
    // RAR4 signature (7 bytes)
    out.extend_from_slice(b"Rar!\x1A\x07\x00");

    // Main archive header (13 bytes)
    let mut main_hdr = [0u8; 13];
    main_hdr[2] = 0x73; // HEAD_TYPE = MAIN_HEAD
    main_hdr[5..7].copy_from_slice(&13u16.to_le_bytes());
    let main_crc = (crc32fast::hash(&main_hdr[2..]) & 0xFFFF) as u16;
    main_hdr[0..2].copy_from_slice(&main_crc.to_le_bytes());
    out.extend_from_slice(&main_hdr);

    for &(name, data) in files {
        let name_bytes = name.as_bytes();
        let head_size = (32 + name_bytes.len()) as u16;
        let mut hdr = Vec::with_capacity(head_size as usize);
        hdr.extend_from_slice(&[0u8; 2]); // placeholder HEAD_CRC
        hdr.push(0x74); // HEAD_TYPE = FILE_HEAD
        hdr.extend_from_slice(&0x8000u16.to_le_bytes()); // LONG_BLOCK
        hdr.extend_from_slice(&head_size.to_le_bytes());
        hdr.extend_from_slice(&(data.len() as u32).to_le_bytes()); // PACK_SIZE
        hdr.extend_from_slice(&(data.len() as u32).to_le_bytes()); // UNP_SIZE
        hdr.push(2); // HOST_OS = Windows
        hdr.extend_from_slice(&crc32fast::hash(data).to_le_bytes()); // FILE_CRC
        hdr.extend_from_slice(&0x5821_0000u32.to_le_bytes()); // FTIME
        hdr.push(20); // UNP_VER
        hdr.push(0x30); // METHOD = Store
        hdr.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes()); // NAME_SIZE
        hdr.extend_from_slice(&0x20u32.to_le_bytes()); // ATTR = archive file
        hdr.extend_from_slice(name_bytes);
        let head_crc = (crc32fast::hash(&hdr[2..]) & 0xFFFF) as u16;
        hdr[0..2].copy_from_slice(&head_crc.to_le_bytes());
        out.extend_from_slice(&hdr);
        out.extend_from_slice(data);
    }

    // End-of-archive header (7 bytes)
    let mut end_hdr = [0u8; 7];
    end_hdr[2] = 0x7B; // HEAD_TYPE = ENDARC_HEAD
    end_hdr[3..5].copy_from_slice(&0x4000u16.to_le_bytes()); // SKIP_IF_UNKNOWN
    end_hdr[5..7].copy_from_slice(&7u16.to_le_bytes());
    let end_crc = (crc32fast::hash(&end_hdr[2..]) & 0xFFFF) as u16;
    end_hdr[0..2].copy_from_slice(&end_crc.to_le_bytes());
    out.extend_from_slice(&end_hdr);
    out
}

#[test]
fn rar_detect_list_extract_preview_convert_and_security() {
    let tmp = TempDir::new().unwrap();
    let cancel = CancelToken::new();

    // 1. RAR5 magic detection without .rar extension
    let rar5_magic_path = tmp.path().join("magic_probe.bin");
    fs::write(&rar5_magic_path, b"Rar!\x1A\x07\x01\x00\x00\x00\x00\x00").unwrap();
    assert_eq!(
        oxidezip_core::detect_format(&rar5_magic_path).unwrap(),
        ArchiveFormat::Rar
    );

    // 2. Valid multi-file stored RAR4 round-trip
    let rar_path = tmp.path().join("sample.rar");
    let readme = b"Hello OxideZip RAR!";
    let nums = [1u8, 2, 3, 4, 5];
    let rar_bytes = build_stored_rar4(&[("docs/readme.txt", readme), ("data/nums.bin", &nums)]);
    fs::write(&rar_path, &rar_bytes).unwrap();

    assert_eq!(
        oxidezip_core::detect_format(&rar_path).unwrap(),
        ArchiveFormat::Rar
    );

    let entries = list(&rar_path, None).unwrap();
    assert_eq!(entries.len(), 2);
    assert!(entries.iter().all(|e| e.method == "RAR" && !e.is_dir));

    let info = archive_info(&rar_path, None).unwrap();
    assert_eq!(info.format, ArchiveFormat::Rar);
    assert_eq!(info.file_count, 2);
    assert_eq!(info.total_size, (readme.len() + nums.len()) as u64);

    let tested = test_archive(&rar_path, None, None, &cancel).unwrap();
    assert!(tested.ok);
    assert_eq!(tested.bytes_verified, (readme.len() + nums.len()) as u64);

    let preview = read_entry_bytes(&rar_path, "docs/readme.txt", None, 1024).unwrap();
    assert_eq!(preview, readme);

    // Smart extract creates sample/docs/readme.txt and sample/data/nums.bin
    let ext_dir = tmp.path().join("out_smart");
    extract(
        &rar_path,
        &ext_dir,
        &ExtractOptions {
            smart_extract: true,
            ..Default::default()
        },
        None,
        &cancel,
    )
    .unwrap();
    assert_eq!(
        fs::read(ext_dir.join("sample/docs/readme.txt")).unwrap(),
        readme
    );
    assert_eq!(
        fs::read(ext_dir.join("sample/data/nums.bin")).unwrap(),
        nums
    );

    // Selective extract extracts ONLY docs/readme.txt
    let sel_dir = tmp.path().join("out_sel");
    oxidezip_core::extract_entries(
        &rar_path,
        &["docs/readme.txt".to_string()],
        &sel_dir,
        &ExtractOptions::default(),
        None,
        &cancel,
    )
    .unwrap();
    assert_eq!(fs::read(sel_dir.join("docs/readme.txt")).unwrap(), readme);
    assert!(!sel_dir.join("data/nums.bin").exists());

    // Flat single-entry extract
    let flat_dir = tmp.path().join("out_flat");
    extract_single_entry(
        &rar_path,
        "docs/readme.txt",
        &flat_dir,
        &ExtractOptions::default(),
    )
    .unwrap();
    assert_eq!(fs::read(flat_dir.join("readme.txt")).unwrap(), readme);

    // Convert RAR -> ZIP
    let out_zip = tmp.path().join("converted.zip");
    oxidezip_core::convert_archive(
        &rar_path,
        &out_zip,
        None,
        &CompressOptions {
            format: Some(ArchiveFormat::Zip),
            ..Default::default()
        },
        None,
        &cancel,
    )
    .unwrap();
    let zip_entries = list(&out_zip, None).unwrap();
    assert_eq!(zip_entries.iter().filter(|e| !e.is_dir).count(), 2);

    // Read-only enforcement: compress/add/delete targeting RAR must fail cleanly
    let dummy = tmp.path().join("dummy.txt");
    fs::write(&dummy, b"x").unwrap();
    assert!(matches!(
        compress(
            std::slice::from_ref(&dummy),
            &tmp.path().join("blocked.rar"),
            &CompressOptions::default(),
            None,
            &cancel
        ),
        Err(OxideError::UnsupportedFormat(_))
    ));
    assert!(matches!(
        oxidezip_core::add_entries(
            &rar_path,
            std::slice::from_ref(&dummy),
            "",
            &CompressOptions::default(),
            None,
            &cancel
        ),
        Err(OxideError::UnsupportedFormat(_))
    ));
    assert!(matches!(
        oxidezip_core::delete_entries(&rar_path, &["docs/readme.txt".to_string()], None, &cancel),
        Err(OxideError::UnsupportedFormat(_))
    ));

    // 3. Zip Slip security guard on RAR
    let evil_rar = tmp.path().join("evil.rar");
    fs::write(
        &evil_rar,
        build_stored_rar4(&[("../evil_rar_escape.txt", b"pwned")]),
    )
    .unwrap();
    let jail = tmp.path().join("jail");
    let evil_res = extract(&evil_rar, &jail, &ExtractOptions::default(), None, &cancel);
    assert!(
        evil_res.is_err(),
        "Expected Zip Slip RAR extraction to fail, got: {evil_res:?}"
    );
    assert!(!tmp.path().join("evil_rar_escape.txt").exists());

    // 4. Corrupt RAR must propagate error (never return empty Ok)
    let broken_rar = tmp.path().join("broken.rar");
    fs::write(&broken_rar, b"Rar!\x1A\x07\x00CORRUPT").unwrap();
    assert!(list(&broken_rar, None).is_err());
}

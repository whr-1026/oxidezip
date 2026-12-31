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
    assert_eq!(Path::new(&sum_empty.output_path), tmp.path());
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

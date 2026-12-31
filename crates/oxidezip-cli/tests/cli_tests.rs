use std::fs;
use std::process::Command;
use tempfile::TempDir;

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_oxidezip"))
}

#[test]
fn cli_full_workflow_and_json_output() {
    let tmp = TempDir::new().unwrap();
    let f1 = tmp.path().join("alpha.txt");
    let f2 = tmp.path().join("beta.txt");
    fs::write(&f1, "OxideZip CLI alpha content\n".repeat(50)).unwrap();
    fs::write(&f2, "OxideZip CLI beta content\n".repeat(50)).unwrap();

    // 1. Compress to .oxz with JSON output
    let oxz = tmp.path().join("bundle.oxz");
    let out = bin()
        .args([
            "c",
            oxz.to_str().unwrap(),
            f1.to_str().unwrap(),
            f2.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["format"], "oxz");
    assert_eq!(v["entries_processed"], 2);

    // 2. List with JSON
    let list_out = bin()
        .args(["l", oxz.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    assert!(list_out.status.success());
    let entries: Vec<serde_json::Value> = serde_json::from_slice(&list_out.stdout).unwrap();
    assert_eq!(entries.len(), 2);

    // 3. Info with JSON
    let info_out = bin()
        .args(["i", oxz.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    assert!(info_out.status.success());
    let info: serde_json::Value = serde_json::from_slice(&info_out.stdout).unwrap();
    assert_eq!(info["format"], "oxz");
    assert_eq!(info["file_count"], 2);

    // 4. Test integrity
    let test_out = bin()
        .args(["t", oxz.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    assert!(test_out.status.success());
    let tr: serde_json::Value = serde_json::from_slice(&test_out.stdout).unwrap();
    assert_eq!(tr["ok"], true);

    // 5. Cat single entry
    let cat_out = bin()
        .args(["cat", oxz.to_str().unwrap(), "alpha.txt"])
        .output()
        .unwrap();
    assert!(cat_out.status.success());
    assert_eq!(
        String::from_utf8_lossy(&cat_out.stdout),
        fs::read_to_string(&f1).unwrap()
    );

    // 6. Smart extract creates `bundle/` subfolder for multi-root archive
    let dest = tmp.path().join("out");
    let ext_out = bin()
        .args([
            "x",
            oxz.to_str().unwrap(),
            "-o",
            dest.to_str().unwrap(),
            "--smart",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(ext_out.status.success());
    assert_eq!(
        fs::read_to_string(dest.join("bundle/alpha.txt")).unwrap(),
        fs::read_to_string(&f1).unwrap()
    );
    assert_eq!(
        fs::read_to_string(dest.join("bundle/beta.txt")).unwrap(),
        fs::read_to_string(&f2).unwrap()
    );

    // 7. Formats listing
    let fmt_out = bin().arg("formats").output().unwrap();
    assert!(fmt_out.status.success());
    let fmt_str = String::from_utf8_lossy(&fmt_out.stdout);
    assert!(fmt_str.contains("OXZ") && fmt_str.contains("TAR.ZST"));

    // 8. Hash JSON output
    let hash_out = bin()
        .args(["hash", f1.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    assert!(hash_out.status.success());
    let hv: serde_json::Value = serde_json::from_slice(&hash_out.stdout).unwrap();
    assert_eq!(hv["crc32"].as_str().unwrap().len(), 8);
    assert_eq!(hv["sha256"].as_str().unwrap().len(), 64);
    assert_eq!(hv["blake3"].as_str().unwrap().len(), 64);

    // 9. Add, Delete, Convert
    let f3 = tmp.path().join("gamma.txt");
    fs::write(&f3, "gamma data").unwrap();
    let add_out = bin()
        .args(["add", oxz.to_str().unwrap(), f3.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        add_out.status.success(),
        "{}",
        String::from_utf8_lossy(&add_out.stderr)
    );

    let del_out = bin()
        .args(["delete", oxz.to_str().unwrap(), "beta.txt"])
        .output()
        .unwrap();
    assert!(
        del_out.status.success(),
        "{}",
        String::from_utf8_lossy(&del_out.stderr)
    );

    let cvt_zip = tmp.path().join("converted.zip");
    let cvt_out = bin()
        .args(["convert", oxz.to_str().unwrap(), cvt_zip.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        cvt_out.status.success(),
        "{}",
        String::from_utf8_lossy(&cvt_out.stderr)
    );

    let cvt_list = bin()
        .args(["l", cvt_zip.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    let cvt_entries: Vec<serde_json::Value> = serde_json::from_slice(&cvt_list.stdout).unwrap();
    assert!(cvt_entries.iter().any(|e| e["path"] == "alpha.txt"));
    assert!(cvt_entries.iter().any(|e| e["path"] == "gamma.txt"));
    assert!(!cvt_entries.iter().any(|e| e["path"] == "beta.txt"));

    // 10. --no-auto-store flag accepted on compress
    let jpg = tmp.path().join("img.jpg");
    fs::write(&jpg, vec![0x42u8; 4096]).unwrap();
    let force_zip = tmp.path().join("no_autostore.zip");
    let ns_out = bin()
        .args([
            "c",
            force_zip.to_str().unwrap(),
            jpg.to_str().unwrap(),
            "--no-auto-store",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(
        ns_out.status.success(),
        "{}",
        String::from_utf8_lossy(&ns_out.stderr)
    );
    let ns_list = bin()
        .args(["l", force_zip.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    let ns_entries: Vec<serde_json::Value> = serde_json::from_slice(&ns_list.stdout).unwrap();
    assert_eq!(ns_entries[0]["method"], "Deflated");
}

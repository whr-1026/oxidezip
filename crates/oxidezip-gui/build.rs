//! Embed Windows PE application icon into `oxidezip-gui.exe` when `rc.exe` is available.
//! Gracefully skips on non-Windows hosts or when the Windows SDK is absent so cross-platform CI passes.

fn main() {
    println!("cargo:rerun-if-changed=assets/oxidezip_pe.ico");

    #[cfg(target_os = "windows")]
    {
        if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
            && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc")
        {
            embed_windows_icon();
        }
    }
}

#[cfg(target_os = "windows")]
fn find_rc_exe() -> Option<std::path::PathBuf> {
    use std::path::PathBuf;
    use std::process::Command;

    if let Ok(out) = Command::new("where.exe").arg("rc.exe").output() {
        if out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout);
            if let Some(first) = text.lines().map(str::trim).find(|l| !l.is_empty()) {
                let p = PathBuf::from(first);
                if p.is_file() {
                    return Some(p);
                }
            }
        }
    }

    let kits_bin = PathBuf::from(r"C:\Program Files (x86)\Windows Kits\10\bin");
    if let Ok(entries) = std::fs::read_dir(&kits_bin) {
        let mut candidates: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path().join("x64").join("rc.exe"))
            .filter(|p| p.is_file())
            .collect();
        candidates.sort();
        candidates.reverse();
        if let Some(best) = candidates.into_iter().next() {
            return Some(best);
        }
    }
    None
}

#[cfg(target_os = "windows")]
fn embed_windows_icon() {
    use std::path::PathBuf;
    use std::process::Command;

    let manifest_dir = match std::env::var_os("CARGO_MANIFEST_DIR") {
        Some(d) => PathBuf::from(d),
        None => return,
    };
    let ico_path = manifest_dir.join("assets").join("oxidezip_pe.ico");
    if !ico_path.is_file() {
        println!(
            "cargo:warning=OxideZip icon not found at {}, skipping PE icon embed",
            ico_path.display()
        );
        return;
    }

    let Some(rc_exe) = find_rc_exe() else {
        println!("cargo:warning=rc.exe not found, skipping Windows PE icon embed");
        return;
    };

    let out_dir = match std::env::var_os("OUT_DIR") {
        Some(d) => PathBuf::from(d),
        None => return,
    };
    let rc_file = out_dir.join("oxidezip.rc");
    let res_file = out_dir.join("oxidezip.res");
    let escaped_ico = ico_path.to_string_lossy().replace('\\', "\\\\");
    let rc_contents = format!("1 ICON \"{escaped_ico}\"\r\n");

    if let Err(e) = std::fs::write(&rc_file, rc_contents) {
        println!("cargo:warning=Failed to write oxidezip.rc: {e}");
        return;
    }

    let status = Command::new(&rc_exe)
        .arg("/nologo")
        .arg("/fo")
        .arg(&res_file)
        .arg(&rc_file)
        .status();

    match status {
        Ok(st) if st.success() => {
            println!(
                "cargo:rustc-link-arg-bin=oxidezip-gui={}",
                res_file.display()
            );
        }
        Ok(st) => {
            println!("cargo:warning=rc.exe failed with status {st}, skipping PE icon embed");
        }
        Err(e) => {
            println!("cargo:warning=Failed to invoke rc.exe: {e}");
        }
    }
}

//! Native Windows per-user (HKCU) default archiver & Explorer integration.
//!
//! Uses only documented HKCU ProgID / Capabilities / RegisteredApplications / `SHChangeNotify`
//! APIs and Windows 10/11's official `ms-settings:defaultapps?registeredAppUser=OxideZip` deep link.
//! Never modifies, deletes, or spoofs Windows `UserChoice` cryptographic hashes.

pub const PROG_ID: &str = "OxideZip.Archive";

pub const ARCHIVE_EXTENSIONS: &[&str] = &[
    ".zip", ".7z", ".oxz", ".tar", ".gz", ".tgz", ".zst", ".tzst", ".xz", ".txz", ".bz2", ".tbz2",
    ".cbz", ".whl", ".jar", ".001",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssocStatus {
    FullDefault,
    RegisteredWithOtherZipDefault(String),
    NotRegistered,
    #[cfg_attr(windows, allow(dead_code))]
    UnsupportedPlatform,
}

#[cfg(any(windows, test))]
fn to_wide_null(s: &str) -> Vec<u16> {
    let mut wide: Vec<u16> = s.encode_utf16().collect();
    wide.push(0);
    wide
}

pub fn friendly_prog_id(prog_id: &str) -> String {
    let lower = prog_id.to_ascii_lowercase();
    if lower.starts_with("bandizip") {
        "Bandizip".to_string()
    } else if lower == "compressedfolder" {
        "Windows 资源管理器".to_string()
    } else if lower.starts_with("winrar") {
        "WinRAR".to_string()
    } else if lower.starts_with("7-zip") || lower.starts_with("7zip") {
        "7-Zip".to_string()
    } else if lower.starts_with("peazip") {
        "PeaZip".to_string()
    } else if lower.starts_with("nanazip") {
        "NanaZip".to_string()
    } else if lower.starts_with("360zip") {
        "360压缩".to_string()
    } else if lower.starts_with("haozip") {
        "好压".to_string()
    } else {
        prog_id.to_string()
    }
}

#[cfg(windows)]
mod win32 {
    use super::{friendly_prog_id, to_wide_null, AssocStatus, ARCHIVE_EXTENSIONS, PROG_ID};
    use oxidezip_core::strip_verbatim_prefix;
    use std::os::windows::process::CommandExt;
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegDeleteValueW, RegOpenKeyExW,
        RegQueryValueExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE,
        REG_OPTION_NON_VOLATILE, REG_SZ,
    };
    use windows_sys::Win32::UI::Shell::{
        SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNF_FLUSHNOWAIT, SHCNF_IDLIST,
    };

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const APP_NAME: &str = "OxideZip";
    const APP_DESC: &str =
        "极速多核 Rust 压缩与解压客户端（支持 ZIP、7Z、OXZ、TAR.ZST 等 12 种格式）";
    const APP_KEY: &str = r"Software\Classes\Applications\oxidezip-gui.exe";
    const PROG_ID_KEY: &str = r"Software\Classes\OxideZip.Archive";
    const CAP_KEY: &str = r"Software\OxideZip\Capabilities";
    const REG_APPS_KEY: &str = r"Software\RegisteredApplications";
    const ZIP_USER_CHOICE_KEY: &str =
        r"Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.zip\UserChoice";

    struct RegKeyGuard(HKEY);

    impl Drop for RegKeyGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    RegCloseKey(self.0);
                }
            }
        }
    }

    fn set_reg_sz(subkey: &str, value_name: Option<&str>, data: &str) -> Result<(), String> {
        let sub_w = to_wide_null(subkey);
        let mut hkey: HKEY = core::ptr::null_mut();
        let rc = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                sub_w.as_ptr(),
                0,
                core::ptr::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_WRITE,
                core::ptr::null(),
                &mut hkey,
                core::ptr::null_mut(),
            )
        };
        if rc != ERROR_SUCCESS {
            return Err(format!("RegCreateKeyExW({subkey}) 失败: 错误码 {rc}"));
        }
        let _guard = RegKeyGuard(hkey);

        let name_w = value_name.map(to_wide_null);
        let name_ptr = name_w.as_ref().map_or(core::ptr::null(), Vec::as_ptr);
        let data_w = to_wide_null(data);
        let byte_len = (data_w.len() * core::mem::size_of::<u16>()) as u32;
        let rc = unsafe {
            RegSetValueExW(
                hkey,
                name_ptr,
                0,
                REG_SZ,
                data_w.as_ptr().cast::<u8>(),
                byte_len,
            )
        };
        if rc != ERROR_SUCCESS {
            return Err(format!(
                "RegSetValueExW({subkey}, {:?}) 失败: 错误码 {rc}",
                value_name.unwrap_or("(Default)")
            ));
        }
        Ok(())
    }

    fn read_reg_sz(subkey: &str, value_name: Option<&str>) -> Option<String> {
        let sub_w = to_wide_null(subkey);
        let mut hkey: HKEY = core::ptr::null_mut();
        let rc =
            unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, sub_w.as_ptr(), 0, KEY_READ, &mut hkey) };
        if rc != ERROR_SUCCESS {
            return None;
        }
        let _guard = RegKeyGuard(hkey);

        let name_w = value_name.map(to_wide_null);
        let name_ptr = name_w.as_ref().map_or(core::ptr::null(), Vec::as_ptr);
        let mut value_type = 0u32;
        let mut byte_len = 0u32;
        let rc = unsafe {
            RegQueryValueExW(
                hkey,
                name_ptr,
                core::ptr::null(),
                &mut value_type,
                core::ptr::null_mut(),
                &mut byte_len,
            )
        };
        if rc != ERROR_SUCCESS || byte_len == 0 {
            return None;
        }

        let u16_len = (byte_len as usize).div_ceil(2);
        let mut buf = vec![0u16; u16_len];
        let mut read_len = (buf.len() * 2) as u32;
        let rc = unsafe {
            RegQueryValueExW(
                hkey,
                name_ptr,
                core::ptr::null(),
                &mut value_type,
                buf.as_mut_ptr().cast::<u8>(),
                &mut read_len,
            )
        };
        if rc != ERROR_SUCCESS {
            return None;
        }
        let actual_u16 = ((read_len as usize) / 2).min(buf.len());
        let slice = &buf[..actual_u16];
        let end = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
        Some(String::from_utf16_lossy(&slice[..end]))
    }

    fn delete_reg_tree(subkey: &str) {
        let sub_w = to_wide_null(subkey);
        unsafe {
            let _ = RegDeleteTreeW(HKEY_CURRENT_USER, sub_w.as_ptr());
        }
    }

    fn delete_reg_value(subkey: &str, value_name: Option<&str>) {
        let sub_w = to_wide_null(subkey);
        let mut hkey: HKEY = core::ptr::null_mut();
        let rc =
            unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, sub_w.as_ptr(), 0, KEY_WRITE, &mut hkey) };
        if rc != ERROR_SUCCESS {
            return;
        }
        let _guard = RegKeyGuard(hkey);
        let name_w = value_name.map(to_wide_null);
        let name_ptr = name_w.as_ref().map_or(core::ptr::null(), Vec::as_ptr);
        unsafe {
            let _ = RegDeleteValueW(hkey, name_ptr);
        }
    }

    fn notify_shell_assoc_changed() {
        unsafe {
            SHChangeNotify(
                SHCNE_ASSOCCHANGED as i32,
                SHCNF_IDLIST | SHCNF_FLUSHNOWAIT,
                core::ptr::null(),
                core::ptr::null(),
            );
        }
    }

    fn current_exe_clean() -> Result<PathBuf, String> {
        std::env::current_exe()
            .map(|p| strip_verbatim_prefix(&p))
            .map_err(|e| format!("无法获取当前程序路径: {e}"))
    }

    fn icon_spec_for(exe: &Path) -> String {
        if let Some(dir) = exe.parent() {
            let ico = dir.join("oxidezip.ico");
            if ico.is_file() {
                return format!("\"{}\",0", ico.display());
            }
        }
        format!("\"{}\",0", exe.display())
    }

    pub fn query_status() -> AssocStatus {
        if read_reg_sz(REG_APPS_KEY, Some(APP_NAME)).is_none() {
            return AssocStatus::NotRegistered;
        }
        let Ok(exe) = current_exe_clean() else {
            return AssocStatus::NotRegistered;
        };
        let exe_lower = exe.display().to_string().to_ascii_lowercase();
        let Some(cmd) = read_reg_sz(&format!(r"{PROG_ID_KEY}\shell\open\command"), None) else {
            return AssocStatus::NotRegistered;
        };
        if !cmd.to_ascii_lowercase().contains(&exe_lower) {
            return AssocStatus::NotRegistered;
        }

        if let Some(pid) = read_reg_sz(ZIP_USER_CHOICE_KEY, Some("ProgId")) {
            if pid.eq_ignore_ascii_case(PROG_ID) {
                return AssocStatus::FullDefault;
            }
            if !pid.is_empty() {
                return AssocStatus::RegisteredWithOtherZipDefault(friendly_prog_id(&pid));
            }
        }

        if let Some(pid) = read_reg_sz(r"Software\Classes\.zip", None) {
            if pid.eq_ignore_ascii_case(PROG_ID) {
                return AssocStatus::FullDefault;
            }
        }
        AssocStatus::RegisteredWithOtherZipDefault("系统默认".to_string())
    }

    pub fn register_as_default() -> Result<AssocStatus, String> {
        let exe = current_exe_clean()?;
        let exe_s = exe.display().to_string();
        let icon_spec = icon_spec_for(&exe);
        let open_cmd = format!("\"{exe_s}\" \"%1\"");
        let smart_ext_cmd = format!("\"{exe_s}\" --smart-extract \"%1\"");
        let quick_zip_cmd = format!("\"{exe_s}\" --quick-zip \"%1\"");

        // 1. Applications\oxidezip-gui.exe (Windows "打开方式")
        set_reg_sz(APP_KEY, Some("FriendlyAppName"), APP_NAME)?;
        set_reg_sz(&format!(r"{APP_KEY}\DefaultIcon"), None, &icon_spec)?;
        set_reg_sz(
            &format!(r"{APP_KEY}\shell\open"),
            Some("FriendlyAppName"),
            APP_NAME,
        )?;
        set_reg_sz(&format!(r"{APP_KEY}\shell\open\command"), None, &open_cmd)?;
        for ext in ARCHIVE_EXTENSIONS {
            set_reg_sz(&format!(r"{APP_KEY}\SupportedTypes"), Some(ext), "")?;
        }

        // 2. ProgID OxideZip.Archive
        set_reg_sz(PROG_ID_KEY, None, "OxideZip 压缩包")?;
        set_reg_sz(&format!(r"{PROG_ID_KEY}\DefaultIcon"), None, &icon_spec)?;
        set_reg_sz(
            &format!(r"{PROG_ID_KEY}\shell\open\command"),
            None,
            &open_cmd,
        )?;

        // 3. Capabilities + per-extension HKCU defaults (immediate for non-UserChoice extensions)
        set_reg_sz(CAP_KEY, Some("ApplicationName"), APP_NAME)?;
        set_reg_sz(CAP_KEY, Some("ApplicationDescription"), APP_DESC)?;
        for ext in ARCHIVE_EXTENSIONS {
            let ext_key = format!(r"Software\Classes\{ext}");
            set_reg_sz(&ext_key, None, PROG_ID)?;
            set_reg_sz(&format!(r"{ext_key}\OpenWithProgids"), Some(PROG_ID), "")?;
            set_reg_sz(&format!(r"{CAP_KEY}\FileAssociations"), Some(ext), PROG_ID)?;

            let sfa_key = format!(
                r"Software\Classes\SystemFileAssociations\{ext}\shell\OxideZipSmartExtract"
            );
            set_reg_sz(&sfa_key, None, "OxideZip 智能解压到此处")?;
            set_reg_sz(&sfa_key, Some("Icon"), &icon_spec)?;
            set_reg_sz(&format!(r"{sfa_key}\command"), None, &smart_ext_cmd)?;
        }
        set_reg_sz(REG_APPS_KEY, Some(APP_NAME), CAP_KEY)?;

        // 4. Explorer right-click menu entries for files and folders
        let file_open = r"Software\Classes\*\shell\OxideZipOpen";
        set_reg_sz(file_open, None, "使用 OxideZip 打开")?;
        set_reg_sz(file_open, Some("Icon"), &icon_spec)?;
        set_reg_sz(&format!(r"{file_open}\command"), None, &open_cmd)?;

        let file_quick = r"Software\Classes\*\shell\OxideZipQuickZip";
        set_reg_sz(file_quick, None, "OxideZip 快速压缩为 .zip")?;
        set_reg_sz(file_quick, Some("Icon"), &icon_spec)?;
        set_reg_sz(&format!(r"{file_quick}\command"), None, &quick_zip_cmd)?;

        let dir_comp = r"Software\Classes\Directory\shell\OxideZipCompress";
        set_reg_sz(dir_comp, None, "使用 OxideZip 压缩...")?;
        set_reg_sz(dir_comp, Some("Icon"), &icon_spec)?;
        set_reg_sz(&format!(r"{dir_comp}\command"), None, &open_cmd)?;

        let dir_quick = r"Software\Classes\Directory\shell\OxideZipQuickZip";
        set_reg_sz(dir_quick, None, "OxideZip 快速压缩为 .zip")?;
        set_reg_sz(dir_quick, Some("Icon"), &icon_spec)?;
        set_reg_sz(&format!(r"{dir_quick}\command"), None, &quick_zip_cmd)?;

        notify_shell_assoc_changed();
        Ok(query_status())
    }

    pub fn open_windows_default_apps() -> Result<(), String> {
        Command::new("explorer.exe")
            .arg("ms-settings:defaultapps?registeredAppUser=OxideZip")
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("无法打开 Windows 默认应用设置: {e}"))
    }

    pub fn unregister_default() -> Result<(), String> {
        for key in [
            APP_KEY,
            PROG_ID_KEY,
            r"Software\OxideZip",
            r"Software\Classes\Directory\shell\OxideZipCompress",
            r"Software\Classes\Directory\shell\OxideZipQuickZip",
            r"Software\Classes\*\shell\OxideZipOpen",
            r"Software\Classes\*\shell\OxideZipQuickZip",
        ] {
            delete_reg_tree(key);
        }
        delete_reg_value(REG_APPS_KEY, Some(APP_NAME));

        for ext in ARCHIVE_EXTENSIONS {
            let ext_key = format!(r"Software\Classes\{ext}");
            delete_reg_value(&format!(r"{ext_key}\OpenWithProgids"), Some(PROG_ID));
            delete_reg_tree(&format!(
                r"Software\Classes\SystemFileAssociations\{ext}\shell\OxideZipSmartExtract"
            ));
            if let Some(cur) = read_reg_sz(&ext_key, None) {
                if cur.eq_ignore_ascii_case(PROG_ID) {
                    delete_reg_value(&ext_key, None);
                }
            }
        }

        notify_shell_assoc_changed();
        Ok(())
    }
}

#[cfg(windows)]
pub use win32::{open_windows_default_apps, query_status, register_as_default, unregister_default};

#[cfg(not(windows))]
pub fn query_status() -> AssocStatus {
    AssocStatus::UnsupportedPlatform
}

#[cfg(not(windows))]
pub fn register_as_default() -> Result<AssocStatus, String> {
    Err("仅支持在 Windows 上设置系统默认解压程序".to_string())
}

#[cfg(not(windows))]
pub fn open_windows_default_apps() -> Result<(), String> {
    Err("仅支持在 Windows 上打开系统默认应用设置".to_string())
}

#[cfg(not(windows))]
pub fn unregister_default() -> Result<(), String> {
    Err("仅支持在 Windows 上取消默认关联".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn wide_null_encodes_ascii_and_cjk() {
        let w = to_wide_null("Oxide压缩");
        assert_eq!(w.last(), Some(&0));
        assert_eq!(String::from_utf16_lossy(&w[..w.len() - 1]), "Oxide压缩");
    }

    #[test]
    fn friendly_prog_id_maps_known_archivers() {
        assert_eq!(friendly_prog_id("Bandizip.zip"), "Bandizip");
        assert_eq!(friendly_prog_id("CompressedFolder"), "Windows 资源管理器");
        assert_eq!(friendly_prog_id("WinRAR.ZIP"), "WinRAR");
        assert_eq!(friendly_prog_id("7-Zip.zip"), "7-Zip");
        assert_eq!(friendly_prog_id("Custom.Archiver"), "Custom.Archiver");
    }

    #[test]
    fn archive_extensions_are_complete_and_unique() {
        assert_eq!(ARCHIVE_EXTENSIONS.len(), 16);
        let mut seen = BTreeSet::new();
        for &ext in ARCHIVE_EXTENSIONS {
            assert!(ext.starts_with('.'), "missing dot: {ext}");
            assert!(seen.insert(ext), "duplicate ext: {ext}");
        }
        for req in [".zip", ".7z", ".oxz", ".tar", ".zst", ".001"] {
            assert!(seen.contains(req), "missing required ext: {req}");
        }
    }

    #[test]
    fn query_status_never_panics() {
        let _ = query_status();
    }
}

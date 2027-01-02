//! Native Windows per-user (HKCU) default archiver & Explorer integration.
//!
//! Strictly uses documented Win32 APIs:
//! - `AssocQueryStringW` (real OS resolution including Windows 11 24H2/26H2 `UserChoiceLatest`)
//! - Per-extension ProgIDs (`OxideZip.<ext>`), `Capabilities\ApplicationIcon`, `App Paths`, `RegisteredApplications`
//! - `ShellExecuteW` for `ms-settings:defaultapps?registeredAppUser=OxideZip`
//! - `SHOpenWithDialog` for native 1-tap "Always" confirmation per extension
//!
//! Never modifies, deletes, or spoofs Windows `UserChoice` / `UserChoiceLatest` hashes.

#[cfg(any(windows, test))]
pub const LEGACY_PROG_ID: &str = "OxideZip.Archive";

pub const ARCHIVE_EXT_SPECS: &[(&str, &str)] = &[
    (".zip", "ZIP 压缩包"),
    (".7z", "7Z 压缩包"),
    (".rar", "RAR 压缩包"),
    (".oxz", "OXZ 压缩包"),
    (".tar", "TAR 归档包"),
    (".gz", "GZIP 压缩包"),
    (".tgz", "TGZ 压缩包"),
    (".zst", "Zstandard 压缩包"),
    (".tzst", "TZST 压缩包"),
    (".xz", "XZ 压缩包"),
    (".txz", "TXZ 压缩包"),
    (".bz2", "BZIP2 压缩包"),
    (".tbz2", "TBZ2 压缩包"),
    (".cbz", "CBZ 漫画包"),
    (".whl", "Python Wheel 包"),
    (".jar", "JAR 归档包"),
    (".001", "分卷压缩包"),
];

#[cfg(any(windows, test))]
pub fn prog_id_for_ext(ext: &str) -> String {
    format!("OxideZip.{}", ext.trim_start_matches('.'))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtAssocState {
    pub ext: &'static str,
    pub is_oxidezip: bool,
    pub current_owner: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssocSummary {
    pub supported: bool,
    pub registered: bool,
    pub default_count: usize,
    pub total_count: usize,
    pub items: Vec<ExtAssocState>,
}

#[cfg(any(windows, test))]
fn to_wide_null(s: &str) -> Vec<u16> {
    let mut wide: Vec<u16> = s.encode_utf16().collect();
    wide.push(0);
    wide
}

#[cfg(windows)]
mod win32 {
    use super::{
        prog_id_for_ext, to_wide_null, AssocSummary, ExtAssocState, ARCHIVE_EXT_SPECS,
        LEGACY_PROG_ID,
    };
    use oxidezip_core::strip_verbatim_prefix;
    use std::path::{Path, PathBuf};
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Com::{
        CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
    };
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegDeleteValueW, RegOpenKeyExW,
        RegQueryValueExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE,
        REG_OPTION_NON_VOLATILE, REG_SZ,
    };
    use windows_sys::Win32::UI::Shell::{
        AssocQueryStringW, SHChangeNotify, SHOpenWithDialog, ShellExecuteW, ASSOCF_NONE,
        ASSOCSTR_EXECUTABLE, ASSOCSTR_FRIENDLYAPPNAME, OAIF_ALLOW_REGISTRATION,
        OAIF_FORCE_REGISTRATION, OAIF_REGISTER_EXT, OPENASINFO, SHCNE_ASSOCCHANGED,
        SHCNF_FLUSHNOWAIT, SHCNF_IDLIST,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    const APP_NAME: &str = "OxideZip";
    const APP_DESC: &str =
        "极速多核 Rust 压缩与解压客户端（支持 ZIP、7Z、RAR、OXZ、TAR.ZST 等 13 种格式）";
    const APP_KEY: &str = r"Software\Classes\Applications\oxidezip-gui.exe";
    const APP_PATHS_KEY: &str =
        r"Software\Microsoft\Windows\CurrentVersion\App Paths\oxidezip-gui.exe";
    const CAP_KEY: &str = r"Software\OxideZip\Capabilities";
    const REG_APPS_KEY: &str = r"Software\RegisteredApplications";
    const SETTINGS_URI: &str = "ms-settings:defaultapps?registeredAppUser=OxideZip";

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

    fn assoc_query_string(ext: &str, str_kind: i32) -> Option<String> {
        let ext_w = to_wide_null(ext);
        let mut len = 0u32;
        unsafe {
            let _ = AssocQueryStringW(
                ASSOCF_NONE,
                str_kind,
                ext_w.as_ptr(),
                core::ptr::null(),
                core::ptr::null_mut(),
                &mut len,
            );
        }
        if len == 0 || len > 4096 {
            return None;
        }
        let mut buf = vec![0u16; len as usize];
        let hr = unsafe {
            AssocQueryStringW(
                ASSOCF_NONE,
                str_kind,
                ext_w.as_ptr(),
                core::ptr::null(),
                buf.as_mut_ptr(),
                &mut len,
            )
        };
        if hr < 0 {
            return None;
        }
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Some(String::from_utf16_lossy(&buf[..end]))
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

    pub fn query_summary() -> AssocSummary {
        let exe_lower = current_exe_clean()
            .ok()
            .map(|p| p.display().to_string().to_ascii_lowercase());
        let zip_pid = prog_id_for_ext(".zip");
        let registered = read_reg_sz(REG_APPS_KEY, Some(APP_NAME)).is_some()
            && exe_lower.as_deref().is_some_and(|exe| {
                read_reg_sz(
                    &format!(r"Software\Classes\{zip_pid}\shell\open\command"),
                    None,
                )
                .or_else(|| {
                    read_reg_sz(
                        &format!(r"Software\Classes\{LEGACY_PROG_ID}\shell\open\command"),
                        None,
                    )
                })
                .is_some_and(|cmd| cmd.to_ascii_lowercase().contains(exe))
            });

        let mut items = Vec::with_capacity(ARCHIVE_EXT_SPECS.len());
        let mut default_count = 0usize;

        for &(ext, _) in ARCHIVE_EXT_SPECS {
            let resolved_exe = assoc_query_string(ext, ASSOCSTR_EXECUTABLE)
                .map(|s| strip_verbatim_prefix(Path::new(&s)).display().to_string())
                .unwrap_or_default();
            let resolved_lower = resolved_exe.to_ascii_lowercase();
            let is_oxidezip = !resolved_lower.is_empty()
                && (exe_lower
                    .as_deref()
                    .is_some_and(|cur| resolved_lower == cur)
                    || resolved_lower.ends_with(r"\oxidezip-gui.exe"));

            let current_owner = if is_oxidezip {
                "OxideZip".to_string()
            } else if resolved_lower.is_empty() || resolved_lower.ends_with(r"\openwith.exe") {
                "未绑定".to_string()
            } else {
                assoc_query_string(ext, ASSOCSTR_FRIENDLYAPPNAME)
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| {
                        Path::new(&resolved_exe)
                            .file_stem()
                            .map(|s| s.to_string_lossy().into_owned())
                            .unwrap_or_else(|| "其他应用".to_string())
                    })
            };

            if is_oxidezip {
                default_count += 1;
            }
            items.push(ExtAssocState {
                ext,
                is_oxidezip,
                current_owner,
            });
        }

        AssocSummary {
            supported: true,
            registered,
            default_count,
            total_count: ARCHIVE_EXT_SPECS.len(),
            items,
        }
    }

    pub fn register_as_default() -> Result<AssocSummary, String> {
        let exe = current_exe_clean()?;
        let exe_s = exe.display().to_string();
        let icon_spec = icon_spec_for(&exe);
        let open_cmd = format!("\"{exe_s}\" \"%1\"");
        let smart_ext_cmd = format!("\"{exe_s}\" --smart-extract \"%1\"");
        let quick_zip_cmd = format!("\"{exe_s}\" --quick-zip \"%1\"");

        // 1. Applications\oxidezip-gui.exe & App Paths (Windows "打开方式")
        set_reg_sz(APP_KEY, Some("FriendlyAppName"), APP_NAME)?;
        set_reg_sz(&format!(r"{APP_KEY}\DefaultIcon"), None, &icon_spec)?;
        set_reg_sz(
            &format!(r"{APP_KEY}\shell\open"),
            Some("FriendlyAppName"),
            APP_NAME,
        )?;
        set_reg_sz(&format!(r"{APP_KEY}\shell\open\command"), None, &open_cmd)?;
        set_reg_sz(APP_PATHS_KEY, None, &exe_s)?;
        if let Some(dir) = exe.parent() {
            set_reg_sz(APP_PATHS_KEY, Some("Path"), &dir.display().to_string())?;
        }

        // 2. Capabilities metadata (including ApplicationIcon for Win11 Default Apps UI)
        set_reg_sz(CAP_KEY, Some("ApplicationName"), APP_NAME)?;
        set_reg_sz(CAP_KEY, Some("ApplicationDescription"), APP_DESC)?;
        set_reg_sz(CAP_KEY, Some("ApplicationIcon"), &icon_spec)?;

        // 3. Dedicated per-extension ProgIDs + HKCU defaults + Smart Extract verb
        for &(ext, desc) in ARCHIVE_EXT_SPECS {
            let pid = prog_id_for_ext(ext);
            let pid_key = format!(r"Software\Classes\{pid}");
            set_reg_sz(&pid_key, None, desc)?;
            set_reg_sz(&format!(r"{pid_key}\DefaultIcon"), None, &icon_spec)?;
            set_reg_sz(&format!(r"{pid_key}\shell\open\command"), None, &open_cmd)?;

            set_reg_sz(&format!(r"{APP_KEY}\SupportedTypes"), Some(ext), "")?;

            let ext_key = format!(r"Software\Classes\{ext}");
            set_reg_sz(&ext_key, None, &pid)?;
            let owp_key = format!(r"{ext_key}\OpenWithProgids");
            delete_reg_value(&owp_key, Some(LEGACY_PROG_ID));
            set_reg_sz(&owp_key, Some(&pid), "")?;
            set_reg_sz(&format!(r"{CAP_KEY}\FileAssociations"), Some(ext), &pid)?;

            let sfa_key = format!(
                r"Software\Classes\SystemFileAssociations\{ext}\shell\OxideZipSmartExtract"
            );
            set_reg_sz(&sfa_key, None, "OxideZip 智能解压到此处")?;
            set_reg_sz(&sfa_key, Some("Icon"), &icon_spec)?;
            set_reg_sz(&format!(r"{sfa_key}\command"), None, &smart_ext_cmd)?;
        }
        set_reg_sz(REG_APPS_KEY, Some(APP_NAME), CAP_KEY)?;

        // Remove legacy shared ProgID so Open-With does not show duplicates.
        delete_reg_tree(&format!(r"Software\Classes\{LEGACY_PROG_ID}"));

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
        Ok(query_summary())
    }

    pub fn open_windows_default_apps() -> Result<(), String> {
        let op = to_wide_null("open");
        let target = to_wide_null(SETTINGS_URI);
        let res = unsafe {
            ShellExecuteW(
                core::ptr::null_mut(),
                op.as_ptr(),
                target.as_ptr(),
                core::ptr::null(),
                core::ptr::null(),
                SW_SHOWNORMAL,
            )
        };
        if (res as isize) > 32 {
            Ok(())
        } else {
            Err(format!(
                "ShellExecuteW 打开系统默认应用失败: 返回码 {}",
                res as isize
            ))
        }
    }

    pub fn open_with_dialog_for_ext(ext: &str) -> Result<(), String> {
        let ext_w = to_wide_null(ext);
        let hr_com = unsafe {
            CoInitializeEx(
                core::ptr::null(),
                (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32,
            )
        };
        let info = OPENASINFO {
            pcszFile: ext_w.as_ptr(),
            pcszClass: core::ptr::null(),
            oaifInFlags: OAIF_ALLOW_REGISTRATION | OAIF_REGISTER_EXT | OAIF_FORCE_REGISTRATION,
        };
        let _hr = unsafe { SHOpenWithDialog(core::ptr::null_mut(), &info) };
        if hr_com >= 0 {
            unsafe {
                CoUninitialize();
            }
        }
        notify_shell_assoc_changed();
        Ok(())
    }

    pub fn unregister_default() -> Result<(), String> {
        for key in [
            APP_KEY,
            APP_PATHS_KEY,
            &format!(r"Software\Classes\{LEGACY_PROG_ID}"),
            r"Software\OxideZip",
            r"Software\Classes\Directory\shell\OxideZipCompress",
            r"Software\Classes\Directory\shell\OxideZipQuickZip",
            r"Software\Classes\*\shell\OxideZipOpen",
            r"Software\Classes\*\shell\OxideZipQuickZip",
        ] {
            delete_reg_tree(key);
        }
        delete_reg_value(REG_APPS_KEY, Some(APP_NAME));

        for &(ext, _) in ARCHIVE_EXT_SPECS {
            let pid = prog_id_for_ext(ext);
            delete_reg_tree(&format!(r"Software\Classes\{pid}"));

            let ext_key = format!(r"Software\Classes\{ext}");
            let owp_key = format!(r"{ext_key}\OpenWithProgids");
            delete_reg_value(&owp_key, Some(&pid));
            delete_reg_value(&owp_key, Some(LEGACY_PROG_ID));
            delete_reg_tree(&format!(
                r"Software\Classes\SystemFileAssociations\{ext}\shell\OxideZipSmartExtract"
            ));
            if let Some(cur) = read_reg_sz(&ext_key, None) {
                if cur.len() >= 9 && cur[..9].eq_ignore_ascii_case("OxideZip.") {
                    delete_reg_value(&ext_key, None);
                }
            }
        }

        notify_shell_assoc_changed();
        Ok(())
    }
}

#[cfg(windows)]
pub use win32::{
    open_windows_default_apps, open_with_dialog_for_ext, query_summary, register_as_default,
    unregister_default,
};

#[cfg(not(windows))]
pub fn query_summary() -> AssocSummary {
    AssocSummary {
        supported: false,
        registered: false,
        default_count: 0,
        total_count: ARCHIVE_EXT_SPECS.len(),
        items: Vec::new(),
    }
}

#[cfg(not(windows))]
pub fn register_as_default() -> Result<AssocSummary, String> {
    Err("仅支持在 Windows 上设置系统默认解压程序".to_string())
}

#[cfg(not(windows))]
pub fn open_windows_default_apps() -> Result<(), String> {
    Err("仅支持在 Windows 上打开系统默认应用设置".to_string())
}

#[cfg(not(windows))]
pub fn open_with_dialog_for_ext(_ext: &str) -> Result<(), String> {
    Err("仅支持在 Windows 上打开选择应用弹窗".to_string())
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
    fn prog_id_for_ext_uses_clean_per_extension_ids() {
        assert_eq!(prog_id_for_ext(".zip"), "OxideZip.zip");
        assert_eq!(prog_id_for_ext(".7z"), "OxideZip.7z");
        assert_eq!(prog_id_for_ext(".rar"), "OxideZip.rar");
        assert_eq!(prog_id_for_ext(".001"), "OxideZip.001");
    }

    #[test]
    fn archive_ext_specs_are_complete_and_unique() {
        assert_eq!(ARCHIVE_EXT_SPECS.len(), 17);
        let mut seen = BTreeSet::new();
        for &(ext, desc) in ARCHIVE_EXT_SPECS {
            assert!(ext.starts_with('.'), "missing dot: {ext}");
            assert!(!desc.is_empty(), "empty desc for {ext}");
            assert!(seen.insert(ext), "duplicate ext: {ext}");
        }
        for req in [".zip", ".7z", ".rar", ".oxz", ".tar", ".zst", ".001"] {
            assert!(seen.contains(req), "missing required ext: {req}");
        }
    }

    #[test]
    fn query_summary_never_panics() {
        let s = query_summary();
        assert_eq!(s.total_count, 17);
    }
}

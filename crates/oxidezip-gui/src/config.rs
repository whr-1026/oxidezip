//! Lightweight zero-dependency persistent configuration for OxideZip desktop client.

use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AppMode {
    #[default]
    Customer,
    Developer,
}

impl AppMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Customer => "customer",
            Self::Developer => "developer",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "customer" | "simple" | "user" | "basic" => Some(Self::Customer),
            "developer" | "dev" | "pro" | "advanced" => Some(Self::Developer),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Customer => "客户模式",
            Self::Developer => "开发模式",
        }
    }
}

#[derive(Debug, Clone)]
pub struct AppConfig {
    pub mode: AppMode,
    pub dark_theme: bool,
    pub open_folder_after_extract: bool,
    pub smart_extract_default: bool,
    pub auto_store_incompressible: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            mode: AppMode::Customer,
            dark_theme: false,
            open_folder_after_extract: true,
            smart_extract_default: true,
            auto_store_incompressible: true,
        }
    }
}

impl AppConfig {
    pub fn config_path() -> PathBuf {
        #[cfg(windows)]
        {
            if let Some(appdata) = std::env::var_os("APPDATA") {
                return PathBuf::from(appdata).join("OxideZip").join("settings.ini");
            }
            if let Some(home) = std::env::var_os("USERPROFILE") {
                return PathBuf::from(home).join(".oxidezip").join("settings.ini");
            }
        }
        #[cfg(not(windows))]
        {
            if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
                return PathBuf::from(xdg).join("oxidezip").join("settings.ini");
            }
            if let Some(home) = std::env::var_os("HOME") {
                return PathBuf::from(home)
                    .join(".config")
                    .join("oxidezip")
                    .join("settings.ini");
            }
        }
        std::env::temp_dir().join("oxidezip_settings.ini")
    }

    pub fn parse_str(text: &str) -> Self {
        let mut cfg = Self::default();
        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with(';') {
                continue;
            }
            let Some((k, v)) = trimmed.split_once('=') else {
                continue;
            };
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim();
            match key.as_str() {
                "mode" => {
                    if let Some(m) = AppMode::parse(val) {
                        cfg.mode = m;
                    }
                }
                "dark_theme" => {
                    if let Some(b) = parse_bool(val) {
                        cfg.dark_theme = b;
                    }
                }
                "open_folder_after_extract" => {
                    if let Some(b) = parse_bool(val) {
                        cfg.open_folder_after_extract = b;
                    }
                }
                "smart_extract_default" => {
                    if let Some(b) = parse_bool(val) {
                        cfg.smart_extract_default = b;
                    }
                }
                "auto_store_incompressible" => {
                    if let Some(b) = parse_bool(val) {
                        cfg.auto_store_incompressible = b;
                    }
                }
                _ => {}
            }
        }
        cfg
    }

    pub fn serialize(&self) -> String {
        format!(
            "# OxideZip Settings\nmode={}\ndark_theme={}\nopen_folder_after_extract={}\nsmart_extract_default={}\nauto_store_incompressible={}\n",
            self.mode.as_str(),
            self.dark_theme,
            self.open_folder_after_extract,
            self.smart_extract_default,
            self.auto_store_incompressible,
        )
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        match fs::read_to_string(path) {
            Ok(text) => Self::parse_str(&text),
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self) {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(path, self.serialize());
    }
}

fn parse_bool(val: &str) -> Option<bool> {
    match val.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" | "on" => Some(true),
        "false" | "0" | "no" | "off" => Some(false),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_customer_light_mode() {
        let cfg = AppConfig::default();
        assert_eq!(cfg.mode, AppMode::Customer);
        assert!(!cfg.dark_theme);
        assert!(cfg.open_folder_after_extract);
        assert!(cfg.smart_extract_default);
        assert!(cfg.auto_store_incompressible);
    }

    #[test]
    fn serialize_and_parse_roundtrip_developer_mode() {
        let orig = AppConfig {
            mode: AppMode::Developer,
            dark_theme: true,
            open_folder_after_extract: false,
            smart_extract_default: false,
            auto_store_incompressible: false,
        };
        let parsed = AppConfig::parse_str(&orig.serialize());
        assert_eq!(parsed.mode, AppMode::Developer);
        assert!(parsed.dark_theme);
        assert!(!parsed.open_folder_after_extract);
        assert!(!parsed.smart_extract_default);
        assert!(!parsed.auto_store_incompressible);
    }

    #[test]
    fn invalid_text_falls_back_to_customer_defaults() {
        let parsed = AppConfig::parse_str("garbage\nmode=unknown\ndark_theme=maybe\n");
        assert_eq!(parsed.mode, AppMode::Customer);
        assert!(!parsed.dark_theme);
        assert!(parsed.open_folder_after_extract);
        assert!(parsed.smart_extract_default);
        assert!(parsed.auto_store_incompressible);
    }
}

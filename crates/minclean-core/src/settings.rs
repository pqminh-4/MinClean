use crate::audit;
use crate::cleaner::safety;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    #[serde(default = "default_lang")]
    pub lang: String,
    #[serde(default)]
    pub dev_roots: Vec<String>,
    #[serde(default)]
    pub dedup_roots: Vec<String>,
    #[serde(default = "default_dedup_min_kb")]
    pub dedup_min_kb: u64,
    #[serde(default = "default_viz_mode")]
    pub viz_mode: String,
    #[serde(default)]
    pub use_logical: bool,
    #[serde(default)]
    pub cleaner_permanent: bool,
    #[serde(default = "default_dev_permanent")]
    pub dev_permanent: bool,
    #[serde(default)]
    pub dedup_permanent: bool,
    #[serde(default)]
    pub custom_exclusions: Vec<String>,
    #[serde(default = "default_auto_check_updates")]
    pub auto_check_updates: bool,
    #[serde(default)]
    pub last_update_check_ts: i64,
    #[serde(default)]
    pub skipped_version: Option<String>,
    #[serde(default = "default_theme_mode")]
    pub theme_mode: String,
    #[serde(default)]
    pub lifetime_reclaimed_bytes: u64,
    // Legacy v0.5.0 fields: accepted on deserialize for backward compatibility, never written back.
    #[serde(default = "default_blur_mode", skip_serializing)]
    pub blur_mode: String,
    #[serde(default = "default_backdrop_frost_pct", skip_serializing)]
    pub backdrop_frost_pct: u8,
    #[serde(default = "default_menu_expanded_frost_pct", skip_serializing)]
    pub menu_expanded_frost_pct: u8,
    #[serde(default, skip_serializing)]
    pub dock_pinned: bool,
}

fn default_lang() -> String {
    "vi".to_string()
}

fn default_dedup_min_kb() -> u64 {
    100
}

fn default_viz_mode() -> String {
    "sunburst".to_string()
}

fn default_dev_permanent() -> bool {
    true
}

fn default_auto_check_updates() -> bool {
    true
}

fn default_theme_mode() -> String {
    "system".to_string()
}

fn default_blur_mode() -> String {
    "acrylic".to_string()
}

fn default_backdrop_frost_pct() -> u8 {
    24
}

fn default_menu_expanded_frost_pct() -> u8 {
    90
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            lang: default_lang(),
            dev_roots: Vec::new(),
            dedup_roots: Vec::new(),
            dedup_min_kb: default_dedup_min_kb(),
            viz_mode: default_viz_mode(),
            use_logical: false,
            cleaner_permanent: false,
            dev_permanent: default_dev_permanent(),
            dedup_permanent: false,
            custom_exclusions: Vec::new(),
            auto_check_updates: default_auto_check_updates(),
            last_update_check_ts: 0,
            skipped_version: None,
            theme_mode: default_theme_mode(),
            lifetime_reclaimed_bytes: 0,
            blur_mode: default_blur_mode(),
            backdrop_frost_pct: default_backdrop_frost_pct(),
            menu_expanded_frost_pct: default_menu_expanded_frost_pct(),
            dock_pinned: false,
        }
    }
}

pub fn settings_file_path() -> PathBuf {
    audit::app_data_dir().join("settings.json")
}

pub fn load_settings_from(path: &Path) -> AppSettings {
    let settings = match fs::read_to_string(path) {
        Ok(raw) => match serde_json::from_str::<AppSettings>(&raw) {
            Ok(parsed) => parsed,
            Err(_) => {
                // Preserve corrupted settings file before defaults are written back
                let backup = path.with_extension("json.corrupt.bak");
                let _ = fs::copy(path, &backup);
                AppSettings::default()
            }
        },
        Err(_) => AppSettings::default(),
    };
    safety::set_custom_exclusions(&settings.custom_exclusions);
    settings
}

pub fn save_settings_to(path: &Path, settings: &AppSettings) -> Result<(), String> {
    safety::set_custom_exclusions(&settings.custom_exclusions);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create settings directory: {e}"))?;
    }
    let json = serde_json::to_string_pretty(settings)
        .map_err(|e| format!("Failed to serialize settings: {e}"))?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json).map_err(|e| format!("Failed to write settings file: {e}"))?;
    let mut last_err = None;
    for attempt in 0..4 {
        match fs::rename(&tmp, path) {
            Ok(()) => {
                last_err = None;
                break;
            }
            Err(e) => {
                last_err = Some(e);
                if attempt < 3 {
                    std::thread::sleep(std::time::Duration::from_millis(60));
                }
            }
        }
    }
    if let Some(e) = last_err {
        let _ = fs::remove_file(&tmp);
        return Err(format!("Failed to commit settings file: {e}"));
    }
    Ok(())
}

pub fn load_settings() -> AppSettings {
    load_settings_from(&settings_file_path())
}

pub fn save_settings(settings: &AppSettings) -> Result<(), String> {
    save_settings_to(&settings_file_path(), settings)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrips_app_settings_json() {
        let _excl_guard = safety::lock_custom_exclusions_for_test();
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("settings.json");
        let original = AppSettings {
            lang: "en".into(),
            dev_roots: vec!["D:\\Projects".into()],
            dedup_roots: vec!["D:\\Downloads".into()],
            dedup_min_kb: 1024,
            viz_mode: "treemap".into(),
            use_logical: true,
            cleaner_permanent: true,
            dev_permanent: false,
            dedup_permanent: true,
            custom_exclusions: vec!["D:\\Vault".into()],
            auto_check_updates: false,
            last_update_check_ts: 1_750_000_000,
            skipped_version: Some("0.3.0".into()),
            theme_mode: "light".into(),
            lifetime_reclaimed_bytes: 12_345_678,
            ..Default::default()
        };
        save_settings_to(&file, &original).unwrap();
        let raw_written = fs::read_to_string(&file).unwrap();
        assert!(!raw_written.contains("blurMode"));
        assert!(!raw_written.contains("dockPinned"));
        let loaded = load_settings_from(&file);
        assert_eq!(loaded, original);

        // Verify legacy v0.5.0 settings.json deserializes cleanly with defaults
        fs::write(
            &file,
            r#"{"lang":"vi","useLogical":true,"blurMode":"clear_glass","dockPinned":true}"#,
        )
        .unwrap();
        let legacy = load_settings_from(&file);
        assert!(legacy.auto_check_updates);
        assert_eq!(legacy.last_update_check_ts, 0);
        assert_eq!(legacy.skipped_version, None);
        assert_eq!(legacy.theme_mode, "system");
        assert_eq!(legacy.lifetime_reclaimed_bytes, 0);
        assert_eq!(legacy.blur_mode, "clear_glass");
        assert!(legacy.dock_pinned);
    }
}

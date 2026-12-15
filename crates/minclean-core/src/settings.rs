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
    pub custom_exclusions: Vec<String>,
    #[serde(default = "default_auto_check_updates")]
    pub auto_check_updates: bool,
    #[serde(default)]
    pub last_update_check_ts: i64,
    #[serde(default)]
    pub skipped_version: Option<String>,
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
            custom_exclusions: Vec::new(),
            auto_check_updates: default_auto_check_updates(),
            last_update_check_ts: 0,
            skipped_version: None,
        }
    }
}

pub fn settings_file_path() -> PathBuf {
    audit::app_data_dir().join("settings.json")
}

pub fn load_settings_from(path: &Path) -> AppSettings {
    let settings = fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str::<AppSettings>(&raw).ok())
        .unwrap_or_default();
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
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("Failed to commit settings file: {e}")
    })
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
            custom_exclusions: vec!["D:\\Vault".into()],
            auto_check_updates: false,
            last_update_check_ts: 1_750_000_000,
            skipped_version: Some("0.3.0".into()),
        };
        save_settings_to(&file, &original).unwrap();
        let loaded = load_settings_from(&file);
        assert_eq!(loaded, original);

        // Verify legacy settings.json without updater fields deserializes cleanly with defaults
        fs::write(&file, r#"{"lang":"vi","useLogical":true}"#).unwrap();
        let legacy = load_settings_from(&file);
        assert!(legacy.auto_check_updates);
        assert_eq!(legacy.last_update_check_ts, 0);
        assert_eq!(legacy.skipped_version, None);

        // Clean up global exclusion after test
        safety::set_custom_exclusions(&[]);
    }
}

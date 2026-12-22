pub mod apply;
pub mod client;
pub mod verify;

use crate::audit;
use crate::settings::AppSettings;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

/// Auto-check cooldown: once every 6 hours (21,600 seconds).
pub const AUTO_CHECK_COOLDOWN_SECS: i64 = 6 * 3600;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactSpec {
    pub url: String,
    pub blake3: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManifestArtifacts {
    pub windows_x64_nsis: ArtifactSpec,
    pub windows_x64_portable: ArtifactSpec,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateManifest {
    pub schema_version: u32,
    pub version: String,
    pub published_at: String,
    pub release_url: String,
    pub notes_vi: String,
    pub notes_en: String,
    pub artifacts: ManifestArtifacts,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallKind {
    NsisInstalled {
        install_dir: PathBuf,
        all_users: bool,
    },
    Portable {
        exe_path: PathBuf,
    },
}

impl InstallKind {
    pub fn is_nsis(&self) -> bool {
        matches!(self, Self::NsisInstalled { .. })
    }

    pub fn is_all_users(&self) -> bool {
        matches!(
            self,
            Self::NsisInstalled {
                all_users: true,
                ..
            }
        )
    }
}

#[derive(Debug, Clone)]
pub struct UpdateInfo {
    pub current_version: String,
    pub version: String,
    pub published_at: String,
    pub release_url: String,
    pub notes_vi: String,
    pub notes_en: String,
    pub install_kind: InstallKind,
    pub artifact: ArtifactSpec,
}

#[derive(Debug, Clone, Default)]
pub struct UpdateDownloadProgress {
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub bytes_per_sec: u64,
    pub verifying: bool,
}

pub fn updates_cache_dir() -> PathBuf {
    let dir = audit::app_data_dir().join("updates");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn should_auto_check(settings: &AppSettings, now_ts: i64) -> bool {
    if !settings.auto_check_updates {
        return false;
    }
    now_ts.saturating_sub(settings.last_update_check_ts) >= AUTO_CHECK_COOLDOWN_SECS
}

pub use apply::{
    apply_nsis_update_for_scope, apply_portable_update, apply_verified_update,
    build_silent_installer_args, cleanup_stale_update_artifacts, detect_install_kind,
};
pub use client::{check_for_updates, download_update_artifact};
pub use verify::EMBEDDED_PUBLIC_KEY_HEX;

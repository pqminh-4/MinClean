use crate::audit;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

static BACKUP_SEQ: AtomicU64 = AtomicU64::new(1);

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegBackupInfo {
    pub filename: String,
    pub path: String,
    pub size_bytes: u64,
    pub modified_ts: i64,
}

/// Hardcoded Registry Safety Blocklist — refuses to ever touch root OS, security/SAM/SYSTEM hives,
/// or top-level Uninstall keys.
pub fn assert_safe_registry_key(key_path: &str) -> Result<(), String> {
    let replaced = key_path
        .trim()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_lowercase();
    // Collapse repeated `\\` separators so paths like `HKLM\\SYSTEM` cannot bypass prefix rules
    let mut raw_norm = String::with_capacity(replaced.len());
    let mut prev_slash = false;
    for ch in replaced.chars() {
        if ch == '\\' {
            if !prev_slash {
                raw_norm.push(ch);
            }
            prev_slash = true;
        } else {
            raw_norm.push(ch);
            prev_slash = false;
        }
    }

    if raw_norm.is_empty() {
        return Err("Refusing to touch empty Registry key path".to_string());
    }

    // Canonicalize full root hive names so `HKEY_LOCAL_MACHINE\SYSTEM\...` cannot bypass blocklist!
    let norm = if let Some(rest) = raw_norm.strip_prefix("hkey_local_machine\\") {
        format!("hklm\\{rest}")
    } else if raw_norm == "hkey_local_machine" {
        "hklm".to_string()
    } else if let Some(rest) = raw_norm.strip_prefix("hkey_current_user\\") {
        format!("hkcu\\{rest}")
    } else if raw_norm == "hkey_current_user" {
        "hkcu".to_string()
    } else if let Some(rest) = raw_norm.strip_prefix("hkey_classes_root\\") {
        format!("hkcr\\{rest}")
    } else if raw_norm == "hkey_classes_root" {
        "hkcr".to_string()
    } else if let Some(rest) = raw_norm.strip_prefix("hkey_users\\") {
        format!("hku\\{rest}")
    } else if raw_norm == "hkey_users" {
        "hku".to_string()
    } else if let Some(rest) = raw_norm.strip_prefix("hkey_current_config\\") {
        format!("hkcc\\{rest}")
    } else if raw_norm == "hkey_current_config" {
        "hkcc".to_string()
    } else {
        raw_norm
    };

    // Strict allowlist: MinClean may ONLY ever touch keys under HKLM\ or HKCU\
    if !norm.starts_with("hklm\\") && !norm.starts_with("hkcu\\") {
        return Err(format!(
            "Unsupported or protected Registry hive blocked by Safety Kernel: {key_path}"
        ));
    }

    // Forbidden entire branches (prefix match)
    let forbidden_prefixes = [
        "hklm\\system",
        "hklm\\sam",
        "hklm\\security",
        "hklm\\hardware",
        "hklm\\bcd",
        "hklm\\software\\classes",
        "hkcu\\software\\classes",
        "hklm\\software\\policies",
        "hkcu\\software\\policies",
        "hklm\\software\\microsoft\\windows nt",
        "hklm\\software\\microsoft\\cryptography",
        "hklm\\software\\microsoft\\windows defender",
        "hklm\\software\\microsoft\\windows\\currentversion\\run",
        "hklm\\software\\microsoft\\windows\\currentversion\\runonce",
        "hkcu\\software\\microsoft\\windows\\currentversion\\run",
        "hkcu\\software\\microsoft\\windows\\currentversion\\runonce",
        "hkcu\\software\\microsoft\\windows\\currentversion\\explorer\\shell folders",
        "hkcu\\software\\microsoft\\windows\\currentversion\\explorer\\user shell folders",
    ];
    for prefix in forbidden_prefixes {
        if norm == prefix || norm.starts_with(&format!("{prefix}\\")) {
            return Err(format!(
                "Protected Windows Registry subtree blocked by Safety Kernel: {key_path}"
            ));
        }
    }

    // Exact protected ancestor containers
    let forbidden_exact = [
        "hklm",
        "hkcu",
        "hkcr",
        "hku",
        "hklm\\software",
        "hkcu\\software",
        "hklm\\software\\wow6432node",
        "hklm\\software\\microsoft",
        "hkcu\\software\\microsoft",
        "hklm\\software\\microsoft\\windows",
        "hkcu\\software\\microsoft\\windows",
        "hklm\\software\\microsoft\\windows\\currentversion",
        "hkcu\\software\\microsoft\\windows\\currentversion",
        "hklm\\software\\microsoft\\windows\\currentversion\\uninstall",
        "hklm\\software\\wow6432node\\microsoft\\windows\\currentversion\\uninstall",
        "hkcu\\software\\microsoft\\windows\\currentversion\\uninstall",
    ];
    if forbidden_exact.contains(&norm.as_str()) {
        return Err(format!(
            "Protected root Windows Registry key blocked by Safety Kernel: {key_path}"
        ));
    }

    // Must have at least 3 path segments (e.g. HKCU\Software\AppName)
    if norm.split('\\').count() < 3 {
        return Err(format!(
            "Registry key path is too broad and unsafe to delete: {key_path}"
        ));
    }
    Ok(())
}

/// Generates a collision-proof unique backup filename (millisecond timestamp + atomic sequence).
pub fn next_backup_filename(app_tag: &str) -> String {
    let safe_tag: String = app_tag
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .take(36)
        .collect();
    let ts = Utc::now().format("%Y%m%d_%H%M%S_%3f");
    let seq = BACKUP_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("{ts}_{seq:04}_{safe_tag}.reg")
}

/// Exports a Registry key branch to `%LocalAppData%\MinClean\backups\<ts>_<seq>_<tag>.reg` using `reg.exe`.
pub fn export_registry_backup(key_path: &str, app_tag: &str) -> Result<PathBuf, String> {
    assert_safe_registry_key(key_path)?;
    let out_path = audit::backup_dir().join(next_backup_filename(app_tag));

    let mut cmd = Command::new("reg.exe");
    cmd.args(["export", key_path, &out_path.to_string_lossy(), "/y"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let status = cmd
        .status()
        .map_err(|e| format!("Failed to invoke reg.exe export: {e}"))?;

    if !status.success() || !out_path.exists() {
        return Err(format!(
            "Registry backup export failed for {key_path} — deletion aborted for safety"
        ));
    }
    Ok(out_path)
}

/// Safely exports a `.reg` backup FIRST, then removes the targeted Registry subkey.
pub fn delete_registry_key_with_backup(key_path: &str, app_tag: &str) -> Result<PathBuf, String> {
    let backup = export_registry_backup(key_path, app_tag)?;
    let mut cmd = Command::new("reg.exe");
    cmd.args(["delete", key_path, "/f"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let status = cmd.status().map_err(|e| {
        let _ = fs::remove_file(&backup);
        format!("Failed to invoke reg.exe delete: {e}")
    })?;

    if !status.success() {
        let _ = fs::remove_file(&backup);
        return Err(format!(
            "Could not delete registry key (Administrator rights may be required): {key_path}"
        ));
    }
    Ok(backup)
}

/// Safely deletes an old `.reg` backup file strictly inside `%LOCALAPPDATA%\MinClean\backups\`.
pub fn delete_reg_backup(backup_path: &str) -> Result<(), String> {
    let target = PathBuf::from(backup_path);
    if !backup_path.to_ascii_lowercase().ends_with(".reg") {
        return Err("Only .reg backup files can be deleted".to_string());
    }
    let dir = audit::backup_dir();
    let canon_dir = fs::canonicalize(&dir).unwrap_or(dir);
    let canon_target =
        fs::canonicalize(&target).map_err(|_| "Backup .reg file does not exist".to_string())?;
    if !canon_target.starts_with(&canon_dir) {
        return Err("Refusing to delete file outside MinClean backups directory".to_string());
    }
    fs::remove_file(&canon_target).map_err(|e| format!("Failed deleting backup file: {e}"))
}

pub fn list_reg_backups() -> Vec<RegBackupInfo> {
    let dir = audit::backup_dir();
    let Ok(rd) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut items: Vec<RegBackupInfo> = rd
        .flatten()
        .filter(|e| {
            e.file_name()
                .to_string_lossy()
                .to_ascii_lowercase()
                .ends_with(".reg")
        })
        .filter_map(|e| {
            let md = e.metadata().ok()?;
            let ts = md
                .modified()
                .ok()
                .and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            Some(RegBackupInfo {
                filename: e.file_name().to_string_lossy().into_owned(),
                path: e.path().to_string_lossy().into_owned(),
                size_bytes: md.len(),
                modified_ts: ts,
            })
        })
        .collect();

    items.sort_by_key(|a| Reverse(a.modified_ts));
    items
}

/// Launches Windows Registry Editor via `ShellExecuteW` (properly handles UAC prompt even when non-elevated!).
#[cfg(windows)]
pub fn open_reg_backup_for_restore(backup_path: &str) -> Result<(), String> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    if !backup_path.to_ascii_lowercase().ends_with(".reg") {
        return Err("Only .reg backup files can be restored".to_string());
    }
    if !std::path::Path::new(backup_path).exists() {
        return Err("Backup .reg file no longer exists".to_string());
    }

    let verb_w: Vec<u16> = OsStr::new("open").encode_wide().chain(Some(0)).collect();
    let file_w: Vec<u16> = OsStr::new(backup_path)
        .encode_wide()
        .chain(Some(0))
        .collect();

    let res = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb_w.as_ptr(),
            file_w.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    if (res as isize) <= 32 {
        return Err(format!(
            "Failed to open .reg backup (ShellExecuteW code {})",
            res as isize
        ));
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn open_reg_backup_for_restore(_backup_path: &str) -> Result<(), String> {
    Err("Registry restore is only supported on Windows".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safety_blocks_critical_registry_subtrees() {
        assert!(assert_safe_registry_key("HKLM\\SYSTEM\\CurrentControlSet\\Services").is_err());
        assert!(assert_safe_registry_key("HKLM\\\\SYSTEM\\\\CurrentControlSet").is_err());
        assert!(assert_safe_registry_key(
            "HKEY_LOCAL_MACHINE\\SYSTEM\\CurrentControlSet\\Services"
        )
        .is_err());
        assert!(assert_safe_registry_key("HKLM\\SAM\\Domains").is_err());
        assert!(assert_safe_registry_key("HKLM\\SECURITY\\Policy").is_err());
        assert!(assert_safe_registry_key("HKLM\\SOFTWARE\\Classes\\.exe").is_err());
        assert!(assert_safe_registry_key("HKCR\\exefile").is_err());
        assert!(assert_safe_registry_key("HKEY_CLASSES_ROOT\\.txt").is_err());
        assert!(assert_safe_registry_key(
            "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run"
        )
        .is_err());
        assert!(assert_safe_registry_key(
            "HKLM\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\RunOnce"
        )
        .is_err());
        assert!(assert_safe_registry_key(
            "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Shell Folders"
        )
        .is_err());
        assert!(delete_reg_backup("C:\\Windows\\notepad.exe").is_err());
        assert!(delete_reg_backup("C:\\Windows\\System32\\fake.reg").is_err());
        assert!(assert_safe_registry_key("HKCU\\Software").is_err());
        assert!(assert_safe_registry_key("HKCU\\Software\\AcmeCorp\\Widget").is_ok());
    }

    #[test]
    fn multiple_reg_backups_in_same_second_do_not_overwrite() {
        let f1 = next_backup_filename("MyApp");
        let f2 = next_backup_filename("MyApp");
        let f3 = next_backup_filename("MyApp");
        assert_ne!(f1, f2);
        assert_ne!(f2, f3);
        assert_ne!(f1, f3);
    }
}

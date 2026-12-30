use super::inventory::{parse_uninstall_command, InstalledAppDto};
use super::reg_backup::{assert_safe_registry_key, delete_registry_key_with_backup};
use crate::cleaner::safety::{
    assert_safe_to_delete, delete_path_safe, measure_path, CleanOutcome, DeleteMode,
};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LeftoverKind {
    Folder,
    File,
    Registry,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LeftoverConfidence {
    High,
    Medium,
    Low,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LeftoverItemDto {
    pub id: String,
    pub kind: LeftoverKind,
    pub path: String,
    pub size_bytes: u64,
    pub confidence: LeftoverConfidence,
    pub reason_vi: String,
    pub reason_en: String,
    pub default_selected: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LeftoverScanReport {
    pub app_name: String,
    pub publisher_protected: bool,
    pub items: Vec<LeftoverItemDto>,
}

const GENERIC_TOKENS: &[&str] = &[
    "app",
    "apps",
    "client",
    "server",
    "service",
    "tools",
    "tool",
    "utils",
    "utility",
    "data",
    "common",
    "shared",
    "runtime",
    "sdk",
    "driver",
    "drivers",
    "windows",
    "microsoft",
    "system",
    "program",
    "software",
    "desktop",
    "launcher",
    "updater",
    "update",
    "setup",
    "install",
    "installer",
    "temp",
    "cache",
    "logs",
    "config",
    "settings",
    "local",
    "roaming",
];

fn normalize_token(s: &str) -> String {
    let base = s.split('(').next().unwrap_or(s).trim();
    let mut words: Vec<&str> = Vec::new();
    for (idx, w) in base.split_whitespace().enumerate() {
        let is_arch_or_ver = w.eq_ignore_ascii_case("x64")
            || w.eq_ignore_ascii_case("x86")
            || w.eq_ignore_ascii_case("version");
        let is_trailing_version = idx > 0 && w.chars().next().is_some_and(|c| c.is_ascii_digit());
        if is_arch_or_ver || is_trailing_version {
            break;
        }
        words.push(w);
    }
    words.join(" ").trim().to_string()
}

fn compact_alnum(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

fn is_safe_match_token(token: &str) -> bool {
    let lower = token.trim().to_ascii_lowercase();
    lower.len() >= 4 && !GENERIC_TOKENS.contains(&lower.as_str())
}

#[cfg(windows)]
fn reg_key_exists(full_key: &str) -> bool {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ,
        KEY_WOW64_32KEY, KEY_WOW64_64KEY,
    };

    let (root, sub, sam) = if let Some(rest) = full_key.strip_prefix("HKLM\\") {
        let extra = if rest
            .to_ascii_lowercase()
            .starts_with("software\\wow6432node\\")
        {
            KEY_WOW64_32KEY
        } else {
            KEY_WOW64_64KEY
        };
        (HKEY_LOCAL_MACHINE, rest, KEY_READ | extra)
    } else if let Some(rest) = full_key.strip_prefix("HKCU\\") {
        (HKEY_CURRENT_USER, rest, KEY_READ)
    } else {
        return false;
    };

    let sub_w: Vec<u16> = std::ffi::OsStr::new(sub)
        .encode_wide()
        .chain(Some(0))
        .collect();
    let mut h: HKEY = std::ptr::null_mut();
    let rc = unsafe { RegOpenKeyExW(root, sub_w.as_ptr(), 0, sam, &mut h) };
    if rc == ERROR_SUCCESS {
        unsafe { RegCloseKey(h) };
        true
    } else {
        false
    }
}

#[cfg(not(windows))]
fn reg_key_exists(_full_key: &str) -> bool {
    false
}

/// Checks whether the application's primary installation artifacts are genuinely gone
/// (prevents flagging live apps that simply leave `InstallLocation` blank in Registry!).
fn is_app_installation_truly_gone(app: &InstalledAppDto, just_uninstalled: bool) -> bool {
    if !app.install_location.is_empty() {
        return !Path::new(&app.install_location).exists();
    }
    // `InstallLocation` is empty -> inspect executable in `UninstallString` & `DisplayIcon`!
    if !app.uninstall_string.is_empty() {
        if let Some((exe, _)) = parse_uninstall_command(&app.uninstall_string) {
            let low = exe.to_ascii_lowercase();
            let is_generic_host =
                low.contains("msiexec") || low.contains("rundll32") || low.ends_with("cmd.exe");
            if !is_generic_host {
                return !Path::new(&exe).exists();
            }
        }
    }
    if !app.display_icon_raw.is_empty() {
        let icon_path = app
            .display_icon_raw
            .trim()
            .trim_start_matches('"')
            .split(['"', ','])
            .next()
            .unwrap_or("")
            .trim();
        if !icon_path.is_empty() && Path::new(icon_path).exists() {
            return false;
        }
    }
    // Only consider an MSI/blank-InstallLocation app's Uninstall key orphaned if we actually just ran its uninstaller
    just_uninstalled
}

fn path_eq_ci(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// Returns true when the app's primary installation binaries/folders are already missing on disk
/// (candidate for Force Uninstall cleanup of an orphaned Apps & Features entry).
pub fn is_app_orphaned(app: &InstalledAppDto) -> bool {
    !app.is_store_app && is_app_installation_truly_gone(app, false)
}

/// Scans filesystem & registry for conservative, confidence-scored leftovers for `app`.
/// Protects shared vendor directories whenever another installed application shares `app.publisher`.
pub fn scan_app_leftovers(
    app: &InstalledAppDto,
    other_installed_apps: &[InstalledAppDto],
    just_uninstalled: bool,
) -> LeftoverScanReport {
    let mut items: Vec<LeftoverItemDto> = Vec::new();
    let app_token = normalize_token(&app.display_name);
    let pub_token = normalize_token(&app.publisher);

    let publisher_shared = !pub_token.is_empty()
        && other_installed_apps.iter().any(|other| {
            other.id != app.id
                && !other.publisher.is_empty()
                && other.publisher.to_lowercase() == pub_token.to_lowercase()
                || (other.id != app.id
                    && !other.publisher.is_empty()
                    && normalize_token(&other.publisher).to_lowercase() == pub_token.to_lowercase())
        });

    // 1. Residual InstallLocation (HIGH confidence ONLY if just uninstalled, else Medium review!)
    if !app.install_location.is_empty() {
        let loc = PathBuf::from(&app.install_location);
        if loc.exists() && loc.is_dir() && assert_safe_to_delete(&loc).is_ok() {
            let (_, bytes) = measure_path(&loc);
            items.push(LeftoverItemDto {
                id: format!("fs:{}", loc.display()),
                kind: LeftoverKind::Folder,
                path: loc.to_string_lossy().into_owned(),
                size_bytes: bytes,
                confidence: if just_uninstalled {
                    LeftoverConfidence::High
                } else {
                    LeftoverConfidence::Medium
                },
                reason_vi: if just_uninstalled {
                    "Thư mục cài đặt cũ còn sót lại trên đĩa".to_string()
                } else {
                    "Thư mục cài đặt hiện tại (ứng dụng có thể vẫn đang được cài)".to_string()
                },
                reason_en: if just_uninstalled {
                    "Residual installation directory still present on disk".to_string()
                } else {
                    "Current installation folder (application may still be installed)".to_string()
                },
                default_selected: just_uninstalled,
            });
        }
    }

    // 2. Orphaned Uninstall Registry Key (ONLY if installation artifacts are truly gone!)
    let install_gone = is_app_installation_truly_gone(app, just_uninstalled);
    if !app.registry_path.is_empty()
        && install_gone
        && reg_key_exists(&app.registry_path)
        && assert_safe_registry_key(&app.registry_path).is_ok()
    {
        items.push(LeftoverItemDto {
            id: format!("reg:{}", app.registry_path),
            kind: LeftoverKind::Registry,
            path: app.registry_path.clone(),
            size_bytes: 0,
            confidence: LeftoverConfidence::High,
            reason_vi: "Khóa Uninstall mồ côi (tệp ứng dụng không còn tồn tại)".to_string(),
            reason_en: "Orphaned Uninstall registry key (application files no longer exist)"
                .to_string(),
            default_selected: true,
        });
    }

    // 3. Exact AppData / LocalAppData / ProgramData folders (Vendor-Protected!)
    if is_safe_match_token(&app_token) {
        let local = std::env::var("LOCALAPPDATA").ok().map(PathBuf::from);
        let roaming = std::env::var("APPDATA").ok().map(PathBuf::from);
        let local_low = local
            .as_ref()
            .and_then(|p| p.parent())
            .map(|p| p.join("LocalLow"));
        let prog_data = std::env::var("ProgramData").ok().map(PathBuf::from);

        let search_roots: Vec<PathBuf> = [roaming, local, local_low, prog_data]
            .into_iter()
            .flatten()
            .filter(|p| p.exists())
            .collect();

        let app_lower = app_token.to_lowercase();
        let app_compact = compact_alnum(&app_lower);
        let pub_lower = pub_token.to_lowercase();
        let pub_compact = compact_alnum(&pub_lower);

        for base in &search_roots {
            if let Ok(rd) = fs::read_dir(base) {
                for e in rd.flatten() {
                    if !e.file_type().is_ok_and(|t| t.is_dir()) {
                        continue;
                    }
                    let name = e.file_name().to_string_lossy().into_owned();
                    let nl = name.to_lowercase();
                    let nc = compact_alnum(&nl);

                    // 3a. Direct exact app folder: AppData\<AppName>
                    let exact_app =
                        nl == app_lower || (app_compact.len() >= 5 && nc == app_compact);
                    if exact_app {
                        let p = e.path();
                        let p_str = p.to_string_lossy();
                        if assert_safe_to_delete(&p).is_ok()
                            && !items.iter().any(|x| path_eq_ci(&x.path, &p_str))
                        {
                            let (_, bytes) = measure_path(&p);
                            items.push(LeftoverItemDto {
                                id: format!("fs:{}", p.display()),
                                kind: LeftoverKind::Folder,
                                path: p.to_string_lossy().into_owned(),
                                size_bytes: bytes,
                                confidence: LeftoverConfidence::Medium,
                                reason_vi: "Thư mục dữ liệu / cấu hình khớp chính xác tên ứng dụng"
                                    .to_string(),
                                reason_en:
                                    "AppData/ProgramData folder matching exact application name"
                                        .to_string(),
                                default_selected: false,
                            });
                        }
                        continue;
                    }

                    // 3b. Nested vendor\app folder: AppData\<Publisher>\<AppName> (supports compact matching too!)
                    let matches_vendor = is_safe_match_token(&pub_token)
                        && (nl == pub_lower || (pub_compact.len() >= 5 && nc == pub_compact));
                    if matches_vendor {
                        if let Ok(sub_rd) = fs::read_dir(e.path()) {
                            for sub in sub_rd.flatten() {
                                if !sub.file_type().is_ok_and(|t| t.is_dir()) {
                                    continue;
                                }
                                let sn = sub.file_name().to_string_lossy().to_lowercase();
                                let snc = compact_alnum(&sn);
                                if sn == app_lower || (app_compact.len() >= 5 && snc == app_compact)
                                {
                                    let nested = sub.path();
                                    let n_str = nested.to_string_lossy();
                                    if assert_safe_to_delete(&nested).is_ok()
                                        && !items.iter().any(|x| path_eq_ci(&x.path, &n_str))
                                    {
                                        let (_, bytes) = measure_path(&nested);
                                        items.push(LeftoverItemDto {
                                            id: format!("fs:{}", nested.display()),
                                            kind: LeftoverKind::Folder,
                                            path: nested.to_string_lossy().into_owned(),
                                            size_bytes: bytes,
                                            confidence: LeftoverConfidence::High,
                                            reason_vi:
                                                "Thư mục con riêng của ứng dụng trong thư mục hãng"
                                                    .to_string(),
                                            reason_en:
                                                "App-specific subfolder inside vendor directory"
                                                    .to_string(),
                                            default_selected: just_uninstalled,
                                        });
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        // 4. Exact Registry Software keys: HKCU\Software\<Publisher>\<App> & HKCU\Software\<App>
        let mut reg_candidates: Vec<(String, LeftoverConfidence)> = Vec::new();
        if is_safe_match_token(&pub_token) {
            reg_candidates.push((
                format!("HKCU\\Software\\{pub_token}\\{app_token}"),
                LeftoverConfidence::High,
            ));
            reg_candidates.push((
                format!("HKLM\\SOFTWARE\\{pub_token}\\{app_token}"),
                LeftoverConfidence::Medium,
            ));
        }
        reg_candidates.push((
            format!("HKCU\\Software\\{app_token}"),
            LeftoverConfidence::Medium,
        ));
        if !publisher_shared
            && is_safe_match_token(&pub_token)
            && pub_token.eq_ignore_ascii_case(&app_token)
        {
            reg_candidates.push((
                format!("HKLM\\SOFTWARE\\{app_token}"),
                LeftoverConfidence::Medium,
            ));
        }

        for (rk, conf) in reg_candidates {
            if reg_key_exists(&rk)
                && assert_safe_registry_key(&rk).is_ok()
                && !items.iter().any(|x| x.path.eq_ignore_ascii_case(&rk))
            {
                items.push(LeftoverItemDto {
                    id: format!("reg:{rk}"),
                    kind: LeftoverKind::Registry,
                    path: rk,
                    size_bytes: 0,
                    confidence: conf,
                    reason_vi: "Khóa cấu hình Registry khớp chính xác tên ứng dụng".to_string(),
                    reason_en: "Application-specific Software Registry key".to_string(),
                    default_selected: just_uninstalled && conf == LeftoverConfidence::High,
                });
            }
        }
    }

    // 5. User + Public Start Menu (including app subfolder) & Desktop `.lnk` shortcuts
    if is_safe_match_token(&app_token) {
        let mut shortcut_dirs = Vec::new();
        if let Ok(roaming) = std::env::var("APPDATA") {
            shortcut_dirs.push(
                PathBuf::from(roaming)
                    .join("Microsoft")
                    .join("Windows")
                    .join("Start Menu")
                    .join("Programs"),
            );
        }
        if let Ok(pd) = std::env::var("ProgramData") {
            shortcut_dirs.push(
                PathBuf::from(pd)
                    .join("Microsoft")
                    .join("Windows")
                    .join("Start Menu")
                    .join("Programs"),
            );
        }
        if let Ok(home) = std::env::var("USERPROFILE") {
            shortcut_dirs.push(PathBuf::from(home).join("Desktop"));
        }
        if let Ok(pub_dir) = std::env::var("PUBLIC") {
            shortcut_dirs.push(PathBuf::from(pub_dir).join("Desktop"));
        }

        let app_lower = app_token.to_lowercase();
        let target_lnk = format!("{app_lower}.lnk");
        for sdir in shortcut_dirs {
            if let Ok(rd) = fs::read_dir(&sdir) {
                for e in rd.flatten() {
                    let fname = e.file_name().to_string_lossy().to_lowercase();
                    let p = e.path();
                    let p_str = p.to_string_lossy();
                    if fname == target_lnk && assert_safe_to_delete(&p).is_ok() {
                        let (_, sz) = measure_path(&p);
                        if !items.iter().any(|x| path_eq_ci(&x.path, &p_str)) {
                            items.push(LeftoverItemDto {
                                id: format!("fs:{}", p.display()),
                                kind: LeftoverKind::File,
                                path: p.to_string_lossy().into_owned(),
                                size_bytes: sz,
                                confidence: LeftoverConfidence::High,
                                reason_vi: "Lối tắt (.lnk) trên Desktop / Start Menu".to_string(),
                                reason_en: "Desktop / Start Menu shortcut (.lnk)".to_string(),
                                default_selected: just_uninstalled,
                            });
                        }
                    } else if fname == app_lower
                        && e.file_type().is_ok_and(|t| t.is_dir())
                        && assert_safe_to_delete(&p).is_ok()
                        && !items.iter().any(|x| path_eq_ci(&x.path, &p_str))
                    {
                        let (_, sz) = measure_path(&p);
                        items.push(LeftoverItemDto {
                            id: format!("fs:{}", p.display()),
                            kind: LeftoverKind::Folder,
                            path: p.to_string_lossy().into_owned(),
                            size_bytes: sz,
                            confidence: LeftoverConfidence::High,
                            reason_vi: "Thư mục lối tắt ứng dụng trong Start Menu".to_string(),
                            reason_en: "Application shortcut folder in Start Menu".to_string(),
                            default_selected: just_uninstalled,
                        });
                    }
                }
            }
        }
    }

    LeftoverScanReport {
        app_name: app.display_name.clone(),
        publisher_protected: publisher_shared,
        items,
    }
}

/// Cleans selected leftovers: filesystem entries go via Safety Kernel (Recycle Bin default),
/// Registry keys ALWAYS export a unique `.reg` backup before deletion!
pub fn clean_selected_leftovers(
    app_name: &str,
    items: &[LeftoverItemDto],
    mode: DeleteMode,
) -> (CleanOutcome, Option<String>) {
    let mut out = CleanOutcome::default();
    let mut last_backup: Option<String> = None;

    for item in items {
        match item.kind {
            LeftoverKind::File | LeftoverKind::Folder => {
                match delete_path_safe(Path::new(&item.path), mode) {
                    Ok(sub) => {
                        out.items_removed += sub.items_removed;
                        out.bytes_reclaimed += sub.bytes_reclaimed;
                        out.skipped_locked += sub.skipped_locked;
                        out.errors.extend(sub.errors);
                    }
                    Err(e) => out.errors.push(e),
                }
            }
            LeftoverKind::Registry => {
                if mode == DeleteMode::DryRun {
                    out.items_removed += 1;
                    continue;
                }
                match delete_registry_key_with_backup(&item.path, app_name) {
                    Ok(backup_path) => {
                        out.items_removed += 1;
                        last_backup = Some(backup_path.to_string_lossy().into_owned());
                    }
                    Err(e) => {
                        out.skipped_locked += 1;
                        out.errors.push(e);
                    }
                }
            }
        }
    }

    (out, last_backup)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_app() -> InstalledAppDto {
        InstalledAppDto {
            id: "1".into(),
            hive: "HKCU".into(),
            registry_path: "HKCU\\Software\\NonExistentTestKey_12345".into(),
            display_name: "Acme Reader 1.0".into(),
            publisher: "Acme Corp".into(),
            version: "1.0".into(),
            install_date: "".into(),
            install_location: "".into(),
            display_icon_raw: "".into(),
            uninstall_string: "".into(),
            quiet_uninstall_string: "".into(),
            estimated_size_bytes: 0,
            is_msi: false,
            is_store_app: false,
            package_full_name: "".into(),
            icon: None,
        }
    }

    #[test]
    fn shared_publisher_is_protected_and_root_reg_blocked() {
        assert!(assert_safe_registry_key(
            "HKLM\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall"
        )
        .is_err());
        assert!(assert_safe_registry_key("HKCU\\Software").is_err());
        assert!(assert_safe_registry_key("HKCU\\Software\\AcmeCorp\\WidgetApp").is_ok());

        let target = sample_app();
        let sibling = InstalledAppDto {
            id: "2".into(),
            display_name: "Acme Studio".into(),
            publisher: "Acme Corp".into(),
            ..target.clone()
        };

        let report = scan_app_leftovers(&target, &[target.clone(), sibling], false);
        assert!(report.publisher_protected);
    }

    #[test]
    fn empty_install_location_with_live_uninstaller_not_flagged_orphan() {
        let tmp = tempfile::tempdir().unwrap();
        let uninst = tmp.path().join("unins000.exe");
        fs::write(&uninst, b"MZ").unwrap();

        let mut app = sample_app();
        app.install_location = String::new();
        app.uninstall_string = format!("\"{}\" /S", uninst.display());

        assert!(!is_app_installation_truly_gone(&app, false));

        fs::remove_file(&uninst).unwrap();
        assert!(is_app_installation_truly_gone(&app, false));
    }

    #[test]
    fn normalize_token_preserves_numeric_leading_app_names() {
        assert_eq!(normalize_token("7-Zip 24.08 (x64)"), "7-Zip");
        assert_eq!(normalize_token("1Password 8.10.2"), "1Password");
        assert_eq!(normalize_token("3DMark 2.28"), "3DMark");
        assert_eq!(normalize_token("Acme Reader 1.0"), "Acme Reader");
    }
}

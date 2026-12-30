use super::safety::{
    clean_directory_contents_with_policy, is_entry_older_than_cutoff, measure_path,
    to_extended_path, CleanOutcome, DeleteMode, DeleteSafetyPolicy, ShallowGuardContext,
};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CleanerCategory {
    Windows,
    GpuShader,
    AppBrowser,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SafetyLevel {
    Safe,
    Caution,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanerTargetDto {
    pub id: String,
    pub category: CleanerCategory,
    pub name_vi: String,
    pub name_en: String,
    pub description_vi: String,
    pub description_en: String,
    pub safety: SafetyLevel,
    pub requires_admin: bool,
    pub access_denied: bool,
    pub is_recycle_bin: bool,
    pub paths: Vec<String>,
    pub file_count: u64,
    pub size_bytes: u64,
    pub default_selected: bool,
}

struct RuleSpec {
    id: &'static str,
    category: CleanerCategory,
    name_vi: &'static str,
    name_en: &'static str,
    desc_vi: &'static str,
    desc_en: &'static str,
    safety: SafetyLevel,
    requires_admin: bool,
    default_selected: bool,
    is_recycle_bin: bool,
    min_age_hours: Option<u64>,
    prefix_filter: Option<&'static str>,
    paths: Vec<PathBuf>,
}

fn env_path(key: &str) -> Option<PathBuf> {
    std::env::var(key)
        .ok()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
}

/// Discovers cache folders across ALL Chromium profiles (`Default`, `Profile 1`, `Profile 2`, ...).
fn collect_chromium_profile_caches(user_data_dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(rd) = fs::read_dir(user_data_dir) else {
        return out;
    };
    for entry in rd.flatten() {
        if !entry.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let lower = name.to_ascii_lowercase();
        let is_profile = lower == "default"
            || lower.starts_with("profile ")
            || lower == "guest profile"
            || lower == "system profile";
        if !is_profile {
            continue;
        }
        let p = entry.path();
        for sub in [
            p.join("Cache").join("Cache_Data"),
            p.join("Code Cache"),
            p.join("GPUCache"),
            p.join("Service Worker").join("CacheStorage"),
        ] {
            if sub.exists() {
                out.push(sub);
            }
        }
    }
    out
}

/// Discovers Firefox `cache2` folders across all local profiles.
fn collect_firefox_caches(local: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let profiles_dir = local.join("Mozilla").join("Firefox").join("Profiles");
    let Ok(rd) = fs::read_dir(profiles_dir) else {
        return out;
    };
    for entry in rd.flatten() {
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            let c2 = entry.path().join("cache2");
            if c2.exists() {
                out.push(c2);
            }
        }
    }
    out
}

#[cfg(windows)]
fn query_recycle_bin() -> (u64, u64) {
    use windows_sys::Win32::UI::Shell::{SHQueryRecycleBinW, SHQUERYRBINFO};

    let mut info: SHQUERYRBINFO = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<SHQUERYRBINFO>() as u32;
    let hr = unsafe { SHQueryRecycleBinW(std::ptr::null(), &mut info) };
    if hr == 0 {
        (info.i64NumItems.max(0) as u64, info.i64Size.max(0) as u64)
    } else {
        (0, 0)
    }
}

#[cfg(not(windows))]
fn query_recycle_bin() -> (u64, u64) {
    (0, 0)
}

#[cfg(windows)]
fn empty_recycle_bin(mode: DeleteMode) -> CleanOutcome {
    use windows_sys::Win32::UI::Shell::{
        SHEmptyRecycleBinW, SHERB_NOCONFIRMATION, SHERB_NOPROGRESSUI, SHERB_NOSOUND,
    };

    let (items, bytes) = query_recycle_bin();
    let mut out = CleanOutcome::default();
    if items == 0 && bytes == 0 {
        return out;
    }
    if mode == DeleteMode::DryRun {
        out.items_removed = items;
        out.bytes_reclaimed = bytes;
        return out;
    }
    let hr = unsafe {
        SHEmptyRecycleBinW(
            std::ptr::null_mut(),
            std::ptr::null(),
            SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND,
        )
    };
    if hr == 0 {
        out.items_removed = items;
        out.bytes_reclaimed = bytes;
    } else {
        out.skipped_locked += 1;
        out.errors
            .push(format!("Failed to empty Recycle Bin (HRESULT 0x{hr:08X})"));
    }
    out
}

#[cfg(not(windows))]
fn empty_recycle_bin(_mode: DeleteMode) -> CleanOutcome {
    CleanOutcome::default()
}

fn build_system_rules() -> Vec<RuleSpec> {
    let local = env_path("LOCALAPPDATA").unwrap_or_default();
    let roaming = env_path("APPDATA").unwrap_or_default();
    let temp = env_path("TEMP").unwrap_or_else(std::env::temp_dir);
    let program_data = env_path("ProgramData").unwrap_or_else(|| PathBuf::from("C:\\ProgramData"));
    let sys_root = env_path("SystemRoot").unwrap_or_else(|| PathBuf::from("C:\\Windows"));
    let local_low = local
        .parent()
        .map(|p| p.join("LocalLow"))
        .unwrap_or_default();

    let mut browser_paths = Vec::new();
    for ud in [
        local.join("Google").join("Chrome").join("User Data"),
        local.join("Microsoft").join("Edge").join("User Data"),
        local
            .join("BraveSoftware")
            .join("Brave-Browser")
            .join("User Data"),
        local.join("Vivaldi").join("User Data"),
    ] {
        browser_paths.extend(collect_chromium_profile_caches(&ud));
    }
    for opera_dir in [
        local
            .join("Opera Software")
            .join("Opera Stable")
            .join("Cache")
            .join("Cache_Data"),
        local
            .join("Opera Software")
            .join("Opera GX Stable")
            .join("Cache")
            .join("Cache_Data"),
    ] {
        if opera_dir.exists() {
            browser_paths.push(opera_dir);
        }
    }
    browser_paths.extend(collect_firefox_caches(&local));

    let mut rules = vec![
        // === WINDOWS SYSTEM ===
        RuleSpec {
            id: "win_user_temp",
            category: CleanerCategory::Windows,
            name_vi: "Tệp tạm người dùng (%TEMP%)",
            name_en: "User Temporary Files (%TEMP%)",
            desc_vi: "Tệp tạm cũ hơn 24 giờ do trình cài đặt & ứng dụng bỏ lại",
            desc_en: "Temporary files older than 24h left by installers and apps",
            safety: SafetyLevel::Safe,
            requires_admin: false,
            default_selected: true,
            is_recycle_bin: false,
            min_age_hours: Some(24),
            prefix_filter: None,
            paths: vec![temp],
        },
        RuleSpec {
            id: "win_sys_temp",
            category: CleanerCategory::Windows,
            name_vi: "Tệp tạm hệ thống (Windows\\Temp)",
            name_en: "Windows System Temp",
            desc_vi: "Tệp tạm hệ thống cũ hơn 24 giờ trong %SystemRoot%\\Temp",
            desc_en: "System temporary files older than 24h in %SystemRoot%\\Temp",
            safety: SafetyLevel::Safe,
            requires_admin: true,
            default_selected: true,
            is_recycle_bin: false,
            min_age_hours: Some(24),
            prefix_filter: None,
            paths: vec![sys_root.join("Temp")],
        },
        RuleSpec {
            id: "win_update_cache",
            category: CleanerCategory::Windows,
            name_vi: "Bộ đệm tải xuống Windows Update",
            name_en: "Windows Update Download Cache",
            desc_vi: "Các gói cập nhật đã tải xuống tại SoftwareDistribution\\Download",
            desc_en: "Downloaded Windows Update packages in SoftwareDistribution\\Download",
            safety: SafetyLevel::Safe,
            requires_admin: true,
            default_selected: true,
            is_recycle_bin: false,
            min_age_hours: None,
            prefix_filter: None,
            paths: vec![sys_root.join("SoftwareDistribution").join("Download")],
        },
        RuleSpec {
            id: "win_delivery_opt",
            category: CleanerCategory::Windows,
            name_vi: "Cache Delivery Optimization",
            name_en: "Delivery Optimization Cache",
            desc_vi: "Bộ đệm P2P Windows Update & Microsoft Store",
            desc_en: "Peer-to-peer Windows Update & Store delivery cache",
            safety: SafetyLevel::Safe,
            requires_admin: true,
            default_selected: true,
            is_recycle_bin: false,
            min_age_hours: None,
            prefix_filter: None,
            paths: vec![sys_root
                .join("ServiceProfiles")
                .join("NetworkService")
                .join("AppData")
                .join("Local")
                .join("Microsoft")
                .join("Windows")
                .join("DeliveryOptimization")
                .join("Cache")],
        },
        RuleSpec {
            id: "win_thumbcache",
            category: CleanerCategory::Windows,
            name_vi: "Cache Ảnh thu nhỏ Explorer",
            name_en: "Explorer Thumbnail Cache",
            desc_vi: "Các tệp thumbcache_*.db sẽ tự tạo lại sạch sẽ khi duyệt ảnh",
            desc_en: "Windows Explorer thumbcache_*.db files (rebuilt automatically)",
            safety: SafetyLevel::Safe,
            requires_admin: false,
            default_selected: true,
            is_recycle_bin: false,
            min_age_hours: None,
            prefix_filter: Some("thumbcache_"),
            paths: vec![local.join("Microsoft").join("Windows").join("Explorer")],
        },
        RuleSpec {
            id: "win_user_crash_dumps",
            category: CleanerCategory::Windows,
            name_vi: "Crash Dumps ứng dụng người dùng",
            name_en: "User Application Crash Dumps",
            desc_vi: "Bản ghi sự cố ứng dụng trong %LOCALAPPDATA%\\CrashDumps",
            desc_en: "Application crash dump files in %LOCALAPPDATA%\\CrashDumps",
            safety: SafetyLevel::Safe,
            requires_admin: false,
            default_selected: true,
            is_recycle_bin: false,
            min_age_hours: None,
            prefix_filter: None,
            paths: vec![local.join("CrashDumps")],
        },
        RuleSpec {
            id: "win_sys_crash_dumps",
            category: CleanerCategory::Windows,
            name_vi: "Minidump hệ thống & Báo cáo lỗi WER",
            name_en: "System Minidumps & Windows Error Reports",
            desc_vi: "Bản ghi BSOD & báo cáo lỗi hệ thống (Windows\\Minidump, ProgramData\\WER)",
            desc_en: "Kernel minidumps and system-wide Windows Error Reporting archives",
            safety: SafetyLevel::Safe,
            requires_admin: true,
            default_selected: true,
            is_recycle_bin: false,
            min_age_hours: None,
            prefix_filter: None,
            paths: vec![
                sys_root.join("Minidump"),
                program_data
                    .join("Microsoft")
                    .join("Windows")
                    .join("WER")
                    .join("ReportArchive"),
                program_data
                    .join("Microsoft")
                    .join("Windows")
                    .join("WER")
                    .join("ReportQueue"),
            ],
        },
        RuleSpec {
            id: "win_recycle_bin",
            category: CleanerCategory::Windows,
            name_vi: "Thùng rác Windows (Recycle Bin)",
            name_en: "Windows Recycle Bin",
            desc_vi: "Dọn sạch toàn bộ tệp đang nằm trong Thùng rác trên các phân vùng (không thể hoàn tác)",
            desc_en: "Permanently empty all items currently in Windows Recycle Bin across drives",
            safety: SafetyLevel::Caution,
            requires_admin: false,
            default_selected: false,
            is_recycle_bin: true,
            min_age_hours: None,
            prefix_filter: None,
            paths: Vec::new(),
        },
        // === GPU SHADER CACHES ===
        RuleSpec {
            id: "gpu_directx_vulkan",
            category: CleanerCategory::GpuShader,
            name_vi: "DirectX & Vulkan Shader Cache",
            name_en: "DirectX & Vulkan Shader Cache",
            desc_vi: "D3DSCache, DirectX Shader Cache & Vulkan Pipeline Cache dùng chung",
            desc_en: "Shared Windows D3DSCache, DirectX Shader Cache & Vulkan Cache",
            safety: SafetyLevel::Safe,
            requires_admin: false,
            default_selected: true,
            is_recycle_bin: false,
            min_age_hours: None,
            prefix_filter: None,
            paths: vec![
                local.join("D3DSCache"),
                local.join("Microsoft").join("DirectX Shader Cache"),
                local.join("VulkanCache"),
            ],
        },
        RuleSpec {
            id: "gpu_nvidia",
            category: CleanerCategory::GpuShader,
            name_vi: "NVIDIA Shader Cache (DXCache / GLCache)",
            name_en: "NVIDIA Shader Cache (DXCache / GLCache)",
            desc_vi: "Shader biên dịch sẵn của driver NVIDIA (tự tạo lại khi chạy game)",
            desc_en: "NVIDIA driver compiled shaders across DXCache, GLCache & PerDriverVersion",
            safety: SafetyLevel::Safe,
            requires_admin: false,
            default_selected: true,
            is_recycle_bin: false,
            min_age_hours: None,
            prefix_filter: None,
            paths: vec![
                local.join("NVIDIA").join("DXCache"),
                local.join("NVIDIA").join("GLCache"),
                local_low
                    .join("NVIDIA")
                    .join("PerDriverVersion")
                    .join("DXCache"),
                local.join("NVIDIA Corporation").join("NV_Cache"),
            ],
        },
        RuleSpec {
            id: "gpu_amd",
            category: CleanerCategory::GpuShader,
            name_vi: "AMD Radeon Shader Cache",
            name_en: "AMD Radeon Shader Cache",
            desc_vi: "Bộ đệm DXCache, DxcCache & VkCache của GPU AMD",
            desc_en: "AMD Adrenalin DXCache, DxcCache & VkCache shader caches",
            safety: SafetyLevel::Safe,
            requires_admin: false,
            default_selected: true,
            is_recycle_bin: false,
            min_age_hours: None,
            prefix_filter: None,
            paths: vec![
                local.join("AMD").join("DXCache"),
                local.join("AMD").join("DxcCache"),
                local.join("AMD").join("VkCache"),
            ],
        },
        RuleSpec {
            id: "gpu_intel",
            category: CleanerCategory::GpuShader,
            name_vi: "Intel Arc / iGPU Shader Cache",
            name_en: "Intel Arc / iGPU Shader Cache",
            desc_vi: "Bộ đệm ShaderCache của card đồ họa Intel",
            desc_en: "Intel graphics compiled ShaderCache directories",
            safety: SafetyLevel::Safe,
            requires_admin: false,
            default_selected: true,
            is_recycle_bin: false,
            min_age_hours: None,
            prefix_filter: None,
            paths: vec![
                local.join("Intel").join("ShaderCache"),
                local_low.join("Intel").join("ShaderCache"),
            ],
        },
        // === BROWSERS & DEV APPS (ONLY CACHE, NEVER COOKIES/LOGINS) ===
        RuleSpec {
            id: "app_browsers_cache",
            category: CleanerCategory::AppBrowser,
            name_vi: "Cache Trình duyệt (Tất cả Profile Chrome / Edge / Brave / Firefox)",
            name_en: "Browser Caches (All Profiles: Chrome / Edge / Brave / Firefox / Opera)",
            desc_vi: "Quét mọi Profile — chỉ dọn Cache_Data, Code Cache, GPUCache & cache2, giữ nguyên Cookies & mật khẩu",
            desc_en: "Scans all profiles — cleans Cache_Data, Code Cache, GPUCache & cache2 only; preserves Cookies & logins",
            safety: SafetyLevel::Safe,
            requires_admin: false,
            default_selected: false,
            is_recycle_bin: false,
            min_age_hours: None,
            prefix_filter: None,
            paths: browser_paths,
        },
        RuleSpec {
            id: "app_dev_electron_cache",
            category: CleanerCategory::AppBrowser,
            name_vi: "Cache Ứng dụng Dev & Chat (VS Code / Cursor / Discord / Slack / Spotify)",
            name_en: "Dev & Chat App Caches (VS Code / Cursor / Discord / Slack / Spotify)",
            desc_vi: "Dọn bộ đệm GPUCache, Cache, Code Cache & CachedData mà không ảnh hưởng cấu hình hay extension",
            desc_en: "Clears Electron GPUCache, Cache, Code Cache & CachedData without touching settings or extensions",
            safety: SafetyLevel::Safe,
            requires_admin: false,
            default_selected: false,
            is_recycle_bin: false,
            min_age_hours: None,
            prefix_filter: None,
            paths: vec![
                roaming.join("Code").join("Cache").join("Cache_Data"),
                roaming.join("Code").join("CachedData"),
                roaming.join("Code").join("Code Cache"),
                roaming.join("Code").join("GPUCache"),
                roaming.join("Cursor").join("Cache").join("Cache_Data"),
                roaming.join("Cursor").join("CachedData"),
                roaming.join("Cursor").join("Code Cache"),
                roaming.join("Cursor").join("GPUCache"),
                roaming.join("discord").join("Cache").join("Cache_Data"),
                roaming.join("discord").join("Code Cache"),
                roaming.join("discord").join("GPUCache"),
                roaming.join("Slack").join("Cache").join("Cache_Data"),
                roaming.join("Slack").join("Code Cache"),
                roaming.join("Slack").join("GPUCache"),
                roaming.join("Postman").join("Cache").join("Cache_Data"),
                roaming.join("Postman").join("Code Cache"),
                local.join("Spotify").join("Storage"),
            ],
        },
    ];

    for rule in &mut rules {
        if !rule.is_recycle_bin {
            rule.paths.retain(|p| {
                !p.as_os_str().is_empty() && fs::symlink_metadata(to_extended_path(p)).is_ok()
            });
        }
    }
    rules
}

fn measure_filtered_dir(
    dir: &Path,
    min_age_hours: Option<u64>,
    prefix: Option<&str>,
    guard: &ShallowGuardContext,
) -> (u64, u64, bool) {
    let cutoff = min_age_hours.map(|h| {
        SystemTime::now()
            .checked_sub(Duration::from_secs(h * 3600))
            .unwrap_or(SystemTime::UNIX_EPOCH)
    });
    let pref_lower = prefix.map(|s| s.to_lowercase());
    let ext = to_extended_path(dir);
    let Ok(meta) = fs::symlink_metadata(&ext) else {
        return (0, 0, false);
    };
    if meta.file_type().is_symlink() {
        return (0, 0, false);
    }
    let dir_norm = guard.canonicalize_dir_norm(dir);
    let rd = match fs::read_dir(&ext) {
        Ok(r) => r,
        Err(e) => {
            let denied = e.kind() == std::io::ErrorKind::PermissionDenied;
            return (0, 0, denied);
        }
    };
    let mut files = 0u64;
    let mut bytes = 0u64;
    for entry in rd.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if let Some(ref pref) = pref_lower {
            if !name.to_lowercase().starts_with(pref.as_str()) {
                continue;
            }
        }
        let is_dir = entry.file_type().is_ok_and(|ft| ft.is_dir());
        if guard.is_child_protected(&dir_norm, &name, is_dir, false) {
            continue;
        }
        let p = entry.path();
        if let Some(cut) = cutoff {
            if !is_entry_older_than_cutoff(&p, cut) {
                continue;
            }
        }
        let (f, b) = measure_path(&p);
        files += f;
        bytes += b;
    }
    (files, bytes, false)
}

pub fn scan_system_cleaner_targets() -> Vec<CleanerTargetDto> {
    let rules = build_system_rules();
    let elevated = crate::platform::is_elevated();
    let guard = ShallowGuardContext::new();

    rules
        .into_par_iter()
        .map(|rule| {
            let (total_files, total_bytes, access_denied) = if rule.is_recycle_bin {
                let (f, b) = query_recycle_bin();
                (f, b, false)
            } else {
                let mut tf = 0u64;
                let mut tb = 0u64;
                let mut denied = false;
                for p in &rule.paths {
                    let (f, b, d) =
                        measure_filtered_dir(p, rule.min_age_hours, rule.prefix_filter, &guard);
                    tf += f;
                    tb += b;
                    denied |= d;
                }
                // Always lock admin-required targets for Standard User while still showing measured size!
                if rule.requires_admin && !elevated {
                    denied = true;
                }
                (tf, tb, denied)
            };

            CleanerTargetDto {
                id: rule.id.to_string(),
                category: rule.category,
                name_vi: rule.name_vi.to_string(),
                name_en: rule.name_en.to_string(),
                description_vi: rule.desc_vi.to_string(),
                description_en: rule.desc_en.to_string(),
                safety: rule.safety,
                requires_admin: rule.requires_admin,
                access_denied,
                is_recycle_bin: rule.is_recycle_bin,
                paths: rule
                    .paths
                    .iter()
                    .map(|p| p.to_string_lossy().into_owned())
                    .collect(),
                file_count: total_files,
                size_bytes: total_bytes,
                default_selected: rule.default_selected && total_bytes > 0 && !access_denied,
            }
        })
        .collect()
}

pub fn clean_system_targets(target_ids: &[String], mode: DeleteMode) -> CleanOutcome {
    let mut rules: Vec<RuleSpec> = build_system_rules()
        .into_iter()
        .filter(|rule| target_ids.iter().any(|id| id == rule.id))
        .collect();
    // Always empty existing Recycle Bin FIRST so items moved to Recycle Bin by other rules
    // during this same cleanup run remain recoverable and are never double-counted!
    rules.sort_by_key(|r| !r.is_recycle_bin);

    let mut total = CleanOutcome::default();

    for rule in rules {
        if rule.is_recycle_bin {
            let sub = empty_recycle_bin(mode);
            total.items_removed += sub.items_removed;
            total.bytes_reclaimed += sub.bytes_reclaimed;
            total.skipped_locked += sub.skipped_locked;
            total.errors.extend(sub.errors);
            continue;
        }
        for p in &rule.paths {
            match clean_directory_contents_with_policy(
                p,
                mode,
                rule.min_age_hours,
                rule.prefix_filter,
                DeleteSafetyPolicy::VerifiedCacheOrArtifact,
            ) {
                Ok(sub) => {
                    total.items_removed += sub.items_removed;
                    total.bytes_reclaimed += sub.bytes_reclaimed;
                    total.skipped_locked += sub.skipped_locked;
                    total.errors.extend(sub.errors);
                }
                Err(e) => total.errors.push(e),
            }
        }
    }
    total
}

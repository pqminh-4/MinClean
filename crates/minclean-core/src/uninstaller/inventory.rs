use crate::scanner::arena::FileArena;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::Path;
use std::process::Command;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Native raw RGBA bitmap icon (eliminates PNG + Base64 double encode/decode round-trip!).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppIconRgba {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledAppDto {
    pub id: String,
    pub hive: String, // "HKLM64" | "HKLM32" | "HKCU" | "STORE"
    pub registry_path: String,
    pub display_name: String,
    pub publisher: String,
    pub version: String,
    pub install_date: String,
    pub install_location: String,
    pub display_icon_raw: String,
    pub uninstall_string: String,
    pub quiet_uninstall_string: String,
    pub estimated_size_bytes: u64,
    pub is_msi: bool,
    pub is_store_app: bool,
    pub package_full_name: String,
    pub icon: Option<AppIconRgba>,
}

/// Checks whether a native uninstaller exit code represents user cancellation
/// (MSI `1602 = ERROR_INSTALL_USEREXIT`, Win32 `1223 = ERROR_CANCELLED`).
pub fn is_uninstall_cancelled_code(code: i32) -> bool {
    code == 1602 || code == 1223
}

/// Checks whether a native uninstaller exit code indicates success
/// (`0 = ERROR_SUCCESS`, `3010 = ERROR_SUCCESS_REBOOT_REQUIRED`, `1641 = ERROR_SUCCESS_REBOOT_INITIATED`).
pub fn is_uninstall_success_code(code: i32) -> bool {
    matches!(code, 0 | 3010 | 1641)
}

/// Splits a raw Windows UninstallString into `(executable, arguments)` cleanly,
/// handling both quoted paths and unquoted paths containing spaces (e.g. `C:\Program Files\...\unins000.exe /S`).
pub fn parse_uninstall_command(raw_cmd: &str) -> Option<(String, String)> {
    let trimmed = raw_cmd.trim();
    if trimmed.is_empty() {
        return None;
    }

    if let Some(rest) = trimmed.strip_prefix('"') {
        let end_q = rest.find('"')?;
        let exe = rest[..end_q].trim().to_string();
        let args = rest[end_q + 1..].trim().to_string();
        return if exe.is_empty() {
            None
        } else {
            Some((exe, args))
        };
    }

    // Unquoted command: scan for known executable boundaries first (handles `C:\Program Files\App\uninst.exe /S`)
    let lower = trimmed.to_ascii_lowercase();
    for ext in [".exe", ".msi", ".bat", ".cmd", ".com"] {
        let mut search_from = 0usize;
        while let Some(rel) = lower[search_from..].find(ext) {
            let end_idx = search_from + rel + ext.len();
            let boundary_ok =
                end_idx == trimmed.len() || trimmed.as_bytes()[end_idx].is_ascii_whitespace();
            if boundary_ok {
                let candidate = trimmed[..end_idx].trim();
                let args = trimmed[end_idx..].trim().to_string();
                if Path::new(candidate).exists()
                    || candidate.eq_ignore_ascii_case("msiexec.exe")
                    || candidate.eq_ignore_ascii_case("rundll32.exe")
                {
                    return Some((candidate.to_string(), args));
                }
            }
            search_from = end_idx;
        }
    }

    // Fallback: split at first whitespace
    if let Some(sp) = trimmed.find(char::is_whitespace) {
        Some((
            trimmed[..sp].trim().to_string(),
            trimmed[sp + 1..].trim().to_string(),
        ))
    } else {
        Some((trimmed.to_string(), String::new()))
    }
}

/// Safely converts `MsiExec` `/I{GUID}` or `/I {GUID}` (modify) switches to `/X` (uninstall)
/// without corrupting arbitrary flags like `/InstallDir=...`.
pub fn normalize_msi_uninstall_args(args: &str) -> String {
    let mut out = String::with_capacity(args.len());
    let chars: Vec<char> = args.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let at_token_start = i == 0 || chars[i - 1].is_whitespace();
        if at_token_start && (chars[i] == '/' || chars[i] == '-') && i + 1 < chars.len() {
            let flag = chars[i + 1];
            let next_ok = i + 2 == chars.len()
                || chars[i + 2].is_whitespace()
                || chars[i + 2] == '{'
                || chars[i + 2] == '"';
            if (flag == 'I' || flag == 'i') && next_ok {
                out.push('/');
                out.push('X');
                i += 2;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

#[cfg(windows)]
fn read_reg_string(hkey: windows_sys::Win32::System::Registry::HKEY, name: &str) -> Option<String> {
    use std::ffi::OsString;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{RegQueryValueExW, REG_EXPAND_SZ, REG_SZ};

    let name_w: Vec<u16> = std::ffi::OsStr::new(name)
        .encode_wide()
        .chain(Some(0))
        .collect();
    let mut val_type: u32 = 0;
    let mut byte_len: u32 = 0;

    let rc = unsafe {
        RegQueryValueExW(
            hkey,
            name_w.as_ptr(),
            std::ptr::null(),
            &mut val_type,
            std::ptr::null_mut(),
            &mut byte_len,
        )
    };
    if rc != ERROR_SUCCESS || byte_len == 0 || (val_type != REG_SZ && val_type != REG_EXPAND_SZ) {
        return None;
    }

    let mut buf = vec![0u16; (byte_len as usize).div_ceil(2)];
    let rc2 = unsafe {
        RegQueryValueExW(
            hkey,
            name_w.as_ptr(),
            std::ptr::null(),
            &mut val_type,
            buf.as_mut_ptr() as *mut u8,
            &mut byte_len,
        )
    };
    if rc2 != ERROR_SUCCESS {
        return None;
    }

    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let raw_str = OsString::from_wide(&buf[..len])
        .to_string_lossy()
        .trim()
        .to_string();
    let s = if val_type == REG_EXPAND_SZ {
        crate::platform::expand_env_strings(&raw_str)
            .trim()
            .to_string()
    } else {
        raw_str
    };
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

#[cfg(windows)]
fn read_reg_dword(hkey: windows_sys::Win32::System::Registry::HKEY, name: &str) -> Option<u32> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{RegQueryValueExW, REG_DWORD};

    let name_w: Vec<u16> = std::ffi::OsStr::new(name)
        .encode_wide()
        .chain(Some(0))
        .collect();
    let mut val_type: u32 = 0;
    let mut val: u32 = 0;
    let mut byte_len: u32 = 4;

    let rc = unsafe {
        RegQueryValueExW(
            hkey,
            name_w.as_ptr(),
            std::ptr::null(),
            &mut val_type,
            &mut val as *mut u32 as *mut u8,
            &mut byte_len,
        )
    };
    if rc == ERROR_SUCCESS && val_type == REG_DWORD {
        Some(val)
    } else {
        None
    }
}

/// Extracts native RGBA pixels directly from a Windows `DisplayIcon` or `.exe` path,
/// reading real bitmap dimensions via `GetObjectW` and respecting `hbmMask` transparency!
#[cfg(windows)]
fn extract_icon_rgba(raw_icon: &str) -> Option<AppIconRgba> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Graphics::Gdi::{
        CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, GetObjectW, BITMAP, BITMAPINFO,
        BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
    };
    use windows_sys::Win32::UI::Shell::ExtractIconExW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, HICON, ICONINFO};

    let cleaned = raw_icon.trim();
    if cleaned.is_empty() {
        return None;
    }

    let (file_part, icon_idx) = if let Some(rest) = cleaned.strip_prefix('"') {
        let end_q = rest.find('"')?;
        let path = &rest[..end_q];
        let after = rest[end_q + 1..].trim();
        let idx = after
            .strip_prefix(',')
            .and_then(|s| s.trim().parse::<i32>().ok())
            .unwrap_or(0);
        (path.to_string(), idx)
    } else if let Some(comma) = cleaned.rfind(',') {
        if let Ok(idx) = cleaned[comma + 1..].trim().parse::<i32>() {
            (cleaned[..comma].trim().to_string(), idx)
        } else {
            (cleaned.to_string(), 0)
        }
    } else {
        (cleaned.to_string(), 0)
    };

    if file_part.is_empty() || !Path::new(&file_part).exists() {
        return None;
    }

    let path_w: Vec<u16> = std::ffi::OsStr::new(&file_part)
        .encode_wide()
        .chain(Some(0))
        .collect();

    let mut large_icon: HICON = std::ptr::null_mut();
    let count = unsafe {
        ExtractIconExW(
            path_w.as_ptr(),
            icon_idx,
            &mut large_icon,
            std::ptr::null_mut(),
            1,
        )
    };
    if count == 0 || large_icon.is_null() {
        return None;
    }

    let mut icon_info: ICONINFO = unsafe { std::mem::zeroed() };
    let ok_info = unsafe { GetIconInfo(large_icon, &mut icon_info) };
    unsafe { DestroyIcon(large_icon) };
    if ok_info == 0 {
        return None;
    }

    let hbm_color = icon_info.hbmColor;
    let hbm_mask = icon_info.hbmMask;
    if hbm_color.is_null() {
        if !hbm_mask.is_null() {
            unsafe { DeleteObject(hbm_mask) };
        }
        return None;
    }

    // Query real bitmap dimensions via GetObjectW instead of hardcoding 32x32!
    let mut bm: BITMAP = unsafe { std::mem::zeroed() };
    let got_bm = unsafe {
        GetObjectW(
            hbm_color,
            std::mem::size_of::<BITMAP>() as i32,
            &mut bm as *mut _ as *mut _,
        )
    };
    let w = if got_bm > 0 && bm.bmWidth > 0 && bm.bmWidth <= 256 {
        bm.bmWidth as usize
    } else {
        32
    };
    let h = if got_bm > 0 && bm.bmHeight > 0 && bm.bmHeight <= 256 {
        bm.bmHeight as usize
    } else {
        32
    };

    let mut bmi: BITMAPINFO = unsafe { std::mem::zeroed() };
    bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    bmi.bmiHeader.biWidth = w as i32;
    bmi.bmiHeader.biHeight = -(h as i32); // top-down DIB
    bmi.bmiHeader.biPlanes = 1;
    bmi.bmiHeader.biBitCount = 32;
    bmi.bmiHeader.biCompression = BI_RGB;

    let mut pixels = vec![0u8; w * h * 4];
    let mut mask_pixels = vec![0u8; w * h * 4];
    let hdc = unsafe { CreateCompatibleDC(std::ptr::null_mut()) };
    let (rows, mask_rows) = if !hdc.is_null() {
        let r = unsafe {
            GetDIBits(
                hdc,
                hbm_color,
                0,
                h as u32,
                pixels.as_mut_ptr() as *mut _,
                &mut bmi,
                DIB_RGB_COLORS,
            )
        };
        let mr = if !hbm_mask.is_null() {
            let mut mbmi = bmi;
            unsafe {
                GetDIBits(
                    hdc,
                    hbm_mask,
                    0,
                    h as u32,
                    mask_pixels.as_mut_ptr() as *mut _,
                    &mut mbmi,
                    DIB_RGB_COLORS,
                )
            }
        } else {
            0
        };
        unsafe { DeleteDC(hdc) };
        (r, mr)
    } else {
        (0, 0)
    };

    unsafe {
        DeleteObject(hbm_color);
        if !hbm_mask.is_null() {
            DeleteObject(hbm_mask);
        }
    }

    if rows == 0 {
        return None;
    }

    let has_alpha = pixels.as_chunks::<4>().0.iter().any(|px| px[3] != 0);
    for (idx, px) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        // BGRA -> RGBA
        px.swap(0, 2);
        if !has_alpha {
            if mask_rows > 0 {
                // In Windows AND-mask DIB: 0 (black) = opaque pixel, 255 (white) = transparent!
                let mask_val = mask_pixels[idx * 4];
                px[3] = if mask_val == 0 { 255 } else { 0 };
            } else if px[0] != 0 || px[1] != 0 || px[2] != 0 {
                px[3] = 255;
            }
        }
    }

    Some(AppIconRgba {
        width: w as u32,
        height: h as u32,
        rgba: pixels,
    })
}

#[cfg(not(windows))]
fn extract_icon_rgba(_raw_icon: &str) -> Option<AppIconRgba> {
    None
}

#[cfg(windows)]
fn enumerate_uninstall_hive(
    root: windows_sys::Win32::System::Registry::HKEY,
    subpath: &str,
    canonical_reg_subpath: &str,
    hive_label: &str,
    reg_prefix: &str,
    extra_sam: u32,
    out: &mut Vec<InstalledAppDto>,
) {
    use std::ffi::OsString;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, HKEY, KEY_ENUMERATE_SUB_KEYS, KEY_READ,
    };

    let sub_w: Vec<u16> = std::ffi::OsStr::new(subpath)
        .encode_wide()
        .chain(Some(0))
        .collect();
    let mut h_parent: HKEY = std::ptr::null_mut();
    let rc = unsafe {
        RegOpenKeyExW(
            root,
            sub_w.as_ptr(),
            0,
            KEY_READ | KEY_ENUMERATE_SUB_KEYS | extra_sam,
            &mut h_parent,
        )
    };
    if rc != ERROR_SUCCESS {
        return;
    }

    let mut idx = 0u32;
    let mut name_buf = [0u16; 256];
    loop {
        let mut name_len = name_buf.len() as u32;
        let er = unsafe {
            RegEnumKeyExW(
                h_parent,
                idx,
                name_buf.as_mut_ptr(),
                &mut name_len,
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        if er != ERROR_SUCCESS {
            break;
        }
        idx += 1;

        let key_name = OsString::from_wide(&name_buf[..name_len as usize])
            .to_string_lossy()
            .into_owned();
        let key_w: Vec<u16> = name_buf[..name_len as usize]
            .iter()
            .copied()
            .chain(Some(0))
            .collect();

        let mut h_item: HKEY = std::ptr::null_mut();
        if unsafe {
            RegOpenKeyExW(
                h_parent,
                key_w.as_ptr(),
                0,
                KEY_READ | extra_sam,
                &mut h_item,
            )
        } != ERROR_SUCCESS
        {
            continue;
        }

        let sys_comp = read_reg_dword(h_item, "SystemComponent").unwrap_or(0);
        let has_parent = read_reg_string(h_item, "ParentKeyName").is_some();
        let display_name = read_reg_string(h_item, "DisplayName");
        let uninstall_string = read_reg_string(h_item, "UninstallString").unwrap_or_default();
        let quiet_uninstall_string =
            read_reg_string(h_item, "QuietUninstallString").unwrap_or_default();

        if sys_comp != 1
            && !has_parent
            && (!uninstall_string.is_empty() || !quiet_uninstall_string.is_empty())
        {
            if let Some(dname) = display_name {
                let publisher = read_reg_string(h_item, "Publisher").unwrap_or_default();
                let version = read_reg_string(h_item, "DisplayVersion").unwrap_or_default();
                let install_date = read_reg_string(h_item, "InstallDate").unwrap_or_default();
                let install_location = read_reg_string(h_item, "InstallLocation")
                    .map(|s| s.trim_matches('"').trim_end_matches('\\').to_string())
                    .unwrap_or_default();
                let est_kb = read_reg_dword(h_item, "EstimatedSize").unwrap_or(0) as u64;
                let display_icon_raw = read_reg_string(h_item, "DisplayIcon").unwrap_or_default();
                let is_msi = read_reg_dword(h_item, "WindowsInstaller").unwrap_or(0) == 1
                    || uninstall_string.to_ascii_lowercase().contains("msiexec");

                let registry_path = format!("{reg_prefix}\\{canonical_reg_subpath}\\{key_name}");
                out.push(InstalledAppDto {
                    id: format!("{hive_label}:{key_name}"),
                    hive: hive_label.to_string(),
                    registry_path,
                    display_name: dname,
                    publisher,
                    version,
                    install_date,
                    install_location,
                    display_icon_raw,
                    uninstall_string,
                    quiet_uninstall_string,
                    estimated_size_bytes: est_kb * 1024,
                    is_msi,
                    is_store_app: false,
                    package_full_name: String::new(),
                    icon: None,
                });
            }
        }

        unsafe { RegCloseKey(h_item) };
    }

    unsafe { RegCloseKey(h_parent) };
}

/// Extracts friendly display name from an AppX/MSIX `AppxManifest.xml` when available,
/// ignoring unresolved `ms-resource:` tokens.
fn read_appx_manifest_label(install_loc: &str, fallback_name: &str) -> (String, String) {
    let manifest_path = Path::new(install_loc).join("AppxManifest.xml");
    if let Ok(xml) = std::fs::read_to_string(manifest_path) {
        let extract_tag = |tag: &str| -> Option<String> {
            let open = format!("<{tag}>");
            let close = format!("</{tag}>");
            let start = xml.find(&open)? + open.len();
            let end = xml[start..].find(&close)? + start;
            let val = xml[start..end].trim();
            if val.is_empty() || val.to_ascii_lowercase().starts_with("ms-resource:") {
                None
            } else {
                Some(val.to_string())
            }
        };
        let dname = extract_tag("DisplayName").unwrap_or_else(|| humanize_appx_name(fallback_name));
        let pub_name = extract_tag("PublisherDisplayName").unwrap_or_default();
        return (dname, pub_name);
    }
    (humanize_appx_name(fallback_name), String::new())
}

fn humanize_appx_name(raw: &str) -> String {
    let short = raw.rsplit('.').next().unwrap_or(raw);
    if short.len() >= 3 {
        short.to_string()
    } else {
        raw.to_string()
    }
}

/// Enumerates removable Microsoft Store / MSIX / UWP applications for the current user.
#[cfg(windows)]
fn enumerate_store_apps() -> Vec<InstalledAppDto> {
    use std::io::Read;
    use std::os::windows::process::CommandExt;
    use std::process::Stdio;
    use std::time::{Duration, Instant};

    let script = "[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; Get-AppxPackage | Where-Object { -not $_.IsFramework -and -not $_.NonRemovable -and $_.SignatureKind -ne 'System' } | Select-Object Name, PackageFullName, Publisher, Version, InstallLocation | ConvertTo-Json -Compress";
    let Ok(mut child) = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
    else {
        return Vec::new();
    };

    // Drain stdout on a short-lived reader thread while enforcing a 12s deadline so a hung
    // PowerShell / Appx service never blocks the Uninstaller tab forever.
    let stdout_pipe = child.stdout.take();
    let reader_handle = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut pipe) = stdout_pipe {
            let _ = pipe.read_to_end(&mut buf);
        }
        buf
    });

    let deadline = Instant::now() + Duration::from_secs(12);
    let exited_ok = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.success(),
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Vec::new();
                }
                std::thread::sleep(Duration::from_millis(40));
            }
            Err(_) => return Vec::new(),
        }
    };

    if !exited_ok {
        return Vec::new();
    }
    let stdout_bytes = reader_handle.join().unwrap_or_default();
    let stdout = String::from_utf8_lossy(&stdout_bytes);
    let trimmed = stdout.trim().trim_start_matches('\u{feff}');
    if trimmed.is_empty() {
        return Vec::new();
    }

    let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) else {
        return Vec::new();
    };
    let entries: Vec<&serde_json::Value> = match &val {
        serde_json::Value::Array(arr) => arr.iter().collect(),
        serde_json::Value::Object(_) => vec![&val],
        _ => return Vec::new(),
    };

    let mut apps = Vec::with_capacity(entries.len());
    for obj in entries {
        let pkg_full = obj
            .get("PackageFullName")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let pkg_name = obj
            .get("Name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if pkg_full.is_empty() || pkg_name.is_empty() {
            continue;
        }
        let version = obj
            .get("Version")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let install_location = obj
            .get("InstallLocation")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .trim_end_matches('\\')
            .to_string();
        let raw_pub = obj
            .get("Publisher")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();

        let (display_name, manifest_pub) = read_appx_manifest_label(&install_location, &pkg_name);
        let publisher = if !manifest_pub.is_empty() {
            manifest_pub
        } else {
            raw_pub
                .split(',')
                .find_map(|part| part.trim().strip_prefix("CN="))
                .unwrap_or(&raw_pub)
                .to_string()
        };

        // Find first .exe in InstallLocation as icon fallback for Store apps
        let mut display_icon_raw = String::new();
        if !install_location.is_empty() {
            if let Ok(rd) = std::fs::read_dir(&install_location) {
                for e in rd.flatten() {
                    let p = e.path();
                    if p.extension()
                        .and_then(|s| s.to_str())
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
                    {
                        display_icon_raw = p.to_string_lossy().into_owned();
                        break;
                    }
                }
            }
        }

        apps.push(InstalledAppDto {
            id: format!("STORE:{pkg_full}"),
            hive: "STORE".to_string(),
            registry_path: String::new(),
            display_name,
            publisher,
            version,
            install_date: String::new(),
            install_location,
            display_icon_raw,
            uninstall_string: format!("Remove-AppxPackage -Package '{pkg_full}'"),
            quiet_uninstall_string: String::new(),
            estimated_size_bytes: 0,
            is_msi: false,
            is_store_app: true,
            package_full_name: pkg_full,
            icon: None,
        });
    }
    apps
}

#[cfg(not(windows))]
fn enumerate_store_apps() -> Vec<InstalledAppDto> {
    Vec::new()
}

/// Enumerates installed Win32 desktop apps (HKLM64, HKLM32, HKCU) + removable Microsoft Store/MSIX apps in parallel!
/// Enriches sizes in O(depth) when an active `FileArena` exists and extracts native RGBA icons in parallel via Rayon.
#[cfg(windows)]
pub fn list_installed_apps(arena: Option<&FileArena>) -> Vec<InstalledAppDto> {
    use windows_sys::Win32::System::Registry::{
        HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_WOW64_32KEY, KEY_WOW64_64KEY,
    };

    let (mut win32_apps, store_apps) = rayon::join(
        || {
            let mut apps = Vec::with_capacity(128);
            enumerate_uninstall_hive(
                HKEY_LOCAL_MACHINE,
                "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
                "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
                "HKLM64",
                "HKLM",
                KEY_WOW64_64KEY,
                &mut apps,
            );
            // Proper Win32 WOW6432 access: open `SOFTWARE\...\Uninstall` with `KEY_WOW64_32KEY`
            enumerate_uninstall_hive(
                HKEY_LOCAL_MACHINE,
                "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
                "SOFTWARE\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
                "HKLM32",
                "HKLM",
                KEY_WOW64_32KEY,
                &mut apps,
            );
            enumerate_uninstall_hive(
                HKEY_CURRENT_USER,
                "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
                "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
                "HKCU",
                "HKCU",
                0,
                &mut apps,
            );
            apps
        },
        enumerate_store_apps,
    );

    win32_apps.extend(store_apps);

    // Deduplicate identical (hive_group, display_name, version, install_location) entries
    let mut seen = HashSet::new();
    win32_apps.retain(|a| {
        let key = format!(
            "{}::{}::{}::{}",
            a.is_store_app,
            a.display_name.to_ascii_lowercase(),
            a.version.to_ascii_lowercase(),
            a.install_location.to_ascii_lowercase()
        );
        seen.insert(key)
    });

    // O(depth) real folder size lookup on active FileArena (replacing the old O(Apps * ArenaNodes) loop!)
    if let Some(ar) = arena {
        for app in &mut win32_apps {
            if !app.install_location.is_empty() {
                if let Some(nid) = ar.find_node_by_path(&app.install_location) {
                    let sz = ar.nodes[nid as usize].effective_size(false);
                    if sz > 0 {
                        app.estimated_size_bytes = sz;
                    }
                }
            }
        }
    }

    // Parallel native RGBA icon extraction across CPU cores (with UninstallString exe fallback!)
    win32_apps.par_iter_mut().for_each(|app| {
        if !app.display_icon_raw.is_empty() {
            app.icon = extract_icon_rgba(&app.display_icon_raw);
        }
        if app.icon.is_none() && !app.is_store_app && !app.uninstall_string.is_empty() {
            if let Some((exe, _)) = parse_uninstall_command(&app.uninstall_string) {
                if !exe.to_ascii_lowercase().contains("msiexec") {
                    app.icon = extract_icon_rgba(&exe);
                }
            }
        }
    });

    win32_apps.sort_by(|a, b| {
        b.estimated_size_bytes
            .cmp(&a.estimated_size_bytes)
            .then_with(|| {
                a.display_name
                    .to_ascii_lowercase()
                    .cmp(&b.display_name.to_ascii_lowercase())
            })
    });
    win32_apps
}

#[cfg(not(windows))]
pub fn list_installed_apps(_arena: Option<&FileArena>) -> Vec<InstalledAppDto> {
    Vec::new()
}

/// Launches the official native uninstaller (Win32 via `ShellExecuteExW` with proper UAC & quoting,
/// or Microsoft Store / MSIX via `Remove-AppxPackage`) and waits for it to finish.
#[cfg(windows)]
pub fn run_native_uninstaller(app: &InstalledAppDto, prefer_quiet: bool) -> Result<i32, String> {
    if app.is_store_app {
        use std::os::windows::process::CommandExt;
        if app.package_full_name.is_empty()
            || !app
                .package_full_name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '+'))
        {
            return Err("Invalid Store package identifier".to_string());
        }
        let cmd = format!(
            "Remove-AppxPackage -Package '{}' -ErrorAction Stop",
            app.package_full_name
        );
        let output = Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", &cmd])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| format!("Failed to invoke Remove-AppxPackage: {e}"))?;
        if !output.status.success() {
            let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
            return Err(if err.is_empty() {
                "Failed to remove Microsoft Store application".to_string()
            } else {
                err
            });
        }
        return Ok(0);
    }

    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        GetExitCodeProcess, WaitForSingleObject, INFINITE,
    };
    use windows_sys::Win32::UI::Shell::{
        ShellExecuteExW, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let raw_cmd = if prefer_quiet && !app.quiet_uninstall_string.is_empty() {
        app.quiet_uninstall_string.trim()
    } else if !app.uninstall_string.is_empty() {
        app.uninstall_string.trim()
    } else {
        return Err("No uninstall command registered for this application".to_string());
    };

    let (exe, raw_args) = parse_uninstall_command(raw_cmd)
        .ok_or_else(|| format!("Invalid uninstall command: {raw_cmd}"))?;

    let final_args = if exe.to_ascii_lowercase().contains("msiexec") {
        normalize_msi_uninstall_args(&raw_args)
    } else {
        raw_args
    };

    let verb_w: Vec<u16> = OsStr::new("open").encode_wide().chain(Some(0)).collect();
    let file_w: Vec<u16> = OsStr::new(&exe).encode_wide().chain(Some(0)).collect();
    let params_w: Vec<u16> = OsStr::new(&final_args)
        .encode_wide()
        .chain(Some(0))
        .collect();

    let mut sei: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    sei.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
    sei.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC;
    sei.lpVerb = verb_w.as_ptr();
    sei.lpFile = file_w.as_ptr();
    sei.lpParameters = if final_args.is_empty() {
        std::ptr::null()
    } else {
        params_w.as_ptr()
    };
    sei.nShow = SW_SHOWNORMAL;

    let ok = unsafe { ShellExecuteExW(&mut sei) };
    if ok == 0 {
        let err = std::io::Error::last_os_error();
        if err.raw_os_error() == Some(1223) {
            return Ok(1223); // User cancelled UAC prompt
        }
        return Err(format!(
            "Failed to launch native uninstaller ({exe}): {err}"
        ));
    }

    let mut exit_code: u32 = 0;
    if !sei.hProcess.is_null() {
        unsafe {
            WaitForSingleObject(sei.hProcess, INFINITE);
            GetExitCodeProcess(sei.hProcess, &mut exit_code);
            CloseHandle(sei.hProcess);
        }
    }

    Ok(exit_code as i32)
}

#[cfg(not(windows))]
pub fn run_native_uninstaller(_app: &InstalledAppDto, _prefer_quiet: bool) -> Result<i32, String> {
    Err("Native uninstaller is only supported on Windows".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_uninstall_commands_and_msi_flags_safely() {
        let (exe, args) =
            parse_uninstall_command(r#""C:\Program Files\My App\unins000.exe" "/SILENT""#).unwrap();
        assert_eq!(exe, r"C:\Program Files\My App\unins000.exe");
        assert_eq!(args, r#""/SILENT""#);

        let (m_exe, m_args) =
            parse_uninstall_command("MsiExec.exe /I{1234-5678} /InstallDir=C:\\App").unwrap();
        assert_eq!(m_exe, "MsiExec.exe");
        assert_eq!(
            normalize_msi_uninstall_args(&m_args),
            "/X{1234-5678} /InstallDir=C:\\App"
        );
    }

    #[test]
    fn enumerates_real_windows_installed_apps() {
        let apps = list_installed_apps(None);
        println!(
            "Detected {} installed Windows applications (Win32 + Store)",
            apps.len()
        );
        assert!(
            !apps.is_empty(),
            "Expected installed Windows applications in Registry / Store"
        );
    }
}

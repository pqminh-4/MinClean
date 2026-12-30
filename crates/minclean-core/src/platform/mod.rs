pub mod drives;
pub mod elevation;

pub use drives::{list_drives, query_volume_cluster_size, DriveInfo, MediaType};
pub use elevation::{get_elevation_status, is_elevated, relaunch_as_admin, ElevationStatus};

pub fn open_in_explorer(path: &str) -> Result<(), String> {
    let cleaned = path.trim().replace('/', "\\");
    if cleaned.is_empty() {
        return Err("Cannot open empty path in Explorer".to_string());
    }
    let p = std::path::Path::new(&cleaned);

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut cmd = std::process::Command::new("explorer.exe");
        if p.is_file() {
            // `explorer.exe` expects raw `/select,"C:\Path With Spaces\file.ext"`
            cmd.raw_arg(format!("/select,\"{cleaned}\""));
        } else {
            cmd.arg(&cleaned);
        }
        cmd.spawn()
            .map_err(|e| format!("Failed to open Explorer: {e}"))?;
        Ok(())
    }

    #[cfg(not(windows))]
    {
        let _ = p;
        Err("Explorer is only supported on Windows".to_string())
    }
}

pub fn open_in_terminal(path: &str) -> Result<(), String> {
    let cleaned = path.trim().replace('/', "\\");
    let target = std::path::Path::new(&cleaned);
    let mut dir = if target.is_file() {
        target
            .parent()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| cleaned.clone())
    } else {
        cleaned
    };

    // Ensure drive roots like "C:" include backslash
    if dir.len() == 2 && dir.ends_with(':') {
        dir.push('\\');
    }

    // `wt.exe` interprets unescaped `;` as a subcommand delimiter even inside quotes!
    // Escape `;` -> `\;` or fall back directly to PowerShell `-LiteralPath` when special chars exist.
    if !dir.contains(';') && !dir.contains('"') {
        let wt_dir = if dir.len() == 3 && dir.ends_with(":\\") {
            format!("{dir}.")
        } else {
            dir.clone()
        };

        if std::process::Command::new("wt.exe")
            .args(["-d", &wt_dir])
            .spawn()
            .is_ok()
        {
            return Ok(());
        }
    }
    std::process::Command::new("powershell.exe")
        .args([
            "-NoExit",
            "-Command",
            &format!("Set-Location -LiteralPath '{}'", dir.replace('\'', "''")),
        ])
        .spawn()
        .map_err(|e| format!("Failed to open terminal: {e}"))?;
    Ok(())
}

/// Safely opens an `https://` URL in the user's default browser using Win32 `ShellExecuteW`
/// (avoids `cmd.exe /C start` shell metacharacter parsing and console flashing).
#[cfg(windows)]
pub fn open_url_safe(url: &str) -> Result<(), String> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let trimmed = url.trim();
    if !trimmed.starts_with("https://")
        || trimmed
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || c == '"')
    {
        return Err(format!("Refused to open unsafe URL: {trimmed}"));
    }

    let verb_w: Vec<u16> = OsStr::new("open").encode_wide().chain(Some(0)).collect();
    let url_w: Vec<u16> = OsStr::new(trimmed).encode_wide().chain(Some(0)).collect();

    let res = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb_w.as_ptr(),
            url_w.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    if (res as isize) <= 32 {
        return Err(format!(
            "Failed to open URL in browser (ShellExecuteW code {})",
            res as isize
        ));
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn open_url_safe(_url: &str) -> Result<(), String> {
    Err("Opening URLs is only supported on Windows".to_string())
}

/// Expands Windows environment variables such as `%ProgramFiles%` or `%SystemRoot%`
/// in `REG_EXPAND_SZ` registry values.
#[cfg(windows)]
pub fn expand_env_strings(raw: &str) -> String {
    use std::ffi::{OsStr, OsString};
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use windows_sys::Win32::System::Environment::ExpandEnvironmentStringsW;

    if !raw.contains('%') {
        return raw.to_string();
    }
    let wide: Vec<u16> = OsStr::new(raw).encode_wide().chain(Some(0)).collect();
    let needed = unsafe { ExpandEnvironmentStringsW(wide.as_ptr(), std::ptr::null_mut(), 0) };
    if needed == 0 {
        return raw.to_string();
    }
    let mut buf = vec![0u16; needed as usize + 2];
    let written =
        unsafe { ExpandEnvironmentStringsW(wide.as_ptr(), buf.as_mut_ptr(), buf.len() as u32) };
    if written == 0 {
        return raw.to_string();
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    OsString::from_wide(&buf[..len])
        .to_string_lossy()
        .into_owned()
}

#[cfg(not(windows))]
pub fn expand_env_strings(raw: &str) -> String {
    raw.to_string()
}

/// Detects whether Windows Apps are configured to Light Theme (`AppsUseLightTheme != 0`).
#[cfg(windows)]
pub fn detect_windows_light_theme() -> bool {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ, REG_DWORD,
    };

    let sub_w: Vec<u16> =
        OsStr::new(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
            .encode_wide()
            .chain(Some(0))
            .collect();
    let val_w: Vec<u16> = OsStr::new("AppsUseLightTheme")
        .encode_wide()
        .chain(Some(0))
        .collect();

    let mut hkey: HKEY = std::ptr::null_mut();
    let rc = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, sub_w.as_ptr(), 0, KEY_READ, &mut hkey) };
    if rc != ERROR_SUCCESS {
        return false;
    }

    let mut val_type: u32 = 0;
    let mut val: u32 = 0;
    let mut byte_len: u32 = 4;
    let qrc = unsafe {
        RegQueryValueExW(
            hkey,
            val_w.as_ptr(),
            std::ptr::null(),
            &mut val_type,
            &mut val as *mut u32 as *mut u8,
            &mut byte_len,
        )
    };
    unsafe { RegCloseKey(hkey) };
    qrc == ERROR_SUCCESS && val_type == REG_DWORD && val != 0
}

#[cfg(not(windows))]
pub fn detect_windows_light_theme() -> bool {
    false
}

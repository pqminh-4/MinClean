use super::{updates_cache_dir, InstallKind};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::Duration;

#[cfg(windows)]
fn read_reg_install_dir(root: windows_sys::Win32::System::Registry::HKEY) -> Option<PathBuf> {
    use std::ffi::OsString;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, KEY_READ, REG_EXPAND_SZ, REG_SZ,
    };

    let sub_w: Vec<u16> = std::ffi::OsStr::new("Software\\MinClean")
        .encode_wide()
        .chain(Some(0))
        .collect();
    let val_w: Vec<u16> = std::ffi::OsStr::new("InstallDir")
        .encode_wide()
        .chain(Some(0))
        .collect();

    let mut hkey: HKEY = std::ptr::null_mut();
    if unsafe { RegOpenKeyExW(root, sub_w.as_ptr(), 0, KEY_READ, &mut hkey) } != ERROR_SUCCESS {
        return None;
    }

    let mut val_type: u32 = 0;
    let mut byte_len: u32 = 0;
    let ok = unsafe {
        RegQueryValueExW(
            hkey,
            val_w.as_ptr(),
            std::ptr::null(),
            &mut val_type,
            std::ptr::null_mut(),
            &mut byte_len,
        )
    };
    if ok != ERROR_SUCCESS || byte_len == 0 || (val_type != REG_SZ && val_type != REG_EXPAND_SZ) {
        unsafe { RegCloseKey(hkey) };
        return None;
    }

    let mut buf = vec![0u16; (byte_len as usize).div_ceil(2)];
    let ok2 = unsafe {
        RegQueryValueExW(
            hkey,
            val_w.as_ptr(),
            std::ptr::null(),
            &mut val_type,
            buf.as_mut_ptr() as *mut u8,
            &mut byte_len,
        )
    };
    unsafe { RegCloseKey(hkey) };
    if ok2 != ERROR_SUCCESS {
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
        Some(PathBuf::from(s))
    }
}

#[cfg(windows)]
fn read_hkcu_install_dir() -> Option<PathBuf> {
    read_reg_install_dir(windows_sys::Win32::System::Registry::HKEY_CURRENT_USER)
}

#[cfg(windows)]
fn read_hklm_install_dir() -> Option<PathBuf> {
    read_reg_install_dir(windows_sys::Win32::System::Registry::HKEY_LOCAL_MACHINE)
}

#[cfg(not(windows))]
fn read_hkcu_install_dir() -> Option<PathBuf> {
    None
}

#[cfg(not(windows))]
fn read_hklm_install_dir() -> Option<PathBuf> {
    None
}

fn norm_dir(p: &Path) -> String {
    p.to_string_lossy()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_lowercase()
}

fn classify_install_kind(
    exe_path: PathBuf,
    has_uninstaller: bool,
    hkcu_dir: Option<PathBuf>,
    hklm_dir: Option<PathBuf>,
    local_app_data: Option<PathBuf>,
    program_files: Option<PathBuf>,
) -> InstallKind {
    let Some(exe_dir) = exe_path.parent() else {
        return InstallKind::Portable { exe_path };
    };
    if !has_uninstaller {
        return InstallKind::Portable { exe_path };
    }

    let exe_dir_norm = norm_dir(exe_dir);
    if let Some(reg_dir) = hklm_dir {
        if norm_dir(&reg_dir) == exe_dir_norm {
            return InstallKind::NsisInstalled {
                install_dir: exe_dir.to_path_buf(),
                all_users: true,
            };
        }
    }
    if let Some(reg_dir) = hkcu_dir {
        if norm_dir(&reg_dir) == exe_dir_norm {
            return InstallKind::NsisInstalled {
                install_dir: exe_dir.to_path_buf(),
                all_users: false,
            };
        }
    }
    if let Some(pf) = program_files {
        let default_machine_dir = pf.join("MinClean");
        if norm_dir(&default_machine_dir) == exe_dir_norm {
            return InstallKind::NsisInstalled {
                install_dir: exe_dir.to_path_buf(),
                all_users: true,
            };
        }
    }
    if let Some(local) = local_app_data {
        let default_user_dir = local.join("MinCleanApp");
        if norm_dir(&default_user_dir) == exe_dir_norm {
            return InstallKind::NsisInstalled {
                install_dir: exe_dir.to_path_buf(),
                all_users: false,
            };
        }
    }

    InstallKind::Portable { exe_path }
}

/// Detects whether MinClean is running as an installed app (Per-User HKCU or All-Users HKLM)
/// or as a standalone Portable `.exe`.
pub fn detect_install_kind() -> InstallKind {
    let exe_path = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("MinClean.exe"));
    let has_uninstaller = exe_path
        .parent()
        .map(|d| d.join("Uninstall.exe").exists())
        .unwrap_or(false);

    classify_install_kind(
        exe_path,
        has_uninstaller,
        read_hkcu_install_dir(),
        read_hklm_install_dir(),
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from),
        std::env::var_os("ProgramFiles").map(PathBuf::from),
    )
}

#[cfg(windows)]
fn spawn_elevated_silent_installer(installer_path: &Path, args: &str) -> Result<(), String> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_HIDE;

    let verb: Vec<u16> = OsStr::new("runas").encode_wide().chain(Some(0)).collect();
    let file: Vec<u16> = installer_path
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect();
    let params: Vec<u16> = OsStr::new(args).encode_wide().chain(Some(0)).collect();

    let h = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            params.as_ptr(),
            std::ptr::null(),
            SW_HIDE,
        )
    };
    if (h as usize) <= 32 {
        return Err(format!(
            "Administrator elevation was cancelled or failed (code {})",
            h as usize
        ));
    }
    Ok(())
}

/// Builds the exact silent installer argument list preserving scope and custom `install_dir`.
pub fn build_silent_installer_args(all_users: bool, install_dir: Option<&Path>) -> Vec<String> {
    let mut args = vec!["/S".to_string(), "/RELAUNCH".to_string()];
    if all_users {
        args.push("/ALLUSERS".to_string());
    } else {
        args.push("/CURRENTUSER".to_string());
    }
    if let Some(dir) = install_dir {
        let s = dir.to_string_lossy();
        if !s.trim().is_empty() {
            args.push(format!("/D={s}"));
        }
    }
    args
}

#[cfg(windows)]
fn quote_arg_for_shell(arg: &str) -> String {
    if !arg.is_empty() && !arg.chars().any(|c| c == ' ' || c == '\t' || c == '"') {
        return arg.to_string();
    }
    let mut out = String::from("\"");
    let mut backslashes = 0usize;
    for ch in arg.chars() {
        if ch == '\\' {
            backslashes += 1;
        } else if ch == '"' {
            for _ in 0..(backslashes * 2 + 1) {
                out.push('\\');
            }
            out.push('"');
            backslashes = 0;
        } else {
            for _ in 0..backslashes {
                out.push('\\');
            }
            backslashes = 0;
            out.push(ch);
        }
    }
    for _ in 0..(backslashes * 2) {
        out.push('\\');
    }
    out.push('"');
    out
}

/// Launches the verified installer in silent auto-update mode (`/S /RELAUNCH`).
/// For All-Users (`Program Files`) installs when running non-elevated, triggers UAC `runas` once.
/// When already running as Admin (MFT Turbo), the child process inherits elevation automatically.
pub fn apply_nsis_update_for_scope(
    installer_path: &Path,
    all_users: bool,
    install_dir: Option<&Path>,
) -> Result<(), String> {
    if !installer_path.exists() {
        return Err("Verified installer file not found".to_string());
    }
    let args = build_silent_installer_args(all_users, install_dir);
    #[cfg(windows)]
    if all_users && !crate::platform::is_elevated() {
        let joined = args
            .iter()
            .map(|a| quote_arg_for_shell(a))
            .collect::<Vec<_>>()
            .join(" ");
        return spawn_elevated_silent_installer(installer_path, &joined);
    }

    let mut cmd = Command::new(installer_path);
    cmd.args(&args);
    cmd.spawn()
        .map_err(|e| format!("Failed launching installer updater: {e}"))?;
    Ok(())
}

/// Performs a crash-safe Windows atomic rename-swap on a Portable executable:
/// 1. Copies `verified_exe` to `<dir>\<name>.new` (handles cross-volume staging safely)
/// 2. Renames running `current_exe` -> `<dir>\<name>.old` (valid on Windows for running .exe!)
/// 3. Renames `<dir>\<name>.new` -> `current_exe` (rolls back `.old` -> `current_exe` on failure!)
pub fn swap_portable_binary(verified_exe: &Path, current_exe: &Path) -> Result<(), String> {
    if !verified_exe.exists() {
        return Err("Verified update executable not found".to_string());
    }
    let parent = current_exe
        .parent()
        .ok_or_else(|| "Current executable has no parent directory".to_string())?;
    let fname = current_exe
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| "Invalid current executable filename".to_string())?;

    let staged_new = parent.join(format!("{fname}.new"));
    let backup_old = parent.join(format!("{fname}.old"));

    let _ = fs::remove_file(&staged_new);
    let _ = fs::remove_file(&backup_old);

    fs::copy(verified_exe, &staged_new).map_err(|e| {
        format!(
            "Cannot write update next to {} (folder may require Administrator rights): {e}",
            current_exe.display()
        )
    })?;

    if let Err(e) = fs::rename(current_exe, &backup_old) {
        let _ = fs::remove_file(&staged_new);
        return Err(format!("Failed preparing portable binary swap: {e}"));
    }

    if let Err(e) = fs::rename(&staged_new, current_exe) {
        // Atomic rollback so original binary is NEVER lost!
        let _ = fs::rename(&backup_old, current_exe);
        let _ = fs::remove_file(&staged_new);
        return Err(format!(
            "Failed finalizing portable update (rolled back safely): {e}"
        ));
    }

    Ok(())
}

/// Swaps the portable binary in place and spawns the newly updated `MinClean.exe`
/// (inheriting the current Administrator token if elevated). Rolls back if relaunch fails.
pub fn apply_portable_update(verified_exe: &Path) -> Result<(), String> {
    let current_exe =
        std::env::current_exe().map_err(|e| format!("Cannot locate running executable: {e}"))?;
    swap_portable_binary(verified_exe, &current_exe)?;

    if let Err(e) = Command::new(&current_exe).spawn() {
        // Attempt rollback so the user isn't left with an unlaunchable binary
        if let (Some(parent), Some(fname)) = (
            current_exe.parent(),
            current_exe.file_name().and_then(|s| s.to_str()),
        ) {
            let backup_old = parent.join(format!("{fname}.old"));
            let failed_new = parent.join(format!("{fname}.failed"));
            if backup_old.exists() && fs::rename(&current_exe, &failed_new).is_ok() {
                let _ = fs::rename(&backup_old, &current_exe);
                let _ = fs::remove_file(&failed_new);
            }
        }
        return Err(format!(
            "Updated binary could not be launched (rolled back): {e}"
        ));
    }
    Ok(())
}

/// Dispatches Smart Hybrid update installation according to detected `InstallKind`.
pub fn apply_verified_update(kind: &InstallKind, verified_path: &Path) -> Result<(), String> {
    match kind {
        InstallKind::NsisInstalled {
            install_dir,
            all_users,
        } => apply_nsis_update_for_scope(verified_path, *all_users, Some(install_dir.as_path())),
        InstallKind::Portable { .. } => apply_portable_update(verified_path),
    }
}

/// Silently removes leftover `<exe>.old` after a Portable swap and cleans cached update files
/// from `%LOCALAPPDATA%\MinClean\updates\`. Safe to call on a background thread at startup.
pub fn cleanup_stale_update_artifacts() {
    if let Ok(exe) = std::env::current_exe() {
        if let (Some(parent), Some(fname)) =
            (exe.parent(), exe.file_name().and_then(|s| s.to_str()))
        {
            let old = parent.join(format!("{fname}.old"));
            if old.exists() {
                // Retry briefly in case the previous process is still tearing down
                for _ in 0..8 {
                    if fs::remove_file(&old).is_ok() || !old.exists() {
                        break;
                    }
                    thread::sleep(Duration::from_millis(250));
                }
            }
            let leftover_new = parent.join(format!("{fname}.new"));
            if leftover_new.exists() {
                let _ = fs::remove_file(&leftover_new);
            }
        }
    }

    let cache_dir = updates_cache_dir();
    if let Ok(rd) = fs::read_dir(cache_dir) {
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_file() {
                for _ in 0..5 {
                    if fs::remove_file(&p).is_ok() || !p.exists() {
                        break;
                    }
                    thread::sleep(Duration::from_millis(250));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portable_atomic_swap_replaces_binary_and_preserves_old() {
        let tmp = tempfile::tempdir().unwrap();
        let cur = tmp.path().join("MinClean.exe");
        let staged = tmp.path().join("verified_v0.3.0.exe");
        fs::write(&cur, b"OLD_BINARY_V020").unwrap();
        fs::write(&staged, b"NEW_BINARY_V030").unwrap();

        swap_portable_binary(&staged, &cur).unwrap();

        assert_eq!(fs::read(&cur).unwrap(), b"NEW_BINARY_V030");
        let old = tmp.path().join("MinClean.exe.old");
        assert!(old.exists());
        assert_eq!(fs::read(&old).unwrap(), b"OLD_BINARY_V020");
    }

    #[test]
    fn classifies_hkcu_hklm_and_portable_installs() {
        let all_users = classify_install_kind(
            PathBuf::from(r"C:\Program Files\MinClean\MinClean.exe"),
            true,
            None,
            Some(PathBuf::from(r"C:\Program Files\MinClean")),
            Some(PathBuf::from(r"C:\Users\dev\AppData\Local")),
            Some(PathBuf::from(r"C:\Program Files")),
        );
        assert_eq!(
            all_users,
            InstallKind::NsisInstalled {
                install_dir: PathBuf::from(r"C:\Program Files\MinClean"),
                all_users: true,
            }
        );

        let per_user = classify_install_kind(
            PathBuf::from(r"C:\Users\dev\AppData\Local\MinCleanApp\MinClean.exe"),
            true,
            Some(PathBuf::from(r"C:\Users\dev\AppData\Local\MinCleanApp")),
            None,
            Some(PathBuf::from(r"C:\Users\dev\AppData\Local")),
            Some(PathBuf::from(r"C:\Program Files")),
        );
        assert_eq!(
            per_user,
            InstallKind::NsisInstalled {
                install_dir: PathBuf::from(r"C:\Users\dev\AppData\Local\MinCleanApp"),
                all_users: false,
            }
        );

        let portable = classify_install_kind(
            PathBuf::from(r"D:\Tools\MinClean.exe"),
            false,
            Some(PathBuf::from(r"C:\Users\dev\AppData\Local\MinCleanApp")),
            Some(PathBuf::from(r"C:\Program Files\MinClean")),
            Some(PathBuf::from(r"C:\Users\dev\AppData\Local")),
            Some(PathBuf::from(r"C:\Program Files")),
        );
        assert_eq!(
            portable,
            InstallKind::Portable {
                exe_path: PathBuf::from(r"D:\Tools\MinClean.exe"),
            }
        );
    }

    #[test]
    fn silent_installer_args_preserve_scope_and_custom_install_dir() {
        let custom = Path::new(r"D:\Custom Apps\MinClean");
        let args = build_silent_installer_args(true, Some(custom));
        assert_eq!(
            args,
            vec![
                "/S",
                "/RELAUNCH",
                "/ALLUSERS",
                r"/D=D:\Custom Apps\MinClean"
            ]
        );

        let per_user = build_silent_installer_args(false, None);
        assert_eq!(per_user, vec!["/S", "/RELAUNCH", "/CURRENTUSER"]);
    }
}

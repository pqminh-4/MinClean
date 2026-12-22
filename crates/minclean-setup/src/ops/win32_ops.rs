use crate::ops::config::{InstallOptions, InstallScope, Lang};
use crate::sfx::{self, SfxTrailer};
use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::Duration;

#[cfg(windows)]
use std::os::windows::ffi::{OsStrExt, OsStringExt};

#[derive(Debug, Clone)]
pub struct ExistingInstall {
    pub scope: InstallScope,
    pub install_dir: PathBuf,
    pub version: Option<String>,
    pub desktop_shortcut: bool,
    pub start_menu_shortcut: bool,
    pub context_menu: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallStage {
    Extracting,
    WritingFiles,
    RegisteringWindows,
    SyncingSettings,
    Finished,
}

#[derive(Debug, Clone)]
pub struct ProgressUpdate {
    pub stage: InstallStage,
    pub fraction: f32,
}

#[cfg(windows)]
pub fn wide_null(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

#[cfg(windows)]
fn wide_path(p: &Path) -> Vec<u16> {
    p.as_os_str().encode_wide().chain(Some(0)).collect()
}

#[cfg(windows)]
pub fn is_elevated() -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::Security::{
        GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let mut elev = TOKEN_ELEVATION { TokenIsElevated: 0 };
        let mut ret_len = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            &mut elev as *mut _ as *mut _,
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret_len,
        );
        CloseHandle(token);
        ok != 0 && elev.TokenIsElevated != 0
    }
}

#[cfg(not(windows))]
pub fn is_elevated() -> bool {
    false
}

/// Checks whether writing to `dir` (or its nearest existing ancestor) requires UAC elevation.
pub fn dir_requires_elevation(scope: InstallScope, dir: &Path) -> bool {
    if is_elevated() {
        return false;
    }
    if scope == InstallScope::AllUsers {
        return true;
    }
    // Probe nearest existing ancestor for writeability
    let mut probe = dir;
    while !probe.exists() {
        match probe.parent() {
            Some(p) => probe = p,
            None => return true,
        }
    }
    let test_file = probe.join(format!(".minclean_probe_{}.tmp", std::process::id()));
    match fs::File::create(&test_file) {
        Ok(_) => {
            let _ = fs::remove_file(&test_file);
            false
        }
        Err(_) => true,
    }
}

fn quote_win_arg(arg: &str) -> String {
    if !arg.is_empty() && !arg.chars().any(|c| c == ' ' || c == '\t' || c == '"') {
        return arg.to_string();
    }
    let mut out = String::from("\"");
    let mut backslashes = 0usize;
    for ch in arg.chars() {
        match ch {
            '\\' => {
                backslashes += 1;
            }
            '"' => {
                for _ in 0..(backslashes * 2 + 1) {
                    out.push('\\');
                }
                out.push('"');
                backslashes = 0;
            }
            _ => {
                for _ in 0..backslashes {
                    out.push('\\');
                }
                backslashes = 0;
                out.push(ch);
            }
        }
    }
    for _ in 0..(backslashes * 2) {
        out.push('\\');
    }
    out.push('"');
    out
}

#[cfg(windows)]
pub fn relaunch_elevated(args: &[String]) -> Result<(), String> {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let exe = std::env::current_exe().map_err(|e| format!("Cannot locate setup exe: {e}"))?;
    let params_str: String = args
        .iter()
        .map(|a| quote_win_arg(a))
        .collect::<Vec<_>>()
        .join(" ");

    let verb = wide_null("runas");
    let file = wide_path(&exe);
    let params = wide_null(&params_str);

    let res = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            params.as_ptr(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    if (res as usize) <= 32 {
        return Err("UAC elevation was cancelled by user or denied by Windows".to_string());
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn relaunch_elevated(_args: &[String]) -> Result<(), String> {
    Err("Elevation is only supported on Windows".to_string())
}

// === REGISTRY HELPERS ===

#[cfg(windows)]
fn scope_hkey(scope: InstallScope) -> windows_sys::Win32::System::Registry::HKEY {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    match scope {
        InstallScope::CurrentUser => HKEY_CURRENT_USER,
        InstallScope::AllUsers => HKEY_LOCAL_MACHINE,
    }
}

#[cfg(windows)]
fn expand_env_strings(raw: &str) -> String {
    use windows_sys::Win32::System::Environment::ExpandEnvironmentStringsW;

    if !raw.contains('%') {
        return raw.to_string();
    }
    let wide = wide_null(raw);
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

#[cfg(windows)]
fn reg_read_string(
    root: windows_sys::Win32::System::Registry::HKEY,
    subkey: &str,
    name: &str,
) -> Option<String> {
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, KEY_READ, REG_EXPAND_SZ, REG_SZ,
    };

    let sub_w = wide_null(subkey);
    let val_w = wide_null(name);
    let mut hkey: HKEY = std::ptr::null_mut();
    if unsafe { RegOpenKeyExW(root, sub_w.as_ptr(), 0, KEY_READ, &mut hkey) } != ERROR_SUCCESS {
        return None;
    }

    let mut val_type = 0u32;
    let mut byte_len = 0u32;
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
    let raw_s = OsString::from_wide(&buf[..len])
        .to_string_lossy()
        .trim()
        .to_string();
    let s = if val_type == REG_EXPAND_SZ {
        expand_env_strings(&raw_s).trim().to_string()
    } else {
        raw_s
    };
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

#[cfg(windows)]
fn reg_read_dword(
    root: windows_sys::Win32::System::Registry::HKEY,
    subkey: &str,
    name: &str,
) -> Option<u32> {
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, KEY_READ, REG_DWORD,
    };

    let sub_w = wide_null(subkey);
    let val_w = wide_null(name);
    let mut hkey: HKEY = std::ptr::null_mut();
    if unsafe { RegOpenKeyExW(root, sub_w.as_ptr(), 0, KEY_READ, &mut hkey) } != ERROR_SUCCESS {
        return None;
    }
    let mut val_type = 0u32;
    let mut data = 0u32;
    let mut byte_len = std::mem::size_of::<u32>() as u32;
    let ok = unsafe {
        RegQueryValueExW(
            hkey,
            val_w.as_ptr(),
            std::ptr::null(),
            &mut val_type,
            &mut data as *mut u32 as *mut u8,
            &mut byte_len,
        )
    };
    unsafe { RegCloseKey(hkey) };
    if ok == ERROR_SUCCESS && val_type == REG_DWORD {
        Some(data)
    } else {
        None
    }
}

#[cfg(windows)]
fn reg_write_string(
    root: windows_sys::Win32::System::Registry::HKEY,
    subkey: &str,
    name: Option<&str>,
    value: &str,
) -> Result<(), String> {
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegSetValueExW, HKEY, KEY_WRITE, REG_OPTION_NON_VOLATILE,
        REG_SZ,
    };

    let sub_w = wide_null(subkey);
    let mut hkey: HKEY = std::ptr::null_mut();
    let res = unsafe {
        RegCreateKeyExW(
            root,
            sub_w.as_ptr(),
            0,
            std::ptr::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            std::ptr::null(),
            &mut hkey,
            std::ptr::null_mut(),
        )
    };
    if res != ERROR_SUCCESS {
        return Err(format!("RegCreateKeyExW failed for {subkey} (code {res})"));
    }

    let val_w = wide_null(value);
    let name_w = name.map(wide_null);
    let name_ptr = name_w
        .as_ref()
        .map(|v| v.as_ptr())
        .unwrap_or(std::ptr::null());
    let set_res = unsafe {
        RegSetValueExW(
            hkey,
            name_ptr,
            0,
            REG_SZ,
            val_w.as_ptr() as *const u8,
            (val_w.len() * 2) as u32,
        )
    };
    unsafe { RegCloseKey(hkey) };
    if set_res != ERROR_SUCCESS {
        return Err(format!(
            "RegSetValueExW failed for {subkey} (code {set_res})"
        ));
    }
    Ok(())
}

#[cfg(windows)]
fn reg_write_dword(
    root: windows_sys::Win32::System::Registry::HKEY,
    subkey: &str,
    name: &str,
    value: u32,
) -> Result<(), String> {
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegSetValueExW, HKEY, KEY_WRITE, REG_DWORD,
        REG_OPTION_NON_VOLATILE,
    };

    let sub_w = wide_null(subkey);
    let mut hkey: HKEY = std::ptr::null_mut();
    let res = unsafe {
        RegCreateKeyExW(
            root,
            sub_w.as_ptr(),
            0,
            std::ptr::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            std::ptr::null(),
            &mut hkey,
            std::ptr::null_mut(),
        )
    };
    if res != ERROR_SUCCESS {
        return Err(format!("RegCreateKeyExW failed for {subkey} (code {res})"));
    }

    let name_w = wide_null(name);
    let set_res = unsafe {
        RegSetValueExW(
            hkey,
            name_w.as_ptr(),
            0,
            REG_DWORD,
            &value as *const u32 as *const u8,
            std::mem::size_of::<u32>() as u32,
        )
    };
    unsafe { RegCloseKey(hkey) };
    if set_res != ERROR_SUCCESS {
        return Err(format!(
            "RegSetValueExW failed for {subkey} (code {set_res})"
        ));
    }
    Ok(())
}

#[cfg(windows)]
fn reg_delete_tree(root: windows_sys::Win32::System::Registry::HKEY, subkey: &str) {
    use windows_sys::Win32::System::Registry::{RegDeleteKeyW, RegDeleteTreeW};
    let sub_w = wide_null(subkey);
    unsafe {
        let _ = RegDeleteTreeW(root, sub_w.as_ptr());
        let _ = RegDeleteKeyW(root, sub_w.as_ptr());
    }
}

fn norm_path_key(p: &Path) -> String {
    p.to_string_lossy()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_ascii_lowercase()
}

/// Detects an existing MinClean installation in HKCU or HKLM (or in the directory of `Uninstall.exe`).
/// When `prefer_current_dir` is true (used by `Uninstall.exe`), matches the hive whose `InstallDir`
/// equals the directory containing the running executable first so dual HKCU+HKLM installs never
/// uninstall the wrong scope!
pub fn detect_existing_install(preferred_scope: Option<InstallScope>) -> Option<ExistingInstall> {
    detect_existing_install_impl(preferred_scope, false)
}

pub fn detect_existing_install_for_uninstaller() -> Option<ExistingInstall> {
    detect_existing_install_impl(None, true)
}

fn detect_existing_install_impl(
    preferred_scope: Option<InstallScope>,
    prefer_current_dir: bool,
) -> Option<ExistingInstall> {
    #[cfg(windows)]
    {
        let order = match preferred_scope {
            Some(InstallScope::AllUsers) => [InstallScope::AllUsers, InstallScope::CurrentUser],
            _ => [InstallScope::CurrentUser, InstallScope::AllUsers],
        };
        let mut found: Vec<ExistingInstall> = Vec::new();
        for scope in order {
            let root = scope_hkey(scope);
            if let Some(dir_str) = reg_read_string(root, r"Software\MinClean", "InstallDir") {
                let dir = PathBuf::from(dir_str);
                let version = reg_read_string(
                    root,
                    r"Software\Microsoft\Windows\CurrentVersion\Uninstall\MinClean",
                    "DisplayVersion",
                );
                let desktop = reg_read_dword(root, r"Software\MinClean", "CreateDesktopShortcut")
                    .map(|v| v != 0)
                    .unwrap_or(true);
                let startmenu =
                    reg_read_dword(root, r"Software\MinClean", "CreateStartMenuShortcut")
                        .map(|v| v != 0)
                        .unwrap_or(true);
                let ctx = reg_read_dword(root, r"Software\MinClean", "RegisterContextMenu")
                    .map(|v| v != 0)
                    .unwrap_or(true);
                found.push(ExistingInstall {
                    scope,
                    install_dir: dir,
                    version,
                    desktop_shortcut: desktop,
                    start_menu_shortcut: startmenu,
                    context_menu: ctx,
                });
            }
        }

        if prefer_current_dir {
            if let Some(exe_dir) = std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(Path::to_path_buf))
            {
                let cur_norm = norm_path_key(&exe_dir);
                if let Some(exact) = found
                    .iter()
                    .find(|ex| norm_path_key(&ex.install_dir) == cur_norm)
                {
                    return Some(exact.clone());
                }
            }
        }
        if let Some(first) = found.into_iter().next() {
            return Some(first);
        }
    }

    // Fallback when running Uninstall.exe directly from an installation directory
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            if parent.join("MinClean.exe").exists() {
                let scope = if let Some(pf) = std::env::var_os("ProgramFiles") {
                    let pf_low = PathBuf::from(pf).to_string_lossy().to_ascii_lowercase();
                    if parent
                        .to_string_lossy()
                        .to_ascii_lowercase()
                        .starts_with(&pf_low)
                    {
                        InstallScope::AllUsers
                    } else {
                        InstallScope::CurrentUser
                    }
                } else {
                    InstallScope::CurrentUser
                };
                return Some(ExistingInstall {
                    scope,
                    install_dir: parent.to_path_buf(),
                    version: None,
                    desktop_shortcut: true,
                    start_menu_shortcut: true,
                    context_menu: true,
                });
            }
        }
    }

    None
}

/// Queries available free bytes on the volume containing `path` (or its nearest existing ancestor).
#[cfg(windows)]
pub fn query_free_space(path: &Path) -> Option<u64> {
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

    let mut cur = path;
    while !cur.exists() {
        cur = cur.parent()?;
    }
    let w = wide_path(cur);
    let mut free_avail: u64 = 0;
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            w.as_ptr(),
            &mut free_avail,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    if ok != 0 {
        Some(free_avail)
    } else {
        None
    }
}

#[cfg(not(windows))]
pub fn query_free_space(_path: &Path) -> Option<u64> {
    None
}

// === RUNNING PROCESS DETECTION & GRACEFUL SHUTDOWN ===

#[cfg(windows)]
pub fn find_running_minclean_pids(target_exe: &Path) -> Vec<u32> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    let target_norm = target_exe
        .to_string_lossy()
        .replace('/', "\\")
        .to_ascii_lowercase();
    let self_pid = std::process::id();
    let mut pids = Vec::new();

    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE || snap.is_null() {
            return pids;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;

        if Process32FirstW(snap, &mut entry) != 0 {
            loop {
                let pid = entry.th32ProcessID;
                if pid != 0 && pid != self_pid {
                    let name_len = entry
                        .szExeFile
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(entry.szExeFile.len());
                    let exe_name = OsString::from_wide(&entry.szExeFile[..name_len])
                        .to_string_lossy()
                        .to_ascii_lowercase();
                    if exe_name == "minclean.exe" {
                        // Prefer exact path match if accessible, otherwise match filename
                        let mut matched = true;
                        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
                        if !h.is_null() {
                            let mut buf = vec![0u16; 1024];
                            let mut len = buf.len() as u32;
                            if QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len) != 0 {
                                let full = OsString::from_wide(&buf[..len as usize])
                                    .to_string_lossy()
                                    .replace('/', "\\")
                                    .to_ascii_lowercase();
                                matched = full == target_norm;
                            }
                            CloseHandle(h);
                        }
                        if matched {
                            pids.push(pid);
                        }
                    }
                }
                if Process32NextW(snap, &mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
    }

    pids
}

#[cfg(not(windows))]
pub fn find_running_minclean_pids(_target_exe: &Path) -> Vec<u32> {
    Vec::new()
}

/// Gracefully closes running `MinClean.exe` instances via `WM_CLOSE`, waiting up to 3.5s
/// before terminating remaining locked instances (called only when user confirms).
#[cfg(windows)]
pub fn close_running_minclean(target_exe: &Path) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM};
    use windows_sys::Win32::System::Threading::{OpenProcess, TerminateProcess, PROCESS_TERMINATE};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowThreadProcessId, PostMessageW, WM_CLOSE,
    };

    let pids = find_running_minclean_pids(target_exe);
    if pids.is_empty() {
        return true;
    }

    unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> i32 {
        let target_pids = &*(lparam as *const Vec<u32>);
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if target_pids.contains(&pid) {
            let _ = PostMessageW(hwnd, WM_CLOSE, 0, 0);
        }
        1
    }

    unsafe {
        EnumWindows(Some(enum_cb), &pids as *const Vec<u32> as LPARAM);
    }

    for _ in 0..14 {
        thread::sleep(Duration::from_millis(250));
        if find_running_minclean_pids(target_exe).is_empty() {
            return true;
        }
    }

    // Fallback terminate if still locked
    for pid in find_running_minclean_pids(target_exe) {
        unsafe {
            let h = OpenProcess(PROCESS_TERMINATE, 0, pid);
            if !h.is_null() {
                let _ = TerminateProcess(h, 0);
                CloseHandle(h);
            }
        }
    }
    thread::sleep(Duration::from_millis(350));
    find_running_minclean_pids(target_exe).is_empty()
}

#[cfg(not(windows))]
pub fn close_running_minclean(_target_exe: &Path) -> bool {
    true
}

// === NATIVE WINDOWS COM SHORTCUT CREATION (IShellLinkW + IPersistFile) ===

#[cfg(windows)]
pub fn create_shortcut(
    lnk_path: &Path,
    target_exe: &Path,
    args: &str,
    working_dir: &Path,
    description: &str,
) -> Result<(), String> {
    use std::ffi::c_void;
    use windows_sys::core::GUID;
    use windows_sys::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
        COINIT_APARTMENTTHREADED,
    };

    const CLSID_SHELL_LINK: GUID = GUID {
        data1: 0x00021401,
        data2: 0x0000,
        data3: 0x0000,
        data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
    };
    const IID_ISHELL_LINK_W: GUID = GUID {
        data1: 0x000214F9,
        data2: 0x0000,
        data3: 0x0000,
        data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
    };
    const IID_IPERSIST_FILE: GUID = GUID {
        data1: 0x0000010B,
        data2: 0x0000,
        data3: 0x0000,
        data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
    };

    #[repr(C)]
    struct IShellLinkWVtbl {
        query_interface:
            unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> i32,
        add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
        release: unsafe extern "system" fn(*mut c_void) -> u32,
        get_path: *const c_void,
        get_id_list: *const c_void,
        set_id_list: *const c_void,
        get_description: *const c_void,
        set_description: unsafe extern "system" fn(*mut c_void, *const u16) -> i32,
        get_working_directory: *const c_void,
        set_working_directory: unsafe extern "system" fn(*mut c_void, *const u16) -> i32,
        get_arguments: *const c_void,
        set_arguments: unsafe extern "system" fn(*mut c_void, *const u16) -> i32,
        get_hotkey: *const c_void,
        set_hotkey: *const c_void,
        get_show_cmd: *const c_void,
        set_show_cmd: *const c_void,
        get_icon_location: *const c_void,
        set_icon_location: unsafe extern "system" fn(*mut c_void, *const u16, i32) -> i32,
        set_relative_path: *const c_void,
        resolve: *const c_void,
        set_path: unsafe extern "system" fn(*mut c_void, *const u16) -> i32,
    }

    #[repr(C)]
    struct IPersistFileVtbl {
        query_interface:
            unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> i32,
        add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
        release: unsafe extern "system" fn(*mut c_void) -> u32,
        get_class_id: *const c_void,
        is_dirty: *const c_void,
        load: *const c_void,
        save: unsafe extern "system" fn(*mut c_void, *const u16, i32) -> i32,
        save_completed: *const c_void,
        get_cur_file: *const c_void,
    }

    if let Some(parent) = lnk_path.parent() {
        let _ = fs::create_dir_all(parent);
    }

    unsafe {
        let hr_init = CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
        let should_uninit = hr_init == 0 || hr_init == 1; // S_OK or S_FALSE

        let mut sl_ptr: *mut c_void = std::ptr::null_mut();
        let hr = CoCreateInstance(
            &CLSID_SHELL_LINK,
            std::ptr::null_mut(),
            CLSCTX_INPROC_SERVER,
            &IID_ISHELL_LINK_W,
            &mut sl_ptr,
        );
        if hr < 0 || sl_ptr.is_null() {
            if should_uninit {
                CoUninitialize();
            }
            return Err(format!("CoCreateInstance(ShellLink) failed: 0x{hr:08X}"));
        }

        let vtbl = &*(*(sl_ptr as *const *const IShellLinkWVtbl));
        let target_w = wide_path(target_exe);
        let work_w = wide_path(working_dir);
        let desc_w = wide_null(description);
        let args_w = wide_null(args);

        let _ = (vtbl.set_path)(sl_ptr, target_w.as_ptr());
        let _ = (vtbl.set_working_directory)(sl_ptr, work_w.as_ptr());
        let _ = (vtbl.set_description)(sl_ptr, desc_w.as_ptr());
        if !args.is_empty() {
            let _ = (vtbl.set_arguments)(sl_ptr, args_w.as_ptr());
        }
        let _ = (vtbl.set_icon_location)(sl_ptr, target_w.as_ptr(), 0);

        let mut pf_ptr: *mut c_void = std::ptr::null_mut();
        let hr_qi = (vtbl.query_interface)(sl_ptr, &IID_IPERSIST_FILE, &mut pf_ptr);
        let save_res = if hr_qi >= 0 && !pf_ptr.is_null() {
            let pf_vtbl = &*(*(pf_ptr as *const *const IPersistFileVtbl));
            let lnk_w = wide_path(lnk_path);
            let hr_save = (pf_vtbl.save)(pf_ptr, lnk_w.as_ptr(), 1);
            (pf_vtbl.release)(pf_ptr);
            if hr_save < 0 {
                Err(format!("IPersistFile::Save failed: 0x{hr_save:08X}"))
            } else {
                Ok(())
            }
        } else {
            Err(format!(
                "QueryInterface(IPersistFile) failed: 0x{hr_qi:08X}"
            ))
        };

        (vtbl.release)(sl_ptr);
        if should_uninit {
            CoUninitialize();
        }
        save_res
    }
}

#[cfg(not(windows))]
pub fn create_shortcut(
    _lnk_path: &Path,
    _target_exe: &Path,
    _args: &str,
    _working_dir: &Path,
    _description: &str,
) -> Result<(), String> {
    Ok(())
}

// === NATIVE WINDOWS 11 FOLDER PICKER (IFileOpenDialog + FOS_PICKFOLDERS) ===

#[cfg(windows)]
pub fn pick_folder_dialog(owner_hwnd: isize, title: &str) -> Option<PathBuf> {
    use std::ffi::c_void;
    use windows_sys::core::GUID;
    use windows_sys::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER,
        COINIT_APARTMENTTHREADED,
    };

    const CLSID_FILE_OPEN_DIALOG: GUID = GUID {
        data1: 0xDC1C5A9C,
        data2: 0xE88A,
        data3: 0x4DDE,
        data4: [0xA5, 0xA1, 0x60, 0xF8, 0x2A, 0x20, 0xAE, 0xF7],
    };
    const IID_IFILE_OPEN_DIALOG: GUID = GUID {
        data1: 0xD57C7288,
        data2: 0xD4AD,
        data3: 0x4768,
        data4: [0xBE, 0x02, 0x9D, 0x96, 0x95, 0x32, 0xD9, 0x60],
    };
    const FOS_PICKFOLDERS: u32 = 0x0000_0020;
    const FOS_FORCEFILESYSTEM: u32 = 0x0000_0040;
    const SIGDN_FILESYSPATH: u32 = 0x8005_8000;

    #[repr(C)]
    struct IFileOpenDialogVtbl {
        query_interface: *const c_void,
        add_ref: *const c_void,
        release: unsafe extern "system" fn(*mut c_void) -> u32,
        show: unsafe extern "system" fn(*mut c_void, isize) -> i32,
        set_file_types: *const c_void,
        set_file_type_index: *const c_void,
        get_file_type_index: *const c_void,
        advise: *const c_void,
        unadvise: *const c_void,
        set_options: unsafe extern "system" fn(*mut c_void, u32) -> i32,
        get_options: unsafe extern "system" fn(*mut c_void, *mut u32) -> i32,
        set_default_folder: *const c_void,
        set_folder: *const c_void,
        get_folder: *const c_void,
        get_current_selection: *const c_void,
        set_file_name: *const c_void,
        get_file_name: *const c_void,
        set_title: unsafe extern "system" fn(*mut c_void, *const u16) -> i32,
        set_ok_button_label: *const c_void,
        set_file_name_label: *const c_void,
        get_result: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32,
    }

    #[repr(C)]
    struct IShellItemVtbl {
        query_interface: *const c_void,
        add_ref: *const c_void,
        release: unsafe extern "system" fn(*mut c_void) -> u32,
        bind_to_handler: *const c_void,
        get_parent: *const c_void,
        get_display_name: unsafe extern "system" fn(*mut c_void, u32, *mut *mut u16) -> i32,
    }

    unsafe {
        let hr_init = CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
        let should_uninit = hr_init == 0 || hr_init == 1;

        let mut dlg_ptr: *mut c_void = std::ptr::null_mut();
        let hr = CoCreateInstance(
            &CLSID_FILE_OPEN_DIALOG,
            std::ptr::null_mut(),
            CLSCTX_INPROC_SERVER,
            &IID_IFILE_OPEN_DIALOG,
            &mut dlg_ptr,
        );
        if hr < 0 || dlg_ptr.is_null() {
            if should_uninit {
                CoUninitialize();
            }
            return None;
        }

        let vtbl = &*(*(dlg_ptr as *const *const IFileOpenDialogVtbl));
        let mut opts = 0u32;
        let _ = (vtbl.get_options)(dlg_ptr, &mut opts);
        let _ = (vtbl.set_options)(dlg_ptr, opts | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM);
        let title_w = wide_null(title);
        let _ = (vtbl.set_title)(dlg_ptr, title_w.as_ptr());

        let mut picked = None;
        if (vtbl.show)(dlg_ptr, owner_hwnd) >= 0 {
            let mut item_ptr: *mut c_void = std::ptr::null_mut();
            if (vtbl.get_result)(dlg_ptr, &mut item_ptr) >= 0 && !item_ptr.is_null() {
                let item_vtbl = &*(*(item_ptr as *const *const IShellItemVtbl));
                let mut psz: *mut u16 = std::ptr::null_mut();
                if (item_vtbl.get_display_name)(item_ptr, SIGDN_FILESYSPATH, &mut psz) >= 0
                    && !psz.is_null()
                {
                    let mut len = 0usize;
                    while *psz.add(len) != 0 {
                        len += 1;
                    }
                    let s = OsString::from_wide(std::slice::from_raw_parts(psz, len));
                    CoTaskMemFree(psz as *const c_void);
                    picked = Some(PathBuf::from(s));
                }
                (item_vtbl.release)(item_ptr);
            }
        }

        (vtbl.release)(dlg_ptr);
        if should_uninit {
            CoUninitialize();
        }
        picked
    }
}

#[cfg(not(windows))]
pub fn pick_folder_dialog(_owner_hwnd: isize, _title: &str) -> Option<PathBuf> {
    None
}

// === SHORTCUT PATHS & EXPLORER CONTEXT MENU ===

#[cfg(windows)]
fn known_folder_path(folder_id: &windows_sys::core::GUID) -> Option<PathBuf> {
    use windows_sys::Win32::System::Com::CoTaskMemFree;
    use windows_sys::Win32::UI::Shell::SHGetKnownFolderPath;

    unsafe {
        let mut psz: *mut u16 = std::ptr::null_mut();
        if SHGetKnownFolderPath(folder_id, 0, std::ptr::null_mut(), &mut psz) == 0 && !psz.is_null()
        {
            let mut len = 0usize;
            while *psz.add(len) != 0 {
                len += 1;
            }
            let s = OsString::from_wide(std::slice::from_raw_parts(psz, len));
            CoTaskMemFree(psz as *const _);
            Some(PathBuf::from(s))
        } else {
            None
        }
    }
}

#[cfg(windows)]
fn desktop_dir(scope: InstallScope) -> Option<PathBuf> {
    use windows_sys::Win32::UI::Shell::{FOLDERID_Desktop, FOLDERID_PublicDesktop};
    match scope {
        InstallScope::CurrentUser => known_folder_path(&FOLDERID_Desktop),
        InstallScope::AllUsers => known_folder_path(&FOLDERID_PublicDesktop),
    }
}

#[cfg(windows)]
fn start_menu_programs_dir(scope: InstallScope) -> Option<PathBuf> {
    use windows_sys::Win32::UI::Shell::{FOLDERID_CommonPrograms, FOLDERID_Programs};
    match scope {
        InstallScope::CurrentUser => known_folder_path(&FOLDERID_Programs),
        InstallScope::AllUsers => known_folder_path(&FOLDERID_CommonPrograms),
    }
}

#[cfg(not(windows))]
fn desktop_dir(_scope: InstallScope) -> Option<PathBuf> {
    None
}

#[cfg(not(windows))]
fn start_menu_programs_dir(_scope: InstallScope) -> Option<PathBuf> {
    None
}

const CTX_KEYS: [&str; 3] = [
    r"Software\Classes\Directory\shell\MinCleanScan",
    r"Software\Classes\Directory\Background\shell\MinCleanScan",
    r"Software\Classes\Drive\shell\MinCleanScan",
];

#[cfg(windows)]
pub fn register_explorer_context_menu(scope: InstallScope, exe_path: &Path, lang: Lang) {
    let root = scope_hkey(scope);
    let label = lang.t("Quét bằng MinClean", "Scan with MinClean");
    let exe_str = exe_path.to_string_lossy();
    let icon_val = format!("{exe_str},0");

    let entries = [
        (CTX_KEYS[0], format!("\"{exe_str}\" --scan \"%1\"")),
        (CTX_KEYS[1], format!("\"{exe_str}\" --scan \"%V\"")),
        (CTX_KEYS[2], format!("\"{exe_str}\" --scan \"%1\"")),
    ];

    for (key, cmd) in entries {
        let _ = reg_write_string(root, key, None, label);
        let _ = reg_write_string(root, key, Some("Icon"), &icon_val);
        let cmd_key = format!(r"{key}\command");
        let _ = reg_write_string(root, &cmd_key, None, &cmd);
    }
}

#[cfg(windows)]
pub fn unregister_explorer_context_menu(scope: InstallScope) {
    let root = scope_hkey(scope);
    for key in CTX_KEYS {
        reg_delete_tree(root, key);
    }
}

#[cfg(not(windows))]
pub fn register_explorer_context_menu(_scope: InstallScope, _exe_path: &Path, _lang: Lang) {}

#[cfg(not(windows))]
pub fn unregister_explorer_context_menu(_scope: InstallScope) {}

/// Synchronizes the user's chosen language into `%LOCALAPPDATA%\MinClean\settings.json`
/// without overwriting any existing preferences (exclusions, update checks, dev roots).
pub fn sync_app_language(lang: Lang) {
    let Some(local) = std::env::var_os("LOCALAPPDATA") else {
        return;
    };
    let dir = PathBuf::from(local).join("MinClean");
    let _ = fs::create_dir_all(&dir);
    let path = dir.join("settings.json");

    let mut obj = fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default();

    obj.insert(
        "lang".to_string(),
        serde_json::Value::String(lang.code().to_string()),
    );

    if let Ok(json) = serde_json::to_string_pretty(&serde_json::Value::Object(obj)) {
        let tmp = path.with_extension("json.tmp");
        if fs::write(&tmp, json).is_ok() {
            let _ = fs::rename(&tmp, &path);
        }
    }
}

// === FULL INSTALL & UNINSTALL PIPELINES ===

pub fn execute_install<F>(
    self_exe: &Path,
    trailer: &SfxTrailer,
    opts: &InstallOptions,
    silent_lock_wait: bool,
    mut on_progress: F,
) -> Result<(), String>
where
    F: FnMut(ProgressUpdate),
{
    let target_exe = opts.install_dir.join("MinClean.exe");
    let target_uninst = opts.install_dir.join("Uninstall.exe");

    // In silent auto-update (/S), wait up to 15s (30 × 500ms) for old MinClean.exe to exit
    if silent_lock_wait && target_exe.exists() {
        let mut unlocked = false;
        for _ in 0..30 {
            if find_running_minclean_pids(&target_exe).is_empty()
                && fs::OpenOptions::new().write(true).open(&target_exe).is_ok()
            {
                unlocked = true;
                break;
            }
            thread::sleep(Duration::from_millis(500));
        }
        if !unlocked {
            return Err("MinClean.exe remained locked after 15s silent wait".to_string());
        }
    }

    fs::create_dir_all(&opts.install_dir).map_err(|e| {
        format!(
            "Cannot create install directory {}: {e}",
            opts.install_dir.display()
        )
    })?;

    on_progress(ProgressUpdate {
        stage: InstallStage::Extracting,
        fraction: 0.05,
    });

    // Stage 1: Extract & BLAKE3-verify into temporary file next to destination
    let staged_exe = opts.install_dir.join("MinClean.exe.staging");
    let _ = fs::remove_file(&staged_exe);
    sfx::extract_payload_verified(self_exe, trailer, &staged_exe, |done, total| {
        let ratio = if total > 0 {
            (done as f32 / total as f32).clamp(0.0, 1.0)
        } else {
            0.5
        };
        on_progress(ProgressUpdate {
            stage: InstallStage::Extracting,
            fraction: 0.05 + ratio * 0.65,
        });
    })?;

    // Stage 2: Crash-safe atomic swap into MinClean.exe (with rollback) + stripped Uninstall.exe (~1 MB)
    on_progress(ProgressUpdate {
        stage: InstallStage::WritingFiles,
        fraction: 0.74,
    });

    let backup_exe = opts.install_dir.join("MinClean.exe.install_bak");
    let _ = fs::remove_file(&backup_exe);
    let had_old_exe = target_exe.exists();
    if had_old_exe {
        fs::rename(&target_exe, &backup_exe).map_err(|e| {
            let _ = fs::remove_file(&staged_exe);
            format!("Cannot replace MinClean.exe (file may be in use): {e}")
        })?;
    }
    if let Err(e) = fs::rename(&staged_exe, &target_exe) {
        if had_old_exe {
            let _ = fs::rename(&backup_exe, &target_exe);
        }
        let _ = fs::remove_file(&staged_exe);
        return Err(format!("Cannot install MinClean.exe (rolled back): {e}"));
    }
    if had_old_exe {
        let _ = fs::remove_file(&backup_exe);
    }

    let staged_uninst = opts.install_dir.join("Uninstall.exe.staging");
    sfx::write_stripped_uninstaller(self_exe, trailer, &staged_uninst)?;
    let backup_uninst = opts.install_dir.join("Uninstall.exe.install_bak");
    let _ = fs::remove_file(&backup_uninst);
    let had_old_uninst = target_uninst.exists();
    if had_old_uninst {
        let _ = fs::rename(&target_uninst, &backup_uninst);
    }
    if let Err(e) = fs::rename(&staged_uninst, &target_uninst) {
        if had_old_uninst {
            let _ = fs::rename(&backup_uninst, &target_uninst);
        }
        let _ = fs::remove_file(&staged_uninst);
        return Err(format!("Cannot install Uninstall.exe: {e}"));
    }
    if had_old_uninst {
        let _ = fs::remove_file(&backup_uninst);
    }

    on_progress(ProgressUpdate {
        stage: InstallStage::RegisteringWindows,
        fraction: 0.84,
    });

    // Stage 3: Registry Apps & Features, shortcuts, and Explorer context menu
    #[cfg(windows)]
    {
        let root = scope_hkey(opts.scope);
        let dir_str = opts.install_dir.to_string_lossy().into_owned();
        let exe_str = target_exe.to_string_lossy().into_owned();
        let uninst_str = target_uninst.to_string_lossy().into_owned();

        reg_write_string(root, r"Software\MinClean", Some("InstallDir"), &dir_str)?;
        reg_write_string(
            root,
            r"Software\MinClean",
            Some("InstallScope"),
            opts.scope.as_str(),
        )?;
        let _ = reg_write_dword(
            root,
            r"Software\MinClean",
            "CreateDesktopShortcut",
            u32::from(opts.desktop_shortcut),
        );
        let _ = reg_write_dword(
            root,
            r"Software\MinClean",
            "CreateStartMenuShortcut",
            u32::from(opts.start_menu_shortcut),
        );
        let _ = reg_write_dword(
            root,
            r"Software\MinClean",
            "RegisterContextMenu",
            u32::from(opts.context_menu),
        );

        let est_kb = ((trailer.uncompressed_size + trailer.payload_offset) / 1024) as u32;
        let uninst_key = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\MinClean";
        reg_write_string(
            root,
            uninst_key,
            Some("DisplayName"),
            "MinClean (Studio Aurora Native)",
        )?;
        reg_write_string(root, uninst_key, Some("Publisher"), "MinClean")?;
        reg_write_string(root, uninst_key, Some("DisplayVersion"), &trailer.version)?;
        reg_write_string(root, uninst_key, Some("InstallLocation"), &dir_str)?;
        let _ = reg_write_string(
            root,
            uninst_key,
            Some("DisplayIcon"),
            &format!("{exe_str},0"),
        );
        reg_write_string(
            root,
            uninst_key,
            Some("UninstallString"),
            &format!("\"{uninst_str}\""),
        )?;
        let _ = reg_write_string(
            root,
            uninst_key,
            Some("QuietUninstallString"),
            &format!("\"{uninst_str}\" /S"),
        );
        let _ = reg_write_dword(root, uninst_key, "EstimatedSize", est_kb);
        let _ = reg_write_dword(root, uninst_key, "NoModify", 1);
        let _ = reg_write_dword(root, uninst_key, "NoRepair", 1);
    }

    // Desktop shortcut
    if let Some(desk) = desktop_dir(opts.scope) {
        let lnk = desk.join("MinClean.lnk");
        if opts.desktop_shortcut {
            let _ = create_shortcut(
                &lnk,
                &target_exe,
                "",
                &opts.install_dir,
                "MinClean — Studio Aurora Disk Analyzer & Cleaner",
            );
        } else {
            let _ = fs::remove_file(&lnk);
        }
    }

    // Start Menu shortcuts
    if let Some(sm) = start_menu_programs_dir(opts.scope) {
        let folder = sm.join("MinClean");
        if opts.start_menu_shortcut {
            let _ = create_shortcut(
                &folder.join("MinClean.lnk"),
                &target_exe,
                "",
                &opts.install_dir,
                "MinClean — Studio Aurora Disk Analyzer & Cleaner",
            );
            let _ = create_shortcut(
                &folder.join("Uninstall MinClean.lnk"),
                &target_uninst,
                "",
                &opts.install_dir,
                "Uninstall MinClean",
            );
        } else {
            let _ = fs::remove_dir_all(&folder);
        }
    }

    // Explorer Context Menu
    if opts.context_menu {
        register_explorer_context_menu(opts.scope, &target_exe, opts.lang);
    } else {
        unregister_explorer_context_menu(opts.scope);
    }

    on_progress(ProgressUpdate {
        stage: InstallStage::SyncingSettings,
        fraction: 0.94,
    });

    // Only sync language in interactive install (avoid overwriting language on silent auto-update)
    if !silent_lock_wait {
        sync_app_language(opts.lang);
    }

    on_progress(ProgressUpdate {
        stage: InstallStage::Finished,
        fraction: 1.0,
    });
    Ok(())
}

pub fn launch_installed_app(install_dir: &Path) -> Result<(), String> {
    let exe = install_dir.join("MinClean.exe");
    Command::new(&exe)
        .current_dir(install_dir)
        .spawn()
        .map_err(|e| format!("Failed launching {}: {e}", exe.display()))?;
    Ok(())
}

/// Copies the running `Uninstall.exe` to `%TEMP%` and spawns it in `--uninstall-worker` mode
/// so `$INSTDIR\Uninstall.exe` can be deleted cleanly without a file lock.
pub fn spawn_self_deleting_uninstall_worker(
    install_dir: &Path,
    scope: InstallScope,
    purge_data: bool,
    silent: bool,
    lang: Lang,
) -> Result<std::process::Child, String> {
    let cur_exe = std::env::current_exe().map_err(|e| format!("Cannot locate uninstaller: {e}"))?;
    let temp_exe = std::env::temp_dir().join(format!("MinClean_Uninst_{}.exe", std::process::id()));
    fs::copy(&cur_exe, &temp_exe).map_err(|e| format!("Failed staging temp uninstaller: {e}"))?;

    let mut args = vec![
        "--uninstall-worker".to_string(),
        "--dir".to_string(),
        install_dir.to_string_lossy().into_owned(),
        "--scope".to_string(),
        scope.as_str().to_string(),
        "--purge-data".to_string(),
        if purge_data { "1" } else { "0" }.to_string(),
        "--lang".to_string(),
        lang.code().to_string(),
    ];
    if silent {
        args.push("/S".to_string());
    }

    Command::new(&temp_exe)
        .args(&args)
        .spawn()
        .map_err(|e| format!("Failed starting uninstall worker: {e}"))
}

/// Executes the actual file, shortcut, context menu, and Registry removal (runs from temp copy).
pub fn execute_uninstall_worker(
    install_dir: &Path,
    scope: InstallScope,
    purge_data: bool,
) -> Result<(), String> {
    let mut errors: Vec<String> = Vec::new();

    // Wait briefly for the parent Uninstall.exe inside install_dir to finish exiting
    let target_uninst = install_dir.join("Uninstall.exe");
    for _ in 0..20 {
        if !target_uninst.exists() || fs::remove_file(&target_uninst).is_ok() {
            break;
        }
        thread::sleep(Duration::from_millis(150));
    }

    let target_exe = install_dir.join("MinClean.exe");
    if !find_running_minclean_pids(&target_exe).is_empty() && !close_running_minclean(&target_exe) {
        errors.push("MinClean.exe is still running and could not be closed".to_string());
    }

    // Remove shortcuts
    if let Some(desk) = desktop_dir(scope) {
        let _ = fs::remove_file(desk.join("MinClean.lnk"));
    }
    if let Some(sm) = start_menu_programs_dir(scope) {
        let _ = fs::remove_dir_all(sm.join("MinClean"));
    }

    // Remove Explorer Context Menu & Registry entries
    unregister_explorer_context_menu(scope);
    #[cfg(windows)]
    {
        let root = scope_hkey(scope);
        reg_delete_tree(
            root,
            r"Software\Microsoft\Windows\CurrentVersion\Uninstall\MinClean",
        );
        reg_delete_tree(root, r"Software\MinClean");
        if reg_read_string(root, r"Software\MinClean", "InstallDir").is_some() {
            errors.push(
                "Failed removing Registry entries (Administrator rights required)".to_string(),
            );
        }
    }

    // Remove binaries & empty install directory
    if target_exe.exists() {
        if let Err(e) = fs::remove_file(&target_exe) {
            errors.push(format!("Cannot remove MinClean.exe: {e}"));
        }
    }
    if target_uninst.exists() {
        if let Err(e) = fs::remove_file(&target_uninst) {
            errors.push(format!("Cannot remove Uninstall.exe: {e}"));
        }
    }
    let _ = fs::remove_file(install_dir.join("MinClean.exe.old"));
    let _ = fs::remove_file(install_dir.join("MinClean.exe.install_bak"));
    let _ = fs::remove_file(install_dir.join("Uninstall.exe.install_bak"));
    let _ = fs::remove_dir(install_dir);

    // Optional user data removal (%LOCALAPPDATA%\MinClean)
    if purge_data {
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            let data_dir = PathBuf::from(local).join("MinClean");
            if data_dir.exists() {
                if let Err(e) = fs::remove_dir_all(&data_dir) {
                    errors.push(format!("Cannot purge user data: {e}"));
                }
            }
        }
    }

    if !errors.is_empty() {
        return Err(errors.join(" | "));
    }
    Ok(())
}

#[cfg(windows)]
pub fn schedule_temp_self_delete() {
    use std::os::windows::process::CommandExt;
    use windows_sys::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_DELAY_UNTIL_REBOOT};

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    if let Ok(cur) = std::env::current_exe() {
        let cur_w = wide_path(&cur);
        unsafe {
            let _ = MoveFileExW(
                cur_w.as_ptr(),
                std::ptr::null(),
                MOVEFILE_DELAY_UNTIL_REBOOT,
            );
        }
        let path_str = cur.to_string_lossy().replace('"', "");
        let cmd_str = format!("ping -n 2 127.0.0.1 >nul & del /f /q \"{path_str}\"");
        let _ = Command::new("cmd.exe")
            .args(["/C", &cmd_str])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }
}

#[cfg(not(windows))]
pub fn schedule_temp_self_delete() {}

pub fn format_size_short(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.1} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

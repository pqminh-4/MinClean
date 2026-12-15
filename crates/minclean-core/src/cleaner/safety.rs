use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::RwLock;
use std::time::{Duration, SystemTime};

static CUSTOM_EXCLUSIONS: RwLock<Vec<String>> = RwLock::new(Vec::new());

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeleteMode {
    RecycleBin,
    Permanent,
    DryRun,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanOutcome {
    pub items_removed: u64,
    pub bytes_reclaimed: u64,
    pub skipped_locked: u64,
    pub errors: Vec<String>,
}

/// Registers user-configured protected paths in the Safety Kernel.
pub fn set_custom_exclusions(paths: &[String]) {
    let normalized: Vec<String> = paths
        .iter()
        .map(|p| normalize_for_guard(Path::new(p)))
        .filter(|s| !s.is_empty())
        .collect();
    if let Ok(mut guard) = CUSTOM_EXCLUSIONS.write() {
        *guard = normalized;
    }
}

/// Human-readable summary of built-in immutable Safety Kernel protections.
pub fn protected_rules_summary() -> Vec<&'static str> {
    vec![
        "Drive roots (C:\\, D:\\, ...)",
        "%SystemRoot% (Windows, System32, SysWOW64, WinSxS, Boot, Servicing, SystemApps)",
        "Program Files / Program Files (x86) / ProgramData / Users / Recovery / SVI",
        "User profile roots (%USERPROFILE%, %APPDATA%, %LOCALAPPDATA%)",
        "VCS & Secrets (.git, .ssh, .gnupg, .env, .env.*, id_rsa, id_ed25519)",
    ]
}

/// Resolves relative paths, `.` and `..` segments without requiring the target to exist on disk.
#[cfg(windows)]
pub fn resolve_absolute_path(path: &Path) -> PathBuf {
    use std::ffi::OsString;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use windows_sys::Win32::Storage::FileSystem::GetFullPathNameW;

    let raw = path.to_string_lossy().replace('/', "\\");
    let stripped = raw.strip_prefix("\\\\?\\").unwrap_or(&raw);
    if stripped.is_empty() {
        return PathBuf::new();
    }
    let wide: Vec<u16> = std::ffi::OsStr::new(stripped)
        .encode_wide()
        .chain(Some(0))
        .collect();

    let needed = unsafe { GetFullPathNameW(wide.as_ptr(), 0, std::ptr::null_mut(), std::ptr::null_mut()) };
    if needed == 0 {
        return lexical_normalize(Path::new(stripped));
    }
    let mut buf = vec![0u16; needed as usize + 2];
    let written = unsafe {
        GetFullPathNameW(
            wide.as_ptr(),
            buf.len() as u32,
            buf.as_mut_ptr(),
            std::ptr::null_mut(),
        )
    };
    if written == 0 {
        return lexical_normalize(Path::new(stripped));
    }
    PathBuf::from(OsString::from_wide(&buf[..written as usize]))
}

#[cfg(not(windows))]
pub fn resolve_absolute_path(path: &Path) -> PathBuf {
    lexical_normalize(path)
}

fn lexical_normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Converts a Windows path into a normalized extended-length `\\?\` path to bypass the 260-char MAX_PATH limit.
pub fn to_extended_path(path: &Path) -> PathBuf {
    let raw = path.to_string_lossy();
    if raw.starts_with("\\\\?\\") || raw.starts_with("\\\\.\\") {
        return path.to_path_buf();
    }
    let abs = resolve_absolute_path(path);
    let s = abs.to_string_lossy().replace('/', "\\");
    if s.starts_with("\\\\?\\") || s.starts_with("\\\\.\\") {
        return PathBuf::from(s);
    }
    if let Some(unc_rest) = s.strip_prefix("\\\\") {
        // UNC path \\server\share -> \\?\UNC\server\share
        return PathBuf::from(format!("\\\\?\\UNC\\{unc_rest}"));
    }
    PathBuf::from(format!("\\\\?\\{s}"))
}

fn normalize_for_guard(path: &Path) -> String {
    let abs = resolve_absolute_path(path);
    let raw = abs.to_string_lossy().replace('/', "\\").to_ascii_lowercase();
    let stripped = raw.strip_prefix("\\\\?\\").unwrap_or(&raw);
    let stripped = stripped
        .strip_prefix("unc\\")
        .map(|r| format!("\\\\{r}"))
        .unwrap_or_else(|| stripped.to_string());
    stripped.trim_end_matches('\\').to_string()
}

/// Hardcoded Immutable Safety Blocklist — prevents accidental deletion of critical Windows,
/// user profile roots, Git repositories, SSH/environment secrets, or user custom exclusions.
pub fn assert_safe_to_delete(path: &Path) -> Result<(), String> {
    let norm = normalize_for_guard(path);
    if norm.is_empty() {
        return Err("Refusing to delete empty path".to_string());
    }

    // Block drive roots (e.g. "c:", "d:")
    if norm.len() == 2 && norm.ends_with(':') {
        return Err(format!(
            "Protected drive root cannot be deleted: {}",
            path.display()
        ));
    }

    let sys_drive = std::env::var("SystemDrive")
        .unwrap_or_else(|_| "C:".to_string())
        .trim_end_matches('\\')
        .to_ascii_lowercase();
    let sys_root = std::env::var("SystemRoot")
        .map(|v| normalize_for_guard(Path::new(&v)))
        .unwrap_or_else(|_| format!("{sys_drive}\\windows"));

    // Exact protected top-level OS & user roots (dynamically anchored to SystemDrive & SystemRoot!)
    let mut exact_protected = vec![
        sys_root.clone(),
        format!("{sys_drive}\\windows"),
        format!("{sys_drive}\\program files"),
        format!("{sys_drive}\\program files (x86)"),
        format!("{sys_drive}\\programdata"),
        format!("{sys_drive}\\users"),
        format!("{sys_drive}\\boot"),
        format!("{sys_drive}\\recovery"),
        format!("{sys_drive}\\system volume information"),
    ];

    for env_key in ["USERPROFILE", "APPDATA", "LOCALAPPDATA", "SystemRoot", "ProgramData"] {
        if let Ok(val) = std::env::var(env_key) {
            let n = normalize_for_guard(Path::new(&val));
            if !n.is_empty() {
                exact_protected.push(n);
            }
        }
    }

    if exact_protected.iter().any(|p| p == &norm) {
        return Err(format!(
            "Protected system or profile directory cannot be deleted: {}",
            path.display()
        ));
    }

    // Protected Windows critical subtrees (anchored to dynamic SystemRoot!)
    let forbidden_prefixes = [
        format!("{sys_root}\\system32"),
        format!("{sys_root}\\syswow64"),
        format!("{sys_root}\\winsxs"),
        format!("{sys_root}\\boot"),
        format!("{sys_root}\\servicing"),
        format!("{sys_root}\\systemapps"),
        format!("{sys_drive}\\system volume information"),
        format!("{sys_drive}\\recovery"),
    ];
    for prefix in &forbidden_prefixes {
        if &norm == prefix || norm.starts_with(&format!("{prefix}\\")) {
            return Err(format!(
                "Critical Windows OS path blocked by MinClean Safety Kernel: {}",
                path.display()
            ));
        }
    }

    // User-configured custom exclusions
    if let Ok(excl) = CUSTOM_EXCLUSIONS.read() {
        for protected in excl.iter() {
            if &norm == protected || norm.starts_with(&format!("{protected}\\")) {
                return Err(format!(
                    "Path blocked by user Safety Kernel exclusion: {}",
                    path.display()
                ));
            }
        }
    }

    // Protect Git history, SSH keys, and .env secrets
    let resolved = PathBuf::from(&norm);
    for comp in resolved.components() {
        let seg = comp.as_os_str().to_string_lossy().to_ascii_lowercase();
        if seg == ".git" || seg == ".ssh" || seg == ".gnupg" {
            return Err(format!(
                "Protected developer secret/VCS folder (.git / .ssh) blocked: {}",
                path.display()
            ));
        }
    }
    if let Some(fname) = resolved.file_name().and_then(|s| s.to_str()) {
        let fl = fname.to_ascii_lowercase();
        if fl == ".env" || fl.starts_with(".env.") || fl == "id_rsa" || fl == "id_ed25519" {
            return Err(format!(
                "Protected secret file blocked by Safety Kernel: {}",
                path.display()
            ));
        }
    }

    Ok(())
}

#[cfg(windows)]
fn clear_readonly_attribute(path: &Path) {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        GetFileAttributesW, SetFileAttributesW, FILE_ATTRIBUTE_READONLY, INVALID_FILE_ATTRIBUTES,
    };

    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    unsafe {
        let attrs = GetFileAttributesW(wide.as_ptr());
        if attrs != INVALID_FILE_ATTRIBUTES && (attrs & FILE_ATTRIBUTE_READONLY) != 0 {
            SetFileAttributesW(wide.as_ptr(), attrs & !FILE_ATTRIBUTE_READONLY);
        }
    }
}

#[cfg(not(windows))]
fn clear_readonly_attribute(_path: &Path) {}

/// Computes `(file_count, total_bytes)` of a file or directory without following symlinks/junctions.
pub fn measure_path(path: &Path) -> (u64, u64) {
    let ext = to_extended_path(path);
    let Ok(meta) = fs::symlink_metadata(&ext) else {
        return (0, 0);
    };
    if meta.file_type().is_symlink() {
        return (1, 0);
    }
    if meta.is_file() {
        return (1, meta.len());
    }
    if !meta.is_dir() {
        return (0, 0);
    }

    let files = AtomicU64::new(0);
    let bytes = AtomicU64::new(0);
    measure_dir_recursive(&ext, &files, &bytes, 0);
    (files.load(Ordering::Relaxed), bytes.load(Ordering::Relaxed))
}

fn measure_dir_recursive(dir: &Path, files: &AtomicU64, bytes: &AtomicU64, depth: usize) {
    if depth > 64 {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    let entries: Vec<_> = rd.flatten().collect();
    let iter = |entry: &fs::DirEntry| {
        let Ok(ft) = entry.file_type() else { return };
        if ft.is_symlink() {
            return;
        }
        if ft.is_dir() {
            measure_dir_recursive(&entry.path(), files, bytes, depth + 1);
        } else if ft.is_file() {
            if let Ok(md) = entry.metadata() {
                files.fetch_add(1, Ordering::Relaxed);
                bytes.fetch_add(md.len(), Ordering::Relaxed);
            }
        }
    };
    if depth < 2 && entries.len() >= 4 {
        entries.par_iter().for_each(iter);
    } else {
        entries.iter().for_each(iter);
    }
}

/// Parallel permanent unlink of a directory tree (handles deep `node_modules`, junctions & locked files).
fn permanent_remove_tree(path: &Path, out: &mut CleanOutcome) {
    let ext = to_extended_path(path);
    let Ok(meta) = fs::symlink_metadata(&ext) else {
        return;
    };

    if meta.file_type().is_symlink() {
        // Directory symlinks / NTFS junctions require `remove_dir` on Windows; file symlinks require `remove_file`.
        match fs::remove_dir(&ext).or_else(|_| fs::remove_file(&ext)) {
            Ok(_) => {
                out.items_removed += 1;
            }
            Err(e) => {
                out.skipped_locked += 1;
                out.errors.push(format!("{}: {e}", path.display()));
            }
        }
        return;
    }

    if meta.is_file() {
        let sz = meta.len();
        if meta.permissions().readonly() {
            clear_readonly_attribute(&ext);
        }
        match fs::remove_file(&ext) {
            Ok(_) => {
                out.items_removed += 1;
                out.bytes_reclaimed += sz;
            }
            Err(e) => {
                out.skipped_locked += 1;
                out.errors.push(format!("{}: {e}", path.display()));
            }
        }
        return;
    }

    if !meta.is_dir() {
        return;
    }

    let removed = AtomicU64::new(0);
    let bytes = AtomicU64::new(0);
    let locked = AtomicU64::new(0);

    fn unlink_dir_par(
        dir: &Path,
        removed: &AtomicU64,
        bytes: &AtomicU64,
        locked: &AtomicU64,
        depth: usize,
    ) {
        if depth > 96 {
            return;
        }
        let Ok(rd) = fs::read_dir(dir) else {
            locked.fetch_add(1, Ordering::Relaxed);
            return;
        };
        let entries: Vec<_> = rd.flatten().collect();

        let process = |entry: &fs::DirEntry| {
            let p = entry.path();
            let Ok(ft) = entry.file_type() else { return };
            if ft.is_symlink() {
                if fs::remove_dir(&p).or_else(|_| fs::remove_file(&p)).is_ok() {
                    removed.fetch_add(1, Ordering::Relaxed);
                } else {
                    locked.fetch_add(1, Ordering::Relaxed);
                }
                return;
            }
            if ft.is_dir() {
                unlink_dir_par(&p, removed, bytes, locked, depth + 1);
                let _ = fs::remove_dir(&p);
            } else {
                let sz = entry.metadata().map(|m| m.len()).unwrap_or(0);
                if let Ok(md) = entry.metadata() {
                    if md.permissions().readonly() {
                        clear_readonly_attribute(&p);
                    }
                }
                match fs::remove_file(&p) {
                    Ok(_) => {
                        removed.fetch_add(1, Ordering::Relaxed);
                        bytes.fetch_add(sz, Ordering::Relaxed);
                    }
                    Err(_) => {
                        locked.fetch_add(1, Ordering::Relaxed);
                    }
                }
            }
        };

        if depth < 3 && entries.len() >= 4 {
            entries.par_iter().for_each(process);
        } else {
            entries.iter().for_each(process);
        }
    }

    unlink_dir_par(&ext, &removed, &bytes, &locked, 0);

    let sub_removed = removed.load(Ordering::Relaxed);
    let sub_locked = locked.load(Ordering::Relaxed);

    if meta.permissions().readonly() {
        clear_readonly_attribute(&ext);
    }
    match fs::remove_dir(&ext) {
        Ok(_) => {
            out.items_removed += sub_removed.max(1);
        }
        Err(e) => {
            out.items_removed += sub_removed;
            if sub_locked == 0 {
                out.skipped_locked += 1;
                out.errors.push(format!("{}: {e}", path.display()));
            }
        }
    }

    out.bytes_reclaimed += bytes.load(Ordering::Relaxed);
    out.skipped_locked += sub_locked;
}

/// Safely deletes a file or entire folder (e.g. `node_modules` or selected Analyzer node).
pub fn delete_path_safe(path: &Path, mode: DeleteMode) -> Result<CleanOutcome, String> {
    assert_safe_to_delete(path)?;
    let ext = to_extended_path(path);
    if fs::symlink_metadata(&ext).is_err() {
        return Ok(CleanOutcome::default());
    }

    let mut out = CleanOutcome::default();
    match mode {
        DeleteMode::DryRun => {
            let (files, bytes) = measure_path(path);
            out.items_removed = files.max(1);
            out.bytes_reclaimed = bytes;
        }
        DeleteMode::RecycleBin => {
            let (files, bytes) = measure_path(path);
            let target = resolve_absolute_path(path);
            match trash::delete(&target) {
                Ok(_) => {
                    out.items_removed = files.max(1);
                    out.bytes_reclaimed = bytes;
                }
                Err(e) => {
                    out.skipped_locked += 1;
                    out.errors.push(format!("{}: {e}", path.display()));
                }
            }
        }
        DeleteMode::Permanent => {
            permanent_remove_tree(path, &mut out);
        }
    }
    Ok(out)
}

/// Safely cleans entries *inside* a cache directory while keeping the directory itself intact.
/// Optionally filters by minimum file age (`min_age_hours`) and filename prefix (`prefix_filter`).
pub fn clean_directory_contents(
    dir: &Path,
    mode: DeleteMode,
    min_age_hours: Option<u64>,
    prefix_filter: Option<&str>,
) -> Result<CleanOutcome, String> {
    let ext_dir = to_extended_path(dir);
    if fs::symlink_metadata(&ext_dir).is_err() {
        return Ok(CleanOutcome::default());
    }

    let cutoff = min_age_hours.map(|h| {
        SystemTime::now()
            .checked_sub(Duration::from_secs(h * 3600))
            .unwrap_or(SystemTime::UNIX_EPOCH)
    });

    let mut out = CleanOutcome::default();
    let rd = match fs::read_dir(&ext_dir) {
        Ok(r) => r,
        Err(e) => {
            out.skipped_locked += 1;
            out.errors.push(format!("{}: {e}", dir.display()));
            return Ok(out);
        }
    };

    let prefix_lower = prefix_filter.map(|p| p.to_ascii_lowercase());

    for entry in rd.flatten() {
        let p = entry.path();
        if let Some(ref pref) = prefix_lower {
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if !name.starts_with(pref.as_str()) {
                continue;
            }
        }
        if let Some(cut) = cutoff {
            if let Ok(md) = entry.metadata() {
                if let Ok(modified) = md.modified() {
                    if modified > cut {
                        continue;
                    }
                }
            }
        }

        if assert_safe_to_delete(&p).is_err() {
            continue;
        }

        match delete_path_safe(&p, mode) {
            Ok(sub) => {
                out.items_removed += sub.items_removed;
                out.bytes_reclaimed += sub.bytes_reclaimed;
                out.skipped_locked += sub.skipped_locked;
                out.errors.extend(sub.errors);
            }
            Err(e) => out.errors.push(e),
        }
    }

    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safety_kernel_blocks_critical_paths_and_traversal() {
        assert!(assert_safe_to_delete(Path::new("C:\\")).is_err());
        assert!(assert_safe_to_delete(Path::new("C:\\Windows\\System32")).is_err());
        assert!(assert_safe_to_delete(Path::new("C:\\Windows\\System32\\cmd.exe")).is_err());
        assert!(assert_safe_to_delete(Path::new("C:\\Temp\\..\\Windows\\System32\\cmd.exe")).is_err());
        assert!(assert_safe_to_delete(Path::new("C:\\Windows\\WinSxS\\abc")).is_err());
        assert!(assert_safe_to_delete(Path::new("D:\\Projects\\app\\.git")).is_err());
        assert!(assert_safe_to_delete(Path::new("D:\\Projects\\app\\.env")).is_err());
        assert!(assert_safe_to_delete(Path::new("D:\\Projects\\app\\node_modules")).is_ok());

        set_custom_exclusions(&["D:\\SecretVault".into()]);
        assert!(assert_safe_to_delete(Path::new("D:\\SecretVault\\doc.pdf")).is_err());
        set_custom_exclusions(&[]);
    }

    #[test]
    fn permanent_delete_cleans_temp_tree_and_empty_dir() {
        let tmp = tempfile::tempdir().unwrap();
        let nested = tmp.path().join("node_modules").join("pkg");
        fs::create_dir_all(&nested).unwrap();
        fs::write(nested.join("index.js"), vec![b'x'; 4096]).unwrap();

        let dry = delete_path_safe(&tmp.path().join("node_modules"), DeleteMode::DryRun).unwrap();
        assert_eq!(dry.bytes_reclaimed, 4096);
        assert!(nested.exists());

        let real =
            delete_path_safe(&tmp.path().join("node_modules"), DeleteMode::Permanent).unwrap();
        assert_eq!(real.bytes_reclaimed, 4096);
        assert!(!tmp.path().join("node_modules").exists());

        let empty = tmp.path().join("empty_dir");
        fs::create_dir_all(&empty).unwrap();
        let empty_out = delete_path_safe(&empty, DeleteMode::Permanent).unwrap();
        assert_eq!(empty_out.items_removed, 1);
        assert!(!empty.exists());
    }
}

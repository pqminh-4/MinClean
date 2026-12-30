use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, RwLock};
use std::time::{Duration, SystemTime};

static CUSTOM_EXCLUSIONS: RwLock<Vec<String>> = RwLock::new(Vec::new());

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeleteSafetyPolicy {
    /// Strict user-initiated deletion (Disk Analyzer, Dedup, Uninstaller): blocks `.git`/`.ssh`/`.gnupg`/`.env`
    /// both directly and anywhere inside descendants.
    StrictUserTree,
    /// Manifest-verified build artifact or package/system cache (`node_modules`, `target`, `.venv`,
    /// `%CARGO_HOME%\git\checkouts`, `%TEMP%`): still blocks OS paths, drive/UNC roots, profile roots,
    /// custom exclusions, and direct `.ssh`/`.gnupg`/real `.env`, while allowing nested `.git` checkouts.
    VerifiedCacheOrArtifact,
}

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

    let needed =
        unsafe { GetFullPathNameW(wide.as_ptr(), 0, std::ptr::null_mut(), std::ptr::null_mut()) };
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

/// Resolves 8.3 short paths and intermediate symlinks/junctions on Windows via
/// `GetFinalPathNameByHandleW` when the target (or its parent for a symlink) exists.
#[cfg(windows)]
fn resolve_final_existing_path(path: &Path) -> Option<PathBuf> {
    use std::ffi::OsString;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, GetFinalPathNameByHandleW, FILE_FLAG_BACKUP_SEMANTICS, FILE_SHARE_DELETE,
        FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };

    let ext = to_extended_path(path);
    let wide: Vec<u16> = ext.as_os_str().encode_wide().chain(Some(0)).collect();
    let handle = unsafe {
        CreateFileW(
            wide.as_ptr(),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS,
            std::ptr::null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE || handle.is_null() {
        return None;
    }

    let needed = unsafe { GetFinalPathNameByHandleW(handle, std::ptr::null_mut(), 0, 0) };
    if needed == 0 {
        unsafe { CloseHandle(handle) };
        return None;
    }
    let mut buf = vec![0u16; needed as usize + 2];
    let written =
        unsafe { GetFinalPathNameByHandleW(handle, buf.as_mut_ptr(), buf.len() as u32, 0) };
    unsafe { CloseHandle(handle) };
    if written == 0 {
        return None;
    }
    let len = (written as usize).min(buf.len());
    let actual_len = buf[..len].iter().position(|&c| c == 0).unwrap_or(len);
    Some(PathBuf::from(OsString::from_wide(&buf[..actual_len])))
}

#[cfg(not(windows))]
fn resolve_final_existing_path(_path: &Path) -> Option<PathBuf> {
    None
}

fn canonicalize_for_guard(path: &Path) -> PathBuf {
    let abs = resolve_absolute_path(path);
    let ext = to_extended_path(&abs);
    if let Ok(meta) = fs::symlink_metadata(&ext) {
        if meta.file_type().is_symlink() {
            // Do not resolve through a top-level symlink itself (deleting the link does not touch target),
            // but DO resolve its parent directory to catch intermediate junctions/8.3 names.
            if let (Some(parent), Some(fname)) = (abs.parent(), abs.file_name()) {
                if let Some(final_parent) = resolve_final_existing_path(parent) {
                    return final_parent.join(fname);
                }
            }
            return abs;
        }
        if let Some(final_path) = resolve_final_existing_path(&abs) {
            return final_path;
        }
    } else if let (Some(parent), Some(fname)) = (abs.parent(), abs.file_name()) {
        if let Some(final_parent) = resolve_final_existing_path(parent) {
            return final_parent.join(fname);
        }
    }
    abs
}

fn normalize_for_guard(path: &Path) -> String {
    let abs = canonicalize_for_guard(path);
    normalize_path_lexical(&abs)
}

fn normalize_path_lexical(path: &Path) -> String {
    let raw = path.to_string_lossy().replace('/', "\\").to_lowercase();
    let stripped = raw.strip_prefix("\\\\?\\").unwrap_or(&raw);
    let stripped = stripped
        .strip_prefix("unc\\")
        .map(|r| format!("\\\\{r}"))
        .unwrap_or_else(|| stripped.to_string());
    stripped.trim_end_matches('\\').to_string()
}

fn is_unc_root_or_share(norm: &str) -> bool {
    if let Some(rest) = norm.strip_prefix("\\\\") {
        let segs = rest.split('\\').filter(|s| !s.is_empty()).count();
        return segs <= 2;
    }
    false
}

fn is_protected_secret_dir_name(lower: &str) -> bool {
    matches!(lower, ".git" | ".ssh" | ".gnupg")
}

fn is_protected_credential_dir_name(lower: &str) -> bool {
    matches!(lower, ".ssh" | ".gnupg")
}

fn is_protected_secret_file_name(lower: &str) -> bool {
    if matches!(
        lower,
        ".env.example"
            | ".env.sample"
            | ".env.template"
            | ".env.defaults"
            | ".env.schema"
            | ".env.dist"
            | ".env.test"
    ) {
        return false;
    }
    lower == ".env" || lower.starts_with(".env.") || lower == "id_rsa" || lower == "id_ed25519"
}

/// Walks a real (non-symlink) directory tree to detect any nested `.git`/`.ssh`/`.gnupg`/`.env`
/// or `id_rsa`/`id_ed25519` secret before permitting parent deletion (applies uniformly to
/// Recycle Bin, Permanent Delete, and Dry-Run).
fn find_protected_descendant(dir: &Path) -> Option<PathBuf> {
    let ext = to_extended_path(dir);
    let Ok(meta) = fs::symlink_metadata(&ext) else {
        return None;
    };
    if !meta.is_dir() || meta.file_type().is_symlink() {
        return None;
    }

    let mut stack: Vec<(PathBuf, usize)> = vec![(ext, 0)];
    while let Some((cur, depth)) = stack.pop() {
        if depth > 64 {
            continue;
        }
        let Ok(rd) = fs::read_dir(&cur) else {
            continue;
        };
        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            let entry_path = entry.path();
            if is_protected_secret_dir_name(&name) || is_protected_secret_file_name(&name) {
                let display_clean = entry_path
                    .to_string_lossy()
                    .strip_prefix("\\\\?\\")
                    .map(PathBuf::from)
                    .unwrap_or(entry_path);
                return Some(display_clean);
            }
            if let Ok(ft) = entry.file_type() {
                if ft.is_dir() && !ft.is_symlink() {
                    stack.push((entry_path, depth + 1));
                }
            }
        }
    }
    None
}

/// Hardcoded Immutable Safety Blocklist — prevents accidental deletion of critical Windows,
/// user profile roots, UNC share roots, Git repositories, SSH/environment secrets, or user custom
/// exclusions (including deleting a parent directory that contains protected subtrees or secrets).
pub fn assert_safe_to_delete(path: &Path) -> Result<(), String> {
    assert_safe_to_delete_with_policy(path, DeleteSafetyPolicy::StrictUserTree)
}

pub fn assert_safe_to_delete_with_policy(
    path: &Path,
    policy: DeleteSafetyPolicy,
) -> Result<(), String> {
    let raw_lex = normalize_path_lexical(path);
    if raw_lex.is_empty() {
        return Err("Refusing to delete empty path".to_string());
    }
    if is_unc_root_or_share(&raw_lex) {
        return Err(format!(
            "Protected drive or network share root cannot be deleted: {}",
            path.display()
        ));
    }

    let norm = normalize_for_guard(path);
    if norm.is_empty() {
        return Err("Refusing to delete empty path".to_string());
    }

    // Block drive roots (e.g. "c:", "d:") and UNC share roots ("\\server", "\\server\share")
    if (norm.len() == 2 && norm.ends_with(':')) || is_unc_root_or_share(&norm) {
        return Err(format!(
            "Protected drive or network share root cannot be deleted: {}",
            path.display()
        ));
    }

    let sys_drive = std::env::var("SystemDrive")
        .unwrap_or_else(|_| "C:".to_string())
        .trim_end_matches('\\')
        .to_lowercase();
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

    for env_key in [
        "USERPROFILE",
        "APPDATA",
        "LOCALAPPDATA",
        "SystemRoot",
        "ProgramData",
    ] {
        if let Ok(val) = std::env::var(env_key) {
            let n = normalize_for_guard(Path::new(&val));
            if !n.is_empty() {
                exact_protected.push(n);
            }
        }
    }

    let norm_prefix = format!("{norm}\\");
    if exact_protected
        .iter()
        .any(|p| p == &norm || p.starts_with(&norm_prefix))
    {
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
        if &norm == prefix
            || norm.starts_with(&format!("{prefix}\\"))
            || prefix.starts_with(&norm_prefix)
        {
            return Err(format!(
                "Critical Windows OS path blocked by MinClean Safety Kernel: {}",
                path.display()
            ));
        }
    }

    // User-configured custom exclusions (block both descendants AND ancestors of excluded paths!)
    if let Ok(excl) = CUSTOM_EXCLUSIONS.read() {
        for protected in excl.iter() {
            if &norm == protected
                || norm.starts_with(&format!("{protected}\\"))
                || protected.starts_with(&norm_prefix)
            {
                return Err(format!(
                    "Path blocked by user Safety Kernel exclusion ({protected}): {}",
                    path.display()
                ));
            }
        }
    }

    // Protect Git history, SSH keys, and .env secrets (direct path or path segment)
    let resolved = PathBuf::from(&norm);
    for comp in resolved.components() {
        let seg = comp.as_os_str().to_string_lossy().to_lowercase();
        let blocked = match policy {
            DeleteSafetyPolicy::StrictUserTree => is_protected_secret_dir_name(&seg),
            DeleteSafetyPolicy::VerifiedCacheOrArtifact => is_protected_credential_dir_name(&seg),
        };
        if blocked {
            return Err(format!(
                "Protected developer secret/VCS folder (.git / .ssh) blocked: {}",
                path.display()
            ));
        }
    }
    if let Some(fname) = resolved.file_name().and_then(|s| s.to_str()) {
        let fl = fname.to_lowercase();
        if is_protected_secret_file_name(&fl) {
            return Err(format!(
                "Protected secret file blocked by Safety Kernel: {}",
                path.display()
            ));
        }
    }

    // Block deleting any parent directory that contains protected secrets/VCS inside it
    if policy == DeleteSafetyPolicy::StrictUserTree {
        if let Some(blocked_child) = find_protected_descendant(path) {
            return Err(format!(
                "Folder blocked by Safety Kernel because it contains protected item: {}",
                blocked_child.display()
            ));
        }
    }

    Ok(())
}

/// Pre-computed non-recursive guard context for high-throughput scans (Dedup Stage 1 & Cleaner
/// measurement) so we never re-read env vars, lock `CUSTOM_EXCLUSIONS`, or call `CreateFileW`
/// twice per file.
pub struct ShallowGuardContext {
    forbidden_prefixes: Vec<String>,
    custom_exclusions: Vec<String>,
}

impl Default for ShallowGuardContext {
    fn default() -> Self {
        Self::new()
    }
}

impl ShallowGuardContext {
    pub fn new() -> Self {
        let sys_drive = std::env::var("SystemDrive")
            .unwrap_or_else(|_| "C:".to_string())
            .trim_end_matches('\\')
            .to_lowercase();
        let sys_root = std::env::var("SystemRoot")
            .map(|v| normalize_for_guard(Path::new(&v)))
            .unwrap_or_else(|_| format!("{sys_drive}\\windows"));

        let forbidden_prefixes = vec![
            format!("{sys_root}\\system32"),
            format!("{sys_root}\\syswow64"),
            format!("{sys_root}\\winsxs"),
            format!("{sys_root}\\boot"),
            format!("{sys_root}\\servicing"),
            format!("{sys_root}\\systemapps"),
            format!("{sys_drive}\\system volume information"),
            format!("{sys_drive}\\recovery"),
        ];
        let custom_exclusions = CUSTOM_EXCLUSIONS
            .read()
            .map(|g| g.clone())
            .unwrap_or_default();

        Self {
            forbidden_prefixes,
            custom_exclusions,
        }
    }

    /// Canonicalizes a directory once (resolving junctions/8.3 names) into lowercase guard form.
    pub fn canonicalize_dir_norm(&self, dir: &Path) -> String {
        normalize_for_guard(dir)
    }

    /// Checks a normalized path string strictly in RAM without filesystem I/O.
    pub fn is_norm_protected(&self, norm: &str, check_vcs: bool) -> bool {
        if norm.is_empty() || (norm.len() == 2 && norm.ends_with(':')) || is_unc_root_or_share(norm)
        {
            return true;
        }
        for prefix in &self.forbidden_prefixes {
            if norm == prefix
                || (norm.len() > prefix.len()
                    && norm.starts_with(prefix)
                    && norm.as_bytes()[prefix.len()] == b'\\')
            {
                return true;
            }
        }
        for protected in &self.custom_exclusions {
            if norm == protected
                || (norm.len() > protected.len()
                    && norm.starts_with(protected)
                    && norm.as_bytes()[protected.len()] == b'\\')
            {
                return true;
            }
        }
        let resolved = Path::new(norm);
        for comp in resolved.components() {
            let seg = comp.as_os_str().to_string_lossy();
            let blocked = if check_vcs {
                is_protected_secret_dir_name(&seg)
            } else {
                is_protected_credential_dir_name(&seg)
            };
            if blocked {
                return true;
            }
        }
        if let Some(fname) = resolved.file_name().and_then(|s| s.to_str()) {
            if is_protected_secret_file_name(fname) {
                return true;
            }
        }
        false
    }

    /// Zero-handle in-RAM check for a direct child entry under an already-canonicalized directory.
    pub fn is_child_protected(
        &self,
        parent_norm: &str,
        child_name: &str,
        is_dir: bool,
        check_vcs: bool,
    ) -> bool {
        let lower_name = child_name.to_lowercase();
        if is_dir {
            let dir_blocked = if check_vcs {
                is_protected_secret_dir_name(&lower_name)
            } else {
                is_protected_credential_dir_name(&lower_name)
            };
            if dir_blocked {
                return true;
            }
        } else if is_protected_secret_file_name(&lower_name) {
            return true;
        }

        let child_norm = if parent_norm.is_empty() {
            lower_name
        } else {
            format!("{parent_norm}\\{lower_name}")
        };

        for prefix in &self.forbidden_prefixes {
            if child_norm == *prefix
                || (child_norm.len() > prefix.len()
                    && child_norm.starts_with(prefix)
                    && child_norm.as_bytes()[prefix.len()] == b'\\')
            {
                return true;
            }
        }
        for protected in &self.custom_exclusions {
            if child_norm == *protected
                || (child_norm.len() > protected.len()
                    && child_norm.starts_with(protected)
                    && child_norm.as_bytes()[protected.len()] == b'\\')
            {
                return true;
            }
        }
        false
    }
}

/// Fast non-recursive check whether a path itself (without walking descendants) falls inside
/// protected system subtrees, secret/VCS rules, or user custom exclusions.
pub fn is_path_protected_shallow(path: &Path) -> bool {
    let raw_lex = normalize_path_lexical(path);
    if raw_lex.is_empty() || is_unc_root_or_share(&raw_lex) {
        return true;
    }
    let ctx = ShallowGuardContext::new();
    let norm = ctx.canonicalize_dir_norm(path);
    ctx.is_norm_protected(&norm, true)
}

#[cfg(windows)]
pub(crate) fn clear_readonly_attribute(path: &Path) {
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
pub(crate) fn clear_readonly_attribute(_path: &Path) {}

/// Recursively verifies (without following symlinks) that `path` AND every nested descendant
/// inside it were last modified at or before `cutoff`. Prevents deleting an active `%TEMP%`
/// subfolder whose top-level `mtime` is old while inner session files are still being written.
pub(crate) fn is_entry_older_than_cutoff(path: &Path, cutoff: SystemTime) -> bool {
    let ext = to_extended_path(path);
    let Ok(meta) = fs::symlink_metadata(&ext) else {
        return false;
    };
    if let Ok(modified) = meta.modified() {
        if modified > cutoff {
            return false;
        }
    }
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return true;
    }

    let mut stack: Vec<(PathBuf, usize)> = vec![(ext, 0)];
    while let Some((cur, depth)) = stack.pop() {
        if depth > 32 {
            // Too deeply nested to safely confirm all children are stale
            return false;
        }
        let Ok(rd) = fs::read_dir(&cur) else {
            return false;
        };
        for entry in rd.flatten() {
            let child = entry.path();
            let Ok(md) = fs::symlink_metadata(&child) else {
                continue;
            };
            if let Ok(modified) = md.modified() {
                if modified > cutoff {
                    return false;
                }
            }
            if md.is_dir() && !md.file_type().is_symlink() {
                stack.push((child, depth + 1));
            }
        }
    }
    true
}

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
    let sample_errors: Mutex<Vec<String>> = Mutex::new(Vec::new());

    fn push_sample_err(errs: &Mutex<Vec<String>>, p: &Path, e: &std::io::Error) {
        if let Ok(mut guard) = errs.lock() {
            if guard.len() < 12 {
                let clean = p
                    .to_string_lossy()
                    .strip_prefix("\\\\?\\")
                    .map(str::to_string)
                    .unwrap_or_else(|| p.display().to_string());
                guard.push(format!("{clean}: {e}"));
            }
        }
    }

    fn unlink_dir_par(
        dir: &Path,
        removed: &AtomicU64,
        bytes: &AtomicU64,
        locked: &AtomicU64,
        sample_errors: &Mutex<Vec<String>>,
        depth: usize,
    ) {
        if depth > 96 {
            return;
        }
        let rd = match fs::read_dir(dir) {
            Ok(r) => r,
            Err(e) => {
                locked.fetch_add(1, Ordering::Relaxed);
                push_sample_err(sample_errors, dir, &e);
                return;
            }
        };
        let entries: Vec<_> = rd.flatten().collect();

        let process = |entry: &fs::DirEntry| {
            let p = entry.path();
            let Ok(ft) = entry.file_type() else { return };
            if ft.is_symlink() {
                if let Err(e) = fs::remove_dir(&p).or_else(|_| fs::remove_file(&p)) {
                    locked.fetch_add(1, Ordering::Relaxed);
                    push_sample_err(sample_errors, &p, &e);
                } else {
                    removed.fetch_add(1, Ordering::Relaxed);
                }
                return;
            }
            if ft.is_dir() {
                unlink_dir_par(&p, removed, bytes, locked, sample_errors, depth + 1);
                // Clear FILE_ATTRIBUTE_READONLY on subdirectories too (critical for Go GOMODCACHE!)
                clear_readonly_attribute(&p);
                if let Err(e) = fs::remove_dir(&p) {
                    locked.fetch_add(1, Ordering::Relaxed);
                    push_sample_err(sample_errors, &p, &e);
                }
            } else {
                let md = entry.metadata().ok();
                let sz = md.as_ref().map(|m| m.len()).unwrap_or(0);
                if md.as_ref().is_some_and(|m| m.permissions().readonly()) {
                    clear_readonly_attribute(&p);
                }
                match fs::remove_file(&p) {
                    Ok(_) => {
                        removed.fetch_add(1, Ordering::Relaxed);
                        bytes.fetch_add(sz, Ordering::Relaxed);
                    }
                    Err(e) => {
                        locked.fetch_add(1, Ordering::Relaxed);
                        push_sample_err(sample_errors, &p, &e);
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

    unlink_dir_par(&ext, &removed, &bytes, &locked, &sample_errors, 0);

    let sub_removed = removed.load(Ordering::Relaxed);
    let sub_locked = locked.load(Ordering::Relaxed);
    if let Ok(mut errs) = sample_errors.lock() {
        out.errors.append(&mut *errs);
    }

    clear_readonly_attribute(&ext);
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

fn delete_path_unchecked(path: &Path, mode: DeleteMode) -> CleanOutcome {
    let ext = to_extended_path(path);
    if fs::symlink_metadata(&ext).is_err() {
        return CleanOutcome::default();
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
    out
}

/// Safely deletes a file or entire folder using the strict Safety Kernel policy.
pub fn delete_path_safe(path: &Path, mode: DeleteMode) -> Result<CleanOutcome, String> {
    delete_path_safe_with_policy(path, mode, DeleteSafetyPolicy::StrictUserTree)
}

/// Safely deletes a file or folder under the specified `DeleteSafetyPolicy`.
pub fn delete_path_safe_with_policy(
    path: &Path,
    mode: DeleteMode,
    policy: DeleteSafetyPolicy,
) -> Result<CleanOutcome, String> {
    assert_safe_to_delete_with_policy(path, policy)?;
    Ok(delete_path_unchecked(path, mode))
}

/// Safely cleans entries *inside* a cache directory while keeping the directory itself intact.
/// Optionally filters by minimum file age (`min_age_hours`) and filename prefix (`prefix_filter`).
pub fn clean_directory_contents(
    dir: &Path,
    mode: DeleteMode,
    min_age_hours: Option<u64>,
    prefix_filter: Option<&str>,
) -> Result<CleanOutcome, String> {
    clean_directory_contents_with_policy(
        dir,
        mode,
        min_age_hours,
        prefix_filter,
        DeleteSafetyPolicy::StrictUserTree,
    )
}

pub fn clean_directory_contents_with_policy(
    dir: &Path,
    mode: DeleteMode,
    min_age_hours: Option<u64>,
    prefix_filter: Option<&str>,
    policy: DeleteSafetyPolicy,
) -> Result<CleanOutcome, String> {
    let ext_dir = to_extended_path(dir);
    let Ok(meta) = fs::symlink_metadata(&ext_dir) else {
        return Ok(CleanOutcome::default());
    };
    if meta.file_type().is_symlink() {
        return Err(format!(
            "Refusing to traverse symlink/junction directory: {}",
            dir.display()
        ));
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

    let prefix_lower = prefix_filter.map(|p| p.to_lowercase());

    for entry in rd.flatten() {
        let p = entry.path();
        if let Some(ref pref) = prefix_lower {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if !name.starts_with(pref.as_str()) {
                continue;
            }
        }
        if let Some(cut) = cutoff {
            if !is_entry_older_than_cutoff(&p, cut) {
                continue;
            }
        }

        if let Err(reason) = assert_safe_to_delete_with_policy(&p, policy) {
            out.skipped_locked += 1;
            if out.errors.len() < 12 {
                out.errors.push(reason);
            }
            continue;
        }

        let sub = delete_path_unchecked(&p, mode);
        out.items_removed += sub.items_removed;
        out.bytes_reclaimed += sub.bytes_reclaimed;
        out.skipped_locked += sub.skipped_locked;
        out.errors.extend(sub.errors);
    }

    Ok(out)
}

#[cfg(test)]
pub(crate) struct TestExclusionsGuard {
    _guard: std::sync::MutexGuard<'static, ()>,
}

#[cfg(test)]
impl Drop for TestExclusionsGuard {
    fn drop(&mut self) {
        set_custom_exclusions(&[]);
    }
}

#[cfg(test)]
pub(crate) fn lock_custom_exclusions_for_test() -> TestExclusionsGuard {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    set_custom_exclusions(&[]);
    TestExclusionsGuard { _guard: guard }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safety_kernel_blocks_critical_paths_and_traversal() {
        let _excl_guard = lock_custom_exclusions_for_test();
        assert!(assert_safe_to_delete(Path::new("C:\\")).is_err());
        assert!(assert_safe_to_delete(Path::new("C:\\Windows\\System32")).is_err());
        assert!(assert_safe_to_delete(Path::new("C:\\Windows\\System32\\cmd.exe")).is_err());
        assert!(
            assert_safe_to_delete(Path::new("C:\\Temp\\..\\Windows\\System32\\cmd.exe")).is_err()
        );
        assert!(assert_safe_to_delete(Path::new("C:\\Windows\\WinSxS\\abc")).is_err());
        assert!(assert_safe_to_delete(Path::new("D:\\Projects\\app\\.git")).is_err());
        assert!(assert_safe_to_delete(Path::new("D:\\Projects\\app\\.env")).is_err());
        assert!(assert_safe_to_delete(Path::new("D:\\Projects\\app\\node_modules")).is_ok());

        set_custom_exclusions(&["D:\\SecretVault".into()]);
        assert!(assert_safe_to_delete(Path::new("D:\\SecretVault\\doc.pdf")).is_err());
    }

    #[test]
    fn permanent_delete_cleans_temp_tree_and_empty_dir() {
        let _excl_guard = lock_custom_exclusions_for_test();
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

    #[test]
    fn safety_kernel_blocks_parent_dir_containing_secrets_vcs_or_custom_exclusions() {
        let _excl_guard = lock_custom_exclusions_for_test();
        let tmp = tempfile::tempdir().unwrap();

        // 1. Parent containing .git folder must be blocked for both DryRun and Permanent
        let repo_parent = tmp.path().join("my_repo_parent");
        fs::create_dir_all(repo_parent.join("sub").join(".git")).unwrap();
        let err_git = assert_safe_to_delete(&repo_parent).unwrap_err();
        assert!(err_git.contains(".git"), "unexpected error: {err_git}");
        assert!(delete_path_safe(&repo_parent, DeleteMode::DryRun).is_err());

        // 2. Parent containing .env.local secret file must be blocked
        let env_parent = tmp.path().join("env_parent");
        fs::create_dir_all(&env_parent).unwrap();
        fs::write(env_parent.join(".env.local"), "SECRET=1").unwrap();
        let err_env = assert_safe_to_delete(&env_parent).unwrap_err();
        assert!(
            err_env.contains(".env.local"),
            "unexpected error: {err_env}"
        );

        // 3. Parent containing SSH private key must be blocked
        let ssh_parent = tmp.path().join("ssh_parent");
        fs::create_dir_all(&ssh_parent).unwrap();
        fs::write(ssh_parent.join("id_ed25519"), "KEY").unwrap();
        assert!(assert_safe_to_delete(&ssh_parent).is_err());

        // 4. Parent containing a user custom exclusion must be blocked
        let excl_parent = tmp.path().join("work_root");
        let excl_child = excl_parent.join("important_docs");
        fs::create_dir_all(&excl_child).unwrap();
        set_custom_exclusions(&[excl_child.to_string_lossy().into_owned()]);
        let err_excl = assert_safe_to_delete(&excl_parent).unwrap_err();
        assert!(
            err_excl.to_lowercase().contains("important_docs"),
            "unexpected error: {err_excl}"
        );
    }

    #[test]
    fn safety_blocks_unc_roots_and_allows_env_example_and_verified_cache_git() {
        let _excl_guard = lock_custom_exclusions_for_test();
        assert!(assert_safe_to_delete(Path::new(r"\\fileserver\share")).is_err());
        assert!(assert_safe_to_delete(Path::new(r"\\fileserver")).is_err());
        assert!(is_path_protected_shallow(Path::new(r"\\fileserver\share")));

        // Vietnamese Unicode case-insensitive custom exclusion match
        set_custom_exclusions(&[r"D:\Đồ Án Quan Trọng".into()]);
        assert!(assert_safe_to_delete(Path::new(r"D:\đồ án quan trọng\report.docx")).is_err());
        set_custom_exclusions(&[]);

        // `.env.example` / `.env.sample` inside node_modules MUST NOT block deletion
        let tmp = tempfile::tempdir().unwrap();
        let nm = tmp.path().join("node_modules").join("dotenv");
        fs::create_dir_all(&nm).unwrap();
        fs::write(nm.join(".env.example"), "PORT=3000").unwrap();
        assert!(assert_safe_to_delete(&tmp.path().join("node_modules")).is_ok());

        // Verified cache policy allows cleaning Cargo git checkouts containing `.git`
        let cargo_git = tmp.path().join("checkouts").join("crate-abc");
        fs::create_dir_all(cargo_git.join(".git")).unwrap();
        fs::write(cargo_git.join("Cargo.toml"), "[package]").unwrap();
        assert!(assert_safe_to_delete(&cargo_git).is_err());
        let out = clean_directory_contents_with_policy(
            &tmp.path().join("checkouts"),
            DeleteMode::Permanent,
            None,
            None,
            DeleteSafetyPolicy::VerifiedCacheOrArtifact,
        )
        .unwrap();
        assert!(out.items_removed >= 1);
        assert!(!cargo_git.exists());
    }

    #[test]
    fn permanent_delete_clears_readonly_subdirectories_like_gomodcache() {
        let _excl_guard = lock_custom_exclusions_for_test();
        let tmp = tempfile::tempdir().unwrap();
        let ro_sub = tmp.path().join("mod").join("pkg@v1.0.0");
        fs::create_dir_all(&ro_sub).unwrap();
        let ro_file = ro_sub.join("go.mod");
        fs::write(&ro_file, "module example.com/pkg").unwrap();

        #[cfg(windows)]
        {
            use std::os::windows::ffi::OsStrExt;
            use windows_sys::Win32::Storage::FileSystem::{
                GetFileAttributesW, SetFileAttributesW, FILE_ATTRIBUTE_READONLY,
            };
            for target in [&ro_file, &ro_sub] {
                let w: Vec<u16> = target.as_os_str().encode_wide().chain(Some(0)).collect();
                unsafe {
                    let a = GetFileAttributesW(w.as_ptr());
                    SetFileAttributesW(w.as_ptr(), a | FILE_ATTRIBUTE_READONLY);
                }
            }
        }

        let out = delete_path_safe(&tmp.path().join("mod"), DeleteMode::Permanent).unwrap();
        assert_eq!(out.skipped_locked, 0, "errors: {:?}", out.errors);
        assert!(!tmp.path().join("mod").exists());
    }

    #[test]
    fn age_cutoff_checks_nested_temp_children_recursively() {
        let tmp = tempfile::tempdir().unwrap();
        let active_dir = tmp.path().join("session_app");
        let deep = active_dir.join("sub");
        fs::create_dir_all(&deep).unwrap();
        fs::write(deep.join("fresh.tmp"), b"live").unwrap();

        // Cutoff 1 hour in the past: freshly created nested file must protect the directory
        let past_cutoff = SystemTime::now() - Duration::from_secs(3600);
        assert!(!is_entry_older_than_cutoff(&active_dir, past_cutoff));

        // Cutoff 1 hour in the future: everything inside is older than cutoff
        let future_cutoff = SystemTime::now() + Duration::from_secs(3600);
        assert!(is_entry_older_than_cutoff(&active_dir, future_cutoff));
    }
}

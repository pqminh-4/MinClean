use super::arena::{
    FileArena, ScanMode, FLAG_COMPRESSED, FLAG_DIR, FLAG_HIDDEN, FLAG_REPARSE, FLAG_SPARSE,
    FLAG_SYSTEM,
};
use super::ScanProgress;
use crate::platform::query_volume_cluster_size;
use rayon::prelude::*;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Instant;

#[derive(Debug)]
struct RawEntry {
    name: String,
    flags: u16,
    logical_size: u64,
    allocated_size: u64,
    modified_ts: i64,
}

/// Converts a Windows directory path (local, forward-slash, or UNC `\\server\share`) into a valid
/// extended-length Win32 search pattern (`\\?\C:\dir\*` or `\\?\UNC\server\share\*`).
pub fn format_extended_search_pattern(dir_path: &str) -> String {
    let clean = dir_path.trim().replace('/', "\\");
    let clean = clean.trim_end_matches('\\');
    if clean.starts_with("\\\\?\\") {
        format!("{clean}\\*")
    } else if let Some(unc_rest) = clean.strip_prefix("\\\\") {
        format!("\\\\?\\UNC\\{unc_rest}\\*")
    } else {
        format!("\\\\?\\{clean}\\*")
    }
}

#[cfg(windows)]
fn query_real_compressed_file_size(ext_dir_prefix: &str, name: &str) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::GetLastError;
    use windows_sys::Win32::Storage::FileSystem::{GetCompressedFileSizeW, INVALID_FILE_SIZE};

    let full = format!("{ext_dir_prefix}{name}");
    let wide: Vec<u16> = std::ffi::OsStr::new(&full)
        .encode_wide()
        .chain(Some(0))
        .collect();
    let mut high: u32 = 0;
    let low = unsafe { GetCompressedFileSizeW(wide.as_ptr(), &mut high) };
    if low == INVALID_FILE_SIZE && unsafe { GetLastError() } != 0 {
        return None;
    }
    Some(((high as u64) << 32) | (low as u64))
}

#[cfg(windows)]
fn read_dir_win32(dir_path: &str, cluster_size: u64) -> Vec<RawEntry> {
    use std::ffi::OsString;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::Storage::FileSystem::{
        FindClose, FindExInfoBasic, FindExSearchNameMatch, FindFirstFileExW, FindNextFileW,
        FILE_ATTRIBUTE_COMPRESSED, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_HIDDEN,
        FILE_ATTRIBUTE_REPARSE_POINT, FILE_ATTRIBUTE_SPARSE_FILE, FILE_ATTRIBUTE_SYSTEM,
        FIND_FIRST_EX_LARGE_FETCH, WIN32_FIND_DATAW,
    };

    let search_pattern = format_extended_search_pattern(dir_path);
    let ext_dir_prefix = search_pattern.strip_suffix('*').unwrap_or(&search_pattern);
    let pattern_w: Vec<u16> = std::ffi::OsStr::new(&search_pattern)
        .encode_wide()
        .chain(Some(0))
        .collect();

    let mut data: WIN32_FIND_DATAW = unsafe { std::mem::zeroed() };
    let handle = unsafe {
        FindFirstFileExW(
            pattern_w.as_ptr(),
            FindExInfoBasic,
            &mut data as *mut _ as *mut _,
            FindExSearchNameMatch,
            std::ptr::null(),
            FIND_FIRST_EX_LARGE_FETCH,
        )
    };

    if handle == INVALID_HANDLE_VALUE || handle.is_null() {
        return Vec::new();
    }

    let mut out = Vec::with_capacity(32);
    loop {
        let name_len = data
            .cFileName
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(data.cFileName.len());
        let name = OsString::from_wide(&data.cFileName[..name_len])
            .to_string_lossy()
            .into_owned();

        if name != "." && name != ".." {
            let attr = data.dwFileAttributes;
            let mut flags = 0u16;
            if (attr & FILE_ATTRIBUTE_DIRECTORY) != 0 {
                flags |= FLAG_DIR;
            }
            if (attr & FILE_ATTRIBUTE_HIDDEN) != 0 {
                flags |= FLAG_HIDDEN;
            }
            if (attr & FILE_ATTRIBUTE_SYSTEM) != 0 {
                flags |= FLAG_SYSTEM;
            }
            if (attr & FILE_ATTRIBUTE_COMPRESSED) != 0 {
                flags |= FLAG_COMPRESSED;
            }
            if (attr & FILE_ATTRIBUTE_SPARSE_FILE) != 0 {
                flags |= FLAG_SPARSE;
            }
            if (attr & FILE_ATTRIBUTE_REPARSE_POINT) != 0 {
                flags |= FLAG_REPARSE;
            }

            let logical_size = if (flags & FLAG_DIR) != 0 {
                0
            } else {
                ((data.nFileSizeHigh as u64) << 32) | (data.nFileSizeLow as u64)
            };

            let allocated_size = if logical_size == 0 {
                0
            } else if (flags & (FLAG_SPARSE | FLAG_COMPRESSED)) != 0 {
                // Query real on-disk physical allocation so sparse VHDX & CompactOS files never inflate size
                query_real_compressed_file_size(ext_dir_prefix, &name)
                    .unwrap_or_else(|| logical_size.div_ceil(cluster_size) * cluster_size)
            } else {
                logical_size.div_ceil(cluster_size) * cluster_size
            };

            let ft = ((data.ftLastWriteTime.dwHighDateTime as u64) << 32)
                | (data.ftLastWriteTime.dwLowDateTime as u64);
            let modified_ts = (ft / 10_000_000).saturating_sub(11_644_473_600) as i64;

            out.push(RawEntry {
                name,
                flags,
                logical_size,
                allocated_size,
                modified_ts,
            });
        }

        if unsafe { FindNextFileW(handle, &mut data) } == 0 {
            break;
        }
    }

    unsafe { FindClose(handle) };
    out
}

#[cfg(not(windows))]
fn read_dir_win32(dir_path: &str, cluster_size: u64) -> Vec<RawEntry> {
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir_path) {
        for e in rd.flatten() {
            if let Ok(md) = e.metadata() {
                let is_dir = md.is_dir();
                let logical_size = if is_dir { 0 } else { md.len() };
                let allocated_size = if logical_size == 0 {
                    0
                } else {
                    logical_size.div_ceil(cluster_size) * cluster_size
                };
                out.push(RawEntry {
                    name: e.file_name().to_string_lossy().into_owned(),
                    flags: if is_dir { FLAG_DIR } else { 0 },
                    logical_size,
                    allocated_size,
                    modified_ts: 0,
                });
            }
        }
    }
    out
}

#[cfg(windows)]
fn query_drive_used_bytes(root_path: &str) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

    let clean = root_path.trim().replace('/', "\\");
    let trimmed = clean.trim_end_matches('\\');
    if trimmed.len() != 2 || !trimmed.ends_with(':') {
        return None;
    }
    let root = format!("{trimmed}\\");
    let root_w: Vec<u16> = std::ffi::OsStr::new(&root)
        .encode_wide()
        .chain(Some(0))
        .collect();
    let mut avail = 0u64;
    let mut total = 0u64;
    let mut free = 0u64;
    let ok = unsafe { GetDiskFreeSpaceExW(root_w.as_ptr(), &mut avail, &mut total, &mut free) };
    if ok != 0 && total > free {
        Some(total - free)
    } else {
        None
    }
}

#[cfg(not(windows))]
fn query_drive_used_bytes(_root_path: &str) -> Option<u64> {
    None
}

/// Breadth-first wave parallel scanner using Win32 `FindFirstFileExW` (`FIND_FIRST_EX_LARGE_FETCH`).
/// Works without Administrator rights, on individual subfolders, exFAT/FAT32, and UNC network shares.
pub fn scan_parallel_fallback<F>(
    root_path: &str,
    cancel: &Arc<AtomicBool>,
    mut on_progress: F,
) -> Result<FileArena, String>
where
    F: FnMut(ScanProgress),
{
    let started = Instant::now();
    let cluster_size = query_volume_cluster_size(root_path).max(512);
    let est_drive_used = query_drive_used_bytes(root_path);
    let mut arena = FileArena::with_capacity(root_path.to_string(), ScanMode::Win32Parallel, 65536);

    let files_seen = AtomicU64::new(0);
    let bytes_seen = AtomicU64::new(0);
    let mut frontier: Vec<(u32, String)> = vec![(0, arena.full_path(0))];
    let mut last_emit = Instant::now();

    on_progress(ScanProgress {
        scan_mode: ScanMode::Win32Parallel,
        phase: "walking".to_string(),
        percent: 2.0,
        files_scanned: 0,
        bytes_scanned: 0,
        elapsed_ms: 0,
    });

    while !frontier.is_empty() {
        if cancel.load(Ordering::Relaxed) {
            return Err("Scan cancelled".to_string());
        }

        let batch_results: Vec<(u32, String, Vec<RawEntry>)> = frontier
            .into_par_iter()
            .filter_map(|(parent_id, dir_path)| {
                if cancel.load(Ordering::Relaxed) {
                    return None;
                }
                let entries = read_dir_win32(&dir_path, cluster_size);
                let mut f_inc = 0u64;
                let mut b_inc = 0u64;
                for e in &entries {
                    if (e.flags & FLAG_DIR) == 0 {
                        f_inc += 1;
                        b_inc += e.allocated_size;
                    }
                }
                files_seen.fetch_add(f_inc, Ordering::Relaxed);
                bytes_seen.fetch_add(b_inc, Ordering::Relaxed);
                Some((parent_id, dir_path, entries))
            })
            .collect();

        let mut next_frontier = Vec::with_capacity(batch_results.len() * 2);

        for (parent_id, dir_path, entries) in batch_results {
            let base = dir_path.trim_end_matches('\\');
            for e in entries {
                let is_dir = (e.flags & FLAG_DIR) != 0;
                let is_reparse = (e.flags & FLAG_REPARSE) != 0;
                let child_id = arena.add_node(
                    parent_id,
                    &e.name,
                    e.flags,
                    e.logical_size,
                    e.allocated_size,
                    e.modified_ts,
                    1,
                );
                if is_dir && !is_reparse {
                    next_frontier.push((child_id, format!("{base}\\{}", e.name)));
                }
            }
        }

        frontier = next_frontier;

        if last_emit.elapsed().as_millis() >= 60 {
            let f_cur = files_seen.load(Ordering::Relaxed);
            let b_cur = bytes_seen.load(Ordering::Relaxed);
            let pct = if let Some(used) = est_drive_used {
                ((b_cur as f64 / used.max(1) as f64) * 90.0).clamp(3.0, 92.0) as f32
            } else {
                // Smooth asymptotic indicator for arbitrary subfolders whose total size is unknown upfront
                ((1.0 - 1.0 / (1.0 + f_cur as f64 / 20_000.0)) * 90.0).clamp(3.0, 90.0) as f32
            };
            on_progress(ScanProgress {
                scan_mode: ScanMode::Win32Parallel,
                phase: "walking".to_string(),
                percent: pct,
                files_scanned: f_cur,
                bytes_scanned: b_cur,
                elapsed_ms: started.elapsed().as_millis() as u64,
            });
            last_emit = Instant::now();
        }
    }

    if cancel.load(Ordering::Relaxed) {
        return Err("Scan cancelled".to_string());
    }

    on_progress(ScanProgress {
        scan_mode: ScanMode::Win32Parallel,
        phase: "building_tree".to_string(),
        percent: 95.0,
        files_scanned: files_seen.load(Ordering::Relaxed),
        bytes_scanned: bytes_seen.load(Ordering::Relaxed),
        elapsed_ms: started.elapsed().as_millis() as u64,
    });

    arena.finalize(started.elapsed().as_millis() as u64);
    Ok(arena)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_unc_and_forward_slash_extended_paths() {
        assert_eq!(
            format_extended_search_pattern("C:/Projects/App/"),
            "\\\\?\\C:\\Projects\\App\\*"
        );
        assert_eq!(
            format_extended_search_pattern("\\\\fileserver\\share\\docs"),
            "\\\\?\\UNC\\fileserver\\share\\docs\\*"
        );
        assert_eq!(
            format_extended_search_pattern("\\\\?\\D:\\Data\\"),
            "\\\\?\\D:\\Data\\*"
        );
    }
}

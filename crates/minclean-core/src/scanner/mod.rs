pub mod arena;
pub mod fallback;
pub mod layout;
pub mod mft;

use crate::platform::is_elevated;
use arena::{FileArena, ScanMode};
use serde::{Deserialize, Serialize};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanProgress {
    pub scan_mode: ScanMode,
    pub phase: String,
    pub percent: f32,
    pub files_scanned: u64,
    pub bytes_scanned: u64,
    pub elapsed_ms: u64,
}

#[cfg(windows)]
fn is_drive_ntfs(letter_upper: &str) -> bool {
    use std::ffi::OsString;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use windows_sys::Win32::Storage::FileSystem::GetVolumeInformationW;

    let root = format!("{letter_upper}\\");
    let root_w: Vec<u16> = std::ffi::OsStr::new(&root)
        .encode_wide()
        .chain(Some(0))
        .collect();
    let mut fs_buf = [0u16; 65];
    let ok = unsafe {
        GetVolumeInformationW(
            root_w.as_ptr(),
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            fs_buf.as_mut_ptr(),
            fs_buf.len() as u32,
        )
    };
    if ok == 0 {
        return false;
    }
    let len = fs_buf.iter().position(|&c| c == 0).unwrap_or(fs_buf.len());
    OsString::from_wide(&fs_buf[..len])
        .to_string_lossy()
        .eq_ignore_ascii_case("NTFS")
}

#[cfg(not(windows))]
fn is_drive_ntfs(_letter_upper: &str) -> bool {
    false
}

/// Checks if a target path is a drive root (e.g., `"C:"` or `"C:\\"`) on an NTFS volume
/// directly via `GetVolumeInformationW` without enumerating unrelated network drives.
fn extract_ntfs_drive_root(path: &str) -> Option<String> {
    let trimmed = path.trim().replace('/', "\\");
    let trimmed = trimmed.trim_end_matches('\\');
    if trimmed.len() == 2 && trimmed.ends_with(':') {
        let upper = trimmed.to_uppercase();
        if is_drive_ntfs(&upper) {
            return Some(upper);
        }
    }
    None
}

/// Hybrid scan dispatcher:
/// - If targeting an NTFS drive root AND elevated as Administrator -> uses 1-2s raw NTFS `$MFT` engine.
/// - Otherwise (non-admin, subfolder, exFAT/FAT32, network share) -> uses parallel Win32 `FindFirstFileExW`.
/// - If MFT scan fails unexpectedly, gracefully falls back and records `arena.fallback_reason`.
pub fn scan_target<F>(
    target_path: &str,
    cancel: &Arc<AtomicBool>,
    mut on_progress: F,
) -> Result<FileArena, String>
where
    F: FnMut(ScanProgress),
{
    let mut mft_err: Option<String> = None;

    if is_elevated() {
        if let Some(drive_letter) = extract_ntfs_drive_root(target_path) {
            match mft::scan_ntfs_mft(&drive_letter, cancel, &mut on_progress) {
                Ok(arena) => return Ok(arena),
                Err(err) if err.contains("cancelled") => return Err(err),
                Err(err) => {
                    mft_err = Some(err);
                }
            }
        }
    }

    let mut arena = fallback::scan_parallel_fallback(target_path, cancel, on_progress)?;
    arena.fallback_reason = mft_err;
    Ok(arena)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn fallback_scans_real_directory_fast() {
        let cancel = Arc::new(AtomicBool::new(false));
        let manifest_dir = env!("CARGO_MANIFEST_DIR");
        let arena = fallback::scan_parallel_fallback(manifest_dir, &cancel, |_| {}).unwrap();
        let sum = arena.summary();
        assert!(sum.total_files > 0);
        assert!(sum.total_allocated_bytes > 0);
    }

    #[test]
    fn bench_large_arena_rollup_and_treemap() {
        let t0 = Instant::now();
        let mut arena = FileArena::with_capacity("C:\\".into(), ScanMode::NtfsMft, 100_050);
        for d in 0..50 {
            let dir_id = arena.add_node(
                0,
                &format!("dir_{d}"),
                arena::FLAG_DIR,
                0,
                0,
                1_700_000_000,
                1,
            );
            for f in 0..2000 {
                let sz = ((d * 2000 + f + 1) as u64) * 4096;
                arena.add_node(dir_id, &format!("file_{f}.rs"), 0, sz, sz, 1_700_000_000, 1);
            }
        }
        let t_build = t0.elapsed();
        let t1 = Instant::now();
        arena.finalize(t_build.as_millis() as u64);
        let t_finalize = t1.elapsed();
        let t2 = Instant::now();
        let rects = layout::compute_treemap(&arena, 0, 1280.0, 720.0, 3, false, 3500);
        let t_layout = t2.elapsed();
        println!(
            "100k nodes: build={:?}, finalize={:?}, treemap({} rects)={:?}",
            t_build,
            t_finalize,
            rects.len(),
            t_layout
        );
        assert_eq!(arena.nodes[0].desc_files, 100_000);
        assert!(!rects.is_empty());
    }
}

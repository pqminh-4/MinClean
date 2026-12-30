use crate::cleaner::safety::{
    assert_safe_to_delete, clear_readonly_attribute, delete_path_safe, resolve_absolute_path,
    to_extended_path, CleanOutcome, DeleteMode, ShallowGuardContext,
};
use ahash::{AHashMap, AHashSet};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Instant, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DedupProgress {
    pub stage: u8, // 1=Size, 2=PreHash, 3=FullBlake3, 4=Done
    pub phase: String,
    pub files_total: u64,
    pub files_processed: u64,
    pub size_candidates: u64,
    pub prehash_candidates: u64,
    pub groups_found: u64,
    pub elapsed_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateFileDto {
    pub path: String,
    pub name: String,
    pub dir: String,
    pub modified_ts: i64,
    pub volume_letter: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateGroupDto {
    pub hash: String,
    pub file_size: u64,
    pub wasted_bytes: u64,
    pub files: Vec<DuplicateFileDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DedupResultDto {
    pub elapsed_ms: u64,
    pub files_scanned: u64,
    pub size_candidates: u64,
    pub prehash_candidates: u64,
    pub total_wasted_bytes: u64,
    pub groups: Vec<DuplicateGroupDto>,
}

#[derive(Debug, Clone)]
struct CandidateFile {
    path: PathBuf,
    size: u64,
    modified_ts: i64,
}

#[cfg(windows)]
fn file_identity_key(path: &Path) -> Option<(u32, u64)> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
    };

    let f = File::open(to_extended_path(path)).ok()?;
    let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    let ok = unsafe { GetFileInformationByHandle(f.as_raw_handle() as _, &mut info) };
    if ok == 0 {
        return None;
    }
    let idx = ((info.nFileIndexHigh as u64) << 32) | (info.nFileIndexLow as u64);
    Some((info.dwVolumeSerialNumber, idx))
}

#[cfg(not(windows))]
fn file_identity_key(_path: &Path) -> Option<(u32, u64)> {
    None
}

/// Removes duplicate and nested roots (e.g., if both `D:\` and `D:\Downloads` are passed, keeps `D:\`).
fn deduplicate_roots(roots: &[String]) -> Vec<PathBuf> {
    let mut normalized: Vec<(String, PathBuf)> = roots
        .iter()
        .map(|r| resolve_absolute_path(Path::new(r)))
        .filter(|p| p.exists())
        .map(|p| {
            let key = p
                .to_string_lossy()
                .replace('/', "\\")
                .trim_end_matches('\\')
                .to_lowercase();
            (key, p)
        })
        .collect();
    normalized.sort_by_key(|(k, _)| k.len());

    let mut kept: Vec<(String, PathBuf)> = Vec::new();
    for (key, pb) in normalized {
        let already_covered = kept
            .iter()
            .any(|(parent_k, _)| key == *parent_k || key.starts_with(&format!("{parent_k}\\")));
        if !already_covered {
            kept.push((key, pb));
        }
    }
    kept.into_iter().map(|(_, p)| p).collect()
}

fn collect_files_recursive<F>(
    roots: &[String],
    min_size_bytes: u64,
    cancel: &Arc<AtomicBool>,
    started: Instant,
    on_progress: &Mutex<F>,
) -> Result<Vec<CandidateFile>, String>
where
    F: FnMut(DedupProgress) + Send,
{
    let guard = ShallowGuardContext::new();
    let mut stack: Vec<PathBuf> = deduplicate_roots(roots);
    let mut out = Vec::with_capacity(4096);
    let mut last_emit = Instant::now();

    while let Some(dir) = stack.pop() {
        if cancel.load(Ordering::Relaxed) {
            return Err("Duplicate scan cancelled".to_string());
        }
        let dir_norm = guard.canonicalize_dir_norm(&dir);
        if guard.is_norm_protected(&dir_norm, true) {
            continue;
        }
        let Ok(rd) = fs::read_dir(to_extended_path(&dir)) else {
            continue;
        };
        for entry in rd.flatten() {
            let Ok(ft) = entry.file_type() else { continue };
            if ft.is_symlink() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            let lower = name.to_lowercase();
            if ft.is_dir() {
                if matches!(
                    lower.as_str(),
                    ".git"
                        | ".ssh"
                        | ".gnupg"
                        | "$recycle.bin"
                        | "system volume information"
                        | "winsxs"
                        | "system32"
                        | "syswow64"
                ) || guard.is_child_protected(&dir_norm, &name, true, true)
                {
                    continue;
                }
                stack.push(dir.join(&name));
            } else if ft.is_file() {
                if guard.is_child_protected(&dir_norm, &name, false, true) {
                    continue;
                }
                let p = dir.join(&name);
                if let Ok(md) = entry.metadata() {
                    let size = md.len();
                    if size >= min_size_bytes.max(1) {
                        let modified_ts = md
                            .modified()
                            .ok()
                            .and_then(|m| m.duration_since(UNIX_EPOCH).ok())
                            .map(|d| d.as_secs() as i64)
                            .unwrap_or(0);
                        out.push(CandidateFile {
                            path: p,
                            size,
                            modified_ts,
                        });
                    }
                }
            }
        }

        if last_emit.elapsed().as_millis() >= 65 {
            if let Ok(mut cb) = on_progress.lock() {
                cb(DedupProgress {
                    stage: 1,
                    phase: "collecting_files".to_string(),
                    files_total: 0,
                    files_processed: out.len() as u64,
                    size_candidates: 0,
                    prehash_candidates: 0,
                    groups_found: 0,
                    elapsed_ms: started.elapsed().as_millis() as u64,
                });
            }
            last_emit = Instant::now();
        }
    }
    Ok(out)
}

fn read_full_or_eof(f: &mut File, buf: &mut [u8]) -> Option<usize> {
    let mut filled = 0;
    while filled < buf.len() {
        match f.read(&mut buf[filled..]) {
            Ok(0) => break,
            Ok(n) => filled += n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return None,
        }
    }
    Some(filled)
}

/// Stage 2: Fast 4KB Head + Mid + Tail fingerprint using BLAKE3.
fn compute_prehash(path: &Path, size: u64) -> Option<[u8; 32]> {
    let mut f = File::open(to_extended_path(path)).ok()?;
    let mut hasher = blake3::Hasher::new();
    let mut buf = [0u8; 4096];

    let n1 = read_full_or_eof(&mut f, &mut buf)?;
    hasher.update(&buf[..n1]);

    if size > 12_288 {
        f.seek(SeekFrom::Start(size / 2)).ok()?;
        let n2 = read_full_or_eof(&mut f, &mut buf)?;
        if n2 == 0 {
            return None;
        }
        hasher.update(&buf[..n2]);
    }

    if size > 8_192 {
        f.seek(SeekFrom::Start(size - 4096)).ok()?;
        let n3 = read_full_or_eof(&mut f, &mut buf)?;
        if n3 == 0 {
            return None;
        }
        hasher.update(&buf[..n3]);
    }

    Some(*hasher.finalize().as_bytes())
}

/// Stage 3: Full cryptographic SIMD BLAKE3 hash with cooperative cancellation.
/// Returns `(hex_hash, actual_bytes_hashed)`.
fn compute_full_blake3(path: &Path, cancel: &Arc<AtomicBool>) -> Option<(String, u64)> {
    let mut f = File::open(to_extended_path(path)).ok()?;
    let mut hasher = blake3::Hasher::new();
    let mut buf = vec![0u8; 256 * 1024];
    let mut total_bytes = 0u64;

    loop {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        let n = f.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        total_bytes = total_bytes.saturating_add(n as u64);
    }
    Some((hasher.finalize().to_hex().to_string(), total_bytes))
}

/// 4-Stage Progressive BLAKE3 Duplicate Finder with live progress callbacks and pre-hash inode dedup.
pub fn scan_duplicates<F>(
    roots: &[String],
    min_size_bytes: u64,
    cancel: &Arc<AtomicBool>,
    on_progress: F,
) -> Result<DedupResultDto, String>
where
    F: FnMut(DedupProgress) + Send,
{
    let started = Instant::now();
    let progress_cb = Mutex::new(on_progress);

    let emit = |p: DedupProgress| {
        if let Ok(mut cb) = progress_cb.lock() {
            cb(p);
        }
    };

    emit(DedupProgress {
        stage: 1,
        phase: "collecting_files".to_string(),
        files_total: 0,
        files_processed: 0,
        size_candidates: 0,
        prehash_candidates: 0,
        groups_found: 0,
        elapsed_ms: 0,
    });

    // === STAGE 1: Collect, Size Bucketing & Early Inode Hardlink Filtering ===
    let all_files = collect_files_recursive(roots, min_size_bytes, cancel, started, &progress_cb)?;
    let files_scanned = all_files.len() as u64;

    let mut by_size: AHashMap<u64, Vec<CandidateFile>> =
        AHashMap::with_capacity(all_files.len() / 2);
    for cf in all_files {
        by_size.entry(cf.size).or_default().push(cf);
    }

    // Deduplicate already-hardlinked physical inodes BEFORE hashing!
    let mut size_buckets: Vec<Vec<CandidateFile>> = Vec::new();
    for bucket in by_size.into_values() {
        if bucket.len() < 2 {
            continue;
        }
        let mut seen_inodes: AHashSet<(u32, u64)> = AHashSet::new();
        let mut distinct: Vec<CandidateFile> = Vec::with_capacity(bucket.len());
        for cf in bucket {
            if let Some(id_key) = file_identity_key(&cf.path) {
                if !seen_inodes.insert(id_key) {
                    continue;
                }
            }
            distinct.push(cf);
        }
        if distinct.len() >= 2 {
            size_buckets.push(distinct);
        }
    }
    let size_candidates: u64 = size_buckets.iter().map(|v| v.len() as u64).sum();

    emit(DedupProgress {
        stage: 2,
        phase: "prehash_4kb".to_string(),
        files_total: size_candidates,
        files_processed: 0,
        size_candidates,
        prehash_candidates: 0,
        groups_found: 0,
        elapsed_ms: started.elapsed().as_millis() as u64,
    });

    if cancel.load(Ordering::Relaxed) {
        return Err("Duplicate scan cancelled".to_string());
    }

    // === STAGE 2: Parallel 4KB Head+Mid+Tail Pre-Hash with Live Progress ===
    let flat_stage2: Vec<CandidateFile> = size_buckets.into_iter().flatten().collect();
    let prehash_done = AtomicU64::new(0);
    let last_emit_s2 = Mutex::new(Instant::now());

    let prehashed: Vec<(u64, [u8; 32], CandidateFile)> = flat_stage2
        .into_par_iter()
        .filter_map(|cf| {
            if cancel.load(Ordering::Relaxed) {
                return None;
            }
            let h = compute_prehash(&cf.path, cf.size)?;
            let done = prehash_done.fetch_add(1, Ordering::Relaxed) + 1;
            if let Ok(mut last) = last_emit_s2.try_lock() {
                if last.elapsed().as_millis() >= 65 {
                    *last = Instant::now();
                    emit(DedupProgress {
                        stage: 2,
                        phase: "prehash_4kb".to_string(),
                        files_total: size_candidates,
                        files_processed: done,
                        size_candidates,
                        prehash_candidates: 0,
                        groups_found: 0,
                        elapsed_ms: started.elapsed().as_millis() as u64,
                    });
                }
            }
            Some((cf.size, h, cf))
        })
        .collect();

    if cancel.load(Ordering::Relaxed) {
        return Err("Duplicate scan cancelled".to_string());
    }

    let mut by_prehash: AHashMap<(u64, [u8; 32]), Vec<CandidateFile>> = AHashMap::new();
    for (sz, h, cf) in prehashed {
        by_prehash.entry((sz, h)).or_default().push(cf);
    }

    let prehash_buckets: Vec<Vec<CandidateFile>> =
        by_prehash.into_values().filter(|v| v.len() >= 2).collect();
    let prehash_candidates: u64 = prehash_buckets.iter().map(|v| v.len() as u64).sum();

    emit(DedupProgress {
        stage: 3,
        phase: "full_blake3".to_string(),
        files_total: prehash_candidates,
        files_processed: 0,
        size_candidates,
        prehash_candidates,
        groups_found: 0,
        elapsed_ms: started.elapsed().as_millis() as u64,
    });

    // === STAGE 3: Parallel Full SIMD BLAKE3 with Live Progress ===
    let flat_stage3: Vec<CandidateFile> = prehash_buckets.into_iter().flatten().collect();
    let full_done = AtomicU64::new(0);
    let last_emit_s3 = Mutex::new(Instant::now());

    let full_hashed: Vec<(String, CandidateFile)> = flat_stage3
        .into_par_iter()
        .filter_map(|mut cf| {
            let (hex, actual_bytes) = compute_full_blake3(&cf.path, cancel)?;
            if actual_bytes < min_size_bytes.max(1) {
                return None;
            }
            cf.size = actual_bytes;
            let done = full_done.fetch_add(1, Ordering::Relaxed) + 1;
            if let Ok(mut last) = last_emit_s3.try_lock() {
                if last.elapsed().as_millis() >= 65 {
                    *last = Instant::now();
                    emit(DedupProgress {
                        stage: 3,
                        phase: "full_blake3".to_string(),
                        files_total: prehash_candidates,
                        files_processed: done,
                        size_candidates,
                        prehash_candidates,
                        groups_found: 0,
                        elapsed_ms: started.elapsed().as_millis() as u64,
                    });
                }
            }
            Some((hex, cf))
        })
        .collect();

    if cancel.load(Ordering::Relaxed) {
        return Err("Duplicate scan cancelled".to_string());
    }

    // === STAGE 4: Assemble Final Duplicate Groups ===
    let mut by_full_hash: AHashMap<String, Vec<CandidateFile>> = AHashMap::new();
    for (hex, cf) in full_hashed {
        by_full_hash.entry(hex).or_default().push(cf);
    }

    let mut groups: Vec<DuplicateGroupDto> = Vec::new();
    let mut total_wasted_bytes: u64 = 0;

    for (hash, files) in by_full_hash {
        if files.len() < 2 {
            continue;
        }
        let file_size = files[0].size;
        let mut distinct_files: Vec<DuplicateFileDto> = files
            .into_iter()
            .map(|cf| {
                let path_str = cf.path.to_string_lossy().into_owned();
                let name = cf
                    .path
                    .file_name()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let dir = cf
                    .path
                    .parent()
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let volume_letter = if path_str.len() >= 2 && path_str.as_bytes()[1] == b':' {
                    path_str[..2].to_uppercase()
                } else {
                    String::new()
                };
                DuplicateFileDto {
                    path: path_str,
                    name,
                    dir,
                    modified_ts: cf.modified_ts,
                    volume_letter,
                }
            })
            .collect();

        if distinct_files.len() < 2 {
            continue;
        }

        distinct_files.sort_by_key(|a| Reverse(a.modified_ts));
        let wasted_bytes = file_size.saturating_mul((distinct_files.len() - 1) as u64);
        total_wasted_bytes = total_wasted_bytes.saturating_add(wasted_bytes);

        groups.push(DuplicateGroupDto {
            hash,
            file_size,
            wasted_bytes,
            files: distinct_files,
        });
    }

    groups.sort_unstable_by_key(|a| Reverse(a.wasted_bytes));

    let elapsed_ms = started.elapsed().as_millis() as u64;
    emit(DedupProgress {
        stage: 4,
        phase: "done".to_string(),
        files_total: prehash_candidates,
        files_processed: prehash_candidates,
        size_candidates,
        prehash_candidates,
        groups_found: groups.len() as u64,
        elapsed_ms,
    });

    Ok(DedupResultDto {
        elapsed_ms,
        files_scanned,
        size_candidates,
        prehash_candidates,
        total_wasted_bytes,
        groups,
    })
}

/// Safely deletes duplicate file paths using Safety Kernel.
pub fn delete_duplicates(paths: &[String], mode: DeleteMode) -> CleanOutcome {
    let mut total = CleanOutcome::default();
    for p in paths {
        match delete_path_safe(Path::new(p), mode) {
            Ok(sub) => {
                total.items_removed += sub.items_removed;
                total.bytes_reclaimed += sub.bytes_reclaimed;
                total.skipped_locked += sub.skipped_locked;
                total.errors.extend(sub.errors);
            }
            Err(e) => total.errors.push(e),
        }
    }
    total
}

/// Power-user NTFS Hardlink Deduplication:
/// Re-verifies exact content identity (preventing TOCTOU data loss) and replaces `duplicate_path`
/// with an NTFS hardlink pointing to `keep_path` using a crash-safe temp-swap.
pub fn merge_duplicate_via_hardlink(
    keep_path: &Path,
    duplicate_path: &Path,
) -> Result<u64, String> {
    assert_safe_to_delete(duplicate_path)?;
    let ext_keep = to_extended_path(keep_path);
    let ext_dup = to_extended_path(duplicate_path);

    let keep_meta = fs::metadata(&ext_keep)
        .map_err(|_| "Source file no longer exists or is unreadable".to_string())?;
    let dup_meta = fs::metadata(&ext_dup)
        .map_err(|_| "Duplicate file no longer exists or is unreadable".to_string())?;

    // Guard 1: Check if already pointing to the exact same physical inode
    if let (Some(k_id), Some(d_id)) = (
        file_identity_key(keep_path),
        file_identity_key(duplicate_path),
    ) {
        if k_id == d_id {
            return Ok(0);
        }
    }

    // Guard 2: Anti-TOCTOU size & full BLAKE3 re-verification immediately before destructive swap!
    let dup_size = dup_meta.len();
    if keep_meta.len() != dup_size {
        return Err(format!(
            "Aborted hardlink merge: file size changed since scan ({})",
            duplicate_path.display()
        ));
    }
    let never_cancel = Arc::new(AtomicBool::new(false));
    let (h_keep, len_keep) = compute_full_blake3(keep_path, &never_cancel)
        .ok_or_else(|| "Could not re-verify source file hash".to_string())?;
    let (h_dup, len_dup) = compute_full_blake3(duplicate_path, &never_cancel)
        .ok_or_else(|| "Could not re-verify duplicate file hash".to_string())?;
    if h_keep != h_dup || len_keep != len_dup || len_dup != dup_size {
        return Err(format!(
            "Aborted hardlink merge: file contents diverged since scan ({})",
            duplicate_path.display()
        ));
    }

    let parent = ext_dup
        .parent()
        .ok_or_else(|| "Duplicate path has no parent directory".to_string())?;

    let nonce = std::time::SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    // Keep temp swap names short & fixed-length so >220-char filenames never hit the 255-char NTFS component cap!
    let temp_hl = parent.join(format!(".minclean_hl_{nonce}.tmp"));
    let temp_bak = parent.join(format!(".minclean_bak_{nonce}.tmp"));

    // 1. Create hardlink first (fails cleanly if cross-volume, non-NTFS, or >1023 NTFS link limit)
    fs::hard_link(&ext_keep, &temp_hl).map_err(|e| {
        if e.raw_os_error() == Some(1142) {
            "NTFS 1023 hardlink limit reached for this file".to_string()
        } else {
            format!("Cannot create NTFS hardlink (ensure both files are on same NTFS volume): {e}")
        }
    })?;

    // 2. Rename original duplicate to temp backup
    if let Err(e) = fs::rename(&ext_dup, &temp_bak) {
        let _ = fs::remove_file(&temp_hl);
        return Err(format!("Could not swap locked duplicate file: {e}"));
    }

    // 3. Rename hardlink into original path (rollback backup on failure!)
    if let Err(e) = fs::rename(&temp_hl, &ext_dup) {
        let _ = fs::rename(&temp_bak, &ext_dup);
        let _ = fs::remove_file(&temp_hl);
        return Err(format!(
            "Failed finalizing hardlink swap (rolled back): {e}"
        ));
    }

    // 4. Clear Read-Only before deleting temp backup; if still locked, roll back cleanly
    clear_readonly_attribute(&temp_bak);
    if let Err(e) = fs::remove_file(&temp_bak) {
        let _ = fs::remove_file(&ext_dup);
        let _ = fs::rename(&temp_bak, &ext_dup);
        return Err(format!(
            "Could not finalize removal of old copy (rolled back cleanly): {e}"
        ));
    }

    Ok(dup_size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blake3_4_stage_detects_exact_duplicates_and_rejects_same_size_diff() {
        let tmp = tempfile::tempdir().unwrap();
        let data_a = vec![0xABu8; 64 * 1024];
        let mut data_b = data_a.clone();
        data_b[10_000] ^= 0x01;

        fs::write(tmp.path().join("orig.bin"), &data_a).unwrap();
        fs::write(tmp.path().join("copy.bin"), &data_a).unwrap();
        fs::write(tmp.path().join("almost_same.bin"), &data_b).unwrap();
        fs::write(tmp.path().join("unique.bin"), vec![0xCDu8; 12_345]).unwrap();

        let cancel = Arc::new(AtomicBool::new(false));
        let mut stages_seen = Vec::new();
        let res = scan_duplicates(
            &[tmp.path().to_string_lossy().into_owned()],
            1024,
            &cancel,
            |p| stages_seen.push(p.stage),
        )
        .unwrap();

        assert_eq!(res.files_scanned, 4);
        assert_eq!(res.size_candidates, 3);
        assert_eq!(res.groups.len(), 1);
        assert_eq!(res.groups[0].files.len(), 2);
        assert_eq!(res.total_wasted_bytes, 64 * 1024);
        assert!(stages_seen.contains(&1) && stages_seen.contains(&4));

        let keep = tmp.path().join("orig.bin");
        let dup = tmp.path().join("copy.bin");
        let saved = merge_duplicate_via_hardlink(&keep, &dup).unwrap();
        assert_eq!(saved, 64 * 1024);
        assert!(dup.exists());
        assert_eq!(fs::read(&dup).unwrap(), data_a);

        // Merging already-hardlinked pair returns Ok(0)
        assert_eq!(merge_duplicate_via_hardlink(&keep, &dup).unwrap(), 0);

        let res_after = scan_duplicates(
            &[tmp.path().to_string_lossy().into_owned()],
            1024,
            &cancel,
            |_| {},
        )
        .unwrap();
        assert_eq!(res_after.groups.len(), 0);
        assert_eq!(res_after.total_wasted_bytes, 0);
    }

    #[test]
    fn hardlink_merge_rejects_modified_file_toctou() {
        let tmp = tempfile::tempdir().unwrap();
        let a = tmp.path().join("a.bin");
        let b = tmp.path().join("b.bin");
        fs::write(&a, vec![0x11u8; 8192]).unwrap();
        fs::write(&b, vec![0x22u8; 8192]).unwrap();

        let err = merge_duplicate_via_hardlink(&a, &b).unwrap_err();
        assert!(err.contains("diverged"));
        // Original b.bin must remain untouched!
        assert_eq!(fs::read(&b).unwrap(), vec![0x22u8; 8192]);
    }

    #[test]
    fn dedup_scanner_skips_protected_git_and_env_files() {
        let tmp = tempfile::tempdir().unwrap();
        let data = vec![0x5Au8; 16 * 1024];
        fs::create_dir_all(tmp.path().join(".git")).unwrap();
        fs::write(tmp.path().join(".git").join("pack.dat"), &data).unwrap();
        fs::write(tmp.path().join(".env"), &data).unwrap();
        fs::write(tmp.path().join("normal.bin"), &data).unwrap();

        let cancel = Arc::new(AtomicBool::new(false));
        let res = scan_duplicates(
            &[tmp.path().to_string_lossy().into_owned()],
            1024,
            &cancel,
            |_| {},
        )
        .unwrap();
        // Only normal.bin should be scanned; .git/* and .env must be skipped!
        assert_eq!(res.files_scanned, 1);
        assert_eq!(res.groups.len(), 0);
    }

    #[test]
    fn hardlink_merge_succeeds_on_readonly_and_long_filenames() {
        let tmp = tempfile::tempdir().unwrap();
        let data = vec![0x7Cu8; 32 * 1024];
        let keep = tmp.path().join("source.bin");
        let long_name = format!("{}.bin", "a".repeat(232));
        let dup = tmp.path().join(long_name);
        fs::write(&keep, &data).unwrap();
        fs::write(&dup, &data).unwrap();

        #[cfg(windows)]
        {
            use std::os::windows::ffi::OsStrExt;
            use windows_sys::Win32::Storage::FileSystem::{
                GetFileAttributesW, SetFileAttributesW, FILE_ATTRIBUTE_READONLY,
            };
            let w: Vec<u16> = dup.as_os_str().encode_wide().chain(Some(0)).collect();
            unsafe {
                let a = GetFileAttributesW(w.as_ptr());
                SetFileAttributesW(w.as_ptr(), a | FILE_ATTRIBUTE_READONLY);
            }
        }

        let saved = merge_duplicate_via_hardlink(&keep, &dup).unwrap();
        assert_eq!(saved, data.len() as u64);
        assert_eq!(fs::read(&dup).unwrap(), data);
    }
}

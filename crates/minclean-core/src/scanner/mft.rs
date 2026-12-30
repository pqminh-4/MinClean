use super::arena::{
    classify_name, FileArena, FileNode, ScanMode, FLAG_COMPRESSED, FLAG_DEV_ARTIFACT, FLAG_DIR,
    FLAG_HARDLINK_DUP, FLAG_HIDDEN, FLAG_REPARSE, FLAG_SPARSE, FLAG_SYSTEM,
};
use super::ScanProgress;
use rayon::prelude::*;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

const MFT_MAGIC: &[u8; 4] = b"FILE";
const MFT_RECORD_FLAG_IN_USE: u16 = 0x0001;
const MFT_RECORD_FLAG_DIR: u16 = 0x0002;
const MFT_ROOT_RECORD_INDEX: u64 = 5;
/// NTFS Update Sequence Array (USA) fixups ALWAYS use 512-byte stride, even on 4Kn NVMe drives!
const NTFS_USA_STRIDE: usize = 512;

const ATTR_STANDARD_INFO: u32 = 0x10;
const ATTR_ATTRIBUTE_LIST: u32 = 0x20;
const ATTR_FILE_NAME: u32 = 0x30;
const ATTR_DATA: u32 = 0x80;
const ATTR_END: u32 = 0xFFFF_FFFF;

const ATTR_FLAG_COMPRESSED: u16 = 0x0001;
const ATTR_FLAG_SPARSE: u16 = 0x8000;

const DOS_HIDDEN: u32 = 0x0002;
const DOS_SYSTEM: u32 = 0x0004;
const DOS_SPARSE: u32 = 0x0200;
const DOS_REPARSE: u32 = 0x0400;
const DOS_COMPRESSED: u32 = 0x0800;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DataRun {
    /// Logical Cluster Number on disk (`None` if sparse run)
    pub lcn: Option<u64>,
    /// Number of contiguous clusters
    pub clusters: u64,
}

#[derive(Debug, Clone)]
struct FileNameEntry {
    parent_ref: u64,
    name: String,
    namespace: u8, // 0=POSIX, 1=Win32, 2=DOS 8.3, 3=Win32&DOS
    fallback_logical: u64,
    fallback_allocated: u64,
}

#[derive(Debug, Clone)]
struct ParsedMftRecord {
    record_index: u64,
    is_extension: bool,
    base_record_index: u64,
    is_dir: bool,
    dos_flags: u16,
    modified_ts: i64,
    logical_size: u64,
    allocated_size: u64,
    has_data_attr: bool,
    names: Vec<FileNameEntry>,
}

#[inline]
fn read_u16_le(buf: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([buf[off], buf[off + 1]])
}

#[inline]
fn read_u32_le(buf: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]])
}

#[inline]
fn read_u64_le(buf: &[u8], off: usize) -> u64 {
    u64::from_le_bytes([
        buf[off],
        buf[off + 1],
        buf[off + 2],
        buf[off + 3],
        buf[off + 4],
        buf[off + 5],
        buf[off + 6],
        buf[off + 7],
    ])
}

#[inline]
fn filetime_to_unix_secs(ft: u64) -> i64 {
    (ft / 10_000_000).saturating_sub(11_644_473_600) as i64
}

fn read_utf16le(slice: &[u8]) -> String {
    let utf16: Vec<u16> = slice
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&c| u16::from_le_bytes(c))
        .collect();
    String::from_utf16_lossy(&utf16)
}

/// Applies NTFS Update Sequence Array (USA) fixups to a raw MFT record buffer in-place.
/// Uses the mandatory 512-byte NTFS `SEQUENCE_NUMBER_STRIDE` regardless of physical disk sector size (512e or 4Kn).
pub fn apply_usa_fixup(record: &mut [u8]) -> bool {
    if record.len() < 48 || &record[0..4] != MFT_MAGIC {
        return false;
    }
    let usa_offset = read_u16_le(record, 4) as usize;
    let usa_count = read_u16_le(record, 6) as usize;
    if usa_count < 2 || usa_offset + usa_count * 2 > record.len() {
        return false;
    }

    let usn0 = record[usa_offset];
    let usn1 = record[usa_offset + 1];

    for sector_idx in 1..usa_count {
        let sector_end = sector_idx * NTFS_USA_STRIDE;
        if sector_end > record.len() {
            break;
        }
        let patch_pos = sector_end - 2;
        if record[patch_pos] != usn0 || record[patch_pos + 1] != usn1 {
            return false;
        }
        let fixup_pos = usa_offset + sector_idx * 2;
        record[patch_pos] = record[fixup_pos];
        record[patch_pos + 1] = record[fixup_pos + 1];
    }
    true
}

/// Decodes NTFS non-resident Data Runs (runlist) into `(Option<LCN>, cluster_count)` extents.
pub fn decode_data_runs(runlist: &[u8]) -> Vec<DataRun> {
    let mut runs = Vec::new();
    let mut i = 0usize;
    let mut prev_lcn: i64 = 0;

    while i < runlist.len() {
        let header = runlist[i];
        i += 1;
        if header == 0 {
            break;
        }
        let len_size = (header & 0x0F) as usize;
        let off_size = ((header >> 4) & 0x0F) as usize;
        if len_size == 0 || len_size > 8 || off_size > 8 || i + len_size + off_size > runlist.len()
        {
            break;
        }

        let mut clusters: u64 = 0;
        for b in 0..len_size {
            clusters |= (runlist[i + b] as u64) << (b * 8);
        }
        i += len_size;

        if off_size == 0 {
            runs.push(DataRun {
                lcn: None,
                clusters,
            });
        } else {
            let mut raw_off: i64 = 0;
            for b in 0..off_size {
                raw_off |= (runlist[i + b] as i64) << (b * 8);
            }
            if (runlist[i + off_size - 1] & 0x80) != 0 && off_size < 8 {
                raw_off |= !0i64 << (off_size * 8);
            }
            i += off_size;

            prev_lcn = prev_lcn.wrapping_add(raw_off);
            if prev_lcn >= 0 {
                runs.push(DataRun {
                    lcn: Some(prev_lcn as u64),
                    clusters,
                });
            }
        }
    }

    runs
}

/// Parses a single fixed-up MFT record into structured metadata.
fn parse_mft_record(record_index: u64, raw: &[u8]) -> Option<ParsedMftRecord> {
    if raw.len() < 48 || &raw[0..4] != MFT_MAGIC {
        return None;
    }
    let flags = read_u16_le(raw, 22);
    if (flags & MFT_RECORD_FLAG_IN_USE) == 0 {
        return None;
    }

    let mut buf = [0u8; 4096];
    let rec_len = raw.len().min(buf.len());
    buf[..rec_len].copy_from_slice(&raw[..rec_len]);
    let rec = &mut buf[..rec_len];

    if !apply_usa_fixup(rec) {
        return None;
    }

    let first_attr_offset = read_u16_le(rec, 20) as usize;
    let base_ref_raw = read_u64_le(rec, 32);
    let is_extension = base_ref_raw != 0;
    let base_record_index = base_ref_raw & 0x0000_FFFF_FFFF_FFFF;
    let is_dir = (flags & MFT_RECORD_FLAG_DIR) != 0;

    let mut dos_flags = if is_dir { FLAG_DIR } else { 0 };
    let mut modified_ts = 0i64;
    let mut logical_size = 0u64;
    let mut allocated_size = 0u64;
    let mut has_data_attr = false;
    let mut names: Vec<FileNameEntry> = Vec::with_capacity(2);

    let mut off = first_attr_offset;
    while off + 8 <= rec.len() {
        let attr_type = read_u32_le(rec, off);
        if attr_type == ATTR_END {
            break;
        }
        let attr_len = read_u32_le(rec, off + 4) as usize;
        if attr_len < 16 || off + attr_len > rec.len() {
            break;
        }

        let non_resident = rec[off + 8];
        let attr_name_len = rec[off + 9] as usize;
        let attr_name_off = read_u16_le(rec, off + 10) as usize;
        let attr_flags = read_u16_le(rec, off + 12);

        match attr_type {
            ATTR_STANDARD_INFO if non_resident == 0 && attr_len >= 24 => {
                let val_off = off + read_u16_le(rec, off + 20) as usize;
                let val_len = read_u32_le(rec, off + 16) as usize;
                if val_off + val_len <= off + attr_len && val_len >= 36 {
                    let ft_mod = read_u64_le(rec, val_off + 8);
                    modified_ts = filetime_to_unix_secs(ft_mod);
                    let dos = read_u32_le(rec, val_off + 32);
                    if (dos & DOS_HIDDEN) != 0 {
                        dos_flags |= FLAG_HIDDEN;
                    }
                    if (dos & DOS_SYSTEM) != 0 {
                        dos_flags |= FLAG_SYSTEM;
                    }
                    if (dos & DOS_COMPRESSED) != 0 {
                        dos_flags |= FLAG_COMPRESSED;
                    }
                    if (dos & DOS_SPARSE) != 0 {
                        dos_flags |= FLAG_SPARSE;
                    }
                    if (dos & DOS_REPARSE) != 0 {
                        dos_flags |= FLAG_REPARSE;
                    }
                }
            }
            ATTR_FILE_NAME if non_resident == 0 && attr_len >= 24 => {
                let val_off = off + read_u16_le(rec, off + 20) as usize;
                let val_len = read_u32_le(rec, off + 16) as usize;
                if val_off + val_len <= off + attr_len && val_len >= 66 {
                    let parent_ref = read_u64_le(rec, val_off) & 0x0000_FFFF_FFFF_FFFF;
                    let fallback_allocated = read_u64_le(rec, val_off + 40);
                    let fallback_logical = read_u64_le(rec, val_off + 48);
                    let name_chars = rec[val_off + 64] as usize;
                    let namespace = rec[val_off + 65];
                    let name_start = val_off + 66;
                    let name_end = name_start + name_chars * 2;
                    if name_end <= val_off + val_len {
                        let name = read_utf16le(&rec[name_start..name_end]);
                        names.push(FileNameEntry {
                            parent_ref,
                            name,
                            namespace,
                            fallback_logical,
                            fallback_allocated,
                        });
                    }
                }
            }
            ATTR_DATA => {
                let stream_name = if attr_name_len > 0 {
                    let ns = off + attr_name_off;
                    let ne = ns + attr_name_len * 2;
                    if ne <= off + attr_len {
                        Some(read_utf16le(&rec[ns..ne]))
                    } else {
                        None
                    }
                } else {
                    None
                };

                // Skip `$BadClus:$Bad` volume-sized sparse placeholder stream
                if stream_name.as_deref() == Some("$Bad") {
                    off += attr_len;
                    continue;
                }
                let is_wof = stream_name.as_deref() == Some("WofCompressedData");

                has_data_attr = true;
                if non_resident == 0 {
                    if attr_len >= 20 && !is_wof {
                        let content_len = read_u32_le(rec, off + 16) as u64;
                        logical_size = logical_size.saturating_add(content_len);
                    }
                } else if attr_len >= 64 {
                    let lowest_vcn = read_u64_le(rec, off + 16);
                    if lowest_vcn == 0 {
                        let mapping_pairs_off = read_u16_le(rec, off + 32) as usize;
                        let compression_unit = read_u16_le(rec, off + 34);
                        let real_sz = read_u64_le(rec, off + 48);
                        let is_comp_or_sparse =
                            (attr_flags & (ATTR_FLAG_COMPRESSED | ATTR_FLAG_SPARSE)) != 0;
                        // Only read CompressedSize at offset 64 if mapping_pairs_offset >= 72 confirms the field exists!
                        let has_compressed_field = (is_comp_or_sparse || compression_unit != 0)
                            && mapping_pairs_off >= 72
                            && attr_len >= 72;
                        let alloc_sz = if has_compressed_field {
                            read_u64_le(rec, off + 64)
                        } else {
                            read_u64_le(rec, off + 40)
                        };
                        // For Windows CompactOS WofCompressedData streams, add only compressed on-disk allocation
                        // without double-counting logical_size (already carried by unnamed $DATA).
                        if !is_wof {
                            logical_size = logical_size.saturating_add(real_sz);
                        }
                        allocated_size = allocated_size.saturating_add(alloc_sz);
                        if (attr_flags & ATTR_FLAG_COMPRESSED) != 0 || is_wof {
                            dos_flags |= FLAG_COMPRESSED;
                        }
                        if (attr_flags & ATTR_FLAG_SPARSE) != 0 {
                            dos_flags |= FLAG_SPARSE;
                        }
                    }
                }
            }
            _ => {}
        }

        off += attr_len;
    }

    Some(ParsedMftRecord {
        record_index,
        is_extension,
        base_record_index,
        is_dir,
        dos_flags,
        modified_ts,
        logical_size,
        allocated_size,
        has_data_attr,
        names,
    })
}

struct MftMetaRuns {
    vcn_runs: Vec<(u64, Vec<DataRun>)>,
    ext_records: Vec<u64>,
    nonres_attr_list_runs: Vec<DataRun>,
    nonres_attr_list_size: u64,
}

fn parse_attr_list_entries(buf: &[u8], out_ext: &mut Vec<u64>) {
    let mut pos = 0usize;
    while pos + 26 <= buf.len() {
        let entry_type = read_u32_le(buf, pos);
        let entry_len = read_u16_le(buf, pos + 4) as usize;
        let entry_name_len = buf[pos + 6];
        if entry_len < 26 || pos + entry_len > buf.len() {
            break;
        }
        if entry_type == ATTR_DATA && entry_name_len == 0 {
            let target_mft = read_u64_le(buf, pos + 16) & 0x0000_FFFF_FFFF_FFFF;
            if target_mft != 0 && !out_ext.contains(&target_mft) {
                out_ext.push(target_mft);
            }
        }
        pos += entry_len;
    }
}

/// Extracts unnamed `$DATA` runs (tagged with `lowest_vcn`) and `$ATTRIBUTE_LIST` extension refs
/// (handling both resident and non-resident `$ATTRIBUTE_LIST`).
fn extract_mft_data_runs(raw: &[u8]) -> MftMetaRuns {
    let mut out = MftMetaRuns {
        vcn_runs: Vec::new(),
        ext_records: Vec::new(),
        nonres_attr_list_runs: Vec::new(),
        nonres_attr_list_size: 0,
    };
    let mut buf = [0u8; 4096];
    let rec_len = raw.len().min(buf.len());
    buf[..rec_len].copy_from_slice(&raw[..rec_len]);
    let rec = &mut buf[..rec_len];

    if !apply_usa_fixup(rec) {
        return out;
    }

    let first_attr_offset = read_u16_le(rec, 20) as usize;
    let mut off = first_attr_offset;
    while off + 8 <= rec.len() {
        let attr_type = read_u32_le(rec, off);
        if attr_type == ATTR_END {
            break;
        }
        let attr_len = read_u32_le(rec, off + 4) as usize;
        if attr_len < 16 || off + attr_len > rec.len() {
            break;
        }
        let non_resident = rec[off + 8];
        let name_len = rec[off + 9];

        if attr_type == ATTR_DATA && non_resident == 1 && name_len == 0 && attr_len >= 40 {
            let lowest_vcn = read_u64_le(rec, off + 16);
            let run_off = off + read_u16_le(rec, off + 32) as usize;
            if run_off < off + attr_len {
                let runs = decode_data_runs(&rec[run_off..off + attr_len]);
                if !runs.is_empty() {
                    out.vcn_runs.push((lowest_vcn, runs));
                }
            }
        } else if attr_type == ATTR_ATTRIBUTE_LIST {
            if non_resident == 0 && attr_len >= 24 {
                let val_off = off + read_u16_le(rec, off + 20) as usize;
                let val_len = read_u32_le(rec, off + 16) as usize;
                let end = (val_off + val_len).min(off + attr_len);
                if val_off < end {
                    parse_attr_list_entries(&rec[val_off..end], &mut out.ext_records);
                }
            } else if non_resident == 1 && attr_len >= 64 {
                let run_off = off + read_u16_le(rec, off + 32) as usize;
                out.nonres_attr_list_size = read_u64_le(rec, off + 48);
                if run_off < off + attr_len {
                    out.nonres_attr_list_runs
                        .extend(decode_data_runs(&rec[run_off..off + attr_len]));
                }
            }
        }

        off += attr_len;
    }

    out
}

/// Deduplicates DOS 8.3 short aliases while keeping true NTFS hardlinks.
fn filter_effective_names(names: &[FileNameEntry]) -> Vec<&FileNameEntry> {
    if names.len() <= 1 {
        return names.iter().collect();
    }
    let has_non_dos = names.iter().any(|n| n.namespace != 2);
    if has_non_dos {
        names.iter().filter(|n| n.namespace != 2).collect()
    } else {
        names.iter().take(1).collect()
    }
}

/// Builds a compact `FileArena` from pre-indexed base MFT records and extension records
/// without holding a duplicate flat `parsed_records` vector in memory (cuts peak RAM ~50%).
fn assemble_arena_from_indexed(
    drive_root: &str,
    mut base_records: Vec<Option<ParsedMftRecord>>,
    extensions: Vec<ParsedMftRecord>,
    elapsed_ms: u64,
) -> FileArena {
    let max_record_index = base_records.len().saturating_sub(1);

    for ext in extensions {
        let base_idx = ext.base_record_index as usize;
        if let Some(Some(base)) = base_records.get_mut(base_idx) {
            base.logical_size = base.logical_size.saturating_add(ext.logical_size);
            base.allocated_size = base.allocated_size.saturating_add(ext.allocated_size);
            if ext.has_data_attr {
                base.has_data_attr = true;
            }
            base.dos_flags |= ext.dos_flags & (FLAG_COMPRESSED | FLAG_SPARSE);
            if !ext.names.is_empty() {
                base.names.extend(ext.names);
            }
        }
    }

    let est_nodes = base_records
        .iter()
        .filter(|x| x.is_some())
        .count()
        .max(1024);
    let mut arena = FileArena::with_capacity(drive_root.to_string(), ScanMode::NtfsMft, est_nodes);

    let mut mft_to_arena: Vec<u32> = vec![u32::MAX; max_record_index + 1];
    if (MFT_ROOT_RECORD_INDEX as usize) < mft_to_arena.len() {
        mft_to_arena[MFT_ROOT_RECORD_INDEX as usize] = 0;
    }

    let mut pending_parents: Vec<(u32, u64)> = Vec::with_capacity(est_nodes);

    for (mft_idx, slot) in base_records.iter().enumerate() {
        if mft_idx == MFT_ROOT_RECORD_INDEX as usize {
            continue;
        }
        let Some(rec) = slot else {
            continue;
        };
        let eff_names = filter_effective_names(&rec.names);
        if eff_names.is_empty() {
            continue;
        }

        // Skip reserved NTFS internal metadata records (< 16) whose names begin with `$` (e.g., `$BadClus`, `$LogFile`, `$MFT`)
        if mft_idx < 16 && eff_names.iter().all(|n| n.name.starts_with('$')) {
            continue;
        }

        let hl_count = eff_names.len().min(u8::MAX as usize) as u8;
        for (link_i, name_entry) in eff_names.iter().enumerate() {
            if name_entry.parent_ref == mft_idx as u64 {
                continue;
            }

            let is_dup_hardlink = link_i > 0;
            let mut flags = rec.dos_flags;
            if is_dup_hardlink {
                flags |= FLAG_HARDLINK_DUP;
            }

            let logical = if rec.has_data_attr || rec.is_dir {
                rec.logical_size
            } else {
                name_entry.fallback_logical
            };
            let allocated = if rec.has_data_attr || rec.is_dir {
                rec.allocated_size
            } else {
                name_entry.fallback_allocated
            };

            let id = arena.nodes.len() as u32;
            let offset = arena.name_pool.len() as u32;
            let bytes = name_entry.name.as_bytes();
            let len = bytes.len().min(u16::MAX as usize);
            arena.name_pool.extend_from_slice(&bytes[..len]);

            let (cat, is_dev) = classify_name(&name_entry.name, rec.is_dir);
            if is_dev {
                flags |= FLAG_DEV_ARTIFACT;
            }

            arena.nodes.push(FileNode {
                parent: u32::MAX,
                first_child: u32::MAX,
                next_sibling: u32::MAX,
                name_offset: offset,
                name_len: len as u16,
                flags,
                category: cat as u8,
                hardlink_count: hl_count,
                logical_size: if rec.is_dir { 0 } else { logical },
                allocated_size: if rec.is_dir { 0 } else { allocated },
                modified_ts: rec.modified_ts,
                desc_files: 0,
                desc_dirs: 0,
            });

            if link_i == 0 {
                mft_to_arena[mft_idx] = id;
            }
            pending_parents.push((id, name_entry.parent_ref));
        }
    }

    for (node_id, parent_mft) in pending_parents {
        let p_idx = parent_mft as usize;
        if p_idx >= mft_to_arena.len() {
            continue;
        }
        let parent_arena = mft_to_arena[p_idx];
        if parent_arena == u32::MAX || parent_arena == node_id {
            continue;
        }
        let prev_first = arena.nodes[parent_arena as usize].first_child;
        arena.nodes[parent_arena as usize].first_child = node_id;
        arena.nodes[node_id as usize].parent = parent_arena;
        arena.nodes[node_id as usize].next_sibling = prev_first;
    }

    arena.finalize(elapsed_ms);
    arena
}

#[cfg(windows)]
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
struct NtfsVolumeDataBuffer {
    volume_serial_number: i64,
    number_sectors: i64,
    total_clusters: i64,
    free_clusters: i64,
    total_reserved: i64,
    bytes_per_sector: u32,
    bytes_per_cluster: u32,
    bytes_per_file_record_segment: u32,
    clusters_per_file_record_segment: u32,
    mft_valid_data_length: i64,
    mft_start_lcn: i64,
    mft2_start_lcn: i64,
    mft_zone_start: i64,
    mft_zone_end: i64,
}

#[cfg(windows)]
fn read_exact_at(
    handle: windows_sys::Win32::Foundation::HANDLE,
    offset: u64,
    buf: &mut [u8],
) -> Result<usize, String> {
    use windows_sys::Win32::Storage::FileSystem::{ReadFile, SetFilePointerEx, FILE_BEGIN};

    let mut new_pos: i64 = 0;
    let ok_seek = unsafe { SetFilePointerEx(handle, offset as i64, &mut new_pos, FILE_BEGIN) };
    if ok_seek == 0 {
        return Err(format!(
            "SetFilePointerEx failed at offset {offset}: {}",
            std::io::Error::last_os_error()
        ));
    }

    let mut total_read = 0usize;
    while total_read < buf.len() {
        let mut bytes_read: u32 = 0;
        let to_read = (buf.len() - total_read).min(u32::MAX as usize) as u32;
        let ok = unsafe {
            ReadFile(
                handle,
                buf[total_read..].as_mut_ptr(),
                to_read,
                &mut bytes_read,
                std::ptr::null_mut(),
            )
        };
        if ok == 0 {
            return Err(format!(
                "ReadFile failed at offset {}: {}",
                offset + total_read as u64,
                std::io::Error::last_os_error()
            ));
        }
        if bytes_read == 0 {
            break;
        }
        total_read += bytes_read as usize;
    }
    Ok(total_read)
}

#[cfg(windows)]
fn flatten_sorted_vcn_runs(vcn_runs: &mut [(u64, Vec<DataRun>)]) -> Vec<DataRun> {
    vcn_runs.sort_by_key(|(vcn, _)| *vcn);
    let mut flat = Vec::new();
    for (_, runs) in vcn_runs.iter() {
        flat.extend_from_slice(runs);
    }
    flat
}

/// Scans an entire NTFS volume (e.g. `"C:"` or `"C:\\"`) directly via its raw `$MFT` table.
/// Requires Administrator privileges (`CreateFileW` on `\\.\X:`).
#[cfg(windows)]
pub fn scan_ntfs_mft<F>(
    drive_letter: &str,
    cancel: &Arc<AtomicBool>,
    mut on_progress: F,
) -> Result<FileArena, String>
where
    F: FnMut(ScanProgress),
{
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_READ, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_FLAG_SEQUENTIAL_SCAN, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows_sys::Win32::System::Ioctl::FSCTL_GET_NTFS_VOLUME_DATA;
    use windows_sys::Win32::System::IO::DeviceIoControl;

    let started = Instant::now();
    let clean_letter = drive_letter.trim().trim_end_matches('\\').to_uppercase();
    if clean_letter.len() != 2 || !clean_letter.ends_with(':') {
        return Err(format!("Invalid drive letter for MFT scan: {drive_letter}"));
    }

    let dev_path = format!("\\\\.\\{clean_letter}");
    let dev_wide: Vec<u16> = std::ffi::OsStr::new(&dev_path)
        .encode_wide()
        .chain(Some(0))
        .collect();

    let handle = unsafe {
        CreateFileW(
            dev_wide.as_ptr(),
            GENERIC_READ,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_SEQUENTIAL_SCAN,
            std::ptr::null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE || handle.is_null() {
        return Err(format!(
            "Cannot open raw NTFS volume {dev_path} (Administrator required): {}",
            std::io::Error::last_os_error()
        ));
    }

    struct HandleGuard(windows_sys::Win32::Foundation::HANDLE);
    impl Drop for HandleGuard {
        fn drop(&mut self) {
            unsafe { CloseHandle(self.0) };
        }
    }
    let _guard = HandleGuard(handle);

    let mut vol_data = NtfsVolumeDataBuffer::default();
    let mut bytes_ret: u32 = 0;
    let ok_ioctl = unsafe {
        DeviceIoControl(
            handle,
            FSCTL_GET_NTFS_VOLUME_DATA,
            std::ptr::null(),
            0,
            &mut vol_data as *mut _ as *mut _,
            std::mem::size_of::<NtfsVolumeDataBuffer>() as u32,
            &mut bytes_ret,
            std::ptr::null_mut(),
        )
    };
    if ok_ioctl == 0 {
        return Err(format!(
            "FSCTL_GET_NTFS_VOLUME_DATA failed (is {clean_letter} NTFS?): {}",
            std::io::Error::last_os_error()
        ));
    }

    let bytes_per_sector = vol_data.bytes_per_sector.max(512) as usize;
    let bytes_per_cluster = vol_data.bytes_per_cluster.max(512) as u64;
    let record_size = vol_data.bytes_per_file_record_segment.max(1024) as usize;
    let mft_valid_bytes = vol_data.mft_valid_data_length.max(0) as u64;
    let mft_start_offset = (vol_data.mft_start_lcn.max(0) as u64).saturating_mul(bytes_per_cluster);

    if mft_valid_bytes == 0 {
        return Err("NTFS volume reports empty $MFT".to_string());
    }

    on_progress(ScanProgress {
        scan_mode: ScanMode::NtfsMft,
        phase: "reading_mft_header".to_string(),
        percent: 2.0,
        files_scanned: 0,
        bytes_scanned: 0,
        elapsed_ms: started.elapsed().as_millis() as u64,
    });

    let mut rec0_cluster = vec![0u8; bytes_per_cluster.max(record_size as u64) as usize];
    read_exact_at(handle, mft_start_offset, &mut rec0_cluster)?;

    let mut meta = extract_mft_data_runs(&rec0_cluster[..record_size]);

    // Handle non-resident $ATTRIBUTE_LIST on heavily fragmented $MFT volumes!
    if !meta.nonres_attr_list_runs.is_empty() && meta.nonres_attr_list_size > 0 {
        let al_target = (meta.nonres_attr_list_size as usize).min(4 * 1024 * 1024);
        let mut al_bytes = Vec::with_capacity(al_target);
        for run in &meta.nonres_attr_list_runs {
            if al_bytes.len() >= al_target {
                break;
            }
            let run_bytes = (run.clusters * bytes_per_cluster) as usize;
            let need = (al_target - al_bytes.len()).min(run_bytes);
            if let Some(lcn) = run.lcn {
                let aligned = need.div_ceil(bytes_per_sector) * bytes_per_sector;
                let mut tmp = vec![0u8; aligned];
                if let Ok(got) = read_exact_at(handle, lcn * bytes_per_cluster, &mut tmp) {
                    al_bytes.extend_from_slice(&tmp[..got.min(need)]);
                }
            }
        }
        parse_attr_list_entries(&al_bytes, &mut meta.ext_records);
    }

    // Read any $MFT extension records (iteratively so extensions located in newly discovered runs are also resolved)
    if !meta.ext_records.is_empty() {
        let mut pending = meta.ext_records.clone();
        let fallback_seed = vec![DataRun {
            lcn: Some(vol_data.mft_start_lcn.max(0) as u64),
            clusters: mft_valid_bytes.div_ceil(bytes_per_cluster),
        }];

        for _pass in 0..4 {
            if pending.is_empty() {
                break;
            }
            let vcn_chunks: Vec<(u64, Vec<DataRun>)> = if meta.vcn_runs.is_empty() {
                vec![(0u64, fallback_seed.clone())]
            } else {
                let mut sorted = meta.vcn_runs.clone();
                sorted.sort_by_key(|(vcn, _)| *vcn);
                sorted
            };
            let mut next_pending = Vec::new();
            let mut progressed = false;

            for ext_idx in pending {
                let target_byte = ext_idx.saturating_mul(record_size as u64);
                let mut located = false;

                'chunk_search: for (chunk_lowest_vcn, runs) in &vcn_chunks {
                    let mut vcn_byte = chunk_lowest_vcn.saturating_mul(bytes_per_cluster);
                    for run in runs {
                        let run_bytes = run.clusters.saturating_mul(bytes_per_cluster);
                        if target_byte >= vcn_byte
                            && target_byte + record_size as u64 <= vcn_byte + run_bytes
                        {
                            if let Some(lcn) = run.lcn {
                                let disk_off = lcn * bytes_per_cluster + (target_byte - vcn_byte);
                                let aligned_off =
                                    (disk_off / bytes_per_sector as u64) * bytes_per_sector as u64;
                                let inner_off = (disk_off - aligned_off) as usize;
                                let read_len = (inner_off + record_size).div_ceil(bytes_per_sector)
                                    * bytes_per_sector;
                                let mut ext_buf = vec![0u8; read_len];
                                if read_exact_at(handle, aligned_off, &mut ext_buf).is_ok() {
                                    let ext_meta = extract_mft_data_runs(
                                        &ext_buf[inner_off..inner_off + record_size],
                                    );
                                    if !ext_meta.vcn_runs.is_empty() {
                                        meta.vcn_runs.extend(ext_meta.vcn_runs);
                                        progressed = true;
                                    }
                                    located = true;
                                }
                            }
                            break 'chunk_search;
                        }
                        vcn_byte = vcn_byte.saturating_add(run_bytes);
                    }
                }
                if !located {
                    next_pending.push(ext_idx);
                }
            }

            pending = next_pending;
            if !progressed {
                break;
            }
        }
    }

    let mut data_runs = flatten_sorted_vcn_runs(&mut meta.vcn_runs);
    if data_runs.is_empty() {
        let clusters = mft_valid_bytes.div_ceil(bytes_per_cluster);
        data_runs.push(DataRun {
            lcn: Some(vol_data.mft_start_lcn.max(0) as u64),
            clusters,
        });
    }

    let est_total_records = (mft_valid_bytes / record_size as u64) as usize;
    let mut base_records: Vec<Option<ParsedMftRecord>> = vec![None; est_total_records + 1];
    let mut extensions: Vec<ParsedMftRecord> = Vec::with_capacity(est_total_records / 64);
    let mut parsed_count: u64 = 0;

    let chunk_size =
        (((4 * 1024 * 1024) / bytes_per_cluster as usize).max(1)) * (bytes_per_cluster as usize);
    let mut io_buf = vec![0u8; chunk_size];

    let mut mft_bytes_processed: u64 = 0;
    let mut current_record_idx: u64 = 0;
    let mut last_emit = Instant::now();

    for run in data_runs {
        if mft_bytes_processed >= mft_valid_bytes {
            break;
        }
        let run_total_bytes = run.clusters.saturating_mul(bytes_per_cluster);
        let remaining_valid = mft_valid_bytes - mft_bytes_processed;
        let bytes_to_process = run_total_bytes.min(remaining_valid);

        let Some(start_lcn) = run.lcn else {
            current_record_idx += bytes_to_process / record_size as u64;
            mft_bytes_processed += bytes_to_process;
            continue;
        };

        let mut run_offset: u64 = 0;
        while run_offset < bytes_to_process {
            if cancel.load(Ordering::Relaxed) {
                return Err("Scan cancelled".to_string());
            }

            let step = ((bytes_to_process - run_offset) as usize).min(chunk_size);
            let aligned_step = step.div_ceil(bytes_per_sector) * bytes_per_sector;
            let disk_offset = start_lcn * bytes_per_cluster + run_offset;

            let actual = read_exact_at(handle, disk_offset, &mut io_buf[..aligned_step])?;
            let valid_in_chunk = actual.min(step);
            let recs_in_chunk = valid_in_chunk / record_size;
            if recs_in_chunk == 0 {
                break;
            }

            let base_idx = current_record_idx;
            let chunk_parsed: Vec<ParsedMftRecord> = io_buf[..recs_in_chunk * record_size]
                .par_chunks_exact(record_size)
                .enumerate()
                .filter_map(|(i, rec_slice)| parse_mft_record(base_idx + i as u64, rec_slice))
                .collect();

            parsed_count += chunk_parsed.len() as u64;
            for rec in chunk_parsed {
                if rec.is_extension {
                    extensions.push(rec);
                } else {
                    let idx = rec.record_index as usize;
                    if idx >= base_records.len() {
                        base_records.resize_with(idx + 1, || None);
                    }
                    base_records[idx] = Some(rec);
                }
            }

            let bytes_consumed = (recs_in_chunk * record_size) as u64;
            current_record_idx += recs_in_chunk as u64;
            run_offset += bytes_consumed;
            mft_bytes_processed += bytes_consumed;

            if last_emit.elapsed().as_millis() >= 50 {
                let pct =
                    ((mft_bytes_processed as f64 / mft_valid_bytes as f64) * 80.0).min(80.0) as f32;
                on_progress(ScanProgress {
                    scan_mode: ScanMode::NtfsMft,
                    phase: "reading_mft".to_string(),
                    percent: pct,
                    files_scanned: parsed_count,
                    bytes_scanned: mft_bytes_processed,
                    elapsed_ms: started.elapsed().as_millis() as u64,
                });
                last_emit = Instant::now();
            }
        }
    }

    if cancel.load(Ordering::Relaxed) {
        return Err("Scan cancelled".to_string());
    }

    on_progress(ScanProgress {
        scan_mode: ScanMode::NtfsMft,
        phase: "building_tree".to_string(),
        percent: 88.0,
        files_scanned: parsed_count,
        bytes_scanned: mft_bytes_processed,
        elapsed_ms: started.elapsed().as_millis() as u64,
    });

    let drive_root = format!("{clean_letter}\\");
    let mut final_arena = assemble_arena_from_indexed(
        &drive_root,
        base_records,
        extensions,
        started.elapsed().as_millis() as u64,
    );
    final_arena.elapsed_ms = started.elapsed().as_millis() as u64;

    on_progress(ScanProgress {
        scan_mode: ScanMode::NtfsMft,
        phase: "done".to_string(),
        percent: 100.0,
        files_scanned: final_arena.nodes[0].desc_files as u64,
        bytes_scanned: final_arena.nodes[0].allocated_size,
        elapsed_ms: final_arena.elapsed_ms,
    });

    Ok(final_arena)
}

#[cfg(not(windows))]
pub fn scan_ntfs_mft<F>(
    _drive_letter: &str,
    _cancel: &Arc<AtomicBool>,
    _on_progress: F,
) -> Result<FileArena, String>
where
    F: FnMut(ScanProgress),
{
    Err("NTFS $MFT scanning is only supported on Windows".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assemble_arena_from_records(
        drive_root: &str,
        records: Vec<ParsedMftRecord>,
        max_record_index: usize,
        elapsed_ms: u64,
    ) -> FileArena {
        let mut base_records: Vec<Option<ParsedMftRecord>> = vec![None; max_record_index + 1];
        let mut extensions = Vec::new();
        for rec in records {
            if rec.is_extension {
                extensions.push(rec);
            } else if (rec.record_index as usize) < base_records.len() {
                let idx = rec.record_index as usize;
                base_records[idx] = Some(rec);
            }
        }
        assemble_arena_from_indexed(drive_root, base_records, extensions, elapsed_ms)
    }

    /// Synthesizes a valid 1024-byte NTFS MFT record with USA fixup applied at 510 & 1022.
    #[allow(clippy::too_many_arguments)]
    fn build_synthetic_mft_record(
        is_dir: bool,
        base_ref: u64,
        parent_ref: u64,
        name: &str,
        namespace: u8,
        non_resident_logical: u64,
        non_resident_alloc: u64,
        attr_flags: u16,
        stream_name: Option<&str>,
    ) -> [u8; 1024] {
        let mut rec = [0u8; 1024];
        rec[0..4].copy_from_slice(MFT_MAGIC);
        let usa_off: u16 = 48;
        let usa_count: u16 = 3; // USN + 2x 512B USA strides
        rec[4..6].copy_from_slice(&usa_off.to_le_bytes());
        rec[6..8].copy_from_slice(&usa_count.to_le_bytes());
        let first_attr: u16 = 56;
        rec[20..22].copy_from_slice(&first_attr.to_le_bytes());
        let flags = MFT_RECORD_FLAG_IN_USE | if is_dir { MFT_RECORD_FLAG_DIR } else { 0 };
        rec[22..24].copy_from_slice(&flags.to_le_bytes());
        rec[32..40].copy_from_slice(&base_ref.to_le_bytes());

        let mut off = first_attr as usize;

        if !name.is_empty() {
            let utf16: Vec<u16> = name.encode_utf16().collect();
            let val_len = 66 + utf16.len() * 2;
            let attr_len = (24 + val_len).div_ceil(8) * 8;
            rec[off..off + 4].copy_from_slice(&ATTR_FILE_NAME.to_le_bytes());
            rec[off + 4..off + 8].copy_from_slice(&(attr_len as u32).to_le_bytes());
            rec[off + 8] = 0; // resident
            rec[off + 16..off + 20].copy_from_slice(&(val_len as u32).to_le_bytes());
            rec[off + 20..off + 22].copy_from_slice(&24u16.to_le_bytes());

            let v = off + 24;
            rec[v..v + 8].copy_from_slice(&parent_ref.to_le_bytes());
            rec[v + 64] = utf16.len() as u8;
            rec[v + 65] = namespace;
            for (i, ch) in utf16.iter().enumerate() {
                rec[v + 66 + i * 2..v + 66 + i * 2 + 2].copy_from_slice(&ch.to_le_bytes());
            }
            off += attr_len;
        }

        if !is_dir && (non_resident_logical > 0 || non_resident_alloc > 0) {
            let sname_u16: Vec<u16> = stream_name
                .map(|s| s.encode_utf16().collect())
                .unwrap_or_default();
            let has_comp = (attr_flags & (ATTR_FLAG_COMPRESSED | ATTR_FLAG_SPARSE)) != 0;
            let name_off: u16 = if has_comp { 72 } else { 64 };
            let mapping_off = (name_off as usize + sname_u16.len() * 2).div_ceil(8) * 8;
            let attr_len = (mapping_off + 8).div_ceil(8) * 8;

            rec[off..off + 4].copy_from_slice(&ATTR_DATA.to_le_bytes());
            rec[off + 4..off + 8].copy_from_slice(&(attr_len as u32).to_le_bytes());
            rec[off + 8] = 1; // non-resident
            rec[off + 9] = sname_u16.len() as u8;
            rec[off + 10..off + 12].copy_from_slice(&name_off.to_le_bytes());
            rec[off + 12..off + 14].copy_from_slice(&attr_flags.to_le_bytes());
            rec[off + 16..off + 24].copy_from_slice(&0u64.to_le_bytes());
            rec[off + 32..off + 34].copy_from_slice(&(mapping_off as u16).to_le_bytes());
            rec[off + 40..off + 48].copy_from_slice(&non_resident_alloc.to_le_bytes());
            rec[off + 48..off + 56].copy_from_slice(&non_resident_logical.to_le_bytes());
            if has_comp {
                rec[off + 64..off + 72].copy_from_slice(&non_resident_alloc.to_le_bytes());
            }
            for (i, ch) in sname_u16.iter().enumerate() {
                let p = off + name_off as usize + i * 2;
                rec[p..p + 2].copy_from_slice(&ch.to_le_bytes());
            }
            off += attr_len;
        }

        rec[off..off + 4].copy_from_slice(&ATTR_END.to_le_bytes());

        let usn: u16 = 0x1234;
        rec[48..50].copy_from_slice(&usn.to_le_bytes());
        let orig_s1 = [rec[510], rec[511]];
        let orig_s2 = [rec[1022], rec[1023]];
        rec[50..52].copy_from_slice(&orig_s1);
        rec[52..54].copy_from_slice(&orig_s2);
        rec[510..512].copy_from_slice(&usn.to_le_bytes());
        rec[1022..1024].copy_from_slice(&usn.to_le_bytes());
        rec
    }

    #[test]
    fn decodes_signed_ntfs_data_runs() {
        let raw: &[u8] = &[
            0x22, 0x00, 0x01, 0x00, 0x04, 0x11, 0x20, 0xF0, 0x01, 0x08, 0x00,
        ];
        let runs = decode_data_runs(raw);
        assert_eq!(
            runs,
            vec![
                DataRun {
                    lcn: Some(1024),
                    clusters: 256
                },
                DataRun {
                    lcn: Some(1008),
                    clusters: 32
                },
                DataRun {
                    lcn: None,
                    clusters: 8
                },
            ]
        );
    }

    #[test]
    fn usa_fixup_uses_512b_stride_independent_of_4kn_sectors() {
        let mut rec = build_synthetic_mft_record(false, 0, 5, "test.bin", 3, 4096, 4096, 0, None);
        // Place sentinel bytes at 510..512 before re-encoding fixup
        rec[50] = 0xAA;
        rec[51] = 0xBB;
        assert!(apply_usa_fixup(&mut rec));
        assert_eq!([rec[510], rec[511]], [0xAA, 0xBB]);
    }

    #[test]
    fn skips_badclus_sparse_giant_logical_size() {
        let badclus = build_synthetic_mft_record(
            false,
            0,
            5,
            "$BadClus",
            3,
            1_000_000_000_000,
            0,
            ATTR_FLAG_SPARSE,
            Some("$Bad"),
        );
        let normal = build_synthetic_mft_record(false, 0, 5, "real.bin", 3, 8192, 8192, 0, None);

        let r_bad = parse_mft_record(8, &badclus).unwrap();
        let r_ok = parse_mft_record(32, &normal).unwrap();

        let arena = assemble_arena_from_records("C:\\", vec![r_bad, r_ok], 40, 2);
        assert_eq!(arena.nodes[0].desc_files, 1);
        assert_eq!(arena.nodes[0].logical_size, 8192);
        assert_eq!(arena.nodes[0].allocated_size, 8192);
    }

    #[test]
    fn sparse_without_compressed_field_does_not_read_runlist_as_size() {
        let mut rec =
            build_synthetic_mft_record(false, 0, 5, "sparse.dat", 3, 65536, 4096, 0, None);
        // Set SPARSE flag while leaving mapping_pairs_offset = 64 (no CompressedSize field!)
        // Put huge garbage at offset +64 (runlist area) and verify parser reads offset +40 instead!
        assert!(apply_usa_fixup(&mut rec));
        let attr_off = 56 + ((24 + 66 + "sparse.dat".len() * 2).div_ceil(8) * 8);
        rec[attr_off + 12..attr_off + 14].copy_from_slice(&ATTR_FLAG_SPARSE.to_le_bytes());
        rec[attr_off + 32..attr_off + 34].copy_from_slice(&64u16.to_le_bytes());
        rec[attr_off + 64..attr_off + 72].copy_from_slice(&0xDEAD_BEEF_DEAD_BEEFu64.to_le_bytes());
        // Re-apply USA fixup markers
        let usn: u16 = 0x5678;
        let orig_s1 = [rec[510], rec[511]];
        let orig_s2 = [rec[1022], rec[1023]];
        rec[48..50].copy_from_slice(&usn.to_le_bytes());
        rec[50..52].copy_from_slice(&orig_s1);
        rec[52..54].copy_from_slice(&orig_s2);
        rec[510..512].copy_from_slice(&usn.to_le_bytes());
        rec[1022..1024].copy_from_slice(&usn.to_le_bytes());

        let parsed = parse_mft_record(40, &rec).unwrap();
        assert_eq!(parsed.allocated_size, 4096);
    }

    #[test]
    fn parses_mft_records_with_vietnamese_names_and_extensions() {
        let dir_rec = build_synthetic_mft_record(true, 0, 5, "Dự_Án", 1, 0, 0, 0, None);
        let file_base =
            build_synthetic_mft_record(false, 0, 10, "bundle.iso", 3, 500_000, 524_288, 0, None);
        let file_ext = build_synthetic_mft_record(false, 11, 0, "", 1, 500_000, 524_288, 0, None);

        let r1 = parse_mft_record(10, &dir_rec).unwrap();
        let r2 = parse_mft_record(11, &file_base).unwrap();
        let r3 = parse_mft_record(12, &file_ext).unwrap();

        let arena = assemble_arena_from_records("D:\\", vec![r1, r2, r3], 20, 5);
        assert_eq!(arena.nodes[0].desc_dirs, 1);
        assert_eq!(arena.nodes[0].desc_files, 1);
        assert_eq!(arena.nodes[0].logical_size, 1_000_000);
        assert_eq!(arena.nodes[0].allocated_size, 1_048_576);
        let dir_id = arena.children_of(0)[0];
        assert_eq!(arena.node_name(dir_id), "Dự_Án");
        let file_id = arena.children_of(dir_id)[0];
        assert_eq!(arena.full_path(file_id), "D:\\Dự_Án\\bundle.iso");
    }
}

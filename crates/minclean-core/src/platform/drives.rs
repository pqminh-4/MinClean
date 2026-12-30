use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaType {
    Nvme,
    Ssd,
    Hdd,
    Removable,
    Network,
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DriveInfo {
    /// e.g. "C:"
    pub letter: String,
    /// e.g. "C:\\"
    pub root_path: String,
    /// Volume label (e.g. "Windows", "Data")
    pub label: String,
    /// e.g. "NTFS", "exFAT", "FAT32"
    pub file_system: String,
    pub is_ntfs: bool,
    pub total_bytes: u64,
    pub free_bytes: u64,
    pub used_bytes: u64,
    pub used_percent: f32,
    pub media_type: MediaType,
    pub is_system_drive: bool,
}

#[cfg(windows)]
fn probe_single_drive(ch: char, drive_type: u32, system_drive: &str) -> Option<DriveInfo> {
    use std::ffi::OsString;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, GetDiskFreeSpaceExW, GetVolumeInformationW, FILE_SHARE_READ, FILE_SHARE_WRITE,
        OPEN_EXISTING,
    };
    use windows_sys::Win32::System::Ioctl::{
        PropertyStandardQuery, StorageAdapterProperty, StorageDeviceSeekPenaltyProperty,
        DEVICE_SEEK_PENALTY_DESCRIPTOR, IOCTL_STORAGE_QUERY_PROPERTY, STORAGE_ADAPTER_DESCRIPTOR,
        STORAGE_PROPERTY_QUERY,
    };
    use windows_sys::Win32::System::IO::DeviceIoControl;

    const DRIVE_REMOVABLE: u32 = 2;
    const DRIVE_FIXED: u32 = 3;
    const DRIVE_REMOTE: u32 = 4;
    const BUS_TYPE_NVME: u8 = 17;

    let letter = format!("{ch}:");
    let root_path = format!("{ch}:\\");
    let root_wide: Vec<u16> = std::ffi::OsStr::new(&root_path)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    let mut free_avail: u64 = 0;
    let mut total_bytes: u64 = 0;
    let mut total_free: u64 = 0;
    let ok_space = unsafe {
        GetDiskFreeSpaceExW(
            root_wide.as_ptr(),
            &mut free_avail,
            &mut total_bytes,
            &mut total_free,
        )
    };
    if ok_space == 0 || total_bytes == 0 {
        return None;
    }

    let mut vol_name_buf = [0u16; 261];
    let mut fs_name_buf = [0u16; 65];
    let mut serial: u32 = 0;
    let mut max_comp: u32 = 0;
    let mut flags: u32 = 0;
    let ok_vol = unsafe {
        GetVolumeInformationW(
            root_wide.as_ptr(),
            vol_name_buf.as_mut_ptr(),
            vol_name_buf.len() as u32,
            &mut serial,
            &mut max_comp,
            &mut flags,
            fs_name_buf.as_mut_ptr(),
            fs_name_buf.len() as u32,
        )
    };

    let (label, file_system) = if ok_vol != 0 {
        let vlen = vol_name_buf
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(vol_name_buf.len());
        let flen = fs_name_buf
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(fs_name_buf.len());
        (
            OsString::from_wide(&vol_name_buf[..vlen])
                .to_string_lossy()
                .into_owned(),
            OsString::from_wide(&fs_name_buf[..flen])
                .to_string_lossy()
                .into_owned(),
        )
    } else {
        (String::new(), "UNKNOWN".to_string())
    };

    let media_type = match drive_type {
        DRIVE_REMOVABLE => MediaType::Removable,
        DRIVE_REMOTE => MediaType::Network,
        DRIVE_FIXED => {
            let dev_path = format!("\\\\.\\{letter}");
            let dev_wide: Vec<u16> = std::ffi::OsStr::new(&dev_path)
                .encode_wide()
                .chain(std::iter::once(0))
                .collect();

            let handle = unsafe {
                CreateFileW(
                    dev_wide.as_ptr(),
                    0,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    std::ptr::null(),
                    OPEN_EXISTING,
                    0,
                    std::ptr::null_mut(),
                )
            };

            if handle != INVALID_HANDLE_VALUE && !handle.is_null() {
                let mut detected = MediaType::Unknown;

                let mut adapter_query: STORAGE_PROPERTY_QUERY = unsafe { std::mem::zeroed() };
                adapter_query.PropertyId = StorageAdapterProperty;
                adapter_query.QueryType = PropertyStandardQuery;
                let mut adapter_desc: STORAGE_ADAPTER_DESCRIPTOR = unsafe { std::mem::zeroed() };
                let mut returned: u32 = 0;

                let ok_adapter = unsafe {
                    DeviceIoControl(
                        handle,
                        IOCTL_STORAGE_QUERY_PROPERTY,
                        &adapter_query as *const _ as *const _,
                        std::mem::size_of::<STORAGE_PROPERTY_QUERY>() as u32,
                        &mut adapter_desc as *mut _ as *mut _,
                        std::mem::size_of::<STORAGE_ADAPTER_DESCRIPTOR>() as u32,
                        &mut returned,
                        std::ptr::null_mut(),
                    )
                };
                if ok_adapter != 0 && adapter_desc.BusType == BUS_TYPE_NVME {
                    detected = MediaType::Nvme;
                }

                if detected == MediaType::Unknown {
                    let mut seek_query: STORAGE_PROPERTY_QUERY = unsafe { std::mem::zeroed() };
                    seek_query.PropertyId = StorageDeviceSeekPenaltyProperty;
                    seek_query.QueryType = PropertyStandardQuery;
                    let mut seek_desc: DEVICE_SEEK_PENALTY_DESCRIPTOR =
                        unsafe { std::mem::zeroed() };
                    let ok_seek = unsafe {
                        DeviceIoControl(
                            handle,
                            IOCTL_STORAGE_QUERY_PROPERTY,
                            &seek_query as *const _ as *const _,
                            std::mem::size_of::<STORAGE_PROPERTY_QUERY>() as u32,
                            &mut seek_desc as *mut _ as *mut _,
                            std::mem::size_of::<DEVICE_SEEK_PENALTY_DESCRIPTOR>() as u32,
                            &mut returned,
                            std::ptr::null_mut(),
                        )
                    };
                    if ok_seek != 0 {
                        detected = if seek_desc.IncursSeekPenalty == 0 {
                            MediaType::Ssd
                        } else {
                            MediaType::Hdd
                        };
                    }
                }

                unsafe { CloseHandle(handle) };
                detected
            } else {
                MediaType::Unknown
            }
        }
        _ => MediaType::Unknown,
    };

    let used_bytes = total_bytes.saturating_sub(total_free);
    let used_percent = if total_bytes > 0 {
        ((used_bytes as f64 / total_bytes as f64) * 100.0) as f32
    } else {
        0.0
    };

    Some(DriveInfo {
        is_ntfs: file_system.eq_ignore_ascii_case("NTFS"),
        is_system_drive: letter.eq_ignore_ascii_case(system_drive),
        letter,
        root_path,
        label,
        file_system,
        total_bytes,
        free_bytes: total_free,
        used_bytes,
        used_percent,
        media_type,
    })
}

#[cfg(windows)]
pub fn list_drives() -> Vec<DriveInfo> {
    use std::os::windows::ffi::OsStrExt;
    use std::sync::mpsc;
    use std::time::Duration;
    use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};

    const DRIVE_REMOVABLE: u32 = 2;
    const DRIVE_FIXED: u32 = 3;
    const DRIVE_REMOTE: u32 = 4;

    let system_drive = std::env::var("SystemDrive")
        .unwrap_or_else(|_| "C:".to_string())
        .to_uppercase();

    let mask = unsafe { GetLogicalDrives() };
    let mut drives = Vec::new();
    let mut remote_receivers = Vec::new();

    for i in 0..26u8 {
        if (mask & (1 << i)) == 0 {
            continue;
        }
        let ch = (b'A' + i) as char;
        let root_path = format!("{ch}:\\");
        let root_wide: Vec<u16> = std::ffi::OsStr::new(&root_path)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();

        let drive_type = unsafe { GetDriveTypeW(root_wide.as_ptr()) };
        if drive_type == DRIVE_FIXED || drive_type == DRIVE_REMOVABLE {
            if let Some(info) = probe_single_drive(ch, drive_type, &system_drive) {
                drives.push(info);
            }
        } else if drive_type == DRIVE_REMOTE {
            // Probe network drives on detached threads with timeout so offline shares never hang startup
            let (tx, rx) = mpsc::channel();
            let sys = system_drive.clone();
            std::thread::spawn(move || {
                let _ = tx.send(probe_single_drive(ch, drive_type, &sys));
            });
            remote_receivers.push(rx);
        }
    }

    let deadline = std::time::Instant::now() + Duration::from_millis(750);
    for rx in remote_receivers {
        let remaining = deadline.saturating_duration_since(std::time::Instant::now());
        if let Ok(Some(info)) = rx.recv_timeout(remaining) {
            drives.push(info);
        }
    }

    drives.sort_by(|a, b| a.letter.cmp(&b.letter));
    drives
}

#[cfg(not(windows))]
pub fn list_drives() -> Vec<DriveInfo> {
    Vec::new()
}

/// Queries the actual volume cluster size in bytes for a given path (fallback: 4096).
#[cfg(windows)]
pub fn query_volume_cluster_size(path: &str) -> u64 {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceW;

    let cleaned = path.trim().replace('/', "\\");
    let root = if cleaned.len() >= 2 && cleaned.as_bytes()[1] == b':' {
        format!("{}\\", &cleaned[..2])
    } else if cleaned.starts_with("\\\\") {
        // UNC root \\server\share\
        let parts: Vec<&str> = cleaned.trim_start_matches('\\').split('\\').collect();
        if parts.len() >= 2 {
            format!("\\\\{}\\{}\\", parts[0], parts[1])
        } else {
            return 4096;
        }
    } else {
        return 4096;
    };

    let root_w: Vec<u16> = std::ffi::OsStr::new(&root)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut sectors_per_cluster: u32 = 0;
    let mut bytes_per_sector: u32 = 0;
    let mut free_clusters: u32 = 0;
    let mut total_clusters: u32 = 0;
    let ok = unsafe {
        GetDiskFreeSpaceW(
            root_w.as_ptr(),
            &mut sectors_per_cluster,
            &mut bytes_per_sector,
            &mut free_clusters,
            &mut total_clusters,
        )
    };
    if ok != 0 && sectors_per_cluster > 0 && bytes_per_sector > 0 {
        (sectors_per_cluster as u64) * (bytes_per_sector as u64)
    } else {
        4096
    }
}

#[cfg(not(windows))]
pub fn query_volume_cluster_size(_path: &str) -> u64 {
    4096
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_local_windows_drives() {
        let drives = list_drives();
        assert!(!drives.is_empty(), "Expected at least one local drive");
        let sys = drives.iter().find(|d| d.is_system_drive);
        assert!(sys.is_some(), "Expected system drive in list");
        let c_cluster = query_volume_cluster_size(&sys.unwrap().root_path);
        assert!(c_cluster >= 512 && c_cluster.is_power_of_two());
    }
}

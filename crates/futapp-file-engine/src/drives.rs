use sysinfo::Disks;

use futapp_core::error::AppResult;
use futapp_core::types::DriveInfo;

/// Rich per-drive details for the Drives management center.
/// Fields that Windows cannot provide stay `None`/empty — never fabricated.
#[derive(Debug, Clone, Default)]
pub struct DriveDetails {
    pub mount_point: String,
    pub name: String,
    pub label: String,
    pub file_system: String,
    pub volume_serial: Option<u32>,
    pub device_serial: Option<String>,
    pub bus_type: Option<String>,
    pub total_bytes: u64,
    pub free_bytes: u64,
    pub used_bytes: u64,
    pub is_removable: bool,
    pub is_network: bool,
    pub is_read_only: bool,
    pub is_fixed: bool,
}

impl DriveDetails {
    pub fn usage_percent(&self) -> f32 {
        if self.total_bytes == 0 {
            0.0
        } else {
            self.used_bytes as f32 / self.total_bytes as f32 * 100.0
        }
    }

    pub fn drive_letter(&self) -> String {
        let m = self.mount_point.trim_end_matches(['\\', '/']);
        m.chars().take(2).collect()
    }
}

/// Enumerates drives with full Windows volume details.
pub fn list_drive_details() -> Vec<DriveDetails> {
    let disks = Disks::new_with_refreshed_list();
    disks
        .list()
        .iter()
        .filter_map(|d| {
            let mount = d.mount_point().to_string_lossy().to_string();
            #[cfg(windows)]
            {
                let b = mount.as_bytes();
                if !(b.len() >= 3 && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/')) {
                    // keep UNC/network mounts too
                    if !mount.starts_with("\\\\") {
                        return None;
                    }
                }
            }
            let mut det = DriveDetails {
                mount_point: mount.clone(),
                name: d.name().to_string_lossy().to_string(),
                total_bytes: d.total_space(),
                free_bytes: d.available_space(),
                used_bytes: d.total_space().saturating_sub(d.available_space()),
                is_removable: d.is_removable(),
                is_network: mount.starts_with("\\\\"),
                is_fixed: !d.is_removable(),
                ..Default::default()
            };
            #[cfg(windows)]
            enrich_windows(&mut det);
            Some(det)
        })
        .collect()
}

/// Enumerates fixed and removable drives.
pub fn list_drives() -> AppResult<Vec<DriveInfo>> {
    let disks = Disks::new_with_refreshed_list();
    let mut out = Vec::new();
    for d in disks.list() {
        let mount = d.mount_point().to_string_lossy().to_string();
        // Skip pseudo filesystems on non-Windows; on Windows sysinfo only lists real drives.
        #[cfg(windows)]
        {
            // Ensure mount point looks like a drive root (C:\, D:\, etc.)
            let bytes = mount.as_bytes();
            if !(bytes.len() >= 3 && bytes[1] == b':' && bytes[2] == b'\\') {
                continue;
            }
        }
        out.push(DriveInfo {
            name: d.name().to_string_lossy().to_string(),
            mount_point: mount,
            total_bytes: d.total_space(),
            free_bytes: d.available_space(),
            is_removable: d.is_removable(),
        });
    }
    if out.is_empty() {
        // Fallback: root of current drive.
        if let Ok(cwd) = std::env::current_dir() {
            if let Some(prefix) = cwd.components().next() {
                out.push(DriveInfo {
                    name: "Local".into(),
                    mount_point: prefix.as_os_str().to_string_lossy().to_string(),
                    total_bytes: 0,
                    free_bytes: 0,
                    is_removable: false,
                });
            }
        }
    }
    Ok(out)
}

/// Persists a snapshot of drives into the database.
pub async fn refresh_drives_db(db: &futapp_database::SharedDb) -> AppResult<()> {
    let drives = list_drives()?;
    for d in &drives {
        sqlx::query(
            "INSERT INTO drives (name, mount_point, total_bytes, free_bytes, is_removable, last_seen)
             VALUES (?, ?, ?, ?, ?, strftime('%s','now'))
             ON CONFLICT(mount_point) DO UPDATE SET
               name=excluded.name, total_bytes=excluded.total_bytes,
               free_bytes=excluded.free_bytes, is_removable=excluded.is_removable,
               last_seen=excluded.last_seen",
        )
        .bind(&d.name)
        .bind(&d.mount_point)
        .bind(d.total_bytes as i64)
        .bind(d.free_bytes as i64)
        .bind(d.is_removable as i64)
        .execute(&db.pool)
        .await
        .map_err(|e| futapp_core::error::AppError::Database(e.to_string()))?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Windows drive details
// ---------------------------------------------------------------------------

/// Populates label, filesystem, serials, bus type and flags from Windows APIs.
/// Every field is optional — failures simply leave it unset.
#[cfg(windows)]
fn enrich_windows(d: &mut DriveDetails) {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::{GetDriveTypeW, GetVolumeInformationW};

    const FILE_READ_ONLY_VOLUME: u32 = 0x0008_0000;
    const DRIVE_REMOVABLE: u32 = 2;
    const DRIVE_FIXED: u32 = 3;
    const DRIVE_REMOTE: u32 = 4;

    let root: Vec<u16> = std::path::Path::new(&d.mount_point)
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    unsafe {
        // Volume label, filesystem, serial, flags.
        let mut vol_name = [0u16; 261];
        let mut fs_name = [0u16; 261];
        let mut serial = 0u32;
        let mut max_comp = 0u32;
        let mut flags = 0u32;
        if GetVolumeInformationW(
            PCWSTR(root.as_ptr()),
            Some(&mut vol_name[..]),
            Some(&mut serial),
            Some(&mut max_comp),
            Some(&mut flags),
            Some(&mut fs_name[..]),
        )
        .is_ok()
        {
            d.label = String::from_utf16_lossy(&vol_name)
                .trim_end_matches('\0')
                .to_string();
            d.file_system = String::from_utf16_lossy(&fs_name)
                .trim_end_matches('\0')
                .to_string();
            d.volume_serial = Some(serial);
            d.is_read_only = flags & FILE_READ_ONLY_VOLUME != 0;
        }

        // Drive type via GetDriveTypeW.
        match GetDriveTypeW(PCWSTR(root.as_ptr())) {
            x if x == DRIVE_FIXED => d.is_fixed = true,
            x if x == DRIVE_REMOVABLE => d.is_removable = true,
            x if x == DRIVE_REMOTE => d.is_network = true,
            _ => {}
        }

        // Bus type + device serial via IOCTL_STORAGE_QUERY_PROPERTY.
        if let Some(disk_path) = storage_device_path(&d.mount_point) {
            query_storage_device(&disk_path, d);
        }
    }
}

/// Resolves a volume mount point like `D:\` to a device path that answers
/// IOCTL_STORAGE_QUERY_PROPERTY (e.g. `\\.\HarddiskVolume3`).
#[cfg(windows)]
fn storage_device_path(mount: &str) -> Option<String> {
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::QueryDosDeviceW;

    let letter = mount.get(..2)?; // "D:"
    let src: Vec<u16> = letter.encode_utf16().chain(std::iter::once(0)).collect();
    let mut buf = [0u16; 512];
    unsafe {
        let n = QueryDosDeviceW(PCWSTR(src.as_ptr()), Some(&mut buf[..])) as usize;
        if n == 0 {
            return None;
        }
        // Result is like "\Device\HarddiskVolume3" possibly multi-string.
        let s = String::from_utf16_lossy(&buf[..n]);
        let first = s.split('\0').next().unwrap_or("");
        if first.starts_with("\\Device\\") {
            return Some(format!("\\\\.\\{}", first.trim_start_matches("\\Device\\")));
        }
        None
    }
}

/// Issues IOCTL_STORAGE_QUERY_PROPERTY / StorageDeviceProperty and reads the
/// bus type and (when present) the device serial number.
#[cfg(windows)]
fn query_storage_device(device: &str, d: &mut DriveDetails) {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{
        CloseHandle, GENERIC_READ, GENERIC_WRITE, INVALID_HANDLE_VALUE,
    };
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows::Win32::System::IO::DeviceIoControl;

    // STORAGE_PROPERTY_QUERY { PropertyId=StorageDeviceProperty(0),
    //   QueryType=PropertyStandardQuery(0) }
    #[repr(C)]
    struct StoragePropertyQuery {
        property_id: u32,
        query_type: u32,
        additional: [u8; 1],
    }

    let path_w: Vec<u16> = device.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let h = CreateFileW(
            PCWSTR(path_w.as_ptr()),
            (GENERIC_READ | GENERIC_WRITE).0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            Default::default(),
            None,
        );
        let Ok(h) = h else { return };
        if h == INVALID_HANDLE_VALUE {
            return;
        }

        let query = StoragePropertyQuery {
            property_id: 0, // StorageDeviceProperty
            query_type: 0,  // PropertyStandardQuery
            additional: [0],
        };
        let mut buf = [0u8; 4096];
        let mut ret = 0u32;
        // IOCTL_STORAGE_QUERY_PROPERTY = 0x2D1400
        let ok = DeviceIoControl(
            h,
            0x002D1400,
            Some(&query as *const StoragePropertyQuery as *const std::ffi::c_void),
            std::mem::size_of::<StoragePropertyQuery>() as u32,
            Some(buf.as_mut_ptr() as *mut std::ffi::c_void),
            buf.len() as u32,
            Some(&mut ret),
            None,
        );
        CloseHandle(h).ok();
        if ok.is_err() || ret < 36 {
            return;
        }

        // STORAGE_DEVICE_DESCRIPTOR layout (x64):
        // Version u32, Size u32, DeviceType u8, DeviceTypeModifier u8,
        // RemovableMedia u8, CommandQueueing u8, VendorIdOffset u32,
        // ProductIdOffset u32, ProductRevisionOffset u32,
        // SerialNumberOffset u32, BusType u32, RawPropertiesLength u32
        let serial_off = u32::from_le_bytes([buf[24], buf[25], buf[26], buf[27]]) as usize;
        let bus = u32::from_le_bytes([buf[28], buf[29], buf[30], buf[31]]);
        d.bus_type = Some(match bus {
            1 => "SCSI".into(),
            2 => "ATAPI".into(),
            3 => "ATA".into(),
            4 => "1394".into(),
            5 => "SSA".into(),
            6 => "Fibre".into(),
            7 => "USB".into(),
            8 => "RAID".into(),
            9 => "iSCSI".into(),
            10 => "SAS".into(),
            11 => "SATA".into(),
            12 => "SD".into(),
            13 => "MMC".into(),
            14 => "Virtual".into(),
            15 => "FileBackedVirtual".into(),
            16 => "Spaces".into(),
            17 => "NVMe".into(),
            _ => format!("Bus {}", bus),
        });

        if serial_off > 0 && serial_off < ret as usize {
            let bytes = &buf[serial_off..ret as usize];
            let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
            let s = String::from_utf8_lossy(&bytes[..end]).trim().to_string();
            if !s.is_empty() {
                d.device_serial = Some(s);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn det(total: u64, free: u64) -> DriveDetails {
        DriveDetails {
            mount_point: "C:\\".into(),
            name: "Windows".into(),
            total_bytes: total,
            free_bytes: free,
            used_bytes: total - free,
            ..Default::default()
        }
    }

    #[test]
    fn usage_percent_math() {
        let d = det(1000, 250);
        assert!((d.usage_percent() - 75.0).abs() < 0.001);
        assert_eq!(det(0, 0).usage_percent(), 0.0);
    }

    #[test]
    fn drive_letter_trims_mount() {
        assert_eq!(det(1, 1).drive_letter(), "C:");
        let mut d = det(1, 1);
        d.mount_point = "D:\\Data".into();
        assert_eq!(d.drive_letter(), "D:");
    }

    #[test]
    fn drive_enumeration_smoke() {
        let drives = list_drive_details();
        assert!(!drives.is_empty(), "expected at least one drive");
        for d in &drives {
            assert!(d.total_bytes > 0);
            assert!(d.usage_percent() >= 0.0 && d.usage_percent() <= 100.0);
        }
    }
}

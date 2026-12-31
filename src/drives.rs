use windows::core::PCWSTR;
use windows::Win32::Storage::FileSystem::{
    GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW,
};

const DRIVE_REMOVABLE: u32 = 2;
const DRIVE_FIXED: u32 = 3;
const DRIVE_REMOTE: u32 = 4;

#[derive(Clone, Debug)]
pub struct Drive {
    pub root: String,
    pub label: String,
    pub kind: &'static str,
    pub total: u64,
    pub free: u64,
}

impl Drive {
    pub fn used(&self) -> u64 {
        self.total.saturating_sub(self.free)
    }
}

pub fn list_drives() -> Vec<Drive> {
    let mask = unsafe { GetLogicalDrives() };
    let mut drives = Vec::new();
    for i in 0..26 {
        if mask & (1 << i) == 0 {
            continue;
        }
        let letter = (b'A' + i as u8) as char;
        let root = format!("{letter}:\\");
        let wide = wide_nul(&root);
        let kind_code = unsafe { GetDriveTypeW(PCWSTR(wide.as_ptr())) };
        let kind = match kind_code {
            DRIVE_FIXED => "Disco",
            DRIVE_REMOVABLE => "Extraíble",
            DRIVE_REMOTE => "Red",
            _ => continue,
        };

        let mut free = 0u64;
        let mut total = 0u64;
        let mut total_free = 0u64;
        let ok = unsafe {
            GetDiskFreeSpaceExW(
                PCWSTR(wide.as_ptr()),
                Some(&mut free),
                Some(&mut total),
                Some(&mut total_free),
            )
        };
        if ok.is_err() || total == 0 {
            continue;
        }

        let mut name = [0u16; 64];
        let mut fs = [0u16; 16];
        let _ = unsafe {
            GetVolumeInformationW(
                PCWSTR(wide.as_ptr()),
                Some(&mut name),
                None,
                None,
                None,
                Some(&mut fs),
            )
        };
        let label = utf16_trim(&name);
        drives.push(Drive {
            root,
            label,
            kind,
            total,
            free,
        });
    }
    drives
}

pub fn cluster_size(root: &str) -> u64 {
    let wide = wide_nul(root);
    let mut sectors = 0u32;
    let mut bytes = 0u32;
    let ok = unsafe {
        windows::Win32::Storage::FileSystem::GetDiskFreeSpaceW(
            PCWSTR(wide.as_ptr()),
            Some(&mut sectors),
            Some(&mut bytes),
            None,
            None,
        )
    };
    if ok.is_ok() && sectors > 0 && bytes > 0 {
        sectors as u64 * bytes as u64
    } else {
        4096
    }
}

fn wide_nul(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn utf16_trim(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}

//! The graphics cards Windows shows the desktop on (no D3D, no COM: the
//! display-device list, and each card's memory from its driver's registry
//! key), for the launcher's GPU readout and vendor defaults.

use windows_sys::Win32::Graphics::Gdi::{DISPLAY_DEVICEW, EnumDisplayDevicesW};
use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_BINARY, RRF_RT_REG_QWORD, RRF_RT_REG_SZ, RegGetValueW};

use crate::wide;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GpuVendor {
    Amd,
    Nvidia,
    Intel,
    Other,
}

impl GpuVendor {
    pub fn is_nvidia(self) -> bool {
        self == GpuVendor::Nvidia
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdapterInfo {
    pub vendor: GpuVendor,
    pub vendor_id: u32,
    pub device_id: u32,
    pub name: String,
    pub vram_mb: u64,
}

impl AdapterInfo {
    /// The model without the maker's words ("RX 7600 XT").
    pub fn short_name(&self) -> String {
        let mut s = self.name.clone();
        for cut in ["AMD ", "Radeon(TM) ", "Radeon ", "NVIDIA ", "GeForce ", "Intel(R) ", "Intel ", "(TM)", "(R)"] {
            s = s.replace(cut, "");
        }
        let s = s.trim().to_owned();
        if self.vram_mb >= 1024 { format!("{s} \u{00b7} {} GB", (self.vram_mb + 512) / 1024) } else { s }
    }
}

fn hex_after(id: &str, tag: &str) -> u32 {
    id.find(tag)
        .and_then(|at| id.get(at + tag.len()..at + tag.len() + 4))
        .and_then(|h| u32::from_str_radix(h, 16).ok())
        .unwrap_or(0)
}

fn reg_string(key: &str, value: &str) -> Option<String> {
    let (k, v) = (wide(key), wide(value));
    let mut buf = vec![0u16; 512];
    let mut len = (buf.len() * 2) as u32;
    // SAFETY: NUL-terminated names and a buffer of the length given.
    let rc = unsafe {
        RegGetValueW(HKEY_LOCAL_MACHINE, k.as_ptr(), v.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), buf.as_mut_ptr().cast(), &mut len)
    };
    (rc == 0).then(|| String::from_utf16_lossy(&buf[..(len as usize / 2).saturating_sub(1)]))
}

fn reg_u64(key: &str, value: &str) -> Option<u64> {
    let (k, v) = (wide(key), wide(value));
    let mut out = 0u64;
    let mut len = 8u32;
    // SAFETY: NUL-terminated names and an 8-byte buffer.
    let rc = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            k.as_ptr(),
            v.as_ptr(),
            RRF_RT_REG_QWORD | RRF_RT_REG_BINARY,
            std::ptr::null_mut(),
            (&raw mut out).cast(),
            &mut len,
        )
    };
    (rc == 0 && len == 8).then_some(out)
}

/// Memory of the card whose driver is called `name`, from the display class key.
fn vram_mb(name: &str) -> u64 {
    const CLASS: &str = r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";
    for i in 0..16 {
        let key = format!(r"{CLASS}\{i:04}");
        if reg_string(&key, "DriverDesc").is_some_and(|d| d.eq_ignore_ascii_case(name))
            && let Some(bytes) = reg_u64(&key, "HardwareInformation.qwMemorySize")
        {
            return bytes / (1024 * 1024);
        }
    }
    0
}

/// Every distinct card on the desktop, the one with the most memory first.
pub fn probe_all() -> Vec<AdapterInfo> {
    let mut out: Vec<AdapterInfo> = Vec::new();
    for i in 0..16u32 {
        let mut dev = DISPLAY_DEVICEW { cb: size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
        // SAFETY: a filled structure of its size.
        if unsafe { EnumDisplayDevicesW(std::ptr::null(), i, &mut dev, 0) } == 0 {
            break;
        }
        let name = String::from_utf16_lossy(&dev.DeviceString[..dev.DeviceString.iter().position(|&c| c == 0).unwrap_or(0)]);
        let id = String::from_utf16_lossy(&dev.DeviceID[..dev.DeviceID.iter().position(|&c| c == 0).unwrap_or(0)]).to_uppercase();
        let vendor_id = hex_after(&id, "VEN_");
        let device_id = hex_after(&id, "DEV_");
        let vendor = match vendor_id {
            0x1002 => GpuVendor::Amd,
            0x10de => GpuVendor::Nvidia,
            0x8086 => GpuVendor::Intel,
            _ => GpuVendor::Other,
        };
        if name.is_empty() || vendor == GpuVendor::Other || out.iter().any(|a| a.name == name) {
            continue;
        }
        out.push(AdapterInfo { vendor, vendor_id, device_id, vram_mb: vram_mb(&name), name });
    }
    out.sort_by_key(|a| std::cmp::Reverse(a.vram_mb));
    out
}

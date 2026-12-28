//! Windows integration: window show/hide, memory use, single instance.
pub mod discord;
pub mod media;
pub mod system;
pub mod tray;

#[cfg(windows)]
mod imp {
    use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS, HWND};
    use windows_sys::Win32::System::ProcessStatus::{
        GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
    };
    use windows_sys::Win32::System::Threading::{CreateMutexW, GetCurrentProcess};
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    pub fn show(hwnd: isize) {
        unsafe {
            let h = hwnd as HWND;
            ShowWindow(h, SW_SHOW);
            if IsIconic(h) != 0 {
                ShowWindow(h, SW_RESTORE);
            }
            SetForegroundWindow(h);
        }
    }

    pub fn hide(hwnd: isize) {
        unsafe {
            ShowWindow(hwnd as HWND, SW_HIDE);
        }
    }

    pub fn is_visible(hwnd: isize) -> bool {
        unsafe { IsWindowVisible(hwnd as HWND) != 0 && IsIconic(hwnd as HWND) == 0 }
    }

    /// Working set in bytes.
    pub fn memory() -> u64 {
        unsafe {
            let mut c: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
            let size = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
            if GetProcessMemoryInfo(GetCurrentProcess(), &mut c, size) != 0 {
                c.WorkingSetSize as u64
            } else {
                0
            }
        }
    }

    /// False (after raising the other window) if the app is already running.
    pub fn claim_single_instance() -> bool {
        unsafe {
            let handle = CreateMutexW(
                std::ptr::null(),
                0,
                wide("Local\\RustifySingleInstance").as_ptr(),
            );
            if !handle.is_null() && GetLastError() == ERROR_ALREADY_EXISTS {
                let other = FindWindowW(std::ptr::null(), wide(crate::config::APP_NAME).as_ptr());
                if !other.is_null() {
                    show(other as isize);
                }
                return false;
            }
            true // the handle lives as long as the process
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn show(_: isize) {}
    pub fn hide(_: isize) {}
    pub fn is_visible(_: isize) -> bool {
        true
    }
    pub fn memory() -> u64 {
        std::fs::read_to_string("/proc/self/statm")
            .ok()
            .and_then(|s| s.split(' ').nth(1)?.parse::<u64>().ok())
            .map_or(0, |pages| pages * 4096)
    }
    pub fn claim_single_instance() -> bool {
        true
    }
}

pub use imp::*;

/// The app mark, drawn in code: a rounded glass tile with sound bars.
pub fn icon_rgba(size: u32) -> Vec<u8> {
    let mut out = vec![0u8; (size * size * 4) as usize];
    let s = size as f32;
    for y in 0..size {
        for x in 0..size {
            let (u, v) = ((x as f32 + 0.5) / s, (y as f32 + 0.5) / s);
            let r = 0.24;
            let dx = (r - u).max(u - (1.0 - r)).max(0.0);
            let dy = (r - v).max(v - (1.0 - r)).max(0.0);
            let alpha = ((r - (dx * dx + dy * dy).sqrt()) * s + 0.5).clamp(0.0, 1.0);
            let t = (u + v) / 2.0;
            let mut c = [90.0 + t * 60.0, 200.0 - t * 110.0, 230.0 + t * 20.0];
            for (cx, half) in [(0.26, 0.12), (0.42, 0.27), (0.58, 0.18), (0.74, 0.09)] {
                let dy = ((v - 0.5f32).abs() - half).max(0.0);
                let d = ((u - cx) * (u - cx) + dy * dy).sqrt();
                let cover = ((0.048 - d) * s + 0.5).clamp(0.0, 1.0);
                c = c.map(|k| k + (255.0 - k) * cover);
            }
            let i = ((y * size + x) * 4) as usize;
            out[i] = c[0] as u8;
            out[i + 1] = c[1] as u8;
            out[i + 2] = c[2] as u8;
            out[i + 3] = (alpha * 255.0) as u8;
        }
    }
    out
}

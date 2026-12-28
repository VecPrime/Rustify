//! Windows integration: window show/hide, memory use, single instance.
pub mod discord;
pub mod hotkeys;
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

/// The logo: four sound bars on a tile of glass, coloured to match the theme.
pub fn icon_rgba(size: u32, accent: [u8; 3], light: bool) -> Vec<u8> {
    fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
        std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
    }
    let accent = accent.map(f32::from);
    let white = [255.0; 3];
    let base = if light {
        [238.0, 241.0, 250.0]
    } else {
        [16.0, 18.0, 30.0]
    };
    let mut out = vec![0u8; (size * size * 4) as usize];
    let s = size as f32;
    for y in 0..size {
        for x in 0..size {
            let (u, v) = ((x as f32 + 0.5) / s, (y as f32 + 0.5) / s);
            // signed distance to the rounded square, in tile widths
            let r = 0.27;
            let (qx, qy) = ((u - 0.5).abs() - (0.5 - r), (v - 0.5).abs() - (0.5 - r));
            let edge = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r;
            let alpha = (0.5 - edge * s).clamp(0.0, 1.0);

            // coloured light pooling behind the glass, strongest at two corners
            let glow = |cx: f32, cy: f32| (1.0 - (u - cx).hypot(v - cy) / 0.95).max(0.0);
            let mut c = mix(base, accent, 0.75 * glow(0.08, 0.04).powi(2));
            c = mix(c, accent, 0.55 * glow(0.98, 1.0).powi(2));
            // sheen across the top half
            let sheen = (1.0 - (v + (u - 0.5) * 0.25) / 0.52).clamp(0.0, 1.0);
            c = mix(c, white, 0.16 * sheen);

            for (cx, half) in [(0.26, 0.11), (0.42, 0.26), (0.58, 0.18), (0.74, 0.08)] {
                let dy = ((v - 0.5f32).abs() - half).max(0.0);
                let d = (u - cx).hypot(dy) - 0.056;
                let halo = (1.0 - d.max(0.0) / 0.09).clamp(0.0, 1.0);
                c = mix(c, accent, 0.35 * halo * halo);
                let t = ((v - 0.24) / 0.52).clamp(0.0, 1.0);
                let fill = if light {
                    mix(accent, [20.0, 24.0, 40.0], 0.35 * t)
                } else {
                    mix(mix(accent, white, 0.85), accent, t)
                };
                c = mix(c, fill, (0.5 - d * s).clamp(0.0, 1.0));
            }

            // bright rim where the glass catches the light
            let rim = (1.0 - (-edge * s - 0.5).abs() / (s * 0.012).max(1.0)).clamp(0.0, 1.0);
            let lit = 0.18 + 0.5 * ((u + v) / 2.0 - 0.5).abs() * 2.0;
            c = mix(c, white, rim * lit);

            let i = ((y * size + x) * 4) as usize;
            for k in 0..3 {
                out[i + k] = c[k].round() as u8;
            }
            out[i + 3] = (alpha * 255.0).round() as u8;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    /// `cargo test export_icon -- --ignored` writes the artwork behind assets/icon.ico.
    #[test]
    #[ignore]
    fn export_icon() {
        let rgba = super::icon_rgba(512, crate::config::DEFAULT_ACCENT, false);
        std::fs::write(std::env::temp_dir().join("rustify-icon.rgba"), rgba).unwrap();
    }
}

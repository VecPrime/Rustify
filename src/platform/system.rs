//! Start-with-Windows and track-change notifications.
use crate::config::Startup;

/// Identity Windows shows on our notifications.
const APP_ID: &str = "VecPrime.Rustify";

#[cfg(windows)]
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

#[cfg(windows)]
fn set_value(key: &str, name: &str, value: Option<&str>) {
    use windows_sys::Win32::System::Registry::*;
    let (key, name) = (wide(key), wide(name));
    unsafe {
        match value {
            Some(v) => {
                let data = wide(v);
                RegSetKeyValueW(
                    HKEY_CURRENT_USER,
                    key.as_ptr(),
                    name.as_ptr(),
                    REG_SZ,
                    data.as_ptr().cast(),
                    (data.len() * 2) as u32,
                );
            }
            None => {
                RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr());
            }
        }
    }
}

/// Opens the Windows page where notifications are allowed or muted.
pub fn open_notification_settings() {
    #[cfg(windows)]
    if let Err(e) = std::process::Command::new("explorer.exe")
        .arg("ms-settings:notifications")
        .spawn()
    {
        log::warn!("could not open notification settings: {e}");
    }
}

pub fn set_startup(mode: Startup) {
    #[cfg(windows)]
    {
        let command = std::env::current_exe().ok().map(|exe| {
            let flag = if mode == Startup::Minimized {
                " --minimized"
            } else {
                ""
            };
            format!("\"{}\"{flag}", exe.display())
        });
        set_value(
            r"Software\Microsoft\Windows\CurrentVersion\Run",
            "Rustify",
            command.as_deref().filter(|_| mode != Startup::No),
        );
    }
    #[cfg(not(windows))]
    let _ = mode;
}

/// Unpackaged apps need a registered name before Windows will show their toasts.
pub fn register_notifications() {
    #[cfg(windows)]
    set_value(
        &format!(r"Software\Classes\AppUserModelId\{APP_ID}"),
        "DisplayName",
        Some("Rustify"),
    );
}

pub fn notify(title: &str, body: &str) {
    #[cfg(windows)]
    {
        use tauri_winrt_notification::Toast;
        let shown = Toast::new(APP_ID)
            .title(title)
            .text1(body)
            .sound(None)
            .show();
        if let Err(e) = shown {
            log::warn!("notification failed: {e}");
        }
    }
    #[cfg(not(windows))]
    let _ = (title, body, APP_ID);
}

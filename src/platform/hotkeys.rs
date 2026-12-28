//! Optional system-wide shortcuts, so music can be controlled from inside a game.
#[cfg(windows)]
use crate::player::Cmd;
use crate::player::{state::PlayerState, CmdTx};
use tokio::sync::watch;

/// What each shortcut does, for the settings page.
pub const KEYS: [(&str, &str); 6] = [
    ("Ctrl + Alt + Space", "Play or pause"),
    ("Ctrl + Alt + Right", "Next song"),
    ("Ctrl + Alt + Left", "Previous song"),
    ("Ctrl + Alt + Up", "Volume up"),
    ("Ctrl + Alt + Down", "Volume down"),
    ("Ctrl + Alt + L", "Save the song to Liked Songs"),
];

pub struct Hotkeys {
    #[cfg(windows)]
    thread: u32,
}

impl Hotkeys {
    /// Returns the handle (dropping it removes the shortcuts) and how many were taken
    /// by another program.
    #[cfg(windows)]
    pub fn start(
        cmds: CmdTx,
        state: watch::Receiver<PlayerState>,
        like: impl Fn(String) + Send + 'static,
    ) -> Option<(Self, usize)> {
        use windows_sys::Win32::System::Threading::GetCurrentThreadId;
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetMessageW, MSG, WM_HOTKEY};

        let (ready, started) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let keys = [VK_SPACE, VK_RIGHT, VK_LEFT, VK_UP, VK_DOWN, b'L' as u16];
            let mut failed = 0;
            for (id, key) in keys.iter().enumerate() {
                let modifiers = MOD_CONTROL | MOD_ALT;
                // SAFETY: registers against this thread's own message queue.
                let ok = unsafe {
                    RegisterHotKey(std::ptr::null_mut(), id as i32, modifiers, u32::from(*key))
                };
                failed += usize::from(ok == 0);
            }
            let _ = ready.send((unsafe { GetCurrentThreadId() }, failed));
            let mut message: MSG = unsafe { std::mem::zeroed() };
            // ends when the handle posts WM_QUIT; Windows then frees the shortcuts
            while unsafe { GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) } > 0 {
                if message.message != WM_HOTKEY {
                    continue;
                }
                let (volume, uri) = {
                    let s = state.borrow();
                    (s.volume, s.track.as_ref().map(|t| t.uri.clone()))
                };
                let cmd = match message.wParam {
                    0 => Cmd::Toggle,
                    1 => Cmd::Next,
                    2 => Cmd::Prev,
                    3 => Cmd::Volume((volume + 5).min(100)),
                    4 => Cmd::Volume(volume.saturating_sub(5)),
                    _ => {
                        if let Some(uri) = uri {
                            like(uri);
                        }
                        continue;
                    }
                };
                let _ = cmds.try_send(cmd);
            }
        });
        let (thread, failed) = started.recv().ok()?;
        Some((Self { thread }, failed))
    }

    #[cfg(not(windows))]
    pub fn start(
        _: CmdTx,
        _: watch::Receiver<PlayerState>,
        _: impl Fn(String) + Send + 'static,
    ) -> Option<(Self, usize)> {
        None
    }
}

#[cfg(windows)]
impl Drop for Hotkeys {
    fn drop(&mut self) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{PostThreadMessageW, WM_QUIT};
        // SAFETY: posting to a thread id is harmless if it has already gone.
        unsafe {
            PostThreadMessageW(self.thread, WM_QUIT, 0, 0);
        }
    }
}

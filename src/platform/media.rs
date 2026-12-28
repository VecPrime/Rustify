//! Media keys and the Windows volume overlay (SMTC) via souvlaki.
use crate::player::{state::PlayerState, Cmd, CmdTx};
use souvlaki::{
    MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig,
};
use std::time::Duration;
use tokio::sync::watch;

pub fn spawn(
    hwnd: isize,
    cmds: CmdTx,
    mut state: watch::Receiver<PlayerState>,
    runtime: tokio::runtime::Handle,
) {
    std::thread::spawn(move || {
        let config = PlatformConfig {
            dbus_name: "glasswave",
            display_name: crate::config::APP_NAME,
            hwnd: (hwnd != 0).then_some(hwnd as *mut std::ffi::c_void),
        };
        let mut controls = match MediaControls::new(config) {
            Ok(c) => c,
            Err(e) => return log::warn!("media controls unavailable: {e:?}"),
        };
        let events = state.clone();
        let attached = controls.attach(move |event| {
            let playing = events.borrow().playing;
            let cmd = match event {
                MediaControlEvent::Toggle => Some(Cmd::Toggle),
                MediaControlEvent::Play if !playing => Some(Cmd::Toggle),
                MediaControlEvent::Pause | MediaControlEvent::Stop if playing => Some(Cmd::Toggle),
                MediaControlEvent::Next => Some(Cmd::Next),
                MediaControlEvent::Previous => Some(Cmd::Prev),
                MediaControlEvent::SetPosition(MediaPosition(p)) => {
                    Some(Cmd::Seek(p.as_millis() as u32))
                }
                _ => None,
            };
            if let Some(cmd) = cmd {
                let _ = cmds.try_send(cmd);
            }
        });
        if let Err(e) = attached {
            return log::warn!("media keys unavailable: {e:?}");
        }
        let mut last_uri = String::new();
        while runtime.block_on(state.changed()).is_ok() {
            let s = state.borrow_and_update().clone();
            let Some(track) = &s.track else { continue };
            if track.uri != last_uri {
                last_uri = track.uri.clone();
                let _ = controls.set_metadata(MediaMetadata {
                    title: Some(&track.title),
                    artist: Some(&track.artists),
                    album: Some(&track.album),
                    cover_url: track.cover.as_deref(),
                    duration: Some(Duration::from_millis(track.duration_ms as u64)),
                });
            }
            let progress = Some(MediaPosition(Duration::from_millis(s.position() as u64)));
            let _ = controls.set_playback(if s.playing {
                MediaPlayback::Playing { progress }
            } else {
                MediaPlayback::Paused { progress }
            });
        }
    });
}

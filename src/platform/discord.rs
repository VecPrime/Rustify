//! Optional Rich Presence. Needs a Discord application ID from the user.
use crate::config::Settings;
use crate::player::state::PlayerState;
use discord_rich_presence::activity::{Activity, ActivityType, Assets, Timestamps};
use discord_rich_presence::{DiscordIpc, DiscordIpcClient};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::watch;

pub fn spawn(
    mut settings: watch::Receiver<Settings>,
    mut state: watch::Receiver<PlayerState>,
    runtime: tokio::runtime::Handle,
) {
    std::thread::spawn(move || {
        let mut client: Option<(String, DiscordIpcClient)> = None;
        let mut shown = String::new();
        loop {
            let open = runtime.block_on(async {
                tokio::select! {
                    r = state.changed() => r.is_ok(),
                    r = settings.changed() => r.is_ok(),
                }
            });
            if !open {
                return;
            }
            let (enabled, id) = {
                let s = settings.borrow_and_update();
                (s.discord, s.discord_app_id.trim().to_string())
            };
            let now = state.borrow_and_update().clone();
            if !enabled || id.is_empty() {
                if let Some((_, mut c)) = client.take() {
                    let _ = c.close();
                }
                shown.clear();
                continue;
            }
            let key = match &now.track {
                Some(t) if now.playing => format!("{}{}", t.uri, now.position_ms),
                _ => String::new(),
            };
            if key == shown {
                continue;
            }
            if client.as_ref().is_none_or(|(old, _)| *old != id) {
                let mut c = DiscordIpcClient::new(&id);
                if c.connect().is_err() {
                    continue; // Discord isn't running; try again on the next change
                }
                client = Some((id.clone(), c));
            }
            let Some((_, c)) = client.as_mut() else {
                continue;
            };
            let result = match (&now.track, now.playing) {
                (Some(t), true) => {
                    let start = SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .unwrap_or(Duration::ZERO)
                        .saturating_sub(Duration::from_millis(now.position() as u64))
                        .as_secs() as i64;
                    let mut activity = Activity::new()
                        .activity_type(ActivityType::Listening)
                        .details(&t.title)
                        .state(&t.artists)
                        .timestamps(
                            Timestamps::new()
                                .start(start)
                                .end(start + (t.duration_ms / 1000) as i64),
                        );
                    if let Some(cover) = &t.cover {
                        activity =
                            activity.assets(Assets::new().large_image(cover).large_text(&t.album));
                    }
                    c.set_activity(activity)
                }
                _ => c.clear_activity(),
            };
            match result {
                Ok(()) => shown = key,
                Err(_) => client = None,
            }
        }
    });
}

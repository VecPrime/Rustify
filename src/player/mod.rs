//! Playback engine: a librespot Connect device, driven through a bounded channel.
pub mod dsp;
pub mod rules;
pub mod sink;
pub mod state;

use crate::api::backoff;
use crate::auth;
use crate::config::{Loudness, Settings, APP_NAME};
use librespot_connect::{
    ConnectConfig, LoadContextOptions, LoadRequest, LoadRequestOptions, Options, PlayingTrack,
    QueueSnapshot, Spirc,
};
use librespot_core::{authentication::Credentials, config::DeviceType, Session, SessionConfig};
use librespot_metadata::audio::UniqueFields;
use librespot_playback::config::{Bitrate, PlayerConfig};
use librespot_playback::mixer::{self, MixerConfig};
use librespot_playback::player::{Player, PlayerEvent};
use state::*;
use std::time::Duration;
use tokio::sync::{mpsc, watch};

#[derive(Debug, Clone)]
pub enum Cmd {
    /// Play a context (album, playlist, artist) or a list of tracks, starting at `start`.
    Load {
        context: Option<String>,
        tracks: Vec<String>,
        start: Option<String>,
    },
    /// Start a list part-way through a song.
    Resume {
        context: Option<String>,
        tracks: Vec<String>,
        start: String,
        position_ms: u32,
    },
    /// Show the chosen song at once, before its audio has arrived.
    Preview(Box<NowPlaying>),
    Toggle,
    Next,
    Prev,
    Seek(u32),
    Volume(u8),
    Shuffle(bool),
    Repeat(Repeat),
    Enqueue(String),
    PlayNext(String),
    Reorder {
        shown: Vec<String>,
        order: Vec<usize>,
    },
    Sleep(Option<Sleep>),
    /// Rebuild the connection (bitrate or account change).
    Restart,
}

pub type CmdTx = mpsc::Sender<Cmd>;

pub struct Engine {
    pub cmds: CmdTx,
    pub state: watch::Receiver<PlayerState>,
}

/// Starts the engine on the current tokio runtime.
pub fn start(settings: watch::Receiver<Settings>) -> Engine {
    let (cmd_tx, cmd_rx) = mpsc::channel(64);
    let (state_tx, state_rx) = watch::channel(PlayerState {
        volume: settings.borrow().volume,
        ..Default::default()
    });
    tokio::spawn(run(settings, cmd_rx, state_tx));
    Engine {
        cmds: cmd_tx,
        state: state_rx,
    }
}

enum Ended {
    Restart,
    Lost,
    AppClosing,
}

async fn run(
    settings: watch::Receiver<Settings>,
    mut cmds: mpsc::Receiver<Cmd>,
    state: watch::Sender<PlayerState>,
) {
    let device_id = device_id();
    let mut attempt = 0u32;
    let mut memory = Memory::default();
    loop {
        let started = std::time::Instant::now();
        let current = settings.borrow().clone();
        match session(&current, &device_id, &mut cmds, &state, &mut memory).await {
            Ok(Ended::AppClosing) => return,
            Ok(Ended::Restart) => {
                memory.note(&state.borrow());
                attempt = 0;
                continue;
            }
            Ok(Ended::Lost) => {
                if started.elapsed() > Duration::from_secs(60) {
                    attempt = 0;
                }
            }
            Err(e) => {
                log::warn!("playback connection failed: {e:#}");
                let text = format!("{e:#}").to_lowercase();
                if text.contains("premium") {
                    state.send_modify(|s| s.link = Link::NeedsPremium);
                    if !wait_for_restart(&mut cmds).await {
                        return;
                    }
                    continue;
                }
                if text.contains("not signed in")
                    || text.contains("invalid_grant")
                    || text.contains("badcredentials")
                {
                    memory = Memory::default();
                    state.send_modify(|s| {
                        s.link = Link::NeedsSignIn;
                        s.track = None;
                        s.playing = false;
                    });
                    if !wait_for_restart(&mut cmds).await {
                        return;
                    }
                    continue;
                }
            }
        }
        memory.note(&state.borrow());
        state.send_modify(|s| {
            s.link = Link::Reconnecting;
            s.position_ms = s.position();
            s.playing = false;
        });
        let delay = backoff(attempt);
        attempt = attempt.saturating_add(1);
        tokio::select! {
            _ = tokio::time::sleep(delay) => {}
            cmd = cmds.recv() => match cmd {
                None => return,
                // a track clicked while offline starts once we're back
                Some(Cmd::Load { context, tracks, start }) => {
                    let first = start.clone().or_else(|| tracks.first().cloned()).unwrap_or_default();
                    memory.source = Some((context, tracks));
                    memory.resume = Some((first, 0, true));
                }
                Some(_) => {}
            },
        }
    }
}

/// What was playing, so a reconnect can carry on where it stopped.
#[derive(Default)]
struct Memory {
    source: Option<(Option<String>, Vec<String>)>,
    /// (track, position, was playing)
    resume: Option<(String, u32, bool)>,
}

impl Memory {
    fn note(&mut self, s: &PlayerState) {
        // keep the first snapshot of an outage; later retries see a paused state
        if self.resume.is_none() {
            self.resume = s
                .track
                .as_ref()
                .map(|t| (t.uri.clone(), s.position(), s.playing));
        }
    }
}

fn resume(
    spirc: &Spirc,
    memory: &mut Memory,
    state: &watch::Sender<PlayerState>,
) -> Result<(), librespot_core::Error> {
    let (Some((uri, position, playing)), Some((context, tracks))) =
        (memory.resume.take(), memory.source.clone())
    else {
        return Ok(());
    };
    if !playing {
        return Ok(()); // don't grab playback from another device for a paused track
    }
    load(
        spirc,
        state,
        context,
        tracks,
        Some(uri).filter(|u| !u.is_empty()),
        position,
    )
}

fn load(
    spirc: &Spirc,
    state: &watch::Sender<PlayerState>,
    context: Option<String>,
    tracks: Vec<String>,
    start: Option<String>,
    seek_to: u32,
) -> Result<(), librespot_core::Error> {
    let (shuffle, repeat) = {
        let s = state.borrow();
        (s.shuffle, s.repeat)
    };
    let options = LoadRequestOptions {
        start_playing: true,
        seek_to,
        context_options: Some(LoadContextOptions::Options(Options {
            shuffle,
            repeat: repeat == Repeat::Context,
            repeat_track: repeat == Repeat::Track,
        })),
        playing_track: start.map(PlayingTrack::Uri),
    };
    let request = match context {
        Some(uri) => LoadRequest::from_context_uri(uri, options),
        None => LoadRequest::from_tracks(tracks, options),
    };
    spirc.activate()?;
    spirc.set_volume(to_u16(state.borrow().volume))?;
    spirc.load(request)?;
    state.send_modify(|s| s.loading = true);
    Ok(())
}

async fn wait_for_restart(cmds: &mut mpsc::Receiver<Cmd>) -> bool {
    while let Some(cmd) = cmds.recv().await {
        if matches!(cmd, Cmd::Restart) {
            return true;
        }
    }
    false
}

/// A stable device ID so phones remember this computer.
fn device_id() -> String {
    let path = crate::config::data_dir().join("device-id");
    if let Ok(id) = std::fs::read_to_string(&path) {
        if id.len() >= 32 {
            return id;
        }
    }
    let id: String = (0..40)
        .map(|_| std::char::from_digit(rand::random::<u32>() % 16, 16).unwrap_or('0'))
        .collect();
    let _ = std::fs::write(path, &id);
    id
}

async fn session(
    settings: &Settings,
    device_id: &str,
    cmds: &mut mpsc::Receiver<Cmd>,
    state: &watch::Sender<PlayerState>,
    memory: &mut Memory,
) -> anyhow::Result<Ended> {
    state.send_modify(|s| {
        if s.link != Link::Reconnecting {
            s.link = Link::Connecting;
        }
    });
    let token = auth::stream_token().await?;

    let session = Session::new(
        SessionConfig {
            device_id: device_id.to_string(),
            autoplay: Some(settings.autoplay),
            proxy: settings.proxy().and_then(|p| p.parse().ok()),
            ..Default::default()
        },
        None,
    );
    let player_config = PlayerConfig {
        bitrate: match settings.bitrate {
            96 => Bitrate::Bitrate96,
            320 => Bitrate::Bitrate320,
            _ => Bitrate::Bitrate160,
        },
        // crossfade needs the next track ready before this one ends
        gapless: settings.gapless || settings.crossfade > 0,
        normalisation: settings.normalisation,
        normalisation_pregain_db: match settings.loudness {
            Loudness::Quiet => -6.0,
            Loudness::Normal => 0.0,
            Loudness::Loud => 3.0,
        },
        position_update_interval: None,
        ..Default::default()
    };
    let mixer_builder = mixer::find(None).ok_or_else(|| anyhow::anyhow!("no mixer"))?;
    let mixer = mixer_builder(MixerConfig::default())?;
    let device = settings.output_device.clone();
    let volume_getter = mixer.get_soft_volume();
    let player = Player::new(
        player_config,
        session.clone(),
        Box::new(sink::Unity),
        move || sink::build(device, volume_getter),
    );
    let mut events = player.get_player_event_channel();

    let volume = state.borrow().volume;
    let (spirc, task) = Spirc::new(
        ConnectConfig {
            name: APP_NAME.to_string(),
            device_type: DeviceType::Computer,
            initial_volume: to_u16(volume),
            ..Default::default()
        },
        session.clone(),
        Credentials::with_access_token(token),
        player.clone(),
        mixer.clone(),
    )
    .await?;
    let mut queue = spirc.queue_watch();
    let task = tokio::spawn(task);
    let mut task = std::pin::pin!(task);

    state.send_modify(|s| {
        s.link = Link::Ready;
        s.notice = None;
    });
    let mut checks = tokio::time::interval(Duration::from_secs(5));
    // the device needs a moment to register before it accepts a load
    let settle = tokio::time::sleep(Duration::from_secs(2));
    let mut settle = std::pin::pin!(settle);
    let mut resumed = false;
    let mut watch_rules = tokio::time::interval(Duration::from_millis(400));
    watch_rules.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    // the track whose rules have already been acted on
    let mut ruled = Ruled::default();

    let ended = loop {
        tokio::select! {
            cmd = cmds.recv() => match cmd {
                None => break Ended::AppClosing,
                Some(Cmd::Restart) => break Ended::Restart,
                Some(cmd) => {
                    if let Cmd::Load { context, tracks, .. } | Cmd::Resume { context, tracks, .. } = &cmd {
                        memory.source = Some((context.clone(), tracks.clone()));
                        memory.resume = None;
                    }
                    if let Err(e) = apply(&spirc, cmd, state) {
                        log::warn!("command failed: {e}");
                        break Ended::Lost;
                    }
                }
            },
            event = events.recv() => match event {
                Some(event) => on_event(event, state),
                None => break Ended::Lost,
            },
            changed = queue.changed() => {
                if changed.is_err() { break Ended::Lost; }
                let snapshot: QueueSnapshot = queue.borrow_and_update().clone();
                state.send_modify(|s| {
                    s.upcoming = snapshot.upcoming.iter().map(|t| (t.uri.clone(), t.queued)).collect();
                });
            },
            _ = checks.tick() => {
                if session.is_invalid() { break Ended::Lost; }
                if !settings.explicit && !session.filter_explicit_content() {
                    session.set_user_attribute("filter-explicit-content", "1");
                    player.emit_filter_explicit_content_changed_event(true);
                }
                if session.get_user_attribute("type").is_some_and(|t| t != "premium") {
                    let _ = spirc.shutdown();
                    anyhow::bail!("Spotify Premium is required");
                }
            },
            _ = watch_rules.tick() => {
                if let Err(e) = enforce(&spirc, state, &mut ruled) {
                    log::warn!("could not apply a rule: {e}");
                }
            },
            _ = &mut settle, if !resumed => {
                resumed = true;
                if let Err(e) = resume(&spirc, memory, state) {
                    log::warn!("could not resume: {e}");
                }
            },
            _ = &mut task => break Ended::Lost,
        }
    };

    let _ = spirc.shutdown();
    if !task.is_finished() {
        let _ = tokio::time::timeout(Duration::from_secs(2), &mut task).await;
    }
    player.stop();
    session.shutdown();
    Ok(ended)
}

#[derive(Default)]
struct Ruled {
    uri: String,
    started: bool,
    ended: bool,
}

/// Skips blocked tracks, honours trims and runs the sleep timer.
fn enforce(
    spirc: &Spirc,
    state: &watch::Sender<PlayerState>,
    done: &mut Ruled,
) -> Result<(), librespot_core::Error> {
    let (uri, artists, duration, position, playing, sleep) = {
        let s = state.borrow();
        let Some(t) = &s.track else {
            return Ok(());
        };
        (
            t.uri.clone(),
            t.artists.clone(),
            t.duration_ms,
            s.position(),
            s.playing,
            s.sleep,
        )
    };
    if done.uri != uri {
        let finished_one = !done.uri.is_empty();
        *done = Ruled {
            uri: uri.clone(),
            ..Default::default()
        };
        if sleep == Some(Sleep::EndOfTrack) && finished_one {
            spirc.pause()?;
            state.send_modify(|s| s.sleep = None);
            return Ok(());
        }
    }
    if !playing {
        return Ok(());
    }
    if matches!(sleep, Some(Sleep::At(at)) if at <= std::time::Instant::now()) {
        spirc.pause()?;
        state.send_modify(|s| s.sleep = None);
        return Ok(());
    }
    if rules::with(|r| r.blocks(&uri, &artists)) {
        if !done.ended {
            done.ended = true;
            spirc.next()?;
        }
        return Ok(());
    }
    let start = rules::with(|r| r.start_of(&uri));
    if !done.started {
        done.started = true;
        if position < start && start < duration {
            spirc.set_position_ms(start)?;
            state.send_modify(|s| s.anchor(start, true));
        }
    }
    if !done.ended && rules::with(|r| r.end_of(&uri, duration)).is_some_and(|end| position >= end) {
        done.ended = true;
        spirc.next()?;
    }
    Ok(())
}

fn apply(
    spirc: &Spirc,
    cmd: Cmd,
    state: &watch::Sender<PlayerState>,
) -> Result<(), librespot_core::Error> {
    match cmd {
        Cmd::Load {
            context,
            tracks,
            start,
        } => load(spirc, state, context, tracks, start, 0)?,
        Cmd::Resume {
            context,
            tracks,
            start,
            position_ms,
        } => load(spirc, state, context, tracks, Some(start), position_ms)?,
        Cmd::Preview(track) => state.send_modify(|s| {
            s.track = Some(*track);
            s.anchor(0, false);
            s.loading = true;
        }),
        Cmd::Toggle => {
            if state.borrow().track.is_none() {
                // nothing loaded yet: pick up wherever the account last was
                spirc.transfer(None)?;
            } else {
                spirc.activate()?;
                spirc.play_pause()?;
            }
        }
        Cmd::Next => spirc.next()?,
        Cmd::Prev => spirc.prev()?,
        Cmd::Seek(ms) => {
            spirc.set_position_ms(ms)?;
            state.send_modify(|s| {
                let playing = s.playing;
                s.anchor(ms, playing);
            });
        }
        Cmd::Volume(v) => {
            // ignored by Spotify until we're the active device; `load` re-applies it
            spirc.set_volume(to_u16(v))?;
            state.send_modify(|s| s.volume = v);
        }
        Cmd::Shuffle(on) => {
            spirc.shuffle(on)?;
            state.send_modify(|s| s.shuffle = on);
        }
        Cmd::Repeat(mode) => {
            spirc.repeat(mode == Repeat::Context)?;
            spirc.repeat_track(mode == Repeat::Track)?;
            state.send_modify(|s| s.repeat = mode);
        }
        Cmd::Enqueue(uri) => spirc.add_to_queue(uri)?,
        Cmd::PlayNext(uri) => spirc.play_next(uri)?,
        Cmd::Reorder { shown, order } => spirc.set_upcoming(shown, order)?,
        Cmd::Sleep(sleep) => state.send_modify(|s| s.sleep = sleep),
        Cmd::Restart => {}
    }
    Ok(())
}

/// The decoder runs ahead of the speakers by whatever the crossfade is holding.
fn heard(decoded_ms: u32) -> u32 {
    decoded_ms.saturating_sub(sink::STATS.delay_ms.load(std::sync::atomic::Ordering::Relaxed) as u32)
}

fn on_event(event: PlayerEvent, state: &watch::Sender<PlayerState>) {
    match event {
        PlayerEvent::TrackChanged { audio_item } => {
            let (artists, album) = match &audio_item.unique_fields {
                UniqueFields::Track { artists, album, .. } => (
                    artists
                        .0
                        .iter()
                        .map(|a| a.name.clone())
                        .collect::<Vec<_>>()
                        .join(", "),
                    album.clone(),
                ),
                UniqueFields::Episode { show_name, .. } => (show_name.clone(), String::new()),
                UniqueFields::Local { artists, album, .. } => (
                    artists.clone().unwrap_or_default(),
                    album.clone().unwrap_or_default(),
                ),
            };
            let cover = audio_item
                .covers
                .iter()
                .filter(|c| c.width >= 300)
                .min_by_key(|c| c.width)
                .or_else(|| audio_item.covers.iter().max_by_key(|c| c.width))
                .map(|c| c.url.clone());
            let track = NowPlaying {
                uri: audio_item.uri.clone(),
                title: audio_item.name.clone(),
                artists,
                album,
                cover,
                duration_ms: audio_item.duration_ms,
            };
            state.send_modify(|s| s.track = Some(track));
        }
        PlayerEvent::Loading { position_ms, .. } => state.send_modify(|s| {
            s.anchor(position_ms, false);
            s.loading = true;
        }),
        PlayerEvent::Playing { position_ms, .. } => {
            state.send_modify(|s| s.anchor(heard(position_ms), true))
        }
        PlayerEvent::Paused { position_ms, .. } => {
            state.send_modify(|s| s.anchor(heard(position_ms), false))
        }
        PlayerEvent::Seeked { position_ms, .. }
        | PlayerEvent::PositionCorrection { position_ms, .. } => state.send_modify(|s| {
            let playing = s.playing;
            s.anchor(position_ms, playing);
        }),
        PlayerEvent::Stopped { .. } => state.send_modify(|s| {
            s.playing = false;
            s.loading = false;
        }),
        PlayerEvent::Unavailable { .. } => {
            state.send_modify(|s| s.notice = Some("That track isn't available to play.".into()))
        }
        PlayerEvent::VolumeChanged { volume } => state.send_modify(|s| s.volume = from_u16(volume)),
        PlayerEvent::ShuffleChanged { shuffle } => state.send_modify(|s| s.shuffle = shuffle),
        PlayerEvent::RepeatChanged { context, track } => state.send_modify(|s| {
            s.repeat = if track {
                Repeat::Track
            } else if context {
                Repeat::Context
            } else {
                Repeat::Off
            }
        }),
        _ => {}
    }
}

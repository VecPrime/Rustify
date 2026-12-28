//! Wraps the rodio/WASAPI sink to report buffer health for the debug badge.
use librespot_playback::audio_backend::{Sink, SinkResult};
use librespot_playback::config::AudioFormat;
use librespot_playback::convert::Converter;
use librespot_playback::decoder::AudioPacket;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::time::Instant;

#[derive(Default)]
pub struct SinkStats {
    pub running: AtomicBool,
    pub packets: AtomicU64,
    /// Longest wait for audio data since playback last started, in ms.
    pub worst_gap_ms: AtomicU64,
}

pub static STATS: SinkStats = SinkStats {
    running: AtomicBool::new(false),
    packets: AtomicU64::new(0),
    worst_gap_ms: AtomicU64::new(0),
};

struct Metered {
    inner: Box<dyn Sink>,
    last_done: Option<Instant>,
}

impl Sink for Metered {
    fn start(&mut self) -> SinkResult<()> {
        STATS.running.store(true, Relaxed);
        STATS.worst_gap_ms.store(0, Relaxed);
        self.last_done = None;
        self.inner.start()
    }

    fn stop(&mut self) -> SinkResult<()> {
        STATS.running.store(false, Relaxed);
        self.inner.stop()
    }

    fn write(&mut self, packet: AudioPacket, converter: &mut Converter) -> SinkResult<()> {
        if let Some(t) = self.last_done {
            STATS
                .worst_gap_ms
                .fetch_max(t.elapsed().as_millis() as u64, Relaxed);
        }
        let result = self.inner.write(packet, converter);
        STATS.packets.fetch_add(1, Relaxed);
        self.last_done = Some(Instant::now());
        result
    }
}

pub fn build() -> Box<dyn Sink> {
    let backend = librespot_playback::audio_backend::find(None).expect("audio backend compiled in");
    Box::new(Metered {
        inner: backend(None, AudioFormat::default()),
        last_done: None,
    })
}

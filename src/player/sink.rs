//! The audio path: librespot → equalizer → mono → crossfade → volume → WASAPI.
use super::dsp::{self, Crossfader, Equalizer};
use cpal::traits::{DeviceTrait, HostTrait};
use librespot_playback::audio_backend::{Sink, SinkResult};
use librespot_playback::config::AudioFormat;
use librespot_playback::convert::Converter;
use librespot_playback::decoder::AudioPacket;
use librespot_playback::mixer::VolumeGetter;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, PoisonError};
use std::time::Instant;

#[derive(Default)]
pub struct SinkStats {
    pub running: AtomicBool,
    pub packets: AtomicU64,
    /// Longest wait for audio data since playback last started, in ms.
    pub worst_gap_ms: AtomicU64,
    /// How far the speakers lag the decoder because of crossfade, in ms.
    pub delay_ms: AtomicU64,
}

pub static STATS: SinkStats = SinkStats {
    running: AtomicBool::new(false),
    packets: AtomicU64::new(0),
    worst_gap_ms: AtomicU64::new(0),
    delay_ms: AtomicU64::new(0),
};

/// Settings that apply while music is playing.
#[derive(Clone, Copy)]
pub struct Sound {
    pub eq_on: bool,
    pub eq: [f32; 6],
    pub mono: bool,
    pub crossfade: u8,
}

static SOUND: Mutex<Sound> = Mutex::new(Sound {
    eq_on: false,
    eq: [0.0; 6],
    mono: false,
    crossfade: 0,
});

pub fn set_sound(sound: Sound) {
    *SOUND.lock().unwrap_or_else(PoisonError::into_inner) = sound;
}

/// Names of the output devices Windows offers.
pub fn devices() -> Vec<String> {
    cpal::default_host()
        .output_devices()
        .map(|d| d.filter_map(|d| d.name().ok()).collect())
        .unwrap_or_default()
}

struct Output {
    inner: Box<dyn Sink>,
    volume: Box<dyn VolumeGetter + Send>,
    eq: Equalizer,
    fader: Crossfader,
    last_done: Option<Instant>,
}

impl Output {
    fn send(&mut self, samples: Vec<f64>, converter: &mut Converter) -> SinkResult<()> {
        STATS
            .delay_ms
            .store((self.fader.held() / 2 * 1000 / dsp::RATE) as u64, Relaxed);
        // Volume is set on the device queue, so the slider acts on audio
        // that is already waiting to be heard.
        self.inner.gain(self.volume.attenuation_factor() as f32);
        if samples.is_empty() {
            return Ok(());
        }
        self.inner.write(AudioPacket::Samples(samples), converter)
    }
}

impl Sink for Output {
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
        let result = match packet {
            AudioPacket::Samples(mut samples) => {
                let sound = *SOUND.lock().unwrap_or_else(PoisonError::into_inner);
                self.eq.set(sound.eq_on, sound.eq);
                self.eq.process(&mut samples);
                if sound.mono {
                    dsp::to_mono(&mut samples);
                }
                self.fader.set_seconds(sound.crossfade);
                let ready = self.fader.push(&samples);
                self.send(ready, converter)
            }
            raw => self.inner.write(raw, converter),
        };
        STATS.packets.fetch_add(1, Relaxed);
        self.last_done = Some(Instant::now());
        result
    }

    fn boundary(&mut self) {
        self.fader.boundary();
    }

    fn clear(&mut self) {
        self.fader.clear();
        self.inner.clear();
        STATS.delay_ms.store(0, Relaxed);
    }

    fn finish(&mut self, converter: &mut Converter) -> SinkResult<()> {
        let tail = self.fader.drain();
        self.send(tail, converter)?;
        self.inner.drain();
        Ok(())
    }
}

pub fn build(
    device: Option<String>,
    volume: Box<dyn VolumeGetter + Send>,
) -> Box<dyn Sink> {
    let backend = librespot_playback::audio_backend::find(None).expect("audio backend compiled in");
    // a device that has been unplugged falls back to the default instead of failing
    let device = device.filter(|d| devices().contains(d));
    Box::new(Output {
        inner: backend(device, AudioFormat::default()),
        volume,
        eq: Equalizer::default(),
        fader: Crossfader::default(),
        last_done: None,
    })
}

/// Stands in for librespot's own volume so it isn't applied before the crossfade buffer.
pub struct Unity;

impl VolumeGetter for Unity {
    fn attenuation_factor(&self) -> f64 {
        1.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[derive(Default)]
    struct Seen {
        gain: f32,
        cleared: u32,
        peak: f64,
    }

    struct Device(Arc<Mutex<Seen>>);

    impl Sink for Device {
        fn write(&mut self, packet: AudioPacket, _: &mut Converter) -> SinkResult<()> {
            let loudest = packet
                .samples()
                .unwrap()
                .iter()
                .fold(0.0, |a: f64, s| a.max(*s));
            self.0.lock().unwrap().peak = loudest;
            Ok(())
        }
        fn gain(&mut self, factor: f32) {
            self.0.lock().unwrap().gain = factor;
        }
        fn clear(&mut self) {
            self.0.lock().unwrap().cleared += 1;
        }
    }

    struct Half;

    impl VolumeGetter for Half {
        fn attenuation_factor(&self) -> f64 {
            0.5
        }
    }

    // A volume change or a skip must reach audio that is already queued.
    #[test]
    fn volume_and_skips_reach_the_device() {
        let seen = Arc::new(Mutex::new(Seen::default()));
        let mut out = Output {
            inner: Box::new(Device(seen.clone())),
            volume: Box::new(Half),
            eq: Equalizer::default(),
            fader: Crossfader::default(),
            last_done: None,
        };
        let mut converter = Converter::new(None);
        out.write(AudioPacket::Samples(vec![0.8; 64]), &mut converter)
            .unwrap();
        out.clear();
        let seen = seen.lock().unwrap();
        assert_eq!(seen.gain, 0.5);
        assert_eq!(seen.peak, 0.8, "samples are queued at full volume");
        assert_eq!(seen.cleared, 1);
    }
}

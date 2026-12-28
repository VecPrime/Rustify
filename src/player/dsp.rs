//! Everything done to samples after decoding: equalizer, mono, crossfade and volume.
//! All of it is stereo `f64` at 44.1 kHz, and none of it allocates per sample.
use std::collections::VecDeque;
use std::f64::consts::PI;

pub const RATE: usize = 44_100;
pub const BANDS: [f32; 6] = [60.0, 150.0, 400.0, 1000.0, 2400.0, 15000.0];

/// One peaking filter (RBJ cookbook), with state for two channels.
#[derive(Clone, Copy, Default)]
struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
    z: [[f64; 2]; 2],
}

impl Biquad {
    fn set(&mut self, freq: f64, gain_db: f64) {
        let amp = 10f64.powf(gain_db / 40.0);
        let w = 2.0 * PI * freq / RATE as f64;
        let alpha = w.sin() / (2.0 * 1.0);
        let a0 = 1.0 + alpha / amp;
        self.b = [
            (1.0 + alpha * amp) / a0,
            -2.0 * w.cos() / a0,
            (1.0 - alpha * amp) / a0,
        ];
        self.a = [-2.0 * w.cos() / a0, (1.0 - alpha / amp) / a0];
    }

    #[inline]
    fn run(&mut self, x: f64, ch: usize) -> f64 {
        let z = &mut self.z[ch];
        let y = self.b[0] * x + z[0];
        z[0] = self.b[1] * x - self.a[0] * y + z[1];
        z[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}

#[derive(Default)]
pub struct Equalizer {
    filters: [Biquad; 6],
    gains: [f32; 6],
    on: bool,
    preamp: f64,
}

impl Equalizer {
    pub fn set(&mut self, on: bool, gains: [f32; 6]) {
        let on = on && gains.iter().any(|g| g.abs() > 0.05);
        if on == self.on && gains == self.gains {
            return;
        }
        (self.on, self.gains) = (on, gains);
        for ((f, freq), gain) in self.filters.iter_mut().zip(BANDS).zip(gains) {
            f.set(f64::from(freq), f64::from(gain.clamp(-12.0, 12.0)));
        }
        // leave headroom so boosted bands don't clip
        let peak = gains.iter().fold(0f32, |m, g| m.max(*g));
        self.preamp = 10f64.powf(-f64::from(peak) * 0.6 / 20.0);
    }

    pub fn process(&mut self, samples: &mut [f64]) {
        if !self.on {
            return;
        }
        for (i, s) in samples.iter_mut().enumerate() {
            let ch = i & 1;
            let mut v = *s * self.preamp;
            for f in &mut self.filters {
                v = f.run(v, ch);
            }
            *s = v.clamp(-1.0, 1.0);
        }
    }
}

pub fn to_mono(samples: &mut [f64]) {
    for pair in samples.chunks_exact_mut(2) {
        let m = (pair[0] + pair[1]) * 0.5;
        pair[0] = m;
        pair[1] = m;
    }
}

/// A delay line of the crossfade length. When a track ends on its own, the audio still held
/// back is the old track's tail, and the next track is mixed straight into it.
#[derive(Default)]
pub struct Crossfader {
    held: VecDeque<f64>,
    /// Target length in samples (both channels).
    len: usize,
    /// While mixing: next index into `held`, and the length of the overlap.
    mix: Option<(usize, usize)>,
}

impl Crossfader {
    pub fn set_seconds(&mut self, seconds: u8) {
        self.len = usize::from(seconds) * RATE * 2;
    }

    /// Samples currently held back (the audible delay).
    pub fn held(&self) -> usize {
        self.held.len()
    }

    /// The current track ended by itself: overlap whatever comes next.
    pub fn boundary(&mut self) {
        self.finish_mix();
        if self.len > 0 && !self.held.is_empty() {
            self.mix = Some((0, self.held.len()));
        }
    }

    /// The listener jumped somewhere else: drop the old audio.
    pub fn clear(&mut self) {
        self.held.clear();
        self.mix = None;
    }

    /// End of the queue: hand back the tail.
    pub fn drain(&mut self) -> Vec<f64> {
        self.mix = None;
        self.held.drain(..).collect()
    }

    fn finish_mix(&mut self) {
        // A next track shorter than the overlap: let the rest of the tail fade on its own.
        if let Some((at, total)) = self.mix.take() {
            for i in at..total.min(self.held.len()) {
                self.held[i] *= fade_out(i, total);
            }
        }
    }

    /// Takes new audio, returns what should be played now.
    pub fn push(&mut self, mut input: &[f64]) -> Vec<f64> {
        if let Some((mut at, total)) = self.mix {
            while at < total && !input.is_empty() {
                let t = (at / 2) as f64 / (total / 2).max(1) as f64;
                let fade_in = (t * PI / 2.0).sin();
                let v = self.held[at] * fade_out(at, total) + input[0] * fade_in;
                self.held[at] = v.clamp(-1.0, 1.0);
                at += 1;
                input = &input[1..];
            }
            self.mix = (at < total).then_some((at, total));
        }
        self.held.extend(input.iter().copied());
        // nothing leaves while the overlap is still being written
        if self.mix.is_some() {
            return Vec::new();
        }
        let extra = self.held.len().saturating_sub(self.len) & !1;
        self.held.drain(..extra).collect()
    }
}

/// Equal-power curve, so the overlap doesn't dip in the middle.
fn fade_out(i: usize, total: usize) -> f64 {
    let t = (i / 2) as f64 / (total / 2).max(1) as f64;
    (t * PI / 2.0).cos()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crossfade_delays_then_overlaps() {
        let mut c = Crossfader::default();
        c.set_seconds(1);
        let len = RATE * 2;
        // first track: everything beyond one second comes straight out
        assert_eq!(c.push(&vec![0.5; len * 3]).len(), len * 2);
        assert_eq!(c.held(), len);
        c.boundary();
        // the next track fills the overlap before anything more is heard
        assert!(c.push(&vec![0.25; len / 2]).is_empty());
        let out = c.push(&vec![0.25; len]);
        assert_eq!(out.len(), len / 2);
        assert!((out[0] - 0.5).abs() < 1e-6, "starts as the old track");
        assert_eq!(c.held(), len);
        let rest = c.drain();
        assert!((rest[rest.len() - 1] - 0.25).abs() < 1e-6);
    }

    #[test]
    fn off_passes_through_and_skip_clears() {
        let mut c = Crossfader::default();
        assert_eq!(c.push(&[0.1, 0.2, 0.3, 0.4]), vec![0.1, 0.2, 0.3, 0.4]);
        c.set_seconds(5);
        assert!(c.push(&[0.1; 100]).is_empty());
        c.clear();
        assert_eq!(c.held(), 0);
    }

    #[test]
    fn equalizer_boosts_its_band_only() {
        let tone = |freq: f64| -> Vec<f64> {
            (0..RATE)
                .flat_map(|i| {
                    let v = 0.1 * (2.0 * PI * freq * i as f64 / RATE as f64).sin();
                    [v, v]
                })
                .collect()
        };
        let peak = |v: &[f64]| v[v.len() / 2..].iter().fold(0f64, |m, s| m.max(s.abs()));
        let mut eq = Equalizer::default();
        eq.set(true, [0.0, 0.0, 0.0, 12.0, 0.0, 0.0]);
        let mut mid = tone(1000.0);
        eq.process(&mut mid);
        let mut low = tone(60.0);
        eq.process(&mut low);
        assert!(peak(&mid) > 2.5 * peak(&low));
    }

    #[test]
    fn mono_averages() {
        let mut s = [1.0, 0.0];
        to_mono(&mut s);
        assert_eq!(s, [0.5, 0.5]);
    }
}

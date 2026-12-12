//! How noise-like every 100-ms block of a side sounds: the spectral flatness of the block.
//!
//! Flatness is the geometric mean of the power spectrum over its arithmetic mean. Music is made
//! of tones and keeps its energy in a few frequencies, so its flatness stays low; applause is a
//! crowd of claps spread over all frequencies and comes out far higher. Distorted guitars and
//! cymbals are noise-like too, so only a block far noisier than the rest of its own side counts
//! as applause (see [`super::gaps`]).
//!
//! A click is noise in the spectrum too, so clicks are bridged before the spectrum is taken:
//! a sample that bends the waveform far more sharply than the rest of its block is replaced by
//! a line between its neighbours, as [`super::wave::Clicks`] finds them.

use realfft::num_complex::Complex;
use realfft::{RealFftPlanner, RealToComplex};

use super::gaps::BLOCK;

/// Lowest and highest frequency looked at: hum and rumble below, the hiss of the groove above.
const LOW_HZ: f64 = 125.0;
const HIGH_HZ: f64 = 6000.0;

/// Spectral flatness of every 100-ms block of interleaved samples, all channels mixed: 0 for a
/// pure tone or silence, towards 1 for white noise. One value per block, as
/// [`super::gaps::block_levels`] gives levels, the last part block included.
pub fn block_noise(samples: &[f32], channels: usize, rate: u32) -> Vec<f32> {
    Flatness::new(channels, rate).blocks(samples)
}

/// Measures the flatness of blocks; made once per side, so the transform is planned once.
pub struct Flatness {
    channels: usize,
    /// Frames per block.
    frames: usize,
    fft: std::sync::Arc<dyn RealToComplex<f64>>,
    input: Vec<f64>,
    spectrum: Vec<Complex<f64>>,
    window: Vec<f64>,
    /// Bins from `low` to `high` are looked at.
    low: usize,
    high: usize,
}

impl Flatness {
    pub fn new(channels: usize, rate: u32) -> Self {
        let channels = channels.max(1);
        let frames = ((rate as f64 * BLOCK) as usize).max(1);
        // one frame per block, the largest power of two that fits in it
        let len = 1usize << (usize::BITS - 1 - frames.max(2).leading_zeros());
        let fft = RealFftPlanner::<f64>::new().plan_fft_forward(len);
        let input = fft.make_input_vec();
        let spectrum = fft.make_output_vec();
        let window = (0..len).map(|i| 0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / len as f64).cos()).collect();
        let hz = rate as f64 / len as f64;
        let low = ((LOW_HZ / hz).ceil() as usize).max(1);
        let high = ((HIGH_HZ.min(0.45 * rate as f64) / hz).floor() as usize).min(len / 2);
        Flatness { channels, frames, fft, input, spectrum, window, low, high }
    }

    /// The flatness of every block of `samples`, which start at a block border.
    pub fn blocks(&mut self, samples: &[f32]) -> Vec<f32> {
        let size = self.frames * self.channels;
        samples.chunks(size).map(|b| self.block(b)).collect()
    }

    fn block(&mut self, block: &[f32]) -> f32 {
        let (channels, len) = (self.channels, self.input.len());
        let n = (block.len() / channels).min(len);
        let mut mono: Vec<f64> = (0..n).map(|i| block[i * channels..(i + 1) * channels].iter().map(|&s| s as f64).sum::<f64>() / channels as f64).collect();
        bridge_clicks(&mut mono);
        for (i, x) in self.input.iter_mut().enumerate() {
            *x = mono.get(i).map_or(0.0, |v| v * self.window[i]);
        }
        if self.high <= self.low || self.fft.process(&mut self.input, &mut self.spectrum).is_err() {
            return 0.0;
        }
        let band = &self.spectrum[self.low..=self.high];
        let count = band.len() as f64;
        let mean = band.iter().map(|c| c.norm_sqr()).sum::<f64>() / count;
        if mean < 1e-18 {
            return 0.0;
        }
        let geo = (band.iter().map(|c| (c.norm_sqr() + 1e-30).ln()).sum::<f64>() / count).exp();
        (geo / mean) as f32
    }
}

/// A bend this many times the block's average marks a click …
const CLICK_RATIO: f64 = 5.0;
/// … if it is also above this, so the noise of a silent groove is no click.
const CLICK_FLOOR: f64 = 0.02;

/// Every sample where the waveform bends far more sharply than on average in `x`, and the two
/// after it, replaced by a straight line between the samples around them.
fn bridge_clicks(x: &mut [f64]) {
    let n = x.len();
    if n < 4 {
        return;
    }
    let bend: Vec<f64> = (0..n).map(|i| if i < 2 { 0.0 } else { (x[i] - 2.0 * x[i - 1] + x[i - 2]).abs() }).collect();
    let mean = bend.iter().sum::<f64>() / n as f64;
    let mut marked = vec![false; n];
    for (i, &b) in bend.iter().enumerate() {
        if b > CLICK_FLOOR && b > CLICK_RATIO * mean {
            for m in marked.iter_mut().skip(i.saturating_sub(1)).take(4) {
                *m = true;
            }
        }
    }
    let mut i = 0;
    while i < n {
        if !marked[i] {
            i += 1;
            continue;
        }
        let from = i;
        while i < n && marked[i] {
            i += 1;
        }
        let a = if from > 0 { x[from - 1] } else { x.get(i).copied().unwrap_or(0.0) };
        let b = x.get(i).copied().unwrap_or(a);
        let span = (i - from + 1) as f64;
        for (k, v) in x[from..i].iter_mut().enumerate() {
            *v = a + (b - a) * (k + 1) as f64 / span;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vinyl::fixtures::{self, side, track, CLEAN};
    use crate::vinyl::gaps::block_levels;

    fn stereo(mono: &[f64]) -> Vec<f32> {
        mono.iter().flat_map(|&v| [v as f32, v as f32]).collect()
    }

    #[test]
    fn a_tone_is_tonal_and_noise_is_flat() {
        let rate = fixtures::RATE as f64;
        let tone: Vec<f64> = (0..400).map(|i| 0.3 * (2.0 * std::f64::consts::PI * 440.0 * i as f64 / rate).sin()).collect();
        let noise = fixtures::white_noise(400, 0.2, 3);
        let t = block_noise(&stereo(&tone), 2, fixtures::RATE)[0];
        let n = block_noise(&stereo(&noise), 2, fixtures::RATE)[0];
        assert!(t < 0.05, "tone {t}");
        assert!(n > 0.3, "noise {n}");
    }

    #[test]
    fn one_value_per_block_like_the_levels() {
        let s = side(&[track(20.0)], 1.0, CLEAN);
        let part = &s.samples[..(1.05 * fixtures::RATE as f64) as usize * 2];
        assert_eq!(block_noise(part, 2, fixtures::RATE).len(), 11);
        assert_eq!(block_noise(part, 2, fixtures::RATE).len(), block_levels(part, 2, fixtures::RATE).len());
    }

    #[test]
    fn silence_is_zero() {
        let v = block_noise(&[0.0; 800], 2, fixtures::RATE);
        assert_eq!(v, vec![0.0]);
    }

    #[test]
    fn works_at_the_rates_of_real_recordings() {
        for rate in [44_100u32, 48_000, 96_000] {
            let noise = fixtures::white_noise(rate as usize / 10, 0.2, 5);
            let n = block_noise(&stereo(&noise), 2, rate)[0];
            assert!(n > 0.3, "{rate}: {n}");
        }
    }

    #[test]
    fn clicks_on_a_tone_leave_it_tonal() {
        let rate = fixtures::RATE as f64;
        let mut tone: Vec<f64> = (0..400).map(|i| 0.2 * (2.0 * std::f64::consts::PI * 180.0 * i as f64 / rate).sin()).collect();
        for at in [40, 130, 250, 333] {
            tone[at] += 0.5;
            tone[at + 1] -= 0.3;
        }
        let t = block_noise(&stereo(&tone), 2, fixtures::RATE)[0];
        assert!(t < 0.05, "tone with clicks {t}");
    }
}

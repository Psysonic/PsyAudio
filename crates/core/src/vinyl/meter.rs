//! The level of a recording while it runs: the peak of every channel in dBFS since the last
//! look, the loudest peak so far for leveling, and every spot where the input clipped.
//!
//! Clipping counts when at least two samples in a row reach full scale: a single sample at
//! 0.999 can be a loud but clean transient, two in a row are a flattened wave.

/// From this magnitude on a sample counts as full scale.
pub const FULL_SCALE: f32 = 0.999;

/// Samples in a row at full scale that make a clip.
const CLIP_RUN: usize = 2;

/// The level the leveling aims at: the loudest passage played during the test run should
/// peak about here, which leaves room for louder ones later on the side.
pub const TARGET_DB: f64 = -12.0;

/// Peak in dBFS of a sample magnitude; silence is a very low value instead of minus infinity.
pub fn peak_db(magnitude: f32) -> f64 {
    20.0 * (magnitude as f64).max(1e-6).log10()
}

/// One spot where the input clipped.
#[derive(Debug, Clone, PartialEq)]
pub struct Clip {
    /// Seconds into the recording where the run of full-scale samples began.
    pub at: f64,
    pub channel: usize,
}

/// What the meter shows after one look.
#[derive(Debug, Clone, PartialEq)]
pub struct Reading {
    /// Peak of every channel since the last look, in dBFS.
    pub peak_db: Vec<f64>,
    /// The loudest peak of any channel since the start, in dBFS.
    pub max_db: f64,
    /// How often the input clipped since the start.
    pub clips: usize,
}

/// How the loudest peak so far fits the leveling target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Advice {
    /// Too far below the target: turn the input up.
    TooQuiet,
    /// Around the target.
    Good,
    /// Above the target but not clipping: fine for a peak, turn down a little for headroom.
    Loud,
    /// The input clipped: turn down and record again.
    Over,
}

/// Below this the level is too quiet; between it and [`LOUD_DB`] it is good.
pub const QUIET_DB: f64 = -20.0;
/// Above this the level is loud.
pub const LOUD_DB: f64 = -6.0;

pub fn advice(max_db: f64, clips: usize) -> Advice {
    if clips > 0 {
        Advice::Over
    } else if max_db < QUIET_DB {
        Advice::TooQuiet
    } else if max_db > LOUD_DB {
        Advice::Loud
    } else {
        Advice::Good
    }
}

/// Measures interleaved samples as they come.
pub struct Meter {
    channels: usize,
    rate: u32,
    frames: u64,
    peak: Vec<f32>,
    /// The peaks of the last reading that had samples, and the frame count at that reading.
    shown: Vec<f32>,
    read_at: u64,
    max: f32,
    run: Vec<usize>,
    clips: Vec<Clip>,
}

impl Meter {
    pub fn new(channels: usize, rate: u32) -> Self {
        let channels = channels.max(1);
        Meter {
            channels,
            rate: rate.max(1),
            frames: 0,
            peak: vec![0.0; channels],
            shown: vec![0.0; channels],
            read_at: 0,
            max: 0.0,
            run: vec![0; channels],
            clips: Vec::new(),
        }
    }

    /// Takes the next interleaved samples; a frame cut between two calls is continued.
    pub fn feed(&mut self, samples: &[f32]) {
        for (i, &s) in samples.iter().enumerate() {
            let c = i % self.channels;
            let m = s.abs();
            if m > self.peak[c] {
                self.peak[c] = m;
            }
            if m >= FULL_SCALE {
                self.run[c] += 1;
                if self.run[c] == CLIP_RUN {
                    let start = (self.frames + (i / self.channels) as u64 + 1).saturating_sub(CLIP_RUN as u64);
                    self.clips.push(Clip { at: start as f64 / self.rate as f64, channel: c });
                }
            } else {
                self.run[c] = 0;
            }
        }
        self.frames += (samples.len() / self.channels) as u64;
    }

    /// The reading since the last look; the per-channel peaks start again from silence.
    ///
    /// A look with no new samples repeats the last peaks: a sound server may hand over its
    /// samples in pieces longer than the time between two looks, and the meter would drop to
    /// silence in between and flicker.
    pub fn read(&mut self) -> Reading {
        if self.frames > self.read_at {
            self.shown = std::mem::replace(&mut self.peak, vec![0.0; self.channels]);
            self.read_at = self.frames;
        }
        self.max = self.shown.iter().copied().fold(self.max, f32::max);
        Reading { peak_db: self.shown.iter().copied().map(peak_db).collect(), max_db: peak_db(self.max), clips: self.clips.len() }
    }

    /// Every clip since the start, in order.
    pub fn clips(&self) -> &[Clip] {
        &self.clips
    }

    /// Seconds measured so far.
    pub fn secs(&self) -> f64 {
        self.frames as f64 / self.rate as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(amp: f32, frames: usize) -> Vec<f32> {
        (0..frames)
            .flat_map(|i| {
                let v = amp * (i as f32 * 0.05).sin();
                [v, v * 0.5]
            })
            .collect()
    }

    #[test]
    fn a_look_without_new_samples_keeps_the_last_peaks() {
        let mut m = Meter::new(2, 1000);
        m.feed(&sine(0.5, 100));
        let first = m.read();
        assert_eq!(m.read().peak_db, first.peak_db, "nothing arrived in between");
        m.feed(&sine(0.1, 100));
        assert!((m.read().peak_db[0] - peak_db(0.1)).abs() < 0.1, "new samples replace them");
        m.feed(&vec![0.0; 200]);
        assert!(m.read().peak_db[0] < -100.0, "real silence still reads as silence");
    }

    #[test]
    fn a_sine_reads_its_peak_per_channel() {
        let mut m = Meter::new(2, 1000);
        m.feed(&sine(0.5, 1000));
        let r = m.read();
        assert!((r.peak_db[0] - peak_db(0.5)).abs() < 0.1, "{r:?}");
        assert!((r.peak_db[1] - peak_db(0.25)).abs() < 0.1, "{r:?}");
        assert_eq!(r.clips, 0);
        assert!((m.secs() - 1.0).abs() < 1e-9);
    }

    #[test]
    fn the_peak_starts_again_after_a_look_but_the_maximum_stays() {
        let mut m = Meter::new(2, 1000);
        m.feed(&sine(0.5, 500));
        m.read();
        m.feed(&sine(0.1, 500));
        let r = m.read();
        assert!(r.peak_db[0] < -19.0, "{r:?}");
        assert!((r.max_db - peak_db(0.5)).abs() < 0.1, "{r:?}");
    }

    #[test]
    fn silence_is_very_low_not_minus_infinity() {
        let mut m = Meter::new(2, 1000);
        m.feed(&[0.0; 200]);
        let r = m.read();
        assert!(r.peak_db[0].is_finite() && r.peak_db[0] <= -119.0);
    }

    #[test]
    fn two_full_scale_samples_in_a_row_are_a_clip_with_its_time_and_channel() {
        let mut m = Meter::new(2, 1000);
        let mut s = vec![0.0f32; 2 * 1000];
        // right channel, frames 500 and 501: a flattened wave
        s[2 * 500 + 1] = 1.0;
        s[2 * 501 + 1] = -1.0;
        m.feed(&s);
        assert_eq!(m.clips(), &[Clip { at: 0.5, channel: 1 }]);
        assert_eq!(m.read().clips, 1);
    }

    #[test]
    fn a_single_full_scale_sample_is_no_clip() {
        let mut m = Meter::new(2, 1000);
        let mut s = vec![0.0f32; 2 * 100];
        s[2 * 10] = 1.0;
        s[2 * 20] = 1.0;
        m.feed(&s);
        assert!(m.clips().is_empty());
    }

    #[test]
    fn a_square_wave_at_full_scale_clips_once_per_flat_top() {
        let mut m = Meter::new(1, 1000);
        // 4 flat tops of 10 samples, with a zero crossing between them
        let s: Vec<f32> = (0..80).map(|i| if (i / 10) % 2 == 0 { 1.0 } else { 0.0 }).collect();
        m.feed(&s);
        assert_eq!(m.clips().len(), 4);
    }

    #[test]
    fn a_clip_cut_between_two_calls_is_still_found() {
        let mut m = Meter::new(2, 1000);
        let mut a = vec![0.0f32; 20];
        a[18] = 1.0; // last frame, left
        let mut b = vec![0.0f32; 20];
        b[0] = 1.0; // first frame of the next call, left
        m.feed(&a);
        m.feed(&b);
        assert_eq!(m.clips(), &[Clip { at: 0.009, channel: 0 }]);
    }

    #[test]
    fn advice_follows_the_loudest_peak_and_any_clip() {
        assert_eq!(advice(-30.0, 0), Advice::TooQuiet);
        assert_eq!(advice(TARGET_DB, 0), Advice::Good);
        assert_eq!(advice(-3.0, 0), Advice::Loud);
        assert_eq!(advice(-12.0, 1), Advice::Over);
    }
}

//! The raw recording of a side: a 24-bit WAV written as the samples come, and the end of the
//! side found from the silence after the run-out groove.
//!
//! The file is flushed every two seconds, header included, so a crash or a pulled cable loses
//! at most those two seconds; everything before stays a readable WAV.

use std::fs::File;
use std::io::BufWriter;
use std::path::Path;

/// Seconds of audio between two flushes of the file.
pub const FLUSH_SECS: f64 = 2.0;

/// Writes interleaved samples to a 24-bit WAV.
pub struct RawWriter {
    wav: hound::WavWriter<BufWriter<File>>,
    channels: usize,
    since_flush: usize,
    flush_every: usize,
    frames: u64,
    rate: u32,
}

const MAX_24: f32 = 8_388_607.0;

impl RawWriter {
    pub fn create(path: &Path, channels: u16, rate: u32) -> Result<Self, String> {
        let spec = hound::WavSpec { channels, sample_rate: rate, bits_per_sample: 24, sample_format: hound::SampleFormat::Int };
        let wav = hound::WavWriter::create(path, spec).map_err(|e| e.to_string())?;
        let channels = channels.max(1) as usize;
        Ok(RawWriter { wav, channels, since_flush: 0, flush_every: (rate as f64 * FLUSH_SECS) as usize * channels, frames: 0, rate })
    }

    pub fn write(&mut self, samples: &[f32]) -> Result<(), String> {
        for &s in samples {
            let v = (s.clamp(-1.0, 1.0) * MAX_24).round() as i32;
            self.wav.write_sample(v).map_err(|e| e.to_string())?;
        }
        self.frames += (samples.len() / self.channels) as u64;
        self.since_flush += samples.len();
        if self.since_flush >= self.flush_every {
            self.since_flush = 0;
            self.wav.flush().map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    /// Seconds written so far.
    pub fn secs(&self) -> f64 {
        self.frames as f64 / self.rate as f64
    }

    /// Writes the rest and closes the file.
    pub fn finish(self) -> Result<(), String> {
        self.wav.finalize().map_err(|e| e.to_string())
    }
}

/// Finds the end of a side: once music was heard, the side ends after `secs` of level below
/// `threshold_db` in a row. The silence before the first track (lead-in, the needle not down
/// yet) never ends it.
pub struct SilenceEnd {
    threshold: f32,
    needed: u64,
    quiet: u64,
    heard: bool,
    channels: usize,
}

/// Level below which the input counts as silence: below a worn record's crackle peaks, above
/// the hiss of a deck.
pub const SILENCE_DB: f64 = -50.0;
/// Seconds of silence after the music that end a side.
pub const SILENCE_SECS: f64 = 10.0;

impl SilenceEnd {
    pub fn new(channels: usize, rate: u32, threshold_db: f64, secs: f64) -> Self {
        SilenceEnd { threshold: 10f64.powf(threshold_db / 20.0) as f32, needed: (secs * rate as f64) as u64, quiet: 0, heard: false, channels: channels.max(1) }
    }

    /// Takes the next interleaved samples; true once the side has ended.
    pub fn feed(&mut self, samples: &[f32]) -> bool {
        for frame in samples.chunks(self.channels) {
            let loud = frame.iter().any(|s| s.abs() >= self.threshold);
            if loud {
                self.heard = true;
                self.quiet = 0;
            } else if self.heard {
                self.quiet += 1;
            }
        }
        self.ended()
    }

    pub fn ended(&self) -> bool {
        self.heard && self.quiet >= self.needed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir() -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("psyaudio-raw-{}-{:?}", std::process::id(), std::thread::current().id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn samples_come_back_as_24_bit_from_the_file() {
        let path = dir().join("side.wav");
        let mut w = RawWriter::create(&path, 2, 1000).unwrap();
        w.write(&[0.5, -0.5, 1.5, -1.0]).unwrap();
        assert!((w.secs() - 0.002).abs() < 1e-9);
        w.finish().unwrap();
        let mut r = hound::WavReader::open(&path).unwrap();
        assert_eq!(r.spec().bits_per_sample, 24);
        let s: Vec<i32> = r.samples::<i32>().map(Result::unwrap).collect();
        assert_eq!(s, vec![4_194_304, -4_194_304, 8_388_607, -8_388_607]);
    }

    #[test]
    fn the_file_stays_readable_when_the_recording_breaks_off() {
        let path = dir().join("broken.wav");
        let mut w = RawWriter::create(&path, 2, 1000).unwrap();
        // 5 s: flushed after 2 s and 4 s, the last second is still in the buffer
        for _ in 0..5 {
            w.write(&vec![0.25f32; 2 * 1000]).unwrap();
        }
        std::mem::forget(w); // a crash: no finish, no drop
        let r = hound::WavReader::open(&path).unwrap();
        assert_eq!(r.duration(), 4000, "everything up to the last flush");
    }

    #[test]
    fn a_side_ends_after_the_silence_that_follows_the_music() {
        let mut e = SilenceEnd::new(2, 100, SILENCE_DB, 2.0);
        assert!(!e.feed(&vec![0.0; 2 * 500]), "lead-in silence does not end the side");
        assert!(!e.feed(&vec![0.3; 2 * 100]));
        assert!(!e.feed(&vec![0.0; 2 * 150]), "a pause between tracks");
        assert!(!e.feed(&[0.3; 2 * 10]), "music again resets the count");
        assert!(e.feed(&vec![0.0; 2 * 200]));
    }

    #[test]
    fn hiss_below_the_threshold_counts_as_silence() {
        let mut e = SilenceEnd::new(1, 100, SILENCE_DB, 1.0);
        e.feed(&[0.3; 50]);
        // hiss at -60 dB with no music
        assert!(e.feed(&[0.001; 100]));
    }
}

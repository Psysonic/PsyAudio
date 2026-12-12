//! A recorded side read once for checking its cuts: the level of every 100-ms block (for the
//! pauses), the peak of every 20-ms step (for drawing the waveform) and the clicks of every second
//! (for the listening sample of the cleaning), without holding the whole side in memory; and a
//! few seconds of it as a WAV to listen to around a cut.

use std::path::Path;

use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{Decoder, DecoderOptions, CODEC_TYPE_NULL};
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use symphonia::core::units::Time;

use super::gaps::{block_levels, BLOCK};
use super::noise::Flatness;

/// Length of one waveform step in seconds.
pub const STEP: f64 = 0.02;

/// What the check of a side needs from its audio.
#[derive(Debug, Clone, PartialEq)]
pub struct Wave {
    pub secs: f64,
    pub rate: u32,
    pub channels: u16,
    /// Level of every 100-ms block, as [`block_levels`] gives it.
    pub levels: Vec<f32>,
    /// Spectral flatness of every 100-ms block, as [`super::noise::block_noise`] gives it.
    pub noise: Vec<f32>,
    /// Loudest sample of every 20-ms step over all channels, 0 (silence) to 255 (full scale).
    pub peaks: Vec<u8>,
    /// Clicks found in every second of the side, see [`Clicks`].
    pub clicks: Vec<u16>,
}

/// Counts clicks: a jump of the second difference (the bend of the waveform) far above its
/// recent average. Music bends smoothly, a scratch or a speck of dust bends sharply for a few
/// samples. One click is counted at most once every 5 ms.
pub struct Clicks {
    channels: usize,
    per_second: usize,
    /// The two samples before, per channel.
    last: Vec<[f32; 2]>,
    /// Running average of the bend outside clicks.
    mean: f32,
    /// Frames until the next click may be counted.
    hold: usize,
    hold_frames: usize,
    in_second: usize,
    count: u16,
    out: Vec<u16>,
}

/// A bend counts as a click above this many times its running average …
const CLICK_RATIO: f32 = 5.0;
/// … and above this, so the noise of a silent groove is no click.
const CLICK_FLOOR: f32 = 0.02;

impl Clicks {
    pub fn new(channels: usize, rate: u32) -> Self {
        let channels = channels.max(1);
        Clicks {
            channels,
            per_second: rate.max(1) as usize,
            last: vec![[0.0; 2]; channels],
            mean: 0.0,
            hold: 0,
            hold_frames: (rate as usize / 200).max(1),
            in_second: 0,
            count: 0,
            out: Vec::new(),
        }
    }

    /// Interleaved samples, continuing the ones fed before.
    pub fn feed(&mut self, samples: &[f32]) {
        for frame in samples.chunks(self.channels) {
            let mut bend = 0f32;
            for (c, s) in frame.iter().enumerate() {
                let [a, b] = self.last[c];
                bend = bend.max((s - 2.0 * a + b).abs());
                self.last[c] = [*s, a];
            }
            if self.hold > 0 {
                self.hold -= 1;
            } else if bend > CLICK_FLOOR && bend > CLICK_RATIO * self.mean {
                self.count = self.count.saturating_add(1);
                self.hold = self.hold_frames;
            } else {
                // about 10 ms of memory at any rate
                let k = 1.0 / (self.per_second as f32 * 0.01).max(1.0);
                self.mean += (bend - self.mean) * k;
            }
            self.in_second += 1;
            if self.in_second == self.per_second {
                self.out.push(self.count);
                self.count = 0;
                self.in_second = 0;
            }
        }
    }

    pub fn finish(mut self) -> Vec<u16> {
        if self.in_second > 0 {
            self.out.push(self.count);
        }
        self.out
    }
}

/// Collects levels and peaks from samples fed in pieces of any size.
pub struct Scan {
    channels: usize,
    rate: u32,
    /// Samples of the block not complete yet.
    pending: Vec<f32>,
    block: usize,
    step: usize,
    /// Loudest sample of the step being filled and how many frames it has.
    peak: f32,
    in_step: usize,
    frames: u64,
    levels: Vec<f32>,
    noise: Vec<f32>,
    flatness: Flatness,
    peaks: Vec<u8>,
    clicks: Clicks,
}

impl Scan {
    pub fn new(channels: usize, rate: u32) -> Self {
        let channels = channels.max(1);
        Scan {
            channels,
            rate,
            pending: Vec::new(),
            block: ((rate as f64 * BLOCK) as usize).max(1) * channels,
            step: ((rate as f64 * STEP) as usize).max(1),
            peak: 0.0,
            in_step: 0,
            frames: 0,
            levels: Vec::new(),
            noise: Vec::new(),
            flatness: Flatness::new(channels, rate),
            peaks: Vec::new(),
            clicks: Clicks::new(channels, rate),
        }
    }

    /// Interleaved samples, continuing the ones fed before.
    pub fn feed(&mut self, samples: &[f32]) {
        for frame in samples.chunks(self.channels) {
            let loud = frame.iter().fold(0f32, |m, s| m.max(s.abs()));
            self.peak = self.peak.max(loud);
            self.in_step += 1;
            if self.in_step == self.step {
                self.push_peak();
            }
        }
        self.clicks.feed(samples);
        self.frames += (samples.len() / self.channels) as u64;
        self.pending.extend_from_slice(samples);
        let whole = self.pending.len() / self.block * self.block;
        if whole > 0 {
            self.levels.extend(block_levels(&self.pending[..whole], self.channels, self.rate));
            self.noise.extend(self.flatness.blocks(&self.pending[..whole]));
            self.pending.drain(..whole);
        }
    }

    fn push_peak(&mut self) {
        self.peaks.push((self.peak.min(1.0) * 255.0).round() as u8);
        self.peak = 0.0;
        self.in_step = 0;
    }

    pub fn finish(mut self) -> Wave {
        if self.in_step > 0 {
            self.push_peak();
        }
        if !self.pending.is_empty() {
            self.levels.extend(block_levels(&self.pending, self.channels, self.rate));
            self.noise.extend(self.flatness.blocks(&self.pending));
        }
        Wave {
            secs: self.frames as f64 / self.rate as f64,
            rate: self.rate,
            channels: self.channels as u16,
            levels: self.levels,
            noise: self.noise,
            peaks: self.peaks,
            clicks: self.clicks.finish(),
        }
    }
}

struct Opened {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn Decoder>,
    track: u32,
    rate: u32,
    channels: usize,
}

fn open(path: &Path) -> Result<Opened, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let probed = symphonia::default::get_probe().format(&hint, mss, &FormatOptions::default(), &MetadataOptions::default()).map_err(|e| e.to_string())?;
    let format = probed.format;
    let track = format.tracks().iter().find(|t| t.codec_params.codec != CODEC_TYPE_NULL).ok_or("no audio track")?;
    let p = &track.codec_params;
    let rate = p.sample_rate.ok_or("no sample rate")?;
    let channels = p.channels.map(|c| c.count()).unwrap_or(2);
    let decoder = symphonia::default::get_codecs().make(p, &DecoderOptions::default()).map_err(|e| e.to_string())?;
    Ok(Opened { track: track.id, format, decoder, rate, channels })
}

/// The next decoded samples (interleaved), `None` at the end of the file.
fn next(o: &mut Opened, buf: &mut Option<SampleBuffer<f32>>) -> Result<Option<(Vec<f32>, u64)>, String> {
    loop {
        let packet = match o.format.next_packet() {
            Ok(p) => p,
            Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
            Err(e) => return Err(e.to_string()),
        };
        if packet.track_id() != o.track {
            continue;
        }
        let decoded = match o.decoder.decode(&packet) {
            Ok(d) => d,
            // a damaged packet is skipped, as players do
            Err(SymError::DecodeError(_)) => continue,
            Err(e) => return Err(e.to_string()),
        };
        let b = buf.get_or_insert_with(|| SampleBuffer::new(decoded.capacity() as u64, *decoded.spec()));
        if b.capacity() < decoded.capacity() {
            *b = SampleBuffer::new(decoded.capacity() as u64, *decoded.spec());
        }
        b.copy_interleaved_ref(decoded);
        return Ok(Some((b.samples().to_vec(), packet.ts())));
    }
}

/// Reads a side once and returns its levels and waveform.
pub fn read(path: &Path) -> Result<Wave, String> {
    let mut o = open(path)?;
    let mut scan = Scan::new(o.channels, o.rate);
    let mut buf = None;
    while let Some((samples, _)) = next(&mut o, &mut buf)? {
        scan.feed(&samples);
    }
    Ok(scan.finish())
}

/// The seconds `from` to `to` of a side as a 16-bit WAV, to be played around a cut.
pub fn snippet(path: &Path, from: f64, to: f64) -> Result<Vec<u8>, String> {
    let mut o = open(path)?;
    let from = from.max(0.0);
    let start = (from * o.rate as f64) as u64;
    let end = (to.max(from) * o.rate as f64) as u64;
    if from > 0.0 {
        let time = Time::new(from.trunc() as u64, from.fract());
        // a format without seeking is read from the start; the frames before are skipped below
        let _ = o.format.seek(SeekMode::Accurate, SeekTo::Time { time, track_id: Some(o.track) });
        o.decoder.reset();
    }
    let spec = hound::WavSpec { channels: o.channels as u16, sample_rate: o.rate, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
    let mut out = std::io::Cursor::new(Vec::new());
    {
        let mut w = hound::WavWriter::new(&mut out, spec).map_err(|e| e.to_string())?;
        let mut buf = None;
        let channels = o.channels as u64;
        while let Some((samples, ts)) = next(&mut o, &mut buf)? {
            for (i, s) in samples.iter().enumerate() {
                let frame = ts + i as u64 / channels;
                if frame >= end {
                    break;
                }
                if frame >= start {
                    w.write_sample((s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16).map_err(|e| e.to_string())?;
                }
            }
            if ts + samples.len() as u64 / channels >= end {
                break;
            }
        }
        w.finalize().map_err(|e| e.to_string())?;
    }
    Ok(out.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vinyl::fixtures::{self, side, track, CLEAN};

    /// A test side as a 24-bit WAV in its own folder under the temp folder.
    fn wav(name: &str, samples: &[f32], rate: u32) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("psyaudio-wave-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("side.wav");
        let spec = hound::WavSpec { channels: 2, sample_rate: rate, bits_per_sample: 24, sample_format: hound::SampleFormat::Int };
        let mut w = hound::WavWriter::create(&p, spec).unwrap();
        for s in samples {
            w.write_sample((s.clamp(-1.0, 1.0) * 8_388_607.0) as i32).unwrap();
        }
        w.finalize().unwrap();
        p
    }

    #[test]
    fn feeding_in_pieces_gives_the_levels_of_the_whole() {
        let s = side(&[track(20.0), track(15.0)], 2.0, CLEAN);
        let mut scan = Scan::new(2, fixtures::RATE);
        for piece in s.samples.chunks(1234) {
            scan.feed(piece);
        }
        let w = scan.finish();
        assert_eq!(w.levels, block_levels(&s.samples, 2, fixtures::RATE));
        assert_eq!(w.noise, super::super::noise::block_noise(&s.samples, 2, fixtures::RATE));
        assert!((w.secs - s.secs).abs() < 1e-6);
        assert_eq!(w.peaks.len(), (s.secs / STEP).ceil() as usize);
    }

    #[test]
    fn the_waveform_is_quiet_in_the_pause_and_loud_in_the_music() {
        let s = side(&[track(10.0), track(10.0)], 3.0, CLEAN);
        let mut scan = Scan::new(2, fixtures::RATE);
        scan.feed(&s.samples);
        let w = scan.finish();
        let at = |secs: f64| w.peaks[(secs / STEP) as usize];
        assert!(at(s.cuts[0]) < 3, "pause {}", at(s.cuts[0]));
        assert!(at(6.0) > 60, "music {}", at(6.0));
    }

    fn clicks_of(aging: fixtures::Aging) -> Vec<u16> {
        let s = side(&[track(30.0), track(30.0)], 3.0, aging);
        let mut scan = Scan::new(2, fixtures::RATE);
        scan.feed(&s.samples);
        scan.finish().clicks
    }

    #[test]
    fn a_clean_side_has_no_clicks() {
        let clicks = clicks_of(CLEAN);
        assert_eq!(clicks.len(), 69);
        assert!(clicks.iter().all(|c| *c == 0), "{clicks:?}");
    }

    #[test]
    fn crackle_is_counted_per_second() {
        let aging = fixtures::Aging { crackle_per_s: 6.0, ..CLEAN };
        let clicks = clicks_of(aging);
        let mean = clicks.iter().map(|c| *c as f64).sum::<f64>() / clicks.len() as f64;
        assert!((3.0..=7.0).contains(&mean), "{mean} per second: {clicks:?}");
    }

    #[test]
    fn hiss_alone_is_no_crackle() {
        let clicks = clicks_of(fixtures::Aging { hiss_db: Some(-50.0), ..CLEAN });
        assert!(clicks.iter().map(|c| *c as u32).sum::<u32>() < 5, "{clicks:?}");
    }

    #[test]
    fn a_side_file_is_read_with_its_length() {
        let s = side(&[track(8.0), track(6.0)], 2.0, CLEAN);
        let w = read(&wav("read", &s.samples, fixtures::RATE)).unwrap();
        assert!((w.secs - s.secs).abs() < 0.01, "{} vs {}", w.secs, s.secs);
        assert_eq!(w.channels, 2);
        assert_eq!(w.levels.len(), block_levels(&s.samples, 2, fixtures::RATE).len());
    }

    #[test]
    fn a_snippet_holds_the_seconds_asked_for() {
        let s = side(&[track(8.0), track(6.0)], 2.0, CLEAN);
        let p = wav("snippet", &s.samples, fixtures::RATE);
        let bytes = snippet(&p, 5.0, 8.0).unwrap();
        let r = hound::WavReader::new(std::io::Cursor::new(bytes)).unwrap();
        assert_eq!(r.spec().channels, 2);
        let frames = r.duration() as f64 / fixtures::RATE as f64;
        assert!((frames - 3.0).abs() < 0.05, "{frames} s");
    }

    #[test]
    fn a_snippet_past_the_end_stops_at_the_end() {
        let s = side(&[track(4.0)], 2.0, CLEAN);
        let p = wav("end", &s.samples, fixtures::RATE);
        let bytes = snippet(&p, s.secs - 1.0, s.secs + 5.0).unwrap();
        let r = hound::WavReader::new(std::io::Cursor::new(bytes)).unwrap();
        assert!((r.duration() as f64 / fixtures::RATE as f64 - 1.0).abs() < 0.05);
    }
}

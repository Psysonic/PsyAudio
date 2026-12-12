//! Artificially aged record and tape sides for the tests: tracks of tones with pauses between
//! them, plus crackle, hiss, a quiet spot inside a track, applause as on a live record and a
//! turntable or deck that runs fast or slow. Every side is built from a fixed seed, so a test sees the same side every time.

/// Sample rate of the test sides: low, so a twenty-minute side stays quick to build and scan.
pub const RATE: u32 = 4000;

/// One track as the album lists it.
#[derive(Clone, Copy)]
pub struct Track {
    /// Length at the right speed, in seconds.
    pub secs: f64,
    /// A spot this many seconds into the track where the music fades to near silence for 1 s.
    pub quiet_at: Option<f64>,
    /// Seconds of applause after the track, before the pause to the next one.
    pub applause_after: Option<f64>,
    /// Applause in place of the music from `.0` to `.1` seconds into the track.
    pub applause_at: Option<(f64, f64)>,
}

pub const fn track(secs: f64) -> Track {
    Track { secs, quiet_at: None, applause_after: None, applause_at: None }
}

/// A track of a live record: `applause` seconds of applause follow its music.
pub const fn live(secs: f64, applause: f64) -> Track {
    Track { secs, quiet_at: None, applause_after: Some(applause), applause_at: None }
}

/// What age and the player did to the side.
#[derive(Clone, Copy)]
pub struct Aging {
    /// Tape hiss over the whole side, as RMS level in dBFS.
    pub hiss_db: Option<f64>,
    /// Clicks per second, all over the side, pauses included.
    pub crackle_per_s: f64,
    /// Playback speed: 1.02 runs 2 % fast, so every part of the side is 2 % shorter.
    pub speed: f64,
    /// Broadband noise in the music 6 dB under the tones, like distorted guitars and cymbals.
    pub noisy_music: bool,
    pub seed: u64,
}

pub const CLEAN: Aging = Aging { hiss_db: None, crackle_per_s: 0.0, speed: 1.0, noisy_music: false, seed: 1 };

/// A built side: interleaved stereo samples and where the cuts truly belong.
pub struct Side {
    pub samples: Vec<f32>,
    /// The middle of every pause between two tracks, in seconds of the recording.
    pub cuts: Vec<f64>,
    /// Where the music of every track begins, in seconds of the recording.
    pub starts: Vec<f64>,
    pub secs: f64,
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> f64 {
        // xorshift64*: enough for noise, no dependency
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64 / (1u64 << 53) as f64
    }

    /// Roughly normal, mean 0 and deviation 1 (sum of uniforms).
    fn gauss(&mut self) -> f64 {
        (0..4).map(|_| self.next()).sum::<f64>() * 3f64.sqrt() - 2.0 * 3f64.sqrt()
    }
}

/// `n` samples of white noise at RMS `rms`, from a fixed seed.
pub fn white_noise(n: usize, rms: f64, seed: u64) -> Vec<f64> {
    let mut rng = Rng(seed.max(1));
    (0..n).map(|_| rms * rng.gauss()).collect()
}

/// RMS of the music of a track: two tones under a slow swell.
const MUSIC_RMS: f64 = 0.18;

fn db(level: f64) -> f64 {
    10f64.powf(level / 20.0)
}

/// Lead-in groove, the tracks with `gap` seconds of pause between them, the run-out groove.
pub fn side(tracks: &[Track], gap: f64, aging: Aging) -> Side {
    let rate = RATE as f64;
    let lead = 2.0;
    let tail = 4.0;
    let mut mono: Vec<f64> = Vec::new();
    let mut cuts = Vec::new();
    let mut starts = Vec::new();
    let mut crowd = Rng(aging.seed.max(1) ^ 0x9E37_79B9_7F4A_7C15);
    // applause: noise at the level of the music, faded in and out over 0.2 s
    let clap = |mono: &mut Vec<f64>, crowd: &mut Rng, secs: f64| {
        let n = (secs / aging.speed * rate) as usize;
        for k in 0..n {
            let fade = (k as f64 / (0.2 * rate)).min(1.0).min((n - k) as f64 / (0.2 * rate));
            mono.push(MUSIC_RMS * fade * crowd.gauss());
        }
    };
    let pause = |mono: &mut Vec<f64>, secs: f64| mono.extend(std::iter::repeat_n(0.0, (secs / aging.speed * rate) as usize));
    pause(&mut mono, lead);
    for (i, t) in tracks.iter().enumerate() {
        starts.push(mono.len() as f64 / rate);
        let n = (t.secs / aging.speed * rate) as usize;
        let f1 = 110.0 + 37.0 * i as f64;
        let f2 = f1 * 1.5;
        for k in 0..n {
            let s = k as f64 / rate; // seconds of the recording
            let nominal = s * aging.speed; // seconds of the track at the right speed
            let fade = (nominal / 0.3).min(1.0).min((t.secs - nominal) / 0.3).max(0.0);
            let mut amp = 0.25 * (0.75 + 0.25 * (nominal * 0.7 + i as f64).sin()) * fade;
            if t.quiet_at.is_some_and(|q| nominal >= q && nominal < q + 1.0) {
                amp *= 0.003;
            }
            if t.applause_at.is_some_and(|(a, b)| nominal >= a && nominal < b) {
                mono.push(MUSIC_RMS * crowd.gauss());
                continue;
            }
            let mut v = amp * ((2.0 * std::f64::consts::PI * f1 * s).sin() + 0.6 * (2.0 * std::f64::consts::PI * f2 * s).sin());
            if aging.noisy_music {
                v += 0.5 * amp * crowd.gauss();
            }
            mono.push(v);
        }
        if let Some(a) = t.applause_after {
            clap(&mut mono, &mut crowd, a);
        }
        if i + 1 < tracks.len() {
            let at = mono.len() as f64 / rate;
            pause(&mut mono, gap);
            cuts.push((at + mono.len() as f64 / rate) / 2.0);
        }
    }
    pause(&mut mono, tail);

    let mut rng = Rng(aging.seed.max(1));
    let floor = db(-72.0);
    let hiss = aging.hiss_db.map(db).unwrap_or(0.0);
    let click_chance = aging.crackle_per_s / rate;
    let mut samples = Vec::with_capacity(mono.len() * 2);
    let mut click_left = 0usize;
    let mut click_amp = 0.0;
    for m in &mono {
        let mut v = m + floor * rng.gauss() + hiss * rng.gauss();
        if click_left == 0 && rng.next() < click_chance {
            click_left = 1 + (rng.next() * 3.0) as usize;
            click_amp = (0.2 + 0.4 * rng.next()) * if rng.next() < 0.5 { -1.0 } else { 1.0 };
        }
        if click_left > 0 {
            v += click_amp;
            click_left -= 1;
        }
        samples.push(v as f32);
        samples.push((v * 0.95) as f32);
    }
    Side { secs: mono.len() as f64 / rate, samples, cuts, starts }
}

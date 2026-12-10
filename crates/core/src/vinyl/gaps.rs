//! The pauses of a recorded side, found from its level in blocks of 100 ms.
//!
//! Clicks and crackle last a few samples; a median over three blocks removes them, so they do
//! not split a pause. The threshold follows the side itself: it lies between the quietest part
//! (the noise floor, hiss included) and the typical level of the music, so a tape with loud
//! hiss gets a higher threshold than a clean record.

/// Length of one level block in seconds.
pub const BLOCK: f64 = 0.1;

/// A pause between `start` and `end` (seconds into the side).
#[derive(Debug, Clone, PartialEq)]
pub struct Gap {
    pub start: f64,
    pub end: f64,
    /// How far the pause lies below the typical level of the music, in dB.
    pub depth_db: f64,
}

impl Gap {
    pub fn middle(&self) -> f64 {
        (self.start + self.end) / 2.0
    }

    pub fn secs(&self) -> f64 {
        self.end - self.start
    }

    /// How sure a pause it is: deep and long counts more; past 3 s length adds nothing.
    pub fn strength(&self) -> f64 {
        self.depth_db.max(0.0) / 40.0 * (self.secs().min(3.0) / 3.0)
    }
}

/// Sub-blocks per level block: the level of a block is a low percentile of theirs.
const SUBS: usize = 10;

/// Level of every 100-ms block of interleaved samples; of several channels the louder one.
///
/// A block is cut into ten parts of 10 ms and its level is the RMS of the part at the 30th
/// percentile. Music keeps every part loud; a click fills one or two parts and is ignored, even
/// when every block of a worn record has some.
pub fn block_levels(samples: &[f32], channels: usize, rate: u32) -> Vec<f32> {
    let channels = channels.max(1);
    let frames = ((rate as f64 * BLOCK) as usize).max(SUBS);
    let sub = frames / SUBS;
    samples
        .chunks(frames * channels)
        .map(|block| {
            let n = block.len() / channels;
            (0..channels)
                .map(|c| {
                    let mut parts: Vec<f64> = (0..n.div_ceil(sub))
                        .map(|p| {
                            let frames = p * sub..((p + 1) * sub).min(n);
                            let len = frames.len().max(1) as f64;
                            (frames.map(|f| (block[f * channels + c] as f64).powi(2)).sum::<f64>() / len).sqrt()
                        })
                        .collect();
                    parts.sort_by(f64::total_cmp);
                    parts[(parts.len() - 1) * 3 / 10]
                })
                .fold(0.0, f64::max) as f32
        })
        .collect()
}

/// Shortest pause that counts, in seconds.
pub const MIN_GAP: f64 = 0.6;

/// How far under the typical level a block may lie and still count as part of the music span
/// (the stretch from the first to the last of them): lead-in and run-out lie further down.
const SPAN_DB: f64 = 20.0;

/// A pause lies at least this far under the typical level of the music.
const PAUSE_UNDER_DB: f64 = 12.0;

/// The pauses in `levels` (from [`block_levels`]), in order.
pub fn find_gaps(levels: &[f32]) -> Vec<Gap> {
    if levels.len() < 3 {
        return Vec::new();
    }
    let raw: Vec<f64> = levels.iter().map(|&l| 20.0 * (l as f64).max(1e-6).log10()).collect();
    let db = median3(&raw);
    let music = percentile(&db, 0.5);
    // the floor is the quietest part between the first and the last music: before the needle
    // drops and after it lifts the input carries only the noise of the device (or exact zeros),
    // far under the surface noise in the pauses, and would push the threshold below every pause
    let loud = |d: &f64| *d > music - SPAN_DB;
    let span = match (db.iter().position(loud), db.iter().rposition(loud)) {
        (Some(a), Some(b)) if (b - a) * 2 > db.len() => &db[a..=b],
        _ => &db[..],
    };
    let floor = percentile(span, 0.005);
    // a pause lies well under the music; without one on the side the floor is the quietest
    // music itself, and the cap keeps its softer passages from becoming pauses
    let threshold = (floor + (0.35 * (music - floor)).max(6.0)).min(music - PAUSE_UNDER_DB);
    let min_blocks = (MIN_GAP / BLOCK).round() as usize;

    let mut gaps = Vec::new();
    let mut i = 0;
    while i < db.len() {
        if db[i] >= threshold {
            i += 1;
            continue;
        }
        let start = i;
        while i < db.len() && db[i] < threshold {
            i += 1;
        }
        if i - start >= min_blocks {
            let mean = db[start..i].iter().sum::<f64>() / (i - start) as f64;
            gaps.push(Gap { start: start as f64 * BLOCK, end: i as f64 * BLOCK, depth_db: music - mean });
        }
    }
    gaps
}

/// Each value replaced by the median of itself and its neighbours: a click lasting one block goes.
fn median3(v: &[f64]) -> Vec<f64> {
    (0..v.len())
        .map(|i| {
            let mut w = [v[i.saturating_sub(1)], v[i], v[(i + 1).min(v.len() - 1)]];
            w.sort_by(f64::total_cmp);
            w[1]
        })
        .collect()
}

/// The value below which the share `p` (0..1) of `v` lies.
fn percentile(v: &[f64], p: f64) -> f64 {
    let mut s = v.to_vec();
    s.sort_by(f64::total_cmp);
    s[((s.len() - 1) as f64 * p).round() as usize]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vinyl::fixtures::{self, side, track, Aging, Track, CLEAN};

    fn gaps_of(s: &fixtures::Side) -> Vec<Gap> {
        find_gaps(&block_levels(&s.samples, 2, fixtures::RATE))
    }

    /// The pauses between the tracks, without lead-in and run-out.
    fn inner(gaps: &[Gap], s: &fixtures::Side) -> Vec<f64> {
        gaps.iter().filter(|g| g.start > 0.05 && g.end < s.secs - 0.05).map(Gap::middle).collect()
    }

    fn near(found: &[f64], truth: &[f64]) {
        assert_eq!(found.len(), truth.len(), "found {found:?}, expected {truth:?}");
        for (f, t) in found.iter().zip(truth) {
            assert!((f - t).abs() < 0.5, "cut at {f:.2}, expected {t:.2}");
        }
    }

    const FIVE: [Track; 5] = [track(95.0), track(120.0), track(80.0), track(140.0), track(110.0)];

    #[test]
    fn levels_are_per_block_and_take_the_louder_channel() {
        let rate = 1000;
        let mut s = vec![0.0f32; 2 * 250];
        for f in 100..200 {
            s[2 * f + 1] = 0.5; // right channel only, second block
        }
        let l = block_levels(&s, 2, rate);
        assert_eq!(l.len(), 3);
        assert_eq!(l[0], 0.0);
        assert!((l[1] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn a_clean_side_has_its_pauses_and_lead_in_and_run_out() {
        let s = side(&FIVE, 3.0, CLEAN);
        let g = gaps_of(&s);
        near(&inner(&g, &s), &s.cuts);
        assert!(g.first().is_some_and(|g| g.start < 0.05), "lead-in groove");
        assert!(g.last().is_some_and(|g| g.end > s.secs - 0.05), "run-out groove");
    }

    #[test]
    fn crackle_neither_hides_a_pause_nor_splits_one() {
        let s = side(&FIVE, 2.0, Aging { crackle_per_s: 25.0, seed: 7, ..CLEAN });
        near(&inner(&gaps_of(&s), &s), &s.cuts);
    }

    #[test]
    fn tape_hiss_raises_the_threshold_with_it() {
        let s = side(&FIVE, 2.5, Aging { hiss_db: Some(-42.0), crackle_per_s: 3.0, seed: 3, ..CLEAN });
        near(&inner(&gaps_of(&s), &s), &s.cuts);
    }

    /// `s` with `lead` seconds of input before the needle drops: Gaussian-ish noise of `rms`
    /// (0 for the exact zeros a USB turntable sends).
    fn with_lead(s: fixtures::Side, lead: f64, rms: f32) -> fixtures::Side {
        let mut seed = 0x9E37_79B9_7F4A_7C15u64;
        let mut noise = || {
            let mut sum = 0.0f32;
            for _ in 0..4 {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                sum += (seed >> 40) as f32 / (1u64 << 24) as f32 - 0.5;
            }
            sum * rms * 1.732
        };
        let mut samples: Vec<f32> = (0..(lead * fixtures::RATE as f64) as usize * 2).map(|_| noise()).collect();
        samples.extend_from_slice(&s.samples);
        fixtures::Side { samples, cuts: s.cuts.iter().map(|c| c + lead).collect(), secs: s.secs + lead }
    }

    /// Before the needle drops the input carries no record: exact zeros or the noise of the
    /// device, far under the surface noise in the pauses. Neither may set the floor, or the
    /// pauses (some 20 dB under the music) never get below the threshold.
    #[test]
    fn the_input_before_the_needle_does_not_hide_the_pauses() {
        for rms in [0.0, 10f32.powf(-79.0 / 20.0)] {
            let s = side(&FIVE, 2.5, Aging { hiss_db: Some(-48.0), crackle_per_s: 3.0, seed: 4, ..CLEAN });
            let shifted = with_lead(s, 10.0, rms);
            let g = gaps_of(&shifted);
            near(&inner(&g, &shifted), &shifted.cuts);
            assert!(g.first().is_some_and(|g| g.start < 0.05 && g.end >= 10.0), "lead of {rms} counts as lead-in: {g:?}");
        }
    }

    #[test]
    fn continuous_music_has_no_pause() {
        let s = side(&[track(300.0)], 0.0, Aging { hiss_db: Some(-50.0), crackle_per_s: 10.0, seed: 5, ..CLEAN });
        assert!(inner(&gaps_of(&s), &s).is_empty());
    }

    #[test]
    fn a_short_pause_is_found_too() {
        let s = side(&FIVE, 1.0, CLEAN);
        near(&inner(&gaps_of(&s), &s), &s.cuts);
    }

    #[test]
    fn a_quiet_spot_in_a_track_is_a_candidate_but_a_weaker_one() {
        let tracks = [track(95.0), Track { secs: 120.0, quiet_at: Some(50.0) }, track(80.0)];
        let s = side(&tracks, 3.0, CLEAN);
        let g = gaps_of(&s);
        let inner: Vec<&Gap> = g.iter().filter(|g| g.start > 0.05 && g.end < s.secs - 0.05).collect();
        assert_eq!(inner.len(), 3, "{inner:?}");
        let quiet = inner.iter().min_by(|a, b| a.secs().total_cmp(&b.secs())).unwrap();
        assert!(inner.iter().filter(|g| !std::ptr::eq(**g, *quiet)).all(|g| g.strength() > quiet.strength()));
    }
}

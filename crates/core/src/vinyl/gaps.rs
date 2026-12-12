//! The pauses of a recorded side, found from its level in blocks of 100 ms.
//!
//! Clicks and crackle last a few samples; a median over three blocks removes them, so they do
//! not split a pause. The threshold follows the side itself: it lies between the quietest part
//! (the noise floor, hiss included) and the typical level of the music, so a tape with loud
//! hiss gets a higher threshold than a clean record.
//!
//! On a live record applause often fills the space between two tracks, nearly as loud as the
//! music. It is found by how noise-like it sounds ([`super::noise`]) against the rest of the
//! side, and a cut there goes where the next music begins: the applause stays with its track.

/// Length of one level block in seconds.
pub const BLOCK: f64 = 0.1;

/// What lies between two tracks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GapKind {
    /// The level drops: the pause of a studio record.
    Pause,
    /// Applause as loud as the music, until the next track begins.
    Applause,
}

/// A pause between `start` and `end` (seconds into the side).
#[derive(Debug, Clone, PartialEq)]
pub struct Gap {
    pub start: f64,
    pub end: f64,
    /// How far the pause lies below the typical level of the music, in dB.
    pub depth_db: f64,
    pub kind: GapKind,
}

impl Gap {
    /// Where a cut in it goes: the middle of a pause, the end of applause.
    pub fn cut_at(&self) -> f64 {
        match self.kind {
            GapKind::Pause => self.middle(),
            GapKind::Applause => self.end,
        }
    }

    pub fn middle(&self) -> f64 {
        (self.start + self.end) / 2.0
    }

    pub fn secs(&self) -> f64 {
        self.end - self.start
    }

    /// How sure a pause it is: deep and long counts more; past 3 s length adds nothing.
    pub fn strength(&self) -> f64 {
        if self.kind == GapKind::Applause {
            return APPLAUSE_STRENGTH;
        }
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

/// Two pauses closer than this are one: a burst of noise in a silence (a thump, a cough of the
/// audience) does not split it into pieces too short to count as a clear pause.
const PAUSE_BRIDGE: f64 = 0.5;

/// Applause is at least this many times as noise-like as the typical music of its side. Measured
/// on real sides: applause on a folk record came out 6 to 15 times its music; distorted guitars
/// and cymbals of studio metal records stay within 2 times their own, though as noisy as that
/// applause in absolute terms.
const APPLAUSE_RATIO: f64 = 4.0;

/// … and at least this noise-like in itself: crackle and hiss make the clean tones of a quiet
/// record many times noisier than its music, yet stay far below applause (0.10 to 0.23 measured,
/// folk music around 0.02).
const APPLAUSE_MIN_NOISE: f64 = 0.08;

/// Shortest applause that counts, in seconds: a single cheer inside a song is shorter.
const MIN_APPLAUSE: f64 = 1.5;

/// Applause followed this closely by a pause, or this close to the lead-in groove, belongs to that
/// pause: a cut goes in the pause as before. A pause before applause stays apart, the next track
/// begins only where the applause ends.
const APPLAUSE_NEXT_TO_PAUSE: f64 = 0.5;

/// Applause often fades into a pause before the next track: a pause this many seconds after the
/// applause, with no music in between, takes the cut.
const APPLAUSE_FADE: f64 = 15.0;

/// A second is music, not fading applause, while it is at most this many times as noise-like as
/// the typical music of the side.
const TONAL_RATIO: f64 = 2.0;

/// How sure a cut candidate applause is: less than a clear pause (a pause 20 dB down and 3 s
/// long scores 0.5), so a real pause nearby wins, but enough to beat a cut by the lengths alone.
const APPLAUSE_STRENGTH: f64 = 0.3;

/// Blocks the noise measure is averaged over to find applause: one second.
const APPLAUSE_SMOOTH: usize = 10;

/// The pauses in `levels` (from [`block_levels`]) and the applause found with `noise` (from
/// [`super::noise::block_noise`], empty for none), in order.
pub fn find_gaps(levels: &[f32], noise: &[f32]) -> Vec<Gap> {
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

    let mut gaps: Vec<Gap> = Vec::new();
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
            let gap = Gap { start: start as f64 * BLOCK, end: i as f64 * BLOCK, depth_db: music - mean, kind: GapKind::Pause };
            match gaps.last_mut() {
                Some(last) if gap.start - last.end < PAUSE_BRIDGE => {
                    let (a, b) = (last.secs(), gap.secs());
                    last.depth_db = (last.depth_db * a + gap.depth_db * b) / (a + b);
                    last.end = gap.end;
                }
                _ => gaps.push(gap),
            }
        }
    }
    let applause = find_applause(&db, music, &noise[..noise.len().min(db.len())], &gaps);
    gaps.extend(applause);
    gaps.sort_by(|a, b| a.start.total_cmp(&b.start));
    gaps
}

/// Stretches far more noise-like than the music of the side, at the level of music, that do not
/// lie next to a pause. `db` is the level per block, `music` its typical value.
fn find_applause(db: &[f64], music: f64, noise: &[f32], pauses: &[Gap]) -> Vec<Gap> {
    let n = noise.len();
    let loud: Vec<bool> = db[..n].iter().map(|d| *d > music - SPAN_DB).collect();
    let of_music: Vec<f64> = (0..n).filter(|&i| loud[i]).map(|i| noise[i] as f64).collect();
    if of_music.len() < APPLAUSE_SMOOTH {
        return Vec::new();
    }
    let typical = percentile(&of_music, 0.5);
    let limit = (APPLAUSE_RATIO * typical).max(APPLAUSE_MIN_NOISE);
    let half = APPLAUSE_SMOOTH / 2;
    let smooth: Vec<f64> = (0..n)
        .map(|i| {
            let w = &noise[i.saturating_sub(half)..(i + half).min(n)];
            w.iter().map(|&v| v as f64).sum::<f64>() / w.len() as f64
        })
        .collect();
    let noisy = |i: usize| loud[i] && noise[i] as f64 > limit;
    let min_blocks = (MIN_APPLAUSE / BLOCK).round() as usize;
    let mut out = Vec::new();
    let mut i = 0;
    while i < n {
        if !(loud[i] && smooth[i] > limit) {
            i += 1;
            continue;
        }
        let run = i;
        while i < n && loud[i] && smooth[i] > limit {
            i += 1;
        }
        // the average blurs the edges by half a second: the first and last noisy block near them
        let first = (run.saturating_sub(half)..i).find(|&k| noisy(k)).unwrap_or(run);
        let last = (run..(i + half).min(n)).rev().find(|&k| noisy(k)).map_or(i, |k| k + 1);
        if last - first < min_blocks {
            continue;
        }
        let (mut start, end) = (first as f64 * BLOCK, last as f64 * BLOCK);
        let near = APPLAUSE_NEXT_TO_PAUSE;
        let middle = (start + end) / 2.0;
        // a pause after the applause takes the cut, so does the lead-in groove right before it
        // soft music counts too (an intro), silence does not: its flatness is 0, and it is a pause
        let in_pause = |k: usize| pauses.iter().any(|p| (p.start..p.end).contains(&(k as f64 * BLOCK)));
        let tonal = |k: usize| noise[k] > 0.0 && smooth[k] <= TONAL_RATIO * typical && !in_pause(k);
        // music between applause and pause: a second of tonal blocks in a row
        let music_until = |to: usize| (last..to.min(n)).collect::<Vec<_>>().split(|&k| !tonal(k)).any(|r| r.len() >= APPLAUSE_SMOOTH);
        let after = |p: &Gap| p.middle() >= middle && p.start - end <= APPLAUSE_FADE.max(near) && !music_until((p.start / BLOCK) as usize);
        let lead_in = |p: &Gap| p.middle() < middle && p.start < BLOCK && start - p.end <= near;
        if pauses.iter().any(|p| after(p) || lead_in(p)) {
            continue;
        }
        // a pause before it ends where the applause begins
        if let Some(p) = pauses.iter().rfind(|p| p.middle() < middle && p.end > start) {
            start = p.end;
        }
        if end - start < MIN_APPLAUSE {
            continue;
        }
        if let Some(last) = out.last_mut().filter(|g: &&mut Gap| start <= g.end) {
            last.end = last.end.max(end);
            continue;
        }
        let from = ((start / BLOCK).round() as usize).max(first);
        let mean = db[from..last].iter().sum::<f64>() / (last - from).max(1) as f64;
        out.push(Gap { start, end, depth_db: music - mean, kind: GapKind::Applause });
    }
    out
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
    use crate::vinyl::fixtures::{self, live, side, track, Aging, Track, CLEAN};
    use crate::vinyl::noise::block_noise;

    fn gaps_of(s: &fixtures::Side) -> Vec<Gap> {
        find_gaps(&block_levels(&s.samples, 2, fixtures::RATE), &block_noise(&s.samples, 2, fixtures::RATE))
    }

    fn applause(gaps: &[Gap]) -> Vec<&Gap> {
        gaps.iter().filter(|g| g.kind == GapKind::Applause).collect()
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
        fixtures::Side { samples, cuts: s.cuts.iter().map(|c| c + lead).collect(), starts: s.starts.iter().map(|c| c + lead).collect(), secs: s.secs + lead }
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
        let tracks = [track(95.0), Track { quiet_at: Some(50.0), ..track(120.0) }, track(80.0)];
        let s = side(&tracks, 3.0, CLEAN);
        let g = gaps_of(&s);
        let inner: Vec<&Gap> = g.iter().filter(|g| g.start > 0.05 && g.end < s.secs - 0.05).collect();
        assert_eq!(inner.len(), 3, "{inner:?}");
        let quiet = inner.iter().min_by(|a, b| a.secs().total_cmp(&b.secs())).unwrap();
        assert!(inner.iter().filter(|g| !std::ptr::eq(**g, *quiet)).all(|g| g.strength() > quiet.strength()));
    }

    #[test]
    fn applause_between_tracks_ends_where_music_starts() {
        let s = side(&[track(60.0), live(95.0, 6.0), track(120.0)], 0.0, CLEAN);
        let g = gaps_of(&s);
        let a = applause(&g);
        assert_eq!(a.len(), 1, "{g:?}");
        assert!((a[0].cut_at() - s.starts[2]).abs() < 0.3, "cut at {:.2}, music at {:.2}", a[0].cut_at(), s.starts[2]);
        assert!((a[0].start - (s.starts[2] - 6.0)).abs() < 0.5, "applause from {:.2}", a[0].start);
    }

    #[test]
    fn applause_then_silence_is_one_pause() {
        let s = side(&[live(95.0, 6.0), track(120.0)], 2.0, CLEAN);
        let g = gaps_of(&s);
        assert!(applause(&g).is_empty(), "{g:?}");
        near(&inner(&g, &s), &s.cuts);
    }

    #[test]
    fn noisy_music_has_no_applause() {
        let s = side(&FIVE, 2.0, Aging { noisy_music: true, crackle_per_s: 3.0, seed: 8, ..CLEAN });
        let g = gaps_of(&s);
        assert!(applause(&g).is_empty(), "{g:?}");
        near(&inner(&g, &s), &s.cuts);
    }

    #[test]
    fn without_the_noise_measure_only_pauses_are_found() {
        let s = side(&[live(95.0, 6.0), track(120.0)], 0.0, CLEAN);
        assert!(applause(&find_gaps(&block_levels(&s.samples, 2, fixtures::RATE), &[])).is_empty());
    }

    #[test]
    fn a_burst_of_noise_does_not_split_a_pause() {
        // music, 4 s of silence with 0.3 s of noise in its middle, music
        let mut levels = vec![0.3f32; 100];
        levels.extend(vec![0.0005; 15]);
        levels.extend(vec![0.05; 3]);
        levels.extend(vec![0.0005; 22]);
        levels.extend(vec![0.3; 100]);
        let g = find_gaps(&levels, &[]);
        assert_eq!(g.len(), 1, "{g:?}");
        assert!((g[0].start - 10.0).abs() < 0.2 && (g[0].end - 14.0).abs() < 0.2, "{g:?}");
    }

    #[test]
    fn a_pause_before_applause_leaves_the_applause_its_end() {
        let s = side(&[track(60.0), live(95.0, 6.0), track(120.0)], 0.0, CLEAN);
        let mut levels = block_levels(&s.samples, 2, fixtures::RATE);
        let noise = block_noise(&s.samples, 2, fixtures::RATE);
        // a second of silence where the applause of the second track begins
        let from = ((s.starts[2] - 6.0) / BLOCK) as usize;
        for l in &mut levels[from - 10..from] {
            *l = 0.0005;
        }
        let g = find_gaps(&levels, &noise);
        let a = applause(&g);
        assert_eq!(a.len(), 1, "{g:?}");
        assert!((a[0].cut_at() - s.starts[2]).abs() < 0.3, "cut at {:.2}, music at {:.2}", a[0].cut_at(), s.starts[2]);
    }

    /// A side with applause before its third track; after the applause, `fade` seconds of
    /// fading applause (noise-like, not tonal) or of music `under_db` under its usual level, then
    /// 3 s of silence.
    fn applause_then_silence_after(fade: f64, music: bool, under_db: f32) -> Vec<Gap> {
        let s = side(&[track(60.0), live(95.0, 6.0), track(120.0)], 0.0, CLEAN);
        let mut levels = block_levels(&s.samples, 2, fixtures::RATE);
        let mut noise = block_noise(&s.samples, 2, fixtures::RATE);
        let end = (s.starts[2] / BLOCK) as usize;
        let quiet = end + (fade / BLOCK) as usize;
        if !music {
            noise[end..quiet].fill(0.06);
        }
        for l in &mut levels[end..quiet] {
            *l *= 10f32.powf(-under_db / 20.0);
        }
        for l in &mut levels[quiet..quiet + 30] {
            *l = 0.0005;
        }
        find_gaps(&levels, &noise)
    }

    #[test]
    fn applause_fading_into_a_pause_leaves_the_cut_to_the_pause() {
        let g = applause_then_silence_after(5.0, false, 0.0);
        assert!(applause(&g).is_empty(), "{g:?}");
    }

    #[test]
    fn applause_before_a_song_with_a_quiet_spot_keeps_its_end() {
        let g = applause_then_silence_after(5.0, true, 0.0);
        assert_eq!(applause(&g).len(), 1, "{g:?}");
    }

    #[test]
    fn applause_before_a_soft_intro_with_a_quiet_spot_keeps_its_end() {
        let g = applause_then_silence_after(5.0, true, 23.0);
        assert_eq!(applause(&g).len(), 1, "{g:?}");
    }
}

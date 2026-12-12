//! What the check of a side starts from: the pauses found, the cuts chosen among them and the
//! length every track should have at the speed the side was played.

use super::align::align;
use super::gaps::{find_gaps, Gap};

#[derive(Debug, Clone, PartialEq)]
pub struct Review {
    /// Where the music starts and ends, after the lead-in and before the run-out groove.
    pub start: f64,
    pub end: f64,
    /// The side's speed against the album (1.02 = played 2 % fast).
    pub speed: f64,
    /// Seconds into the side of every cut.
    pub cuts: Vec<f64>,
    /// Every pause found, lead-in and run-out included.
    pub gaps: Vec<Gap>,
    /// Per track: the album length at the side's speed, `None` without one or without an album.
    pub expected: Vec<Option<f64>>,
}

/// The cuts of a side `secs` long with the block `levels` and `noise` read from it (see
/// [`super::wave::Wave`]), for tracks of the `lengths` the album gives (empty without an album).
pub fn review(levels: &[f32], noise: &[f32], secs: f64, lengths: &[Option<f64>]) -> Review {
    let gaps = find_gaps(levels, noise);
    let plan = align(&gaps, secs, lengths);
    let expected = if lengths.is_empty() { vec![None; plan.cuts.len() + 1] } else { lengths.iter().map(|l| l.map(|l| l / plan.speed)).collect() };
    Review { start: plan.start, end: plan.end, speed: plan.speed, cuts: plan.cuts.iter().map(|c| c.at).collect(), gaps, expected }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vinyl::fixtures::{self, side, track, Aging, CLEAN};
    use crate::vinyl::gaps::block_levels;

    #[test]
    fn the_album_lengths_are_given_at_the_side_speed() {
        let tracks = [track(120.0), track(90.0), track(150.0)];
        let s = side(&tracks, 2.0, Aging { speed: 1.02, ..CLEAN });
        let r = review(&block_levels(&s.samples, 2, fixtures::RATE), &[], s.secs, &[Some(120.0), Some(90.0), None]);
        assert_eq!(r.cuts.len(), 2);
        for (c, t) in r.cuts.iter().zip(&s.cuts) {
            assert!((c - t).abs() < 0.5, "{c} vs {t}");
        }
        assert!((r.expected[0].unwrap() - 120.0 / r.speed).abs() < 1e-9);
        assert_eq!(r.expected[2], None);
        assert!(r.gaps.len() >= 4, "lead-in, two pauses, run-out: {:?}", r.gaps);
    }

    #[test]
    fn without_an_album_no_track_has_a_length() {
        let s = side(&[track(60.0), track(70.0)], 2.5, CLEAN);
        let r = review(&block_levels(&s.samples, 2, fixtures::RATE), &[], s.secs, &[]);
        assert_eq!(r.cuts.len(), 1);
        assert_eq!(r.expected, vec![None, None]);
    }
}

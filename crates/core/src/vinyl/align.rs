//! Where the cuts of a side go: one pause per border between two tracks, chosen so that the
//! track lengths fit the album.
//!
//! A turntable or deck rarely runs at exactly the right speed, so the side's lengths are first
//! compared as a whole: the music of the side against the sum of the album's lengths gives one
//! speed factor for the side. Then dynamic programming picks one pause per border; every track
//! that comes out longer or shorter than its (speed-corrected) album length costs, a deep and long
//! pause earns. A quiet spot inside a track is a pause too, but a choice there makes two tracks
//! miss their lengths, so a real pause nearby wins. Where no pause fits, the cut goes where the
//! lengths say. Without lengths every clear pause becomes a cut.
//!
//! Applause between two live tracks is a place for a border too; the border sits at its end, so
//! the applause counts to the track before.

use super::gaps::{Gap, GapKind};

/// One cut of a side.
#[derive(Debug, Clone, PartialEq)]
pub struct Cut {
    /// Seconds into the side.
    pub at: f64,
    /// The pause it lies in (index into the pauses given), `None` where no pause fitted.
    pub gap: Option<usize>,
}

/// The tracks of a side as cut.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    /// Where the music starts and ends: after the lead-in, before the run-out groove.
    pub start: f64,
    pub end: f64,
    pub cuts: Vec<Cut>,
    /// The side's speed against the album: 1.02 = the recording is 2 % shorter.
    pub speed: f64,
    /// Per track: recorded length minus the speed-corrected album length, `None` without one.
    pub off_by: Vec<Option<f64>>,
}

/// The cuts of a side `secs` long with the `gaps` found in it, for tracks of the `lengths` the
/// album gives (`None` for a track without a length). An empty `lengths` means no album.
pub fn align(gaps: &[Gap], secs: f64, lengths: &[Option<f64>]) -> Plan {
    let edge = 0.05;
    let pause = |g: &Gap| g.kind == GapKind::Pause;
    let lead = gaps.iter().position(|g| pause(g) && g.start < edge);
    let tail = gaps.iter().rposition(|g| pause(g) && g.end > secs - edge).filter(|&t| Some(t) != lead);
    let start = lead.map_or(0.0, |i| gaps[i].end);
    let end = tail.map_or(secs, |i| gaps[i].start);
    // applause with no track before or after it on the side belongs to the track it is next to
    let lone = |g: &Gap| g.kind == GapKind::Applause && (g.start - start < MIN_TRACK || end - g.end < MIN_TRACK);
    let inner: Vec<usize> = (0..gaps.len()).filter(|&i| Some(i) != lead && Some(i) != tail && !lone(&gaps[i])).collect();

    if lengths.is_empty() {
        let cuts: Vec<Cut> = inner.iter().filter(|&&i| gaps[i].secs() >= NO_ALBUM_MIN_GAP).map(|&i| Cut { at: gaps[i].cut_at(), gap: Some(i) }).collect();
        let off_by = vec![None; cuts.len() + 1];
        return Plan { start, end, cuts, speed: 1.0, off_by };
    }

    // first pass at the side's overall speed, then again with the speed of the tracks as cut
    let known: f64 = lengths.iter().flatten().sum();
    let mut speed = if lengths.iter().all(Option::is_some) && end > start { (known / (end - start)).clamp(0.9, 1.1) } else { 1.0 };
    let mut chosen = choose(gaps, &inner, start, end, lengths, speed);
    let measured = track_lengths(&chosen, start, end);
    let recorded: f64 = lengths.iter().zip(&measured).filter(|(l, _)| l.is_some()).map(|(_, m)| m).sum();
    if recorded > 0.0 {
        speed = (known / recorded).clamp(0.9, 1.1);
        chosen = choose(gaps, &inner, start, end, lengths, speed);
    }

    let measured = track_lengths(&chosen, start, end);
    let off_by = lengths.iter().zip(&measured).map(|(l, m)| l.map(|l| m - l / speed)).collect();
    let cuts = chosen.iter().map(|c| Cut { at: (c.start + c.end) / 2.0, gap: c.gap }).collect();
    Plan { start, end, cuts, speed, off_by }
}

/// A track is at least this long; shorter is a piece of one.
const MIN_TRACK: f64 = 20.0;

/// Without an album, a pause shorter than this stays inside a track: quiet spots are shorter.
pub const NO_ALBUM_MIN_GAP: f64 = 1.5;

/// A place a border can go: a pause found, or a point the lengths give (no width, no pause).
#[derive(Debug, Clone, Copy)]
struct Place {
    start: f64,
    end: f64,
    gap: Option<usize>,
    /// What choosing it costs on its own: a deep, long pause earns, a point without pause costs.
    cost: f64,
}

/// What a point without a pause costs; small, so that a pause a few seconds off still wins.
const NO_PAUSE: f64 = 0.5;

/// What a track of `len` seconds costs against its album length at `speed`. The lengths of a
/// `live` record (one with applause found) often count the applause and the breaks differently
/// than the record plays, by many seconds; there a track within the tolerance costs little, so a
/// pause or applause nearby wins, and only beyond it the cost grows fast.
fn track_cost(len: f64, expected: Option<f64>, speed: f64, live: bool) -> f64 {
    match expected {
        Some(l) => {
            let want = l / speed;
            let tolerance = (0.03 * want).max(3.0);
            let off = (len - want).abs();
            if live {
                0.1 * off / tolerance + ((off - tolerance).max(0.0) / tolerance).powi(2)
            } else {
                (off / tolerance).powi(2)
            }
        }
        None if len < MIN_TRACK => 50.0,
        None => 0.0,
    }
}

/// One place per border between two tracks, the cheapest set by dynamic programming.
fn choose(gaps: &[Gap], inner: &[usize], start: f64, end: f64, lengths: &[Option<f64>], speed: f64) -> Vec<Place> {
    let live = gaps.iter().any(|g| g.kind == GapKind::Applause);
    let track_cost = |len, expected, speed| track_cost(len, expected, speed, live);
    let borders = lengths.len().saturating_sub(1);
    if borders == 0 {
        return Vec::new();
    }
    let mut places: Vec<Place> = inner
        .iter()
        .map(|&i| {
            let g = &gaps[i];
            // applause stays with the track before: the border is where it ends
            let start = if g.kind == GapKind::Applause { g.end } else { g.start };
            Place { start, end: g.end, gap: Some(i), cost: -g.strength() }
        })
        .collect();
    // where each border lies by the lengths alone, while all lengths before it are known
    let mut at = start;
    for l in &lengths[..borders] {
        let Some(l) = l else { break };
        at += l / speed;
        if at < end {
            places.push(Place { start: at, end: at, gap: None, cost: NO_PAUSE });
        }
    }
    places.sort_by(|a, b| a.start.total_cmp(&b.start));
    let n = places.len();
    if n < borders {
        // too few places: the clearest pauses, in order
        let mut best = places;
        best.sort_by(|a, b| a.cost.total_cmp(&b.cost));
        best.truncate(borders);
        best.sort_by(|a, b| a.start.total_cmp(&b.start));
        return best;
    }

    // cost[b][j]: borders 0..=b placed, border b at place j; from[b][j]: place of border b-1
    let mut cost = vec![vec![f64::INFINITY; n]; borders];
    let mut from = vec![vec![usize::MAX; n]; borders];
    for (j, p) in places.iter().enumerate() {
        cost[0][j] = track_cost(p.start - start, lengths[0], speed) + p.cost;
    }
    for b in 1..borders {
        for j in 0..n {
            for i in 0..j {
                if !cost[b - 1][i].is_finite() || places[i].end > places[j].start {
                    continue;
                }
                let c = cost[b - 1][i] + track_cost(places[j].start - places[i].end, lengths[b], speed) + places[j].cost;
                if c < cost[b][j] {
                    cost[b][j] = c;
                    from[b][j] = i;
                }
            }
        }
    }
    let last = borders - 1;
    let total = |j: usize| cost[last][j] + track_cost(end - places[j].end, lengths[borders], speed);
    let Some(mut j) = (0..n).filter(|&j| cost[last][j].is_finite()).min_by(|&a, &b| total(a).total_cmp(&total(b))) else {
        return Vec::new();
    };
    let mut picked = vec![places[j]; borders];
    for b in (1..borders).rev() {
        j = from[b][j];
        picked[b - 1] = places[j];
    }
    picked
}

/// The music of every track between the borders chosen (pauses not counted).
fn track_lengths(borders: &[Place], start: f64, end: f64) -> Vec<f64> {
    let mut from = start;
    let mut out = Vec::with_capacity(borders.len() + 1);
    for p in borders {
        out.push(p.start - from);
        from = p.end;
    }
    out.push(end - from);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vinyl::fixtures::{self, live, side, track, Aging, Track, CLEAN};
    use crate::vinyl::gaps::{block_levels, find_gaps, Gap, GapKind};
    use crate::vinyl::noise::block_noise;

    fn plan_of(tracks: &[Track], gap: f64, aging: Aging, lengths: &[Option<f64>]) -> (Plan, fixtures::Side) {
        let s = side(tracks, gap, aging);
        let g = find_gaps(&block_levels(&s.samples, 2, fixtures::RATE), &block_noise(&s.samples, 2, fixtures::RATE));
        (align(&g, s.secs, lengths), s)
    }

    fn lengths(tracks: &[Track]) -> Vec<Option<f64>> {
        tracks.iter().map(|t| Some(t.secs)).collect()
    }

    fn near(plan: &Plan, truth: &[f64]) {
        let at: Vec<f64> = plan.cuts.iter().map(|c| c.at).collect();
        assert_eq!(at.len(), truth.len(), "cuts {at:?}, expected {truth:?}");
        for (f, t) in at.iter().zip(truth) {
            assert!((f - t).abs() < 0.5, "cut at {f:.2}, expected {t:.2} (all: {at:?})");
        }
    }

    const FIVE: [Track; 5] = [track(222.0), track(245.0), track(318.0), track(236.0), track(271.0)];

    #[test]
    fn cuts_follow_the_pauses_on_a_clean_side() {
        let (p, s) = plan_of(&FIVE, 3.0, CLEAN, &lengths(&FIVE));
        near(&p, &s.cuts);
        assert!(p.cuts.iter().all(|c| c.gap.is_some()));
        assert!(p.start > 1.5 && p.start < 2.5, "music starts after the lead-in: {}", p.start);
        assert!(p.off_by.iter().all(|d| d.is_some_and(|d| d.abs() < 4.0)), "{:?}", p.off_by);
    }

    #[test]
    fn a_quiet_spot_inside_a_track_does_not_take_the_cut() {
        let mut tracks = FIVE;
        tracks[2].quiet_at = Some(290.0); // 28 s before its end, like a fade-out with a last chord
        let (p, s) = plan_of(&tracks, 2.0, Aging { crackle_per_s: 8.0, seed: 4, ..CLEAN }, &lengths(&tracks));
        near(&p, &s.cuts);
    }

    #[test]
    fn a_fast_turntable_is_measured_and_allowed_for() {
        let (p, s) = plan_of(&FIVE, 2.0, Aging { speed: 1.03, crackle_per_s: 5.0, seed: 9, ..CLEAN }, &lengths(&FIVE));
        near(&p, &s.cuts);
        assert!((p.speed - 1.03).abs() < 0.01, "speed {}", p.speed);
    }

    #[test]
    fn a_slow_tape_with_hiss_and_a_missing_length() {
        let mut l = lengths(&FIVE);
        l[3] = None;
        let (p, s) = plan_of(&FIVE, 2.5, Aging { speed: 0.98, hiss_db: Some(-40.0), seed: 2, ..CLEAN }, &l);
        near(&p, &s.cuts);
        assert_eq!(p.off_by[3], None);
    }

    #[test]
    fn a_wrong_length_in_the_album_data_is_survived() {
        let mut l = lengths(&FIVE);
        l[1] = Some(245.0 + 7.0); // entered by hand, 7 s off
        let (p, s) = plan_of(&FIVE, 2.0, CLEAN, &l);
        near(&p, &s.cuts);
        assert!(p.off_by[1].is_some_and(|d| d < -4.0), "the wrong track is the one marked: {:?}", p.off_by);
    }

    #[test]
    fn a_border_without_a_pause_is_cut_where_the_lengths_say() {
        // two tracks run into each other: no pause between the second and the third
        let tracks = [track(200.0), track(180.0), track(160.0)];
        let s = side(&tracks, 2.0, CLEAN);
        let mut g = find_gaps(&block_levels(&s.samples, 2, fixtures::RATE), &[]);
        let border = s.cuts[1];
        g.retain(|g| (g.middle() - border).abs() > 5.0);
        let p = align(&g, s.secs, &lengths(&tracks));
        assert_eq!(p.cuts.len(), 2);
        assert!(p.cuts[0].gap.is_some());
        assert_eq!(p.cuts[1].gap, None);
        assert!((p.cuts[1].at - border).abs() < 3.0, "{} vs {border}", p.cuts[1].at);
    }

    #[test]
    fn without_an_album_every_clear_pause_is_a_cut() {
        let mut tracks = FIVE;
        tracks[1].quiet_at = Some(100.0);
        let (p, s) = plan_of(&tracks, 2.5, Aging { hiss_db: Some(-45.0), seed: 6, ..CLEAN }, &[]);
        near(&p, &s.cuts);
        assert!(p.off_by.iter().all(Option::is_none));
        assert_eq!(p.off_by.len(), 5);
    }

    #[test]
    fn applause_between_tracks_takes_the_cut_at_its_end() {
        let tracks = [live(95.0, 6.0), track(120.0), track(80.0)];
        let (p, s) = plan_of(&tracks, 0.0, CLEAN, &[Some(101.0), Some(120.0), Some(80.0)]);
        assert_eq!(p.cuts.len(), 2, "{:?}", p.cuts);
        assert!((p.cuts[0].at - s.starts[1]).abs() < 0.3, "cut at {:.2}, music at {:.2}", p.cuts[0].at, s.starts[1]);
        assert!(p.off_by[0].is_some_and(|d| d.abs() < 1.0), "the applause counts to the first track: {:?}", p.off_by);
    }

    #[test]
    fn applause_inside_a_track_does_not_take_the_cut() {
        let mut tracks = FIVE;
        tracks[1].applause_at = Some((60.0, 67.0)); // cheering in the middle of a song
        let (p, s) = plan_of(&tracks, 2.0, CLEAN, &lengths(&tracks));
        near(&p, &s.cuts);
    }

    #[test]
    fn without_an_album_applause_is_cut_at_its_end() {
        let tracks = [live(95.0, 6.0), track(120.0)];
        let (p, s) = plan_of(&tracks, 0.0, CLEAN, &[]);
        assert_eq!(p.cuts.len(), 1, "{:?}", p.cuts);
        assert!((p.cuts[0].at - s.starts[1]).abs() < 0.3, "cut at {:.2}, music at {:.2}", p.cuts[0].at, s.starts[1]);
    }

    #[test]
    fn album_lengths_a_few_seconds_off_still_cut_after_the_applause() {
        // the album counts a few seconds differently than the record plays, as live records do
        let tracks = [live(95.0, 6.0), live(120.0, 6.0), track(80.0)];
        let (p, s) = plan_of(&tracks, 0.0, CLEAN, &[Some(101.0 + 3.5), Some(126.0 - 3.5), Some(80.0)]);
        assert_eq!(p.cuts.len(), 2, "{:?}", p.cuts);
        for (c, t) in p.cuts.iter().zip(&s.starts[1..]) {
            assert!((c.at - t).abs() < 0.3, "cut at {:.2}, music at {t:.2} (all: {:?})", c.at, p.cuts);
        }
    }

    #[test]
    fn a_quiet_spot_near_a_border_without_a_pause_does_not_take_the_cut() {
        // tracks run into each other; a breakdown 10 s before the end of the third
        let mut tracks = FIVE;
        tracks[2].quiet_at = Some(308.0);
        let (p, s) = plan_of(&tracks, 0.0, CLEAN, &lengths(&tracks));
        near(&p, &s.cuts);
    }

    fn applause_gap(start: f64, end: f64) -> Gap {
        Gap { start, end, depth_db: 1.0, kind: GapKind::Applause }
    }

    #[test]
    fn applause_at_the_edges_of_a_side_is_no_cut() {
        // the side starts in the applause before the first track and stops in the applause after the last
        let gaps = [applause_gap(0.5, 6.0), applause_gap(100.0, 106.0), applause_gap(196.0, 200.1)];
        let p = align(&gaps, 200.0, &[]);
        let at: Vec<f64> = p.cuts.iter().map(|c| c.at).collect();
        assert_eq!(at, vec![106.0]);
    }
}

//! Saving a side: every track is cut from the recording, cleaned when it is ticked for cleaning,
//! and encoded, named and tagged like a CD rip into the album folder. A short text file with how
//! the side was recorded goes beside the tracks; the recording itself is then put in the recycle
//! bin unless it is kept.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::clean::{self, Clean};
use super::side;
use crate::convert::{self, Job, Msg, Plan};
use crate::cover;
use crate::i18n::{t, tf};
use crate::rip_folder;
use crate::settings::FolderArt;
use crate::tags::{self, Tags};

/// How the file names number the tracks: as on the record (A1, A2, B1 …) or counted through the
/// album (01, 02 …). The track number tag always counts through.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub enum Numbering {
    Position,
    Running,
}

/// The album a side belongs to, as far as it is known.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct AlbumInfo {
    pub artist: String,
    pub album: String,
    pub year: String,
    pub label: String,
    pub catalog: String,
    /// Tracks of all sides together.
    pub total: u32,
}

/// One track of the side to save.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SaveTrack {
    /// "A1" and so on.
    pub position: String,
    pub title: String,
    /// Empty: the album's artist.
    pub artist: String,
    /// Counted through the album, from 1.
    pub number: u32,
    pub from: f64,
    pub to: f64,
    pub clean: bool,
}

/// The tags of a track.
pub fn tags_for(album: &AlbumInfo, track: &SaveTrack, numbering: Numbering) -> Tags {
    let mut tg = Tags::default();
    let artist = if track.artist.trim().is_empty() { album.artist.clone() } else { track.artist.clone() };
    tg.set("title", track.title.clone());
    tg.set("artist", artist.clone());
    tg.set("album", album.album.clone());
    if !album.artist.is_empty() && album.artist != artist {
        tg.set("album artist", album.artist.clone());
    }
    tg.set("track", track.number.to_string());
    if album.total > 0 {
        tg.set("track_total", album.total.to_string());
    }
    tg.set("year", album.year.clone());
    tg.set("label", album.label.clone());
    tg.set("catalog", album.catalog.clone());
    if numbering == Numbering::Position && !track.position.is_empty() {
        // read by the naming only, never written into the file
        tg.set(crate::naming::POSITION, track.position.clone());
    }
    tg
}

/// How the side was recorded, for the text file beside the tracks.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Notes {
    pub side: String,
    /// The input recorded from, or the name of the file taken.
    pub source: String,
    pub rate: u32,
    pub channels: u16,
    /// Playing speed against the album lengths (1.0 = right speed); none without lengths.
    pub speed: Option<f64>,
}

fn clean_text(c: Clean) -> String {
    if c.is_off() {
        return t("not cleaned").into();
    }
    let mut parts = Vec::new();
    if c.declick > 0 {
        parts.push(tf(t("clicks removed (level {0} of 3)"), &[("0", c.declick.to_string())]));
    }
    if c.denoise_db > 0 {
        parts.push(tf(t("hiss lowered by {0} dB"), &[("0", c.denoise_db.to_string())]));
    }
    parts.join(", ")
}

fn mmss(secs: f64) -> String {
    let s = secs.max(0.0).round() as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

/// The text file of a side.
pub fn notes_text(album: &AlbumInfo, notes: &Notes, clean: Clean, tracks: &[SaveTrack]) -> String {
    let mut lines = vec![t("PsyAudio – recording of a record or tape").to_string()];
    if !album.album.is_empty() {
        lines.push(tf(t("Album: {0} – {1}"), &[("0", album.artist.clone()), ("1", album.album.clone())]));
    }
    lines.push(tf(t("Side {0}"), &[("0", notes.side.clone())]));
    lines.push(tf(t("Recorded from: {0}"), &[("0", notes.source.clone())]));
    lines.push(tf(t("Format: {0} Hz, {1} channels"), &[("0", notes.rate.to_string()), ("1", notes.channels.to_string())]));
    if let Some(s) = notes.speed {
        lines.push(tf(t("Speed: {0} % against the album"), &[("0", format!("{:+.1}", (s - 1.0) * 100.0))]));
    }
    lines.push(tf(t("Cleaning: {0}"), &[("0", clean_text(clean))]));
    lines.push(String::new());
    for tr in tracks {
        let cleaned = if tr.clean || clean.is_off() { String::new() } else { format!("  ({})", t("not cleaned")) };
        lines.push(format!("{}  {}  {}{cleaned}", tr.position, mmss(tr.to - tr.from), tr.title));
    }
    lines.join("\r\n") + "\r\n"
}

/// The text file's name: the album and the side, so the sides of one album keep their own.
pub fn notes_name(album: &AlbumInfo, side: &str) -> String {
    let name = if album.album.trim().is_empty() { "PsyAudio".to_string() } else { crate::naming::clean_value(&album.album) };
    tf(t("{0} (side {1}).txt"), &[("0", name), ("1", side.to_string())])
}

/// Everything a save needs.
pub struct SaveJob {
    pub plan: Plan,
    pub ffmpeg: PathBuf,
    pub side: PathBuf,
    /// Where the recordings and the cut tracks go meanwhile.
    pub temp: PathBuf,
    /// Folders PsyAudio records sides to; only a side in one of them is put in the recycle bin.
    pub own_dirs: Vec<PathBuf>,
    pub album: AlbumInfo,
    pub tracks: Vec<SaveTrack>,
    pub numbering: Numbering,
    pub clean: Clean,
    pub notes: Notes,
    /// The album's cover, embedded when the plan copies art.
    pub cover: Option<Vec<u8>>,
    /// The cover as a picture file in the album folder, under this name.
    pub folder_art: Option<FolderArt>,
    pub keep_raw: bool,
}

/// What a save tells the window, by row of the side's tracks.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind")]
pub enum SaveMsg {
    Progress {
        row: usize,
        fraction: f32,
    },
    TrackDone {
        row: usize,
        problem: Option<String>,
    },
    /// `raw_kept`: the recording PsyAudio made, when it stays by choice after a complete save.
    Finished {
        saved: usize,
        failed: usize,
        cancelled: bool,
        folder: Option<String>,
        raw_removed: bool,
        raw_kept: Option<String>,
    },
}

/// The name of the cut track in the temp folder: its row, so names never clash.
fn cut_path(temp: &Path, row: usize) -> PathBuf {
    temp.join(format!("PsyAudio track {:02}.wav", row + 1))
}

/// The album folder for the first track; a running save or rip writing the same files gets its
/// own folder instead.
fn claim(plan: &mut Plan, jobs: &[(usize, Tags)]) -> Option<rip_folder::FolderClaim> {
    let tracks: Vec<(usize, u8, Tags)> = jobs.iter().map(|(row, tg)| (*row, (*row + 1).min(255) as u8, tg.clone())).collect();
    crate::rip::claim_album_folder(plan, &tracks)
}

/// Saves the tracks one after another; the last message is `Finished`.
pub fn save_thread(job: SaveJob, cancel: Arc<AtomicBool>, tx: Sender<SaveMsg>) {
    let SaveJob { mut plan, ffmpeg, side, temp, own_dirs, album, tracks, numbering, clean, notes, cover, folder_art, keep_raw } = job;
    let filter = clean::filter(clean);
    let _ = std::fs::create_dir_all(&temp);
    let mut jobs: Vec<(usize, Tags)> = Vec::new();
    for (row, tr) in tracks.iter().enumerate() {
        let mut tg = tags_for(&album, tr, numbering);
        if let (Some(c), true) = (&cover, plan.copy_art) {
            tg.set_front_cover(tags::Art::new(c.clone(), tags::FRONT));
        }
        jobs.push((row, tg));
    }
    let batch = convert::Batch::with_jobs(
        jobs.iter().map(|(row, tg)| Job { id: 0, src: cut_path(&temp, *row), root: None, tags: Some(tg.clone()), audio: None, cut: None }).collect(),
    );
    let _claim = claim(&mut plan, &jobs);
    let (ctx, crx) = channel::<Msg>();
    let mut outputs: Vec<PathBuf> = Vec::new();
    let mut failed = 0;
    for ((row, tg), tr) in jobs.into_iter().zip(&tracks) {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let _ = tx.send(SaveMsg::Progress { row, fraction: 0.0 });
        let cut = cut_path(&temp, row);
        let f = if tr.clean { filter.as_deref() } else { None };
        let result = clean::extract(&ffmpeg, &side, tr.from, tr.to, f, &cut, &cancel).and_then(|()| {
            let _ = tx.send(SaveMsg::Progress { row, fraction: 0.5 });
            let job = Job { id: 0, src: cut.clone(), root: None, tags: Some(tg), audio: None, cut: None };
            batch.run(&plan, &job, &cancel, &ctx)
        });
        let _ = std::fs::remove_file(&cut);
        while crx.try_recv().is_ok() {}
        match result {
            Ok(outs) => {
                outputs.extend(outs);
                let _ = tx.send(SaveMsg::TrackDone { row, problem: None });
            }
            Err(_) if cancel.load(Ordering::Relaxed) => break,
            Err(e) => {
                eprintln!("saving track {}: {e}", tr.position);
                failed += 1;
                let _ = tx.send(SaveMsg::TrackDone { row, problem: Some(e) });
            }
        }
    }
    batch.finish(&plan, &ctx);
    let cancelled = cancel.load(Ordering::Relaxed);
    let folder = outputs.first().and_then(|o| o.parent().map(Path::to_path_buf));
    if let Some(folder) = &folder {
        let _ = rip_folder::write_beside(&folder.join(notes_name(&album, &notes.side)), notes_text(&album, &notes, clean, &tracks).as_bytes());
        if let (Some(c), Some(name)) = (&cover, folder_art) {
            let _ = rip_folder::write_beside(&folder.join(cover::folder_file_name(name, c)), c);
        }
    }
    // only a recording of PsyAudio's own, and only when every track arrived
    let complete = !cancelled && failed == 0 && !outputs.is_empty();
    let own_dirs: Vec<&Path> = own_dirs.iter().map(PathBuf::as_path).collect();
    let raw_removed = complete && !keep_raw && side::discard(&own_dirs, &side).is_ok();
    // a kept recording of PsyAudio's own is shown; a file taken from elsewhere the user knows
    let raw_kept = (complete && keep_raw && own_dirs.iter().any(|d| side::is_own(d, &side))).then(|| side.to_string_lossy().into_owned());
    let _ = tx.send(SaveMsg::Finished {
        saved: tracks.len().min(outputs.len()),
        failed,
        cancelled,
        folder: folder.map(|f| f.to_string_lossy().into_owned()),
        raw_removed,
        raw_kept,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn album() -> AlbumInfo {
        AlbumInfo { artist: "Band".into(), album: "Album".into(), year: "1979".into(), label: "Label".into(), catalog: "ABC 1234".into(), total: 10 }
    }

    fn track(position: &str, number: u32, artist: &str) -> SaveTrack {
        SaveTrack { position: position.into(), title: format!("Title {number}"), artist: artist.into(), number, from: 2.0, to: 224.0, clean: true }
    }

    #[test]
    fn a_track_gets_the_album_tags_and_counts_through_the_album() {
        let tg = tags_for(&album(), &track("B1", 6, ""), Numbering::Running);
        assert_eq!(tg.get("artist"), "Band");
        assert_eq!(tg.get("album artist"), "");
        assert_eq!(tg.get("track"), "6");
        assert_eq!(tg.get("track_total"), "10");
        assert_eq!(tg.get("catalog"), "ABC 1234");
        assert_eq!(tg.get(crate::naming::POSITION), "");
    }

    #[test]
    fn a_guest_artist_keeps_the_album_artist() {
        let tg = tags_for(&album(), &track("A2", 2, "Band feat. Guest"), Numbering::Running);
        assert_eq!(tg.get("artist"), "Band feat. Guest");
        assert_eq!(tg.get("album artist"), "Band");
    }

    #[test]
    fn numbering_by_position_reaches_the_naming_only() {
        let tg = tags_for(&album(), &track("B1", 6, ""), Numbering::Position);
        assert_eq!(tg.get(crate::naming::POSITION), "B1");
        assert_eq!(tg.get("track"), "6");
        let scheme: Vec<String> = ["track", " - ", "title"].iter().map(|s| s.to_string()).collect();
        let (_, file) = crate::naming::names(&scheme, &tg, Path::new("cut.wav"));
        assert_eq!(file, "B1 - Title 6");
    }

    #[test]
    fn the_notes_say_how_the_side_was_recorded() {
        let notes = Notes { side: "A".into(), source: "Line in".into(), rate: 48_000, channels: 2, speed: Some(1.012) };
        let mut tracks = vec![track("A1", 1, ""), track("A2", 2, "")];
        tracks[1].clean = false;
        let text = notes_text(&album(), &notes, Clean { declick: 2, denoise_db: 12 }, &tracks);
        assert!(text.contains("Band – Album"), "{text}");
        assert!(text.contains("Line in"));
        assert!(text.contains("48000 Hz"));
        assert!(text.contains("+1.2 %"));
        assert!(text.contains("level 2 of 3"));
        assert!(text.contains("12 dB"));
        assert!(text.contains("A1  3:42  Title 1\r\n"), "{text}");
        assert!(text.contains("A2  3:42  Title 2  (not cleaned)"));
        assert!(notes_text(&album(), &notes, Clean::OFF, &tracks).contains("not cleaned\r\n"));
        assert_eq!(notes_name(&album(), "B"), "Album (side B).txt");
        assert_eq!(notes_name(&AlbumInfo::default(), "A"), "PsyAudio (side A).txt");
    }

    #[test]
    fn messages_reach_the_window_with_their_kind() {
        let v = serde_json::to_value(SaveMsg::Finished {
            saved: 5,
            failed: 0,
            cancelled: false,
            folder: Some("/home/user/Music/Band".into()),
            raw_removed: true,
            raw_kept: None,
        })
        .unwrap();
        assert_eq!(v["kind"], "Finished");
        assert_eq!(v["raw_removed"], true);
        assert!(v["raw_kept"].is_null());
        let n: Numbering = serde_json::from_str("\"position\"").unwrap();
        assert_eq!(n, Numbering::Position);
    }

    /// The whole way with the real FFmpeg: two tracks of a side cut, one cleaned, saved as FLAC
    /// with the naming, a text file beside them, the recording kept. Skipped without FFmpeg.
    #[test]
    fn a_side_is_saved_as_tracks_into_the_album_folder() {
        use crate::vinyl::fixtures::{self, side, track as ftrack, Aging, CLEAN};
        let Some(ff) = crate::audio::find_tool("", "ffmpeg") else { return };
        let dir = std::env::temp_dir().join(format!("psyaudio-save-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let temp = dir.join("temp");
        std::fs::create_dir_all(&temp).unwrap();
        let s = side(&[ftrack(6.0), ftrack(5.0)], 2.0, Aging { crackle_per_s: 4.0, ..CLEAN });
        let raw = side::new_path(&temp, 7);
        let spec = hound::WavSpec { channels: 2, sample_rate: fixtures::RATE, bits_per_sample: 24, sample_format: hound::SampleFormat::Int };
        let mut w = hound::WavWriter::create(&raw, spec).unwrap();
        for x in &s.samples {
            w.write_sample((x.clamp(-1.0, 1.0) * 8_388_607.0) as i32).unwrap();
        }
        w.finalize().unwrap();
        let settings = crate::settings::Settings { rip_codec: crate::encode::Codec::Flac, ..Default::default() };
        let mut plan = convert::plan_from_settings(&settings, crate::encode::Codec::Flac, crate::ffmpeg::FfmpegSet::only(&ff));
        plan.output_mode = crate::settings::OutputMode::SingleFolder;
        plan.output_folder = dir.join("out");
        plan.scheme = ["album", crate::naming::FOLDER, "track", " - ", "title"].iter().map(|x| x.to_string()).collect();
        plan.overwrite = true;
        plan.copy_tags = true;
        plan.threads = 1;
        let mut tracks = vec![track("A1", 1, ""), track("A2", 2, "")];
        tracks[0].from = 1.0;
        tracks[0].to = s.cuts[0];
        tracks[1].from = s.cuts[0];
        tracks[1].to = s.secs - 2.0;
        tracks[1].clean = false;
        let job = SaveJob {
            plan,
            ffmpeg: ff,
            side: raw.clone(),
            temp: temp.clone(),
            own_dirs: vec![temp.clone()],
            album: album(),
            tracks,
            numbering: Numbering::Position,
            clean: Clean { declick: 2, denoise_db: 0 },
            notes: Notes { side: "A".into(), source: "Line in".into(), rate: fixtures::RATE, channels: 2, speed: None },
            cover: None,
            folder_art: None,
            keep_raw: true,
        };
        let (tx, rx) = channel();
        save_thread(job, Arc::new(AtomicBool::new(false)), tx);
        let msgs: Vec<SaveMsg> = rx.into_iter().collect();
        let Some(SaveMsg::Finished { saved, failed, cancelled, folder, raw_removed, raw_kept }) = msgs.last().cloned() else { panic!("{msgs:?}") };
        assert_eq!((saved, failed, cancelled, raw_removed), (2, 0, false, false), "{msgs:?}");
        assert_eq!(raw_kept, Some(raw.to_string_lossy().into_owned()), "a kept recording of its own is named");
        let folder = PathBuf::from(folder.unwrap());
        assert_eq!(folder, dir.join("out").join("Album"));
        let first = folder.join("A1 - Title 1.flac");
        assert!(first.exists() && folder.join("A2 - Title 2.flac").exists(), "{:?}", std::fs::read_dir(&folder).unwrap().collect::<Vec<_>>());
        let (tg, _) = tags::read(&first);
        assert_eq!((tg.get("track"), tg.get("album"), tg.get("title")), ("1", "Album", "Title 1"));
        assert!(folder.join("Album (side A).txt").exists());
        assert!(raw.exists(), "kept");
        assert_eq!(std::fs::read_dir(&temp).unwrap().count(), 1, "cut tracks removed");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

//! Ripping a CD: the worker thread, its messages and the per-track verdicts.

use crate::cdrip::{self, DiscMeta, Toc};
use crate::convert::{self, Job, Msg, Plan};
use crate::ctdb::{self, Entry};
use crate::naming;
use crate::rip_folder;
use crate::settings::{DriveProfile, OffsetMethod, RipMode, RipSettings};
use crate::tags::Tags;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::Arc;

/// What a rip reports; statuses are codes, worded only by `text()` (log, egui) or the window.
pub enum RipMsg {
    /// Row, share of the row done (0..1), what it is doing.
    Progress(usize, f32, RipPhase),
    TrackDone(usize, TrackStatus, Option<CtdbResult>),
    Log(String),
    Finished(RipSummary),
}

/// What a track's rip is doing right now.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(tag = "kind")]
pub enum RipPhase {
    /// `done`: share of the reading (0..1).
    Reading {
        done: f32,
    },
    Encoding,
}

impl RipPhase {
    pub fn text(self) -> String {
        match self {
            RipPhase::Reading { done } if done <= 0.0 => crate::i18n::t("Reading…").to_string(),
            RipPhase::Reading { done } => crate::i18n::tf(crate::i18n::t("Reading {0} %"), &[("0", format!("{:.0}", done * 100.0))]),
            RipPhase::Encoding => crate::i18n::t("Encoding…").to_string(),
        }
    }
}

/// How a track came off the disc.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind")]
pub enum TrackStatus {
    /// Passes agreed (or the CUETools database confirmed the first one); `rereads` blocks were read again.
    Secure {
        passes: u32,
        rereads: u32,
        verified_first_pass: bool,
    },
    /// Burst mode: read once without correction.
    Burst,
    Insecure {
        sectors: u32,
    },
    /// "Titel als Fehler markieren": insecure, or (`unconfirmed`) not confirmed by the CUETools database.
    Marked {
        unconfirmed: bool,
        was: Box<TrackStatus>,
    },
    /// Reading (`encoding` false) or encoding failed.
    Failed {
        reason: String,
        encoding: bool,
    },
    Cancelled,
}

impl TrackStatus {
    /// The wording of the egui version (log file, egui window).
    pub fn text(&self) -> String {
        use crate::i18n::{plural, t, tf};
        match self {
            TrackStatus::Secure { verified_first_pass: true, .. } => t("Secure (1 pass, confirmed by CTDB)").to_string(),
            TrackStatus::Secure { passes, rereads, .. } if *rereads > 0 => {
                let text = plural(*rereads as u64, "Secure (warning: {0} passes, {1} block re-read)", "Secure (warning: {0} passes, {1} blocks re-read)");
                tf(t(text), &[("0", passes.to_string()), ("1", rereads.to_string())])
            }
            TrackStatus::Secure { passes, .. } => tf(t("Secure ({0} passes identical)"), &[("0", passes.to_string())]),
            TrackStatus::Burst => t("Ripped (burst)").to_string(),
            TrackStatus::Insecure { sectors } => {
                tf(t(plural(*sectors as u64, "Insecure ({0} sector)", "Insecure ({0} sectors)")), &[("0", sectors.to_string())])
            }
            TrackStatus::Marked { unconfirmed: false, was } => tf(t("Error – {status}"), &[("status", was.text())]),
            TrackStatus::Marked { unconfirmed: true, was } => tf(t("Error – not confirmed by CTDB ({status})"), &[("status", was.text())]),
            TrackStatus::Failed { reason, encoding: false } => tf(t("Error: {e}"), &[("e", reason.clone())]),
            TrackStatus::Failed { reason, encoding: true } => tf(t("Error while encoding: {e}"), &[("e", reason.clone())]),
            TrackStatus::Cancelled => t("Cancelled").to_string(),
        }
    }
}

/// What the CUETools database (CTDB) says about one ripped track.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CtdbResult {
    pub confirmed: bool,
    /// Rips in the database with the same checksum for this track.
    pub confidence: u32,
    /// Rips of the disc the database knows.
    pub total: u32,
    /// The database knows the disc.
    pub in_db: bool,
    /// Why there is no answer from the database at all.
    pub unavailable: Option<String>,
}

impl CtdbResult {
    pub fn text(&self) -> String {
        use crate::i18n::{t, tf};
        if let Some(why) = &self.unavailable {
            return crate::ctdb::unavailable_text(why);
        }
        if self.confirmed {
            tf(t("CTDB: confirmed ({c} of {total})"), &[("c", self.confidence.to_string()), ("total", self.total.to_string())])
        } else if self.in_db {
            t("CTDB: not confirmed").to_string()
        } else {
            t("CTDB: disc not in the database").to_string()
        }
    }
}

/// The database's answer for track `idx` (among `audio_tracks` audio tracks) with checksum `crc`.
pub fn ctdb_result(db: &Result<Vec<Entry>, String>, idx: usize, crc: u32, audio_tracks: usize) -> CtdbResult {
    match db {
        Err(why) => CtdbResult { confirmed: false, confidence: 0, total: 0, in_db: false, unavailable: Some(why.clone()) },
        Ok(entries) => {
            let total = ctdb::disc_confidence(entries, audio_tracks);
            let confidence = ctdb::track_confidence(entries, idx, crc, audio_tracks);
            CtdbResult { confirmed: confidence > 0, confidence, total, in_db: total > 0, unavailable: None }
        }
    }
}

/// How the drive's offset was found, for the log: method and date, or that it was never measured.
pub fn offset_note(p: Option<&DriveProfile>) -> String {
    use crate::i18n::t;
    match p {
        None => t("not measured").to_string(),
        Some(p) => {
            let how = match p.method {
                OffsetMethod::Ctdb => "CTDB",
                OffsetMethod::Manual => t("by hand"),
                OffsetMethod::Adopted => t("taken over"),
            };
            format!("{how}, {}", p.measured)
        }
    }
}

/// The status of a track; `mark_error` 1 marks insecure tracks, 2 unconfirmed ones as failed.
pub fn rip_status(mark_error: u8, status: TrackStatus, insecure: bool, confirmed: bool) -> TrackStatus {
    match mark_error {
        1 if insecure => TrackStatus::Marked { unconfirmed: false, was: Box::new(status) },
        2 if !confirmed => TrackStatus::Marked { unconfirmed: true, was: Box::new(status) },
        _ => status,
    }
}

/// How a rip ended.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind")]
pub enum RipSummary {
    Done {
        files: usize,
        accurate: usize,
        insecure: usize,
        folder: Option<String>,
    },
    Cancelled,
    /// The drive could not be opened.
    Failed {
        reason: String,
    },
}

impl RipSummary {
    pub fn text(&self) -> String {
        use crate::i18n::{plural, t, tf};
        match self {
            RipSummary::Done { files, accurate, .. } => {
                let text = plural(*files as u64, "Done: {0} file, {accurate} confirmed by CTDB", "Done: {0} files, {accurate} confirmed by CTDB");
                tf(t(text), &[("0", files.to_string()), ("accurate", accurate.to_string())])
            }
            RipSummary::Cancelled => t("Cancelled").to_string(),
            RipSummary::Failed { reason } => reason.clone(),
        }
    }
}

/// "Stop after an insecure track": decided on the rip itself, not on the status text.
pub fn stop_after_track(cancel_on_insecure: bool, insecure_sectors: u32) -> bool {
    cancel_on_insecure && insecure_sectors > 0
}

pub struct RipContext {
    pub letter: char,
    pub toc: Toc,
    pub plan: Plan,
    pub rs: RipSettings,
    /// The disc's entries in the CUETools database, or why there are none.
    pub ctdb: Result<Vec<Entry>, String>,
    pub cover: Option<Vec<u8>>,
    pub first_audio: u8,
    pub last_audio: u8,
    pub meta: DiscMeta,
}

/// The drive's buffer for a rip: the stored one, else asked from the drive. Not asked on macOS:
/// the drive is handed out only with the disc unmounted, and mounting it again would start the
/// system's CD action while the rip begins; the buffer there comes from measuring the drive.
pub(crate) fn rip_buffer(stored: Option<u32>, ask: impl FnOnce() -> Option<u32>) -> Option<u32> {
    if stored.is_some() || cfg!(target_os = "macos") {
        return stored;
    }
    ask()
}

/// Claims the album folder of the first track for this rip. Rips of other discs of the album
/// share it; when a running rip writes a file of the same name there (the same disc twice),
/// `plan` writes into the rip's own folder instead. The claim lasts until it is dropped.
pub fn claim_album_folder(plan: &mut Plan, tracks: &[(usize, u8, Tags)]) -> Option<rip_folder::FolderClaim> {
    let codec = *plan.outputs().first()?;
    let (_, number, tg) = tracks.first()?;
    let at = |n: u8, tg: &Tags, codec| {
        let src = PathBuf::from(format!("Track{n:02}.wav"));
        plan.destination(&src, None, tg, &crate::tags::Info::default(), codec, None)
    };
    let wanted = at(*number, tg, codec).parent()?.to_path_buf();
    let files: Vec<String> = tracks
        .iter()
        .flat_map(|(_, n, tg)| plan.outputs().iter().map(move |&c| (n, tg, c)).collect::<Vec<_>>())
        .filter_map(|(n, tg, c)| {
            let path = at(*n, tg, c);
            let name = path.strip_prefix(&wanted).ok()?;
            Some(name.to_string_lossy().into_owned())
        })
        .collect();
    let claim = rip_folder::claim(&wanted, &files);
    if claim.folder() != wanted {
        plan.folder_swap = Some((wanted, claim.folder().to_path_buf()));
    }
    Some(claim)
}

/// The name of the log and the CUE file: the album, and with several discs the disc's number,
/// so that the discs of one album sharing a folder each keep their own.
fn side_file_base(meta: &DiscMeta) -> String {
    let album = if meta.album.trim().is_empty() { "CD".to_string() } else { naming::clean_value(&meta.album) };
    if meta.disc_total > 1 && meta.disc > 0 {
        format!("{album} (CD {})", meta.disc)
    } else {
        album
    }
}

/// Rip the chosen tracks one after another, check them against the CUETools database and encode each.
pub fn rip_thread(c: RipContext, tracks: Vec<(usize, u8, Tags)>, cancel: Arc<AtomicBool>, tx: Sender<RipMsg>) {
    let RipContext { letter, toc, mut plan, rs, ctdb: db, cover, first_audio, last_audio, meta } = c;
    // the drive's measured offset; until it has one, the single offset of earlier versions
    let key = cdrip::drive_key(letter);
    let profile = rs.drive(&key);
    let offset = profile.map(|p| p.offset).unwrap_or(rs.drive_offset);
    // a re-read must come from the disc: read more elsewhere than the drive's buffer holds
    let buffer = rip_buffer(profile.and_then(|p| p.buffer_kb), || crate::scsi::buffer_kb(letter));
    let flush = crate::scsi::flush_kb(rs.cache_kb, buffer);
    let drive = match cdrip::Drive::open(letter) {
        Ok(d) => d,
        Err(e) => {
            let _ = tx.send(RipMsg::Finished(RipSummary::Failed { reason: e }));
            return;
        }
    };
    // all tracks known up front: the album artist of a disc without one compares them
    let batch = convert::Batch::with_jobs(
        tracks
            .iter()
            .map(|(_, n, tg)| Job { id: 0, src: PathBuf::from(format!("Track{n:02}.wav")), root: None, tags: Some(tg.clone()), audio: None, cut: None })
            .collect(),
    );
    let mut log = vec![
        crate::i18n::t("PsyAudio – audio extraction log").to_string(),
        crate::i18n::tf(crate::i18n::t("Album: {0} – {1}"), &[("0", meta.artist.to_string()), ("1", meta.album.to_string())]),
        crate::i18n::tf(
            crate::i18n::t("Drive {letter} ({model})  offset {0} samples ({how})  mode: {1}"),
            &[
                ("letter", cdrip::drive_name(letter)),
                ("model", key.clone()),
                ("0", format!("{offset:+}")),
                ("how", offset_note(profile)),
                ("1", (if rs.mode == RipMode::Secure { crate::i18n::t("Secure") } else { "Burst" }).to_string()),
            ],
        ),
        crate::i18n::tf(
            crate::i18n::t("Drive buffer {0}, {1} KB are read before a re-read"),
            &[("0", buffer.map(|kb| format!("{kb} KB")).unwrap_or_else(|| crate::i18n::t("unknown").into())), ("1", flush.to_string())],
        ),
        format!("MusicBrainz Disc-ID: {}   freedb: {:08x}", cdrip::musicbrainz_id(&toc), cdrip::freedb_id(&toc)),
        String::new(),
    ];
    // another rip writing into the same album folder right now: this one gets its own
    let _claim = claim_album_folder(&mut plan, &tracks);
    let mut outputs: Vec<(u8, PathBuf)> = Vec::new();
    let (ctx, crx) = channel::<Msg>();
    let mut accurate = 0;
    let mut insecure_tracks = 0;
    let audio_numbers: Vec<u8> = toc.audio_tracks().iter().map(|t| t.number).collect();
    let disc_samples = ctdb::disc_samples(&toc);
    let ctdb_crc = |raw: &[u8], number: u8| ctdb::track_crc(raw, number == first_audio, number == last_audio, disc_samples);
    for (row, number, tg) in tracks {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let _ = tx.send(RipMsg::Progress(row, 0.0, RipPhase::Reading { done: 0.0 }));
        let txp = tx.clone();
        let prog = move |f: f32| {
            let _ = txp.send(RipMsg::Progress(row, f * 0.8, RipPhase::Reading { done: f }));
        };
        // a first pass that the database confirms needs no second pass
        let idx = audio_numbers.iter().position(|n| *n == number).unwrap_or(0);
        let confirms = |raw: &[u8]| -> bool {
            match db.as_ref() {
                Ok(entries) if rs.ctdb => ctdb::track_confidence(entries, idx, ctdb_crc(raw, number), audio_numbers.len()) > 0,
                _ => false,
            }
        };
        let rp = crate::cdrip_read::ReadParams {
            secure: rs.mode == RipMode::Secure,
            reread_limit: rs.reread_limit,
            extra_passes: rs.extra_passes,
            extra_min: rs.extra_min,
            extra_max: rs.extra_max,
            extra_clean: rs.extra_clean,
            cache_kb: flush,
            abort_unrecoverable: rs.abort_unrecoverable,
            interpolate: rs.interpolate,
        };
        let r = crate::cdrip_read::rip_track(&drive, &toc, number, offset, rp, &cancel, &prog, &confirms);
        let rip = match r {
            Ok(r) => r,
            Err(e) => {
                // a stop in the middle of a track is no read error
                let status = if cancel.load(Ordering::Relaxed) { TrackStatus::Cancelled } else { TrackStatus::Failed { reason: e.clone(), encoding: false } };
                let _ = tx.send(RipMsg::TrackDone(row, status, None));
                log.push(crate::i18n::tf(crate::i18n::t("Track {number}: error {e}"), &[("number", format!("{number:02}")), ("e", e.to_string())]));
                continue;
            }
        };
        let status = if rs.mode == RipMode::Burst {
            TrackStatus::Burst
        } else if rip.insecure_sectors > 0 {
            insecure_tracks += 1;
            TrackStatus::Insecure { sectors: rip.insecure_sectors }
        } else {
            TrackStatus::Secure { passes: rip.passes, rereads: rip.rereads, verified_first_pass: rip.verified_first_pass }
        };
        let check = rs.ctdb.then(|| ctdb_result(&db, idx, ctdb_crc(&rip.raw, number), audio_numbers.len()));
        let confirmed = check.as_ref().is_some_and(|c| c.confirmed);
        if confirmed {
            accurate += 1;
        }
        let status = rip_status(rs.mark_error, status, rip.insecure_sectors > 0, confirmed);
        log.push(crate::i18n::tf(
            crate::i18n::t("Track {number}  {0}  CRC32 {1}  {status}  {ctdb}"),
            &[
                ("number", format!("{number:02}")),
                ("0", tg.get("title").to_string()),
                ("1", format!("{:08X}", rip.crc)),
                ("status", status.text()),
                ("ctdb", check.as_ref().map(CtdbResult::text).unwrap_or_default()),
            ],
        ));
        let _ = tx.send(RipMsg::Progress(row, 0.85, RipPhase::Encoding));
        let audio = Arc::new(cdrip::raw_to_audio(&rip.raw));
        let job = Job { id: 0, src: PathBuf::from(format!("Track{number:02}.wav")), root: None, tags: Some(tg), audio: Some(audio), cut: None };
        match batch.run(&plan, &job, &cancel, &ctx) {
            Ok(outs) => {
                for o in outs {
                    outputs.push((number, o));
                }
                let _ = tx.send(RipMsg::TrackDone(row, status.clone(), check));
            }
            Err(e) => {
                let _ = tx.send(RipMsg::TrackDone(row, TrackStatus::Failed { reason: e.clone(), encoding: true }, check));
                log.push(crate::i18n::tf(crate::i18n::t("   Encoding error: {e}"), &[("e", e.to_string())]));
            }
        }
        while crx.try_recv().is_ok() {}
        if stop_after_track(rs.cancel_on_insecure, rip.insecure_sectors) {
            log.push(crate::i18n::t("Stopped after an insecure track").into());
            break;
        }
    }
    batch.finish(&plan, &ctx);
    while let Ok(m) = crx.try_recv() {
        if let Msg::Report(r) = m {
            let _ = tx.send(RipMsg::Log(r));
        }
    }
    let folder = outputs.first().and_then(|o| o.1.parent().map(|p| p.to_path_buf()));
    if let Some(folder) = &folder {
        let base = side_file_base(&meta);
        if rs.write_log {
            log.push(String::new());
            log.push(crate::i18n::tf(
                crate::i18n::t(crate::i18n::plural(
                    accurate as u64,
                    "1 track confirmed by CTDB, {insecure_tracks} insecure",
                    "{accurate} tracks confirmed by CTDB, {insecure_tracks} insecure",
                )),
                &[("accurate", format!("{accurate}")), ("insecure_tracks", format!("{insecure_tracks}"))],
            ));
            // anyone can check the result on the disc's public page
            if rs.ctdb {
                log.push(format!("CTDB: {}", ctdb::disc_url(&toc)));
            }
            let _ = rip_folder::write_beside(&folder.join(format!("{base}.log")), log.join("\r\n").as_bytes());
        }
        if rs.write_cue {
            let mut cue = format!("PERFORMER \"{}\"\r\nTITLE \"{}\"\r\n", meta.artist, meta.album);
            for (n, o) in &outputs {
                let name = o.file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
                let i = audio_numbers.iter().position(|x| x == n).unwrap_or(0);
                let title = meta.tracks.get(i).map(|t| t.0.clone()).unwrap_or_default();
                cue += &format!("FILE \"{name}\" WAVE\r\n  TRACK {n:02} AUDIO\r\n    TITLE \"{title}\"\r\n    INDEX 01 00:00:00\r\n");
            }
            let _ = rip_folder::write_beside(&folder.join(format!("{base}.cue")), cue.as_bytes());
        }
        if rs.folder_jpg {
            if let Some(c) = &cover {
                let _ = rip_folder::write_beside(&folder.join(crate::cover::folder_file_name(rs.folder_art, c)), c);
            }
        }
    }
    if rs.eject_after && !cancel.load(Ordering::Relaxed) {
        if let Err(e) = drive.eject() {
            log.push(crate::i18n::tf(crate::i18n::t("Could not eject the CD: {e}"), &[("e", e)]));
        }
    } else {
        // the drive would keep spinning at full speed for a while: let it rest
        let _ = crate::scsi::stop_disc(letter);
    }
    let summary = if cancel.load(Ordering::Relaxed) {
        RipSummary::Cancelled
    } else {
        RipSummary::Done { files: outputs.len(), accurate, insecure: insecure_tracks, folder: folder.map(|f| f.to_string_lossy().into_owned()) }
    };
    // the extraction log (CRC32 and CTDB per track) for the window, also when no file is written
    for line in &log {
        let _ = tx.send(RipMsg::Log(line.clone()));
    }
    let _ = tx.send(RipMsg::Finished(summary));
}

#[cfg(test)]
mod rip_status_tests {
    use super::*;

    #[test]
    fn rip_start_asks_the_drive_for_its_buffer_only_where_that_is_harmless() {
        assert_eq!(rip_buffer(Some(2048), || panic!("asked")), Some(2048));
        if cfg!(target_os = "macos") {
            // macOS hands out the drive only with the disc unmounted: never at rip start
            assert_eq!(rip_buffer(None, || panic!("asked")), None);
        } else {
            assert_eq!(rip_buffer(None, || Some(4096)), Some(4096));
        }
    }

    fn entry(confidence: u32, crcs: &[u32]) -> Entry {
        Entry { confidence, track_crcs: crcs.to_vec() }
    }

    #[test]
    fn ctdb_result_counts_and_explains() {
        let db = vec![entry(29, &[0xA, 0xB]), entry(1039, &[0xA, 0xB]), entry(1, &[0xA, 0xC])];
        let r = ctdb_result(&Ok(db.clone()), 1, 0xB, 2);
        assert_eq!((r.confirmed, r.confidence, r.total, r.in_db), (true, 1068, 1069, true));
        assert_eq!(r.text(), "CTDB: confirmed (1068 of 1069)");
        let r = ctdb_result(&Ok(db), 1, 0xD, 2);
        assert_eq!((r.confirmed, r.in_db), (false, true));
        assert_eq!(r.text(), "CTDB: not confirmed");
        let r = ctdb_result(&Ok(Vec::new()), 0, 0xA, 2);
        assert_eq!(r.text(), "CTDB: disc not in the database");
        let r = ctdb_result(&Err("not looked up".into()), 0, 1, 2);
        assert!(!r.confirmed);
        assert_eq!(r.unavailable.as_deref(), Some("not looked up"));
        assert_eq!(r.text(), "CTDB: not looked up");
    }

    #[test]
    fn mark_error_two_uses_ctdb_wording() {
        let secure = TrackStatus::Secure { passes: 2, rereads: 0, verified_first_pass: false };
        assert!(rip_status(2, secure, false, false).text().contains("not confirmed by CTDB"));
        let first = TrackStatus::Secure { passes: 1, rereads: 0, verified_first_pass: true };
        assert_eq!(first.text(), "Secure (1 pass, confirmed by CTDB)");
    }

    #[test]
    fn marking_as_failed_does_not_hide_an_insecure_track() {
        let secure = TrackStatus::Secure { passes: 2, rereads: 0, verified_first_pass: false };
        assert!(rip_status(2, secure.clone(), false, false).text().starts_with("Error"));
        assert_eq!(rip_status(2, secure.clone(), false, true), secure);
        assert!(rip_status(1, TrackStatus::Insecure { sectors: 3 }, true, true).text().starts_with("Error"));
        assert!(stop_after_track(true, 3));
        assert!(!stop_after_track(true, 0));
    }

    #[test]
    fn one_sector_block_or_file_is_named_in_the_singular() {
        assert_eq!(TrackStatus::Insecure { sectors: 1 }.text(), "Insecure (1 sector)");
        assert_eq!(TrackStatus::Insecure { sectors: 3 }.text(), "Insecure (3 sectors)");
        let warned = TrackStatus::Secure { passes: 2, rereads: 1, verified_first_pass: false };
        assert_eq!(warned.text(), "Secure (warning: 2 passes, 1 block re-read)");
        let done = RipSummary::Done { files: 1, accurate: 1, insecure: 0, folder: None };
        assert_eq!(done.text(), "Done: 1 file, 1 confirmed by CTDB");
    }

    #[test]
    fn status_is_a_code() {
        let secure = TrackStatus::Secure { passes: 2, rereads: 0, verified_first_pass: false };
        assert_eq!(rip_status(2, secure.clone(), false, false), TrackStatus::Marked { unconfirmed: true, was: Box::new(secure.clone()) });
        assert_eq!(rip_status(2, secure.clone(), false, true), secure);
        let insecure = TrackStatus::Insecure { sectors: 3 };
        assert_eq!(rip_status(1, insecure.clone(), true, true), TrackStatus::Marked { unconfirmed: false, was: Box::new(insecure.clone()) });
        assert_eq!(rip_status(0, insecure.clone(), true, false), insecure);
        // the wording is only made for log and window
        assert_eq!(secure.text(), "Secure (2 passes identical)");
        let v = serde_json::to_value(&insecure).unwrap();
        assert_eq!(v, serde_json::json!({ "kind": "Insecure", "sectors": 3 }));
    }

    #[test]
    fn offset_note_names_method_and_date() {
        let p = crate::settings::DriveProfile {
            model: "Band Drive X".into(),
            offset: 667,
            method: crate::settings::OffsetMethod::Ctdb,
            measured: "2026-11-14".into(),
            buffer_kb: None,
        };
        assert_eq!(offset_note(Some(&p)), "CTDB, 2026-11-14");
        assert_eq!(offset_note(None), "not measured");
    }
}

#[cfg(test)]
mod album_folder_tests {
    use super::*;
    use crate::encode::Codec;

    fn plan(out: &std::path::Path) -> Plan {
        let s = crate::settings::Settings::default();
        let mut plan = convert::plan_from_settings(&s, Codec::Flac, crate::ffmpeg::FfmpegSet::default());
        plan.output_mode = crate::settings::OutputMode::SingleFolder;
        plan.output_folder = out.to_path_buf();
        plan.scheme = s.rip.name_scheme.clone();
        plan
    }

    fn tracks(album: &str) -> Vec<(usize, u8, Tags)> {
        disc_tracks(album, 1, 1)
    }

    fn disc_tracks(album: &str, disc: u32, disc_total: u32) -> Vec<(usize, u8, Tags)> {
        let meta = DiscMeta { artist: "Band".into(), album: album.into(), disc, disc_total, ..Default::default() };
        vec![(0, 1, cdrip::tags_for_track(&meta, 1, 2, "First Song", "Band"))]
    }

    #[test]
    fn two_discs_of_one_album_ripped_at_once_share_its_folder() {
        let out = std::env::temp_dir().join(format!("psyaudio-albumfolder3-{}", std::process::id()));
        let (one, two) = (disc_tracks("Album", 1, 2), disc_tracks("Album", 2, 2));
        let (mut p1, mut p2) = (plan(&out), plan(&out));
        let a = claim_album_folder(&mut p1, &one).unwrap();
        let b = claim_album_folder(&mut p2, &two).unwrap();
        assert_eq!(a.folder(), b.folder(), "both discs go into the album folder");
        assert!(p1.folder_swap.is_none() && p2.folder_swap.is_none());
        drop((a, b));
    }

    #[test]
    fn each_disc_of_an_album_keeps_its_own_log_and_cue() {
        let meta = |disc, disc_total| DiscMeta { album: "Album".into(), disc, disc_total, ..Default::default() };
        assert_eq!(side_file_base(&meta(1, 1)), "Album");
        assert_eq!(side_file_base(&meta(2, 2)), "Album (CD 2)");
        assert_eq!(side_file_base(&DiscMeta::default()), "CD");
    }

    fn folder_of(plan: &Plan, tracks: &[(usize, u8, Tags)]) -> PathBuf {
        let (_, n, tg) = &tracks[0];
        let src = PathBuf::from(format!("Track{n:02}.wav"));
        plan.destination(&src, None, tg, &crate::tags::Info::default(), Codec::Flac, None).parent().unwrap().to_path_buf()
    }

    #[test]
    fn two_rips_of_one_album_at_once_write_into_two_folders() {
        let out = std::env::temp_dir().join(format!("psyaudio-albumfolder-{}", std::process::id()));
        let t = tracks("Album");
        let mut first = plan(&out);
        let mut second = plan(&out);
        let wanted = folder_of(&first, &t);
        let a = claim_album_folder(&mut first, &t).unwrap();
        let b = claim_album_folder(&mut second, &t).unwrap();
        assert_eq!(a.folder(), wanted);
        assert!(first.folder_swap.is_none(), "the first rip writes where it always did");
        let own = folder_of(&second, &t);
        assert_ne!(own, wanted, "the second rip must not write into the first one's folder");
        assert_eq!(own, b.folder());
        assert!(own.file_name().unwrap().to_string_lossy().ends_with(" (2)"));
        drop((a, b));
    }

    #[test]
    fn different_albums_keep_their_folders() {
        let out = std::env::temp_dir().join(format!("psyaudio-albumfolder2-{}", std::process::id()));
        let (x, y) = (tracks("Album X"), tracks("Album Y"));
        let (mut px, mut py) = (plan(&out), plan(&out));
        let _a = claim_album_folder(&mut px, &x);
        let _b = claim_album_folder(&mut py, &y);
        assert!(px.folder_swap.is_none() && py.folder_swap.is_none());
    }
}

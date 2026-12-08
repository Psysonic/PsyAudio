//! The CD ripper: drives, reading the disc, MusicBrainz and the CUETools database, the drive offset, the rip.
//! Everything that touches the drive or the network runs off the window's thread.

use crate::run_cmd::ProgressGate;
use crate::state::AppState;
use base64::Engine;
use psyaudio_core::cdrip::{self, DiscMeta, Toc};
use psyaudio_core::convert;
use psyaudio_core::cover;
use psyaudio_core::ctdb::{self, Entry};
use psyaudio_core::encode::{self, Env};
use psyaudio_core::ffmpeg::FfmpegSet;
use psyaudio_core::i18n::t;
use psyaudio_core::rip::{self, CtdbResult, RipContext, RipMsg, RipPhase, RipSummary, TrackStatus};
use psyaudio_core::settings::{DriveProfile, OffsetMethod, OutputMode, Settings, SourceSettings};
use psyaudio_core::sources::{discogs, gnudb, Names, Source};
use psyaudio_core::tags;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::mpsc::channel;
use std::time::Instant;
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, State};

#[cfg(test)]
mod tests {
    #[test]
    fn only_release_pages_of_discogs_open() {
        assert!(super::is_release_page("https://www.discogs.com/release/16058744"));
        for no in [
            "https://www.discogs.com/release/",
            "https://www.discogs.com/release/1?x",
            "https://evil.example/release/1",
            "file:///c:/x",
            "https://www.discogs.com/release/1/../../x",
        ] {
            assert!(!super::is_release_page(no), "{no}");
        }
    }

    use super::*;
    use psyaudio_core::cdrip::TocTrack;

    #[test]
    fn meta_survives_the_window() {
        let meta = DiscMeta {
            source: "Discogs".into(),
            catalog: "LBL 001".into(),
            format: "Vinyl".into(),
            release_id: "release-1".into(),
            artist: "Band".into(),
            album: "Album".into(),
            year: "2024".into(),
            genre: "Rock".into(),
            disc: 1,
            disc_total: 2,
            label: "Label".into(),
            tracks: vec![("Lied".into(), "Band".into(), "ISRC1".into())],
        };
        let back = DiscMetaView::from(&meta).into_meta();
        assert_eq!(back.release_id, "release-1");
        assert_eq!((back.source.as_str(), back.catalog.as_str(), back.format.as_str()), ("Discogs", "LBL 001", "Vinyl"));
        assert_eq!(back.tracks, meta.tracks);
        assert_eq!((back.disc, back.disc_total), (1, 2));
    }

    #[test]
    fn disc_info_has_track_lengths() {
        let toc = Toc { tracks: vec![TocTrack { number: 1, lba: 0, audio: true }, TocTrack { number: 2, lba: 7500, audio: true }], leadout: 15000 };
        let info = disc_info(&toc);
        let secs: Vec<f64> = info.tracks.iter().map(|t| t.seconds).collect();
        assert_eq!(secs, vec![100.0, 100.0]);
        assert_eq!(info.total_seconds, 200.0);
        assert_eq!(info.freedb_id.len(), 8);
    }

    #[test]
    fn rip_preview_uses_the_disc() {
        let dir = std::env::temp_dir().join("psyaudio-rip-preview");
        let mut settings = Settings { rip_folder: dir.to_string_lossy().into_owned(), ..Settings::default() };
        settings.rip.name_scheme = ["album", "/", "track", " - ", "title"].iter().map(|s| s.to_string()).collect();
        let meta = DiscMetaView {
            album: "Album".into(),
            artist: "Band".into(),
            tracks: vec![TrackMeta { title: "Lied".into(), ..TrackMeta::default() }],
            ..DiscMetaView::default()
        };
        let got = PathBuf::from(rip_preview(&settings, meta, 0, 3, 1).unwrap());
        assert_eq!(got.parent(), Some(dir.join("Album").as_path()));
        assert_eq!(got.file_stem().map(|s| s.to_string_lossy().into_owned()), Some("03 - Lied".into()));
    }

    #[test]
    fn old_lookup_does_not_touch_new_disc() {
        let mut cd = DiscState::default();
        let first = cd.generation;
        cd.new_disc(Some('G'), None);
        cd.set_cover(first, vec![1, 2, 3]);
        cd.set_ctdb(first, Ok(Vec::new()));
        assert!(cd.cover.is_none() && cd.ctdb.is_none(), "a lookup of the disc before must not land here");
        let now = cd.generation;
        cd.set_cover(now, vec![4]);
        assert_eq!(cd.cover.as_deref(), Some(&[4u8][..]));
    }

    #[test]
    fn the_chosen_match_brings_its_own_cover() {
        let mut cd = DiscState::default();
        cd.new_disc(Some('G'), None);
        let g = cd.generation;
        cd.set_cover(g, vec![1]);
        assert!(cd.replace_cover(g, Some(vec![2])));
        assert_eq!(cd.rip_cover(), Some(vec![2]), "the rip takes the chosen release's cover");
        cd.set_cover(g, vec![1]);
        assert_eq!(cd.rip_cover(), Some(vec![2]), "the first match's cover arriving late must not win");
        assert!(cd.replace_cover(g, None));
        assert_eq!(cd.rip_cover(), None, "a release without a cover must not keep the first match's");
        cd.new_disc(Some('G'), None);
        assert!(!cd.replace_cover(g, Some(vec![3])), "an answer for the disc before is dropped");
        assert_eq!(cd.rip_cover(), None);
    }

    #[test]
    fn an_own_cover_wins_until_the_next_disc() {
        let mut cd = DiscState::default();
        cd.new_disc(Some('G'), None);
        let g = cd.generation;
        cd.set_cover(g, vec![1]);
        assert_eq!(cd.rip_cover(), Some(vec![1]), "without a choice the rip takes the looked-up cover");
        cd.choice = cover::Choice::Own(vec![9]);
        cd.set_cover(g, vec![2]);
        assert_eq!(cd.rip_cover(), Some(vec![9]), "a late lookup answer must not replace the own picture");
        cd.choice.remove();
        assert_eq!(cd.rip_cover(), Some(vec![2]));
        cd.choice.remove();
        assert_eq!(cd.rip_cover(), None);
        cd.new_disc(Some('G'), None);
        assert_eq!(cd.choice, cover::Choice::Lookup, "the next disc starts without a choice");
    }

    #[test]
    fn two_drives_keep_their_own_disc() {
        let mut all = CdState::default();
        all.disc('G').new_disc(Some('G'), None);
        all.disc('H').new_disc(Some('H'), None);
        let (g, h) = (all.disc('G').generation, all.disc('H').generation);
        all.disc('G').set_cover(g, vec![1]);
        all.disc('H').set_cover(h, vec![2]);
        all.disc('H').choice = cover::Choice::Own(vec![9]);
        assert_eq!(all.disc('G').rip_cover(), Some(vec![1]), "H's own picture must not reach G");
        assert_eq!(all.disc('H').rip_cover(), Some(vec![9]));
        all.disc('G').new_disc(Some('G'), None);
        assert_eq!(all.disc('G').rip_cover(), None, "a new disc in G forgets G's cover");
        assert_eq!(all.disc('H').rip_cover(), Some(vec![9]), "and leaves H alone");
        assert_eq!(all.disc('G').drive, Some('G'));
    }

    #[test]
    fn rip_events_carry_codes() {
        let e = rip_event(RipMsg::TrackDone(2, TrackStatus::Insecure { sectors: 4 }, None));
        let v = serde_json::to_value(e).unwrap();
        assert_eq!(v, serde_json::json!({ "kind": "TrackDone", "row": 2, "status": { "kind": "Insecure", "sectors": 4 }, "ctdb": null }));
    }

    #[test]
    fn ctdb_answer_becomes_count_and_link() {
        let toc = Toc {
            tracks: vec![
                psyaudio_core::cdrip::TocTrack { number: 1, lba: 0, audio: true },
                psyaudio_core::cdrip::TocTrack { number: 2, lba: 11413, audio: true },
            ],
            leadout: 25024,
        };
        let entries = vec![psyaudio_core::ctdb::Entry { confidence: 7, track_crcs: vec![1, 2] }];
        let v = serde_json::to_value(ctdb_event(&toc, &Ok(entries))).unwrap();
        assert_eq!(v["kind"], "Ctdb");
        assert_eq!(v["total"], 7);
        assert!(v["url"].as_str().unwrap().starts_with("https://db.cue.tools/ui/?tocid="));
        let v = serde_json::to_value(ctdb_event(&toc, &Err("weg".into()))).unwrap();
        assert_eq!(v, serde_json::json!({ "kind": "Failed", "source": "ctdb", "reason": "weg" }));
    }

    #[test]
    fn a_measurement_becomes_a_drive_profile() {
        let p = profile_from("Band Drive X".into(), 667, Some(4096), "2026-11-14");
        assert_eq!(
            (p.model.as_str(), p.offset, p.method, p.measured.as_str(), p.buffer_kb),
            ("Band Drive X", 667, OffsetMethod::Ctdb, "2026-11-14", Some(4096))
        );
        let v = serde_json::to_value(MeasureEvent::Done { profile: p, agreeing_tracks: 2 }).unwrap();
        assert_eq!(v["kind"], "Done");
        assert_eq!(v["profile"]["offset"], 667);
        assert_eq!(v["agreeing_tracks"], 2);
    }
}

/// Each drive's disc read last, with what the lookups found (kept between commands).
#[derive(Default)]
pub struct CdState {
    discs: std::collections::HashMap<char, DiscState>,
}

impl CdState {
    /// The disc state of drive `d` (empty until a disc was read there).
    fn disc(&mut self, d: char) -> &mut DiscState {
        self.discs.entry(d).or_default()
    }
}

/// One drive's disc read last, with what the lookups found.
#[derive(Default)]
pub struct DiscState {
    /// Counts the discs read (and ejects): a lookup still running for the disc before must not
    /// write its cover or database answer onto the next one.
    generation: u64,
    drive: Option<char>,
    toc: Option<Toc>,
    /// The CUETools database's entries, or why there are none; `None` while not asked yet.
    ctdb: Option<Result<Vec<Entry>, String>>,
    ctdb_pending: bool,
    /// The cover MusicBrainz found.
    cover: Option<Vec<u8>>,
    /// A match was chosen by hand: the lookup's late answer (the first match's cover) is dropped.
    chosen: bool,
    /// Whether the rip takes that one, a picture chosen by hand, or none.
    choice: cover::Choice,
}

impl DiscState {
    /// A disc was read (or the tray opened): forget the old one and its lookups.
    fn new_disc(&mut self, drive: Option<char>, toc: Option<Toc>) {
        *self = DiscState { generation: self.generation + 1, drive, toc, ..DiscState::default() };
    }

    /// The cover found by a lookup started for disc `generation`.
    fn set_cover(&mut self, generation: u64, cover: Vec<u8>) {
        if generation == self.generation && !self.chosen {
            self.cover = Some(cover);
        }
    }

    /// The cover of the match chosen by hand for disc `generation`; None when that release has
    /// none, so the first match's cover does not go out under another album's name.
    fn replace_cover(&mut self, generation: u64, cover: Option<Vec<u8>>) -> bool {
        if generation != self.generation {
            return false;
        }
        self.cover = cover;
        self.chosen = true;
        true
    }

    /// The cover the rip writes.
    fn rip_cover(&self) -> Option<Vec<u8>> {
        self.choice.effective(self.cover.as_deref()).map(<[u8]>::to_vec)
    }

    /// The database's answer for disc `generation`.
    fn set_ctdb(&mut self, generation: u64, r: Result<Vec<Entry>, String>) {
        if generation == self.generation {
            self.ctdb = Some(r);
            self.ctdb_pending = false;
        }
    }
}

fn drive_char(id: &str) -> Result<char, String> {
    id.chars().next().ok_or_else(|| t("No CD drive found").to_string())
}

#[derive(Serialize)]
pub struct DriveInfo {
    id: String,
    name: String,
    /// Vendor and product, when the system tells them.
    model: Option<String>,
}

/// The CD drives of this computer (letters on Windows, /dev/srN on Linux).
#[tauri::command]
pub fn list_drives() -> Vec<DriveInfo> {
    cdrip::drives().into_iter().map(|d| DriveInfo { id: d.to_string(), name: cdrip::drive_name(d), model: cdrip::drive_model(d) }).collect()
}

#[derive(Serialize)]
pub struct TrackInfo {
    number: u8,
    seconds: f64,
}

#[derive(Serialize)]
pub struct DiscInfo {
    tracks: Vec<TrackInfo>,
    total_seconds: f64,
    musicbrainz_id: String,
    freedb_id: String,
}

fn disc_info(toc: &Toc) -> DiscInfo {
    let tracks: Vec<TrackInfo> = toc
        .audio_tracks()
        .iter()
        .map(|tr| TrackInfo { number: tr.number, seconds: toc.span(tr.number).map(|(a, b)| (b - a) as f64 / 75.0).unwrap_or(0.0) })
        .collect();
    DiscInfo {
        total_seconds: tracks.iter().map(|tr| tr.seconds).sum(),
        tracks,
        musicbrainz_id: cdrip::musicbrainz_id(toc),
        freedb_id: format!("{:08x}", cdrip::freedb_id(toc)),
    }
}

/// Reads the disc's table of contents; the lookups follow with `lookup_disc`.
#[tauri::command]
pub async fn read_disc(state: State<'_, AppState>, drive: String) -> Result<DiscInfo, String> {
    let d = drive_char(&drive)?;
    let toc = tauri::async_runtime::spawn_blocking(move || cdrip::Drive::open(d).and_then(|dr| dr.toc())).await.map_err(|e| e.to_string())??;
    cdrip::require_audio(&toc)?;
    let info = disc_info(&toc);
    state.cd.lock().unwrap_or_else(|e| e.into_inner()).disc(d).new_disc(Some(d), Some(toc));
    Ok(info)
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct TrackMeta {
    title: String,
    artist: String,
    isrc: String,
}

/// Album data as the window shows and edits it.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct DiscMetaView {
    /// "MusicBrainz", "gnudb" or "Discogs"; "" for data typed in.
    #[serde(default)]
    source: String,
    album: String,
    artist: String,
    year: String,
    genre: String,
    disc: u32,
    disc_total: u32,
    label: String,
    #[serde(default)]
    catalog: String,
    /// The medium when it is not a CD ("Vinyl", "Cassette"; Discogs); "" for a CD.
    #[serde(default)]
    format: String,
    release_id: Option<String>,
    tracks: Vec<TrackMeta>,
}

impl From<&DiscMeta> for DiscMetaView {
    fn from(m: &DiscMeta) -> Self {
        DiscMetaView {
            source: m.source.clone(),
            album: m.album.clone(),
            artist: m.artist.clone(),
            year: m.year.clone(),
            genre: m.genre.clone(),
            disc: m.disc,
            disc_total: m.disc_total,
            label: m.label.clone(),
            catalog: m.catalog.clone(),
            format: m.format.clone(),
            release_id: (!m.release_id.is_empty()).then(|| m.release_id.clone()),
            tracks: m.tracks.iter().map(|(title, artist, isrc)| TrackMeta { title: title.clone(), artist: artist.clone(), isrc: isrc.clone() }).collect(),
        }
    }
}

impl DiscMetaView {
    fn into_meta(self) -> DiscMeta {
        DiscMeta {
            source: self.source,
            release_id: self.release_id.unwrap_or_default(),
            artist: self.artist,
            album: self.album,
            year: self.year,
            genre: self.genre,
            disc: self.disc.max(1),
            disc_total: self.disc_total.max(1),
            label: self.label,
            catalog: self.catalog,
            format: self.format,
            tracks: self.tracks.into_iter().map(|tr| (tr.title, tr.artist, tr.isrc)).collect(),
        }
    }
}

#[derive(Clone, Serialize)]
#[serde(tag = "kind")]
pub enum LookupEvent {
    Candidates {
        list: Vec<DiscMetaView>,
    },
    Cover {
        mime: String,
        data_base64: String,
    },
    /// How many rips of the disc the database knows, and its public page.
    Ctdb {
        total: u32,
        url: String,
    },
    Failed {
        source: &'static str,
        reason: String,
    },
}

fn image_mime(data: &[u8]) -> &'static str {
    cover::ImageKind::detect(data).unwrap_or(cover::ImageKind::Jpeg).mime()
}

/// A picture as the window shows it.
#[derive(Serialize)]
pub struct CoverView {
    mime: String,
    data_base64: String,
}

/// Uses the picture at `path` as the cover of the disc read last, in place of the one from
/// MusicBrainz, until the next disc.
#[tauri::command]
pub fn set_own_cover(app: AppHandle, drive: String, path: String) -> Result<CoverView, String> {
    let d = drive_char(&drive)?;
    let state = app.state::<AppState>();
    let mut all = state.cd.lock().unwrap_or_else(|e| e.into_inner());
    let cd = all.disc(d);
    if cd.toc.is_none() {
        return Err(t("Read a CD first").into());
    }
    let (data, kind) = cover::load(Path::new(&path))?;
    let view = CoverView { mime: kind.mime().into(), data_base64: base64::engine::general_purpose::STANDARD.encode(&data) };
    cd.choice = cover::Choice::Own(data);
    Ok(view)
}

/// "Choose cover on COV …" is waiting; `cancel_cov` ends it.
static COV_CANCEL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// A cover picked on COV, and where COV found it ("Amazon Music"; empty if it does not say).
#[derive(Serialize)]
pub struct CovPicked {
    cover: CoverView,
    source: String,
}

/// "Choose cover on COV …": opens COV in the browser with the disc's artist and album and waits
/// for the cover the user clicks there; it becomes the disc's cover like a picture chosen by hand.
/// None: the user cancelled or closed the tab. Never part of an automatic run (COV's rules).
#[tauri::command]
pub async fn pick_cover_on_cov(app: AppHandle, drive: String, artist: String, album: String) -> Result<Option<CovPicked>, String> {
    use psyaudio_core::cov;
    use std::sync::atomic::Ordering;
    let d = drive_char(&drive)?;
    let generation = {
        let state = app.state::<AppState>();
        let mut all = state.cd.lock().unwrap_or_else(|e| e.into_inner());
        let cd = all.disc(d);
        if cd.toc.is_none() {
            return Err(t("Read a CD first").into());
        }
        cd.generation
    };
    COV_CANCEL.store(false, Ordering::Relaxed);
    let bridge = cov::Bridge::start(Box::new(cov::fetch_cover)).map_err(|e| e.to_string())?;
    let text = psyaudio_core::i18n::tf(t("PsyAudio: a click on a cover takes it for “{0}”"), &[("0", album.trim().to_string())]);
    psyaudio_core::audio::open_url(&cov::site_url(&artist, &album, bridge.port(), &text))?;
    let app2 = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        while !COV_CANCEL.load(Ordering::Relaxed) && !bridge.tab_closed() {
            let Some(pick) = bridge.next_pick(std::time::Duration::from_millis(100)) else { continue };
            if let Some(why) = cov::refusal(&pick.data) {
                pick.reply(Some(why));
                continue;
            }
            let state = app2.state::<AppState>();
            let mut all = state.cd.lock().unwrap_or_else(|e| e.into_inner());
            let cd = all.disc(d);
            if cd.generation != generation {
                pick.reply(Some(t("Read a CD first").into()));
                return Err(t("Read a CD first").to_string());
            }
            let view = CoverView { mime: image_mime(&pick.data).into(), data_base64: base64::engine::general_purpose::STANDARD.encode(&pick.data) };
            cd.choice = cover::Choice::Own(pick.data.clone());
            drop(all);
            pick.reply(None);
            // let the answer reach the site before the lifeline closes its tab
            std::thread::sleep(std::time::Duration::from_millis(300));
            return Ok(Some(CovPicked { cover: view, source: pick.source.clone() }));
        }
        Ok(None)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Ends a waiting "Choose cover on COV …"; the cover stays as it was.
#[tauri::command]
pub fn cancel_cov() {
    COV_CANCEL.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// A match chosen from the list: its own cover from the Cover Art Archive (MusicBrainz releases
/// only), in place of the first match's. None: that release has no cover.
#[tauri::command]
pub async fn choose_release(app: AppHandle, drive: String, release_id: Option<String>) -> Result<Option<CoverView>, String> {
    let d = drive_char(&drive)?;
    let generation = app.state::<AppState>().cd.lock().unwrap_or_else(|e| e.into_inner()).disc(d).generation;
    let id = release_id.unwrap_or_default();
    let cover = tauri::async_runtime::spawn_blocking(move || cdrip::cover_art(&id)).await.map_err(|e| e.to_string())?;
    let view = cover.as_deref().map(|c| CoverView { mime: image_mime(c).into(), data_base64: base64::engine::general_purpose::STANDARD.encode(c) });
    let state = app.state::<AppState>();
    if !state.cd.lock().unwrap_or_else(|e| e.into_inner()).disc(d).replace_cover(generation, cover) {
        return Err(t("Read a CD first").into());
    }
    Ok(view)
}

/// "Remove cover": an own picture gives way to the one from MusicBrainz, that one goes entirely.
#[tauri::command]
pub fn remove_cover(app: AppHandle, drive: String) -> Result<(), String> {
    let d = drive_char(&drive)?;
    app.state::<AppState>().cd.lock().unwrap_or_else(|e| e.into_inner()).disc(d).choice.remove();
    Ok(())
}

/// The database's answer as the window shows it: how many rips it knows and the disc's page.
fn ctdb_event(toc: &Toc, r: &Result<Vec<Entry>, String>) -> LookupEvent {
    match r {
        Ok(entries) => LookupEvent::Ctdb { total: ctdb::disc_confidence(entries, toc.audio_tracks().len()), url: ctdb::disc_url(toc) },
        Err(reason) => LookupEvent::Failed { source: "ctdb", reason: reason.clone() },
    }
}

/// Asks the track-info sources in the user's order (MusicBrainz, gnudb, Discogs: the first that
/// finds the disc wins; the cover only from MusicBrainz) and the CUETools database (whether the
/// disc is known) about the disc read last; each answer comes as its own event.
#[tauri::command]
pub fn lookup_disc(app: AppHandle, drive: String, musicbrainz: bool, ctdb: bool, sources: SourceSettings, on: Channel<LookupEvent>) -> Result<(), String> {
    let d = drive_char(&drive)?;
    let state = app.state::<AppState>();
    let (toc, generation) = {
        let mut all = state.cd.lock().unwrap_or_else(|e| e.into_inner());
        let cd = all.disc(d);
        if ctdb {
            cd.ctdb_pending = true;
        }
        (cd.toc.clone().ok_or_else(|| t("Read a CD first").to_string())?, cd.generation)
    };
    if musicbrainz {
        let (toc, on, app) = (toc.clone(), on.clone(), app.clone());
        std::thread::spawn(move || {
            let order = psyaudio_core::sources::ready(&sources);
            let found = psyaudio_core::sources::lookup_in_order(&order, |src, names| ask_source(src, &toc, &sources, names));
            if found.source.is_none() && !found.failed.is_empty() {
                let reason = found.failed.iter().map(|(_, why)| why.as_str()).collect::<Vec<_>>().join(" · ");
                let _ = on.send(LookupEvent::Failed { source: "tracks", reason });
                return;
            }
            let _ = on.send(LookupEvent::Candidates { list: found.list.iter().map(DiscMetaView::from).collect() });
            if let Some(cover) = found.list.first().and_then(|m| cdrip::cover_art(&m.release_id)) {
                let data_base64 = base64::engine::general_purpose::STANDARD.encode(&cover);
                let _ = on.send(LookupEvent::Cover { mime: image_mime(&cover).into(), data_base64 });
                app.state::<AppState>().cd.lock().unwrap_or_else(|e| e.into_inner()).disc(d).set_cover(generation, cover);
            }
        });
    }
    if ctdb {
        std::thread::spawn(move || {
            let r = ctdb::lookup(&toc);
            let event = ctdb_event(&toc, &r);
            app.state::<AppState>().cd.lock().unwrap_or_else(|e| e.into_inner()).disc(d).set_ctdb(generation, r);
            let _ = on.send(event);
        });
    }
    Ok(())
}

/// One source asked about the disc; "no match" is an empty list, not an error.
fn ask_source(src: Source, toc: &Toc, s: &SourceSettings, names: &Names) -> Result<Vec<DiscMeta>, String> {
    match src {
        Source::MusicBrainz => match cdrip::musicbrainz_lookup(toc) {
            Err(why) if why == t("No matches on MusicBrainz") => Ok(Vec::new()),
            other => other,
        },
        Source::Gnudb => gnudb::lookup(toc, &s.gnudb_email),
        Source::Discogs => discogs::lookup(toc, &s.discogs_token, &names.artist, &names.album, true),
    }
}

/// "Search Discogs …" by hand for the disc read last: a pasted address of a release or master
/// page, else artist and album as typed; the releases with the disc's number of tracks come back
/// (their lengths may be unknown).
#[tauri::command]
pub async fn search_discogs(
    state: State<'_, AppState>,
    drive: String,
    artist: String,
    album: String,
    address: String,
    token: String,
) -> Result<DiscogsResults, String> {
    let d = drive_char(&drive)?;
    let toc = state.cd.lock().unwrap_or_else(|e| e.into_inner()).disc(d).toc.clone().ok_or_else(|| t("Read a CD first").to_string())?;
    let address = match address.trim() {
        "" => None,
        text => Some(discogs::parse_address(text).ok_or_else(|| t("This is not a Discogs address").to_string())?),
    };
    let disc = discogs::disc_lengths(&toc);
    let hits = tauri::async_runtime::spawn_blocking(move || match address {
        Some(a) => discogs::search_address(&toc, &token, a),
        None => discogs::search(&toc, &token, &artist, &album),
    })
    .await
    .map_err(|e| e.to_string())??;
    Ok(DiscogsResults { disc, hits: hits.iter().map(HitView::from).collect() })
}

/// What "Search Discogs …" found: the disc's track lengths and the releases.
#[derive(Clone, Debug, Serialize)]
pub struct DiscogsResults {
    disc: Vec<i64>,
    hits: Vec<HitView>,
}

/// One release of the results window.
#[derive(Clone, Debug, Serialize)]
pub struct HitView {
    url: String,
    artist: String,
    album: String,
    year: String,
    country: String,
    format: String,
    label: String,
    catalog: String,
    tracks: Vec<HitTrack>,
    /// The track info for the disc; null when the release has no tracks.
    meta: Option<DiscMetaView>,
    /// Whether its number of tracks fits the disc; if not, `meta` takes its tracks in order.
    fits: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct HitTrack {
    title: String,
    seconds: Option<i64>,
}

impl From<&discogs::Hit> for HitView {
    fn from(h: &discogs::Hit) -> Self {
        HitView {
            url: format!("https://www.discogs.com/release/{}", h.id),
            artist: h.artist.clone(),
            album: h.album.clone(),
            year: h.year.clone(),
            country: h.country.clone(),
            format: h.format.clone(),
            label: h.label.clone(),
            catalog: h.catalog.clone(),
            tracks: h.tracks.iter().map(|(title, seconds)| HitTrack { title: title.clone(), seconds: *seconds }).collect(),
            meta: h.meta.as_ref().or(h.in_order.as_ref()).map(DiscMetaView::from),
            fits: h.meta.is_some(),
        }
    }
}

/// "https://www.discogs.com/release/<number>", as [`HitView`] makes it, and nothing else.
fn is_release_page(url: &str) -> bool {
    url.strip_prefix("https://www.discogs.com/release/").is_some_and(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
}

/// Opens a release's page on discogs.com in the browser; only pages there.
#[tauri::command]
pub fn open_discogs_release(url: String) -> Result<(), String> {
    if !is_release_page(&url) {
        return Err(t("This is not a Discogs address").into());
    }
    psyaudio_core::audio::open_external(url.as_ref())
}

/// Opens Discogs' page for personal tokens in the browser; only that page.
#[tauri::command]
pub fn open_discogs_tokens() -> Result<(), String> {
    psyaudio_core::audio::open_external("https://www.discogs.com/settings/developers".as_ref())
}

/// Whether Discogs takes the token; its user name when it does.
#[tauri::command]
pub async fn verify_discogs_token(token: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || discogs::verify_token(&token)).await.map_err(|e| e.to_string())?
}

/// Opens the drive tray; the disc read last is forgotten.
#[tauri::command]
pub async fn eject(state: State<'_, AppState>, drive: String) -> Result<(), String> {
    let d = drive_char(&drive)?;
    if state.jobs.rip_busy(d) {
        return Err(t("Wait for the rip to finish or cancel it first").into());
    }
    tauri::async_runtime::spawn_blocking(move || cdrip::Drive::open(d).and_then(|dr| dr.eject())).await.map_err(|e| e.to_string())??;
    state.cd.lock().unwrap_or_else(|e| e.into_inner()).disc(d).new_disc(Some(d), None);
    Ok(())
}

#[derive(Clone, Serialize)]
#[serde(tag = "kind")]
pub enum MeasureEvent {
    Progress {
        fraction: f32,
    },
    /// The drive's profile for the window to store, and how many tracks agreed on the offset.
    Done {
        profile: DriveProfile,
        agreeing_tracks: usize,
    },
    Failed {
        reason: String,
    },
}

/// A measured drive as the settings keep it.
fn profile_from(model: String, offset: i32, buffer_kb: Option<u32>, today: &str) -> DriveProfile {
    DriveProfile { model, offset, method: OffsetMethod::Ctdb, measured: today.to_string(), buffer_kb }
}

/// Measures the drive's read offset (with the disc in it and the CUETools database) and its
/// buffer; the window stores the profile. Uses the drive like a rip, so it counts as one.
#[tauri::command]
pub fn measure_drive(app: AppHandle, drive: String, on: Channel<MeasureEvent>) -> Result<(), String> {
    let state = app.state::<AppState>();
    let d = drive_char(&drive)?;
    let handle = state.jobs.begin_rip(d)?;
    std::thread::spawn(move || {
        let progress = {
            let on = on.clone();
            let last = std::sync::Mutex::new(Instant::now());
            move |f: f32| {
                let mut l = last.lock().unwrap_or_else(|e| e.into_inner());
                if l.elapsed().as_millis() >= 100 {
                    *l = Instant::now();
                    let _ = on.send(MeasureEvent::Progress { fraction: f });
                }
            }
        };
        let r = (|| {
            let dr = cdrip::Drive::open(d)?;
            let toc = dr.toc()?;
            let entries = ctdb::lookup(&toc).map_err(|why| ctdb::unavailable_text(&why))?;
            let found = ctdb::find_offset(&dr, &toc, &entries, &handle.cancel, &progress);
            // our own handle would keep the disc busy (macOS unmounts it for the buffer query)
            drop(dr);
            // the drive would keep spinning at full speed for a while: let it rest
            let _ = psyaudio_core::scsi::stop_disc(d);
            let (offset, agreeing) = found?;
            let profile = profile_from(cdrip::drive_key(d), offset, psyaudio_core::scsi::buffer_kb(d), &psyaudio_core::settings::today());
            Ok::<_, String>((profile, agreeing))
        })();
        handle.finish();
        let _ = on.send(match r {
            Ok((profile, agreeing_tracks)) => MeasureEvent::Done { profile, agreeing_tracks },
            Err(reason) => MeasureEvent::Failed { reason },
        });
    });
    Ok(())
}

/// Opens the CUETools database's page of the disc read last in the browser, so anyone can check
/// the count; only that page, never an address from the window.
#[tauri::command]
pub fn open_ctdb_page(state: State<'_, AppState>, drive: String) -> Result<(), String> {
    let d = drive_char(&drive)?;
    let toc = state.cd.lock().unwrap_or_else(|e| e.into_inner()).disc(d).toc.clone().ok_or_else(|| t("Read a CD first").to_string())?;
    let url = ctdb::disc_url(&toc);
    psyaudio_core::audio::open_external(url.as_ref())
}

/// One row of the track list as the rip needs it.
#[derive(Clone, Debug, Deserialize)]
pub struct RipTrack {
    number: u8,
    title: String,
    artist: String,
    #[serde(default)]
    isrc: String,
    selected: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "kind")]
pub enum RipEvent {
    Progress { row: usize, fraction: f32, phase: RipPhase },
    TrackDone { row: usize, status: TrackStatus, ctdb: Option<CtdbResult> },
    Log { line: String },
    Finished { summary: RipSummary },
}

fn rip_event(m: RipMsg) -> RipEvent {
    match m {
        RipMsg::Progress(row, fraction, phase) => RipEvent::Progress { row, fraction, phase },
        RipMsg::TrackDone(row, status, ctdb) => RipEvent::TrackDone { row, status, ctdb },
        RipMsg::Log(line) => RipEvent::Log { line },
        RipMsg::Finished(summary) => RipEvent::Finished { summary },
    }
}

/// Rips the ticked tracks into `rip_folder` with the CD ripper's format and naming; may run while
/// a conversion runs. Events per row; the window words the statuses.
#[tauri::command]
pub fn start_rip(app: AppHandle, drive: String, settings: Settings, tracks: Vec<RipTrack>, meta: DiscMetaView, on: Channel<RipEvent>) -> Result<(), String> {
    let d = drive_char(&drive)?;
    let state = app.state::<AppState>();
    let (letter, toc, ctdb, cover) = {
        let mut all = state.cd.lock().unwrap_or_else(|e| e.into_inner());
        let cd = all.disc(d);
        let (Some(letter), Some(toc)) = (cd.drive, cd.toc.clone()) else {
            return Err(t("Read a CD first").into());
        };
        // no answer from the database: say why in every row instead of "not in the database"
        let ctdb = match (&cd.ctdb, cd.ctdb_pending) {
            (Some(r), _) => r.clone(),
            (None, true) => Err(t("lookup was still running at the start").to_string()),
            (None, false) => Err(t("not looked up").to_string()),
        };
        (letter, toc, ctdb, cd.rip_cover())
    };
    let codec = settings.rip_codec;
    let tools = crate::tools_cmd::ffmpeg(&state, &settings.tools.ffmpeg, false);
    let env = Env { ffmpeg: &tools.set, tools: &settings.tools, temp: Path::new("") };
    if let Some(m) = encode::plan_requirement(codec, &settings.enc, &env) {
        return Err(m);
    }
    let mut plan = convert::plan_from_settings(&settings, codec, tools.set.clone());
    plan.output_mode = OutputMode::SingleFolder;
    plan.output_folder = PathBuf::from(&settings.rip_folder);
    if let Some(m) = convert::output_location_problem(&plan.output_folder) {
        return Err(m);
    }
    plan.scheme = settings.rip.name_scheme.clone();
    plan.overwrite = true;
    plan.copy_art = settings.rip.embed_art;
    plan.copy_tags = true;
    plan.threads = 1;

    let meta = meta.into_meta();
    let audio = toc.audio_tracks();
    let total = audio.len();
    let mut jobs = Vec::new();
    for (row, tr) in tracks.iter().enumerate() {
        if !tr.selected {
            continue;
        }
        let artist = if tr.artist.trim().is_empty() { meta.artist.clone() } else { tr.artist.clone() };
        let mut tg = cdrip::tags_for_track(&meta, tr.number, total, &tr.title, &artist);
        tg.set("isrc", tr.isrc.clone());
        if let (Some(c), true) = (&cover, settings.rip.embed_art) {
            tg.set_front_cover(tags::Art::new(c.clone(), tags::FRONT));
        }
        jobs.push((row, tr.number, tg));
    }
    if jobs.is_empty() {
        return Err(t("No tracks selected").into());
    }
    let handle = state.jobs.begin_rip(letter)?;
    let first_audio = audio.first().map(|tr| tr.number).unwrap_or(1);
    let last_audio = audio.last().map(|tr| tr.number).unwrap_or(1);
    let ctx = RipContext { letter, toc: toc.clone(), plan, rs: settings.rip.clone(), ctdb, cover, first_audio, last_audio, meta };
    let (tx, rx) = channel();
    let cancel = handle.cancel.clone();
    std::thread::spawn(move || rip::rip_thread(ctx, jobs, cancel, tx));
    let rows = tracks.len();
    std::thread::spawn(move || {
        // Windows ties "stay awake" to the thread that asked for it: this one lasts as long as the rip
        psyaudio_core::integration::keep_awake(true);
        let mut gate = ProgressGate::new(rows);
        for m in rx {
            let send = match &m {
                RipMsg::Progress(row, ..) => gate.due(*row, Instant::now()),
                _ => true,
            };
            let finished = matches!(m, RipMsg::Finished(_));
            if finished {
                handle.finish();
            }
            if send {
                let _ = on.send(rip_event(m));
            }
            if finished {
                break;
            }
        }
        handle.finish();
        psyaudio_core::integration::keep_awake(false);
    });
    Ok(())
}

/// Where track `number` (row `row`, of `total`) would be saved with the CD ripper's folder, naming and format.
fn rip_preview(settings: &Settings, meta: DiscMetaView, row: usize, number: u8, total: usize) -> Option<String> {
    let mut plan = convert::plan_from_settings(settings, settings.rip_codec, FfmpegSet::default());
    plan.output_mode = OutputMode::SingleFolder;
    plan.output_folder = PathBuf::from(&settings.rip_folder);
    plan.scheme = settings.rip.name_scheme.clone();
    let codec = *plan.outputs().first()?;
    let meta = meta.into_meta();
    let (title, artist, _) = meta.tracks.get(row).cloned().unwrap_or_default();
    let artist = if artist.trim().is_empty() { meta.artist.clone() } else { artist };
    let tg = cdrip::tags_for_track(&meta, number, total, &title, &artist);
    let src = PathBuf::from(format!("Track{number:02}.wav"));
    Some(plan.destination(&src, None, &tg, &tags::Info::default(), codec, None).to_string_lossy().into_owned())
}

/// The preview line of the CD ripper's naming: the first ticked track of this disc (or sample data).
#[tauri::command]
pub fn preview_rip_name(settings: Settings, meta: DiscMetaView, row: usize, number: u8, total: usize) -> Option<String> {
    rip_preview(&settings, meta, row, number, total)
}

/// Asks the running rip (or offset search) of `drive` to stop.
#[tauri::command]
pub fn cancel_rip(state: State<'_, AppState>, drive: String) -> Result<(), String> {
    state.jobs.cancel_rip(drive_char(&drive)?);
    Ok(())
}

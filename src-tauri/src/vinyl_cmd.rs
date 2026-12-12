//! Vinyl and cassette: the inputs of the computer, the test run for leveling, the recording of
//! a side, a side taken from a file recorded elsewhere, checking its cuts, cleaning and saving.

use crate::state::AppState;
use psyaudio_core::settings::Settings;
use psyaudio_core::vinyl::album::{self, Album, Media};
use psyaudio_core::vinyl::capture::{self, CaptureError, Done, Event, Recorder, Update};
use psyaudio_core::vinyl::clean::{self, Clean};
use psyaudio_core::vinyl::gaps::GapKind;
use psyaudio_core::vinyl::meter::Advice;
use psyaudio_core::vinyl::review::{self, Review};
use psyaudio_core::vinyl::save::{self, AlbumInfo, Notes, Numbering, SaveJob, SaveMsg, SaveTrack};
use psyaudio_core::vinyl::side::{self, Side, SideError};
use psyaudio_core::vinyl::wave;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager};

/// The recording or test run in progress.
#[derive(Default)]
pub struct VinylState {
    recorder: Mutex<Option<Recorder>>,
    /// Stops the save running, if one runs.
    saving: Mutex<Option<Arc<AtomicBool>>>,
}

/// Why something failed, as a word the window turns into a sentence in the reader's language.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Problem {
    NoDevice,
    Denied,
    Busy,
    Unsupported,
    Unreadable,
    Lossy,
    Running,
    NoFfmpeg,
    Other,
}

impl From<&CaptureError> for Problem {
    fn from(e: &CaptureError) -> Self {
        match e {
            CaptureError::NoDevice => Problem::NoDevice,
            CaptureError::Denied => Problem::Denied,
            CaptureError::Busy => Problem::Busy,
            CaptureError::Unsupported => Problem::Unsupported,
            CaptureError::Other(_) => Problem::Other,
        }
    }
}

fn problem(e: &CaptureError) -> Problem {
    if let CaptureError::Other(why) = e {
        eprintln!("recording: {why}");
    }
    e.into()
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct InputView {
    pub id: String,
    pub name: String,
    pub default: bool,
    /// The rate the device itself runs at, if known.
    pub native_rate: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SideView {
    pub path: String,
    pub secs: f64,
    pub rate: u32,
    pub channels: u16,
}

impl From<&Side> for SideView {
    fn from(s: &Side) -> Self {
        SideView { path: s.path.to_string_lossy().into_owned(), secs: s.secs, rate: s.rate, channels: s.channels }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AdviceView {
    TooQuiet,
    Good,
    Loud,
    Over,
}

impl From<Advice> for AdviceView {
    fn from(a: Advice) -> Self {
        match a {
            Advice::TooQuiet => AdviceView::TooQuiet,
            Advice::Good => AdviceView::Good,
            Advice::Loud => AdviceView::Loud,
            Advice::Over => AdviceView::Over,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind")]
pub enum VinylEvent {
    Level {
        peak_db: Vec<f64>,
        max_db: f64,
        advice: AdviceView,
        clips: Vec<f64>,
        secs: f64,
        ended: bool,
    },
    /// The recording ended: with the side when one was recorded, with the problem when it broke.
    Done {
        side: Option<SideView>,
        clips: Vec<f64>,
        problem: Option<Problem>,
    },
}

impl From<Update> for VinylEvent {
    fn from(u: Update) -> Self {
        VinylEvent::Level { peak_db: u.peak_db, max_db: u.max_db, advice: u.advice.into(), clips: u.clips, secs: u.secs, ended: u.ended }
    }
}

impl From<Done> for VinylEvent {
    fn from(d: Done) -> Self {
        VinylEvent::Done { side: d.side().as_ref().map(SideView::from), clips: d.clips.clone(), problem: d.error.as_ref().map(problem) }
    }
}

/// The inputs to record from, the default one marked.
#[tauri::command]
pub fn vinyl_inputs() -> Result<Vec<InputView>, Problem> {
    let list = capture::inputs().map_err(|e| problem(&e))?;
    Ok(list.into_iter().map(|i| InputView { id: i.id, name: i.name, default: i.default, native_rate: i.native_rate }).collect())
}

/// Starts the test run (`record` false: level only) or the recording of a side. Levels and the
/// end arrive on `on`; a second start while one runs is refused.
#[tauri::command]
pub fn vinyl_start(app: AppHandle, input: Option<String>, rate: u32, record: bool, on: Channel<VinylEvent>) -> Result<(), Problem> {
    let state = app.state::<AppState>();
    let mut slot = state.vinyl.recorder.lock().unwrap_or_else(|e| e.into_inner());
    if slot.as_ref().is_some_and(|r| !r.finished()) {
        return Err(Problem::Running);
    }
    let file = record.then(|| {
        let dir = side::recordings_dir();
        let _ = std::fs::create_dir_all(&dir);
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        side::new_path(&dir, stamp)
    });
    let r = Recorder::start(input.as_deref(), rate, file.as_deref(), move |e| {
        let _ = on.send(match e {
            Event::Level(u) => u.into(),
            Event::Done(d) => d.into(),
        });
    })
    .map_err(|e| problem(&e))?;
    *slot = Some(r);
    Ok(())
}

/// Ends the test run or the recording; the end arrives as the last event of its start.
#[tauri::command]
pub fn vinyl_stop(app: AppHandle) {
    let state = app.state::<AppState>();
    let r = state.vinyl.recorder.lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some(r) = r {
        // joining waits for the file to be closed; the window does not wait for it
        std::thread::spawn(move || drop(r.stop()));
    }
}

/// A side recorded elsewhere (WAV, FLAC, AIFF), instead of a recording.
#[tauri::command]
pub fn vinyl_side_from_file(path: String) -> Result<SideView, Problem> {
    match side::from_file(Path::new(&path)) {
        Ok(s) => Ok((&s).into()),
        Err(SideError::Lossy) => Err(Problem::Lossy),
        Err(SideError::Unreadable(why)) => {
            eprintln!("side from file: {why}");
            Err(Problem::Unreadable)
        }
    }
}

/// A recorded side the user does not keep (recorded again after clipping): to the recycle bin.
#[tauri::command]
pub fn vinyl_discard(settings: Settings, path: String) -> Result<(), Problem> {
    side::discard(&[&side::recordings_dir(), &settings.temp_dir()], Path::new(&path)).map_err(|e| {
        eprintln!("discard side: {e}");
        Problem::Other
    })
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AlbumTrackView {
    pub position: String,
    pub title: String,
    pub artist: String,
    pub secs: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AlbumSideView {
    pub name: String,
    pub tracks: Vec<AlbumTrackView>,
    pub guessed: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AlbumView {
    pub source: String,
    pub release_id: String,
    pub artist: String,
    pub album: String,
    pub year: String,
    pub country: String,
    pub label: String,
    pub catalog: String,
    pub format: String,
    pub sides: Vec<AlbumSideView>,
    pub missing_lengths: usize,
}

impl From<Album> for AlbumView {
    fn from(a: Album) -> Self {
        AlbumView {
            missing_lengths: a.missing_lengths(),
            source: a.source,
            release_id: a.release_id,
            artist: a.artist,
            album: a.album,
            year: a.year,
            country: a.country,
            label: a.label,
            catalog: a.catalog,
            format: a.format,
            sides: a
                .sides
                .into_iter()
                .map(|s| AlbumSideView {
                    name: s.name,
                    guessed: s.guessed,
                    tracks: s.tracks.into_iter().map(|t| AlbumTrackView { position: t.position, title: t.title, artist: t.artist, secs: t.secs }).collect(),
                })
                .collect(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct FoundView {
    pub albums: Vec<AlbumView>,
    /// Sentences in the reader's language, one per source that failed.
    pub failed: Vec<String>,
    pub discogs_skipped: bool,
}

fn media(name: &str) -> Media {
    match name {
        "vinyl" => Media::Vinyl,
        "cassette" => Media::Cassette,
        _ => Media::Both,
    }
}

/// Searches MusicBrainz and (with a token) Discogs for the album of a record or tape: barcode,
/// catalogue number or names; `media` is "vinyl", "cassette" or "both".
#[tauri::command]
pub async fn vinyl_search_album(settings: Settings, text: String, media: String) -> Result<FoundView, String> {
    let token = settings.sources.discogs_token.clone();
    let wanted = self::media(&media);
    let found = tauri::async_runtime::spawn_blocking(move || album::search(&text, wanted, &token)).await.map_err(|e| e.to_string())?;
    Ok(FoundView {
        albums: found.albums.into_iter().map(AlbumView::from).collect(),
        failed: found.failed.into_iter().map(|(_, why)| why).collect(),
        discogs_skipped: found.discogs_skipped,
    })
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct GapView {
    pub start: f64,
    pub end: f64,
    /// Applause rather than a pause: a cut in it goes at its end.
    pub applause: bool,
}

/// A side ready for checking its cuts: the waveform and the cuts suggested.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ReviewView {
    pub secs: f64,
    /// Seconds per waveform value.
    pub step: f64,
    /// Loudest sample of every step, 0 to 255.
    pub peaks: Vec<u8>,
    pub start: f64,
    pub end: f64,
    pub speed: f64,
    pub cuts: Vec<f64>,
    pub gaps: Vec<GapView>,
    pub expected: Vec<Option<f64>>,
    /// Clicks found in every second of the side.
    pub clicks: Vec<u16>,
}

impl ReviewView {
    fn new(w: wave::Wave, r: Review) -> Self {
        ReviewView {
            secs: w.secs,
            step: wave::STEP,
            peaks: w.peaks,
            start: r.start,
            end: r.end,
            speed: r.speed,
            cuts: r.cuts,
            gaps: r.gaps.iter().map(|g| GapView { start: g.start, end: g.end, applause: g.kind == GapKind::Applause }).collect(),
            expected: r.expected,
            clicks: w.clicks,
        }
    }
}

/// Reads a recorded side and suggests its cuts for the album `lengths` of its tracks (empty
/// without an album).
#[tauri::command]
pub async fn vinyl_review(path: String, lengths: Vec<Option<f64>>) -> Result<ReviewView, Problem> {
    tauri::async_runtime::spawn_blocking(move || {
        let w = wave::read(Path::new(&path)).map_err(|why| {
            eprintln!("reading the side: {why}");
            Problem::Unreadable
        })?;
        let r = review::review(&w.levels, &w.noise, w.secs, &lengths);
        Ok(ReviewView::new(w, r))
    })
    .await
    .map_err(|_| Problem::Other)?
}

/// Longest stretch played around a cut.
const SNIPPET_MAX: f64 = 30.0;

/// The seconds `from` to `to` of a side as a WAV, to listen to around a cut.
#[tauri::command]
pub async fn vinyl_snippet(path: String, from: f64, to: f64) -> Result<tauri::ipc::Response, Problem> {
    let to = to.min(from + SNIPPET_MAX);
    tauri::async_runtime::spawn_blocking(move || wave::snippet(Path::new(&path), from, to))
        .await
        .map_err(|_| Problem::Other)?
        .map(tauri::ipc::Response::new)
        .map_err(|why| {
            eprintln!("playing the side: {why}");
            Problem::Unreadable
        })
}

/// Longest listening sample of the cleaning.
const SAMPLE_MAX: f64 = 15.0;

fn ffmpeg_path(app: &AppHandle, settings: &Settings) -> Result<PathBuf, Problem> {
    let state = app.state::<AppState>();
    let tools = crate::tools_cmd::ffmpeg(&state, &settings.tools.ffmpeg, false);
    tools.set.for_decode().map(|f| f.path.clone()).ok_or(Problem::NoFfmpeg)
}

/// The seconds `from` to `to` of a side cleaned as `clean` says, as a WAV to listen to.
#[tauri::command]
pub async fn vinyl_clean_sample(app: AppHandle, settings: Settings, path: String, from: f64, to: f64, clean: Clean) -> Result<tauri::ipc::Response, Problem> {
    let ffmpeg = ffmpeg_path(&app, &settings)?;
    let to = to.min(from + SAMPLE_MAX);
    let dir = settings.temp_dir();
    tauri::async_runtime::spawn_blocking(move || {
        let _ = std::fs::create_dir_all(&dir);
        let out = dir.join("PsyAudio cleaning sample.wav");
        let filter = clean::filter(clean);
        clean::extract(&ffmpeg, Path::new(&path), from, to, filter.as_deref(), &out, &AtomicBool::new(false))?;
        let bytes = std::fs::read(&out).map_err(|e| e.to_string());
        let _ = std::fs::remove_file(&out);
        bytes
    })
    .await
    .map_err(|_| Problem::Other)?
    .map(tauri::ipc::Response::new)
    .map_err(|why| {
        eprintln!("cleaning sample: {why}");
        Problem::Other
    })
}

/// Saves the tracks of a side with the CD ripper's format, folder and naming; events by row on
/// `on`. The album cover comes from MusicBrainz for a MusicBrainz release.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn vinyl_save(
    app: AppHandle,
    settings: Settings,
    path: String,
    album: AlbumInfo,
    release_id: String,
    tracks: Vec<SaveTrack>,
    numbering: Numbering,
    clean: Clean,
    notes: Notes,
    keep_raw: bool,
    on: Channel<SaveMsg>,
) -> Result<(), String> {
    use psyaudio_core::convert;
    use psyaudio_core::encode::{self, Env};
    use psyaudio_core::settings::OutputMode;
    let state = app.state::<AppState>();
    let mut slot = state.vinyl.saving.lock().unwrap_or_else(|e| e.into_inner());
    if slot.is_some() {
        return Err(psyaudio_core::i18n::t("A side is being saved – wait for it or cancel it").into());
    }
    if tracks.is_empty() {
        return Err(psyaudio_core::i18n::t("No tracks selected").into());
    }
    let ffmpeg = ffmpeg_path(&app, &settings).map_err(|_| psyaudio_core::i18n::t("FFmpeg is missing").to_string())?;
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
    let cancel = Arc::new(AtomicBool::new(false));
    *slot = Some(cancel.clone());
    drop(slot);
    let wants_cover = settings.rip.embed_art || settings.rip.folder_jpg;
    let folder_art = settings.rip.folder_jpg.then_some(settings.rip.folder_art);
    let temp = settings.temp_dir();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let cover = if wants_cover { psyaudio_core::cdrip::cover_art(&release_id) } else { None };
        let own_dirs = vec![side::recordings_dir(), temp.clone()];
        let job = SaveJob { plan, ffmpeg, side: PathBuf::from(path), temp, own_dirs, album, tracks, numbering, clean, notes, cover, folder_art, keep_raw };
        save::save_thread(job, cancel, tx);
    });
    let app2 = app.clone();
    std::thread::spawn(move || {
        psyaudio_core::integration::keep_awake(true);
        for m in rx {
            let finished = matches!(m, SaveMsg::Finished { .. });
            let _ = on.send(m);
            if finished {
                break;
            }
        }
        {
            let state = app2.state::<AppState>();
            let mut slot = state.vinyl.saving.lock().unwrap_or_else(|e| e.into_inner());
            *slot = None;
        }
        psyaudio_core::integration::keep_awake(false);
    });
    Ok(())
}

/// Where a track of the side would be saved with the CD ripper's folder, naming and format.
#[tauri::command]
pub fn vinyl_preview_name(settings: Settings, album: AlbumInfo, track: SaveTrack, numbering: Numbering) -> Option<String> {
    use psyaudio_core::convert;
    use psyaudio_core::ffmpeg::FfmpegSet;
    use psyaudio_core::settings::OutputMode;
    let mut plan = convert::plan_from_settings(&settings, settings.rip_codec, FfmpegSet::default());
    plan.output_mode = OutputMode::SingleFolder;
    plan.output_folder = PathBuf::from(&settings.rip_folder);
    plan.scheme = settings.rip.name_scheme.clone();
    let codec = *plan.outputs().first()?;
    let tg = save::tags_for(&album, &track, numbering);
    let src = PathBuf::from("PsyAudio track 01.wav");
    Some(plan.destination(&src, None, &tg, &psyaudio_core::tags::Info::default(), codec, None).to_string_lossy().into_owned())
}

/// Stops the running save after the track being written.
#[tauri::command]
pub fn vinyl_cancel_save(app: AppHandle) {
    let state = app.state::<AppState>();
    let running = state.vinyl.saving.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if let Some(c) = running {
        c.store(true, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_reach_the_window_with_their_kind() {
        let u = Update { peak_db: vec![-6.0, -7.0], max_db: -6.0, advice: Advice::Good, clips: vec![], secs: 1.5, ended: false };
        let v = serde_json::to_value(VinylEvent::from(u)).unwrap();
        assert_eq!(v["kind"], "Level");
        assert_eq!(v["advice"], "good");
        let d = Done { path: Some("/home/user/tmp/PsyAudio side 1.wav".into()), secs: 60.0, clips: vec![12.5], rate: 48_000, channels: 2, error: None };
        let v = serde_json::to_value(VinylEvent::from(d)).unwrap();
        assert_eq!(v["kind"], "Done");
        assert_eq!(v["side"]["secs"], 60.0);
        assert_eq!(v["clips"][0], 12.5);
        assert!(v["problem"].is_null());
    }

    #[test]
    fn a_failed_start_reaches_the_window_as_a_word() {
        assert_eq!(serde_json::to_value(problem(&CaptureError::Denied)).unwrap(), "denied");
        assert_eq!(serde_json::to_value(Problem::Lossy).unwrap(), "lossy");
    }

    #[test]
    fn the_name_preview_numbers_a_track_as_chosen() {
        let mut settings = Settings { rip_folder: "/home/user/Music".into(), ..Settings::default() };
        settings.rip.name_scheme = ["album", "/", "track", " - ", "title"].iter().map(|s| s.to_string()).collect();
        let album = AlbumInfo { artist: "Band".into(), album: "Album".into(), total: 10, ..AlbumInfo::default() };
        let track = SaveTrack { position: "B1".into(), title: "One".into(), artist: String::new(), number: 6, from: 0.0, to: 1.0, clean: true };
        let by_side = vinyl_preview_name(settings.clone(), album.clone(), track.clone(), Numbering::Position).unwrap();
        assert!(by_side.replace('\\', "/").ends_with("Album/B1 - One.flac"), "{by_side}");
        let through = vinyl_preview_name(settings, album, track, Numbering::Running).unwrap();
        assert!(through.replace('\\', "/").ends_with("Album/06 - One.flac"), "{through}");
    }

    #[test]
    fn the_media_filter_comes_as_a_word() {
        assert_eq!(media("vinyl"), Media::Vinyl);
        assert_eq!(media("cassette"), Media::Cassette);
        assert_eq!(media("both"), Media::Both);
    }

    #[test]
    fn an_album_reaches_the_window_with_its_sides_and_missing_lengths() {
        use psyaudio_core::vinyl::album::{AlbumSide, AlbumTrack};
        let a = Album {
            source: "MusicBrainz".into(),
            release_id: "release-1".into(),
            artist: "Band".into(),
            album: "Album".into(),
            year: "1979".into(),
            country: "DE".into(),
            label: "Label".into(),
            catalog: "ABC 1234".into(),
            format: "Vinyl".into(),
            sides: vec![AlbumSide {
                name: "A".into(),
                guessed: false,
                tracks: vec![AlbumTrack { position: "A1".into(), title: "One".into(), artist: "Band".into(), secs: None }],
            }],
        };
        let v = serde_json::to_value(AlbumView::from(a)).unwrap();
        assert_eq!(v["missing_lengths"], 1);
        assert_eq!(v["sides"][0]["tracks"][0]["position"], "A1");
        assert!(v["sides"][0]["tracks"][0]["secs"].is_null());
    }

    #[test]
    fn a_review_reaches_the_window_with_its_waveform_and_pauses() {
        use psyaudio_core::vinyl::gaps::Gap;
        let w = wave::Wave { secs: 10.0, rate: 48_000, channels: 2, levels: vec![], noise: vec![], peaks: vec![0, 128, 255], clicks: vec![0, 3] };
        let r = Review {
            start: 1.0,
            end: 9.0,
            speed: 1.0,
            cuts: vec![5.0],
            gaps: vec![
                Gap { start: 4.0, end: 6.0, depth_db: 40.0, kind: GapKind::Pause },
                Gap { start: 7.0, end: 8.5, depth_db: 1.0, kind: GapKind::Applause },
            ],
            expected: vec![Some(4.0), None],
        };
        let v = serde_json::to_value(ReviewView::new(w, r)).unwrap();
        assert_eq!(v["peaks"], serde_json::json!([0, 128, 255]));
        assert_eq!(v["step"], wave::STEP);
        assert_eq!(v["gaps"][0], serde_json::json!({ "start": 4.0, "end": 6.0, "applause": false }));
        assert_eq!(v["gaps"][1], serde_json::json!({ "start": 7.0, "end": 8.5, "applause": true }));
        assert!(v["expected"][1].is_null());
        assert_eq!(v["clicks"], serde_json::json!([0, 3]));
    }
}

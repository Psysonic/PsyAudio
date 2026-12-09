//! Vinyl and cassette: the inputs of the computer, the test run for leveling, the recording of
//! a side, and a side taken from a file recorded elsewhere.

use crate::state::AppState;
use psyaudio_core::settings::Settings;
use psyaudio_core::vinyl::album::{self, Album, Media};
use psyaudio_core::vinyl::capture::{self, CaptureError, Done, Event, Recorder, Update};
use psyaudio_core::vinyl::meter::Advice;
use psyaudio_core::vinyl::side::{self, Side, SideError};
use serde::Serialize;
use std::path::Path;
use std::sync::Mutex;
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager};

/// The recording or test run in progress.
#[derive(Default)]
pub struct VinylState {
    recorder: Mutex<Option<Recorder>>,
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
    Ok(list.into_iter().map(|i| InputView { id: i.id, name: i.name, default: i.default }).collect())
}

/// Starts the test run (`record` false: level only) or the recording of a side. Levels and the
/// end arrive on `on`; a second start while one runs is refused.
#[tauri::command]
pub fn vinyl_start(app: AppHandle, settings: Settings, input: Option<String>, rate: u32, record: bool, on: Channel<VinylEvent>) -> Result<(), Problem> {
    let state = app.state::<AppState>();
    let mut slot = state.vinyl.recorder.lock().unwrap_or_else(|e| e.into_inner());
    if slot.as_ref().is_some_and(|r| !r.finished()) {
        return Err(Problem::Running);
    }
    let file = record.then(|| {
        let dir = settings.temp_dir();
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
    side::discard(&settings.temp_dir(), Path::new(&path)).map_err(|e| {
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
}

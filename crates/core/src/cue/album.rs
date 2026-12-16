//! A CUE file together with its audio file: the tracks, their tags and the cover.

use super::parse::{self, Sheet};
use super::{is_cue_file, sample_at, Range, FRAMES_PER_SECOND};
use crate::convert::{Cut, Job};
use crate::encode::Codec;
use crate::tags::{self, Info, Tags};
use crate::{audio, cover};
use std::path::{Path, PathBuf};

/// Why a CUE file gives no tracks.
#[derive(Debug, PartialEq)]
pub enum Problem {
    Unreadable,
    NoTracks,
    /// The audio file it names is not in its folder.
    NoAudio(String),
    /// Its tracks begin after the audio file's end.
    TooLong,
}

impl Problem {
    pub fn text(&self) -> String {
        use crate::i18n::{t, tf};
        match self {
            Problem::Unreadable => t("The CUE file could not be read.").into(),
            Problem::NoTracks => t("The CUE file has no tracks.").into(),
            Problem::NoAudio(name) => tf(t("The audio file for this CUE file is missing: {0}"), &[("0", name.clone())]),
            Problem::TooLong => t("The CUE file does not match the audio file: its tracks go past the end.").into(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Track {
    pub number: u32,
    pub range: Range,
    title: String,
    performer: String,
    songwriter: String,
    isrc: String,
}

/// An audio file and the tracks a CUE file finds in it.
#[derive(Clone, Debug)]
pub struct Album {
    pub sheet: PathBuf,
    pub audio: PathBuf,
    pub tracks: Vec<Track>,
    /// Length, bit rate and so on of the whole file.
    pub info: Info,
    /// What every track shares: from the audio file's own tags, the sheet goes first.
    shared: Tags,
}

impl Album {
    /// The tags of track `i`.
    pub fn tags(&self, i: usize) -> Tags {
        let mut t = self.shared.clone();
        let Some(track) = self.tracks.get(i) else { return t };
        t.set("title", track.title.as_str());
        t.set("track", track.number.to_string());
        for (k, own) in [("artist", &track.performer), ("composer", &track.songwriter), ("isrc", &track.isrc)] {
            if !own.is_empty() {
                t.set(k, own.as_str());
            }
        }
        if t.get("artist").is_empty() {
            t.set("artist", self.shared.get("album artist").to_string());
        }
        t
    }

    /// The path the track would have as a file of its own: names built from the source's file
    /// name, its number in the folder and what the list shows all go by it.
    pub fn track_path(&self, i: usize) -> PathBuf {
        let number = self.tracks.get(i).map_or(0, |t| t.number);
        let title = self.tracks.get(i).map(|t| crate::naming::clean_value(&t.title)).unwrap_or_default();
        let title = title.trim().trim_end_matches('.');
        let stem = if title.is_empty() { format!("{number:02}") } else { format!("{number:02} - {title}") };
        let ext = self.audio.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
        self.audio.with_file_name(format!("{stem}.{ext}"))
    }

    /// Length of track `i` in seconds.
    pub fn seconds(&self, i: usize) -> f64 {
        let Some(Track { range, .. }) = self.tracks.get(i) else { return 0.0 };
        let end = range.to.map_or(self.info.seconds, |to| to as f64 / FRAMES_PER_SECOND as f64);
        (end - range.from as f64 / FRAMES_PER_SECOND as f64).max(0.0)
    }

    /// The format the tracks can keep without any loss: MP3 is cut between its frames, lossless
    /// audio is written again in the same format. Other compressed formats cannot be cut
    /// cleanly: their first block would be damaged.
    pub fn keep_codec(&self) -> Option<Codec> {
        let ext = self.audio.extension()?.to_string_lossy().to_ascii_lowercase();
        let lossless = self.info.bits.is_some();
        match ext.as_str() {
            "mp3" => Some(Codec::Mp3),
            "flac" => Some(Codec::Flac),
            "wav" | "wave" => Some(Codec::Wave),
            "aif" | "aiff" => Some(Codec::Aiff),
            "wv" => Some(Codec::WavPack),
            "m4a" if lossless => Some(Codec::Alac),
            _ => None,
        }
    }

    /// The job that writes track `i`; with `keep` in the source's own format where that works.
    pub fn job(&self, i: usize, id: usize, root: Option<PathBuf>, keep: bool) -> Option<Job> {
        let range = self.tracks.get(i)?.range;
        let keep = if keep { self.keep_codec() } else { None };
        let cut = Cut { range, path: self.track_path(i), keep };
        Some(Job { id, src: self.audio.clone(), root, tags: Some(self.tags(i)), audio: None, cut: Some(cut) })
    }

    /// Whether converting the tracks costs quality (the audio file is compressed with loss).
    pub fn lossy(&self) -> bool {
        self.info.bits.is_none()
    }
}

/// The file of `dir` called `name`, whatever its case.
fn find_name(dir: &[PathBuf], name: &str) -> Option<PathBuf> {
    let name = name.to_lowercase();
    dir.iter().find(|p| p.file_name().is_some_and(|n| n.to_string_lossy().to_lowercase() == name)).cloned()
}

/// The audio file of `dir` called `stem` with any extension.
fn find_stem(dir: &[PathBuf], stem: &str) -> Option<PathBuf> {
    let stem = stem.to_lowercase();
    dir.iter().find(|p| audio::is_audio_file(p) && p.file_stem().is_some_and(|n| n.to_string_lossy().to_lowercase() == stem)).cloned()
}

/// The audio file a FILE line means. Sheets often name the WAV the album was ripped to, while
/// the folder holds the MP3 or FLAC made from it; `only` allows the CUE file's own name too.
fn find_audio(dir: &[PathBuf], named: &str, sheet: &Path, only: bool) -> Option<PathBuf> {
    // a path in the sheet comes from another computer: only its last part counts
    let name = named.rsplit(['\\', '/']).next().unwrap_or(named);
    let stem = name.rsplit_once('.').map_or(name, |(s, _)| s);
    find_name(dir, name).filter(|p| audio::is_audio_file(p)).or_else(|| find_stem(dir, stem)).or_else(|| {
        let own = sheet.file_stem()?.to_string_lossy().into_owned();
        // "Album.flac.cue" beside "Album.flac"
        only.then(|| find_stem(dir, &own).or_else(|| find_name(dir, &own).filter(|p| audio::is_audio_file(p))))?
    })
}

/// A cover picture in the folder: the usual names first, else the only picture there.
fn folder_cover(dir: &[PathBuf]) -> Option<tags::Art> {
    let pictures: Vec<&PathBuf> = dir.iter().filter(|p| cover::looks_like_picture(p)).collect();
    let named = |n: &str| pictures.iter().find(|p| p.file_stem().is_some_and(|s| s.eq_ignore_ascii_case(n))).copied();
    let pick = ["cover", "folder", "front", "album"].iter().find_map(|n| named(n)).or_else(|| (pictures.len() == 1).then(|| pictures[0]))?;
    cover::load(pick).ok().map(|(data, _)| tags::Art::new(data, tags::FRONT))
}

fn shared_tags(sheet: &Sheet, own: &Tags, total: usize, dir: &[PathBuf]) -> Tags {
    let mut t = Tags::default();
    tags::take_album_fields(&mut t, own);
    let fields = [
        ("album", &sheet.title),
        ("album artist", &sheet.performer),
        ("genre", &sheet.genre),
        ("composer", &sheet.songwriter),
        ("year", &sheet.date),
        ("disc", &sheet.disc),
        ("disc_total", &sheet.discs),
    ];
    for (k, v) in fields {
        if !v.is_empty() {
            t.set(k, v.as_str());
        }
    }
    if t.get("album artist").is_empty() {
        t.set("album artist", own.get("artist"));
    }
    t.set("track_total", total.to_string());
    if t.art.is_empty() {
        if let Some(art) = folder_cover(dir) {
            t.set_front_cover(art);
        }
    }
    t
}

/// What a CUE file refers to.
#[derive(Debug, Default)]
pub struct Read {
    /// Audio files holding several tracks.
    pub albums: Vec<Album>,
    /// Audio files that are one track each, as a CD ripper writes them: nothing to split.
    pub single: Vec<PathBuf>,
}

fn listing(sheet: &Path) -> Vec<PathBuf> {
    let dir = sheet.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir).map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.is_file()).collect()).unwrap_or_default();
    files.sort();
    files
}

/// Reads a CUE file and finds its audio files beside it.
pub fn read(sheet_path: &Path) -> Result<Read, Problem> {
    let bytes = std::fs::read(sheet_path).map_err(|_| Problem::Unreadable)?;
    let sheet = parse::parse(&parse::decode(&bytes));
    let total: usize = sheet.files.iter().map(|f| f.tracks.len()).sum();
    if total == 0 {
        return Err(Problem::NoTracks);
    }
    let dir = listing(sheet_path);
    let used: Vec<&parse::File> = sheet.files.iter().filter(|f| !f.tracks.is_empty()).collect();
    let mut out = Read::default();
    let mut problem = None;
    for file in &used {
        let Some(audio_path) = find_audio(&dir, &file.name, sheet_path, used.len() == 1) else {
            problem.get_or_insert(Problem::NoAudio(file.name.clone()));
            continue;
        };
        if file.tracks.len() == 1 {
            out.single.push(audio_path);
            continue;
        }
        let (own, info) = tags::read(&audio_path);
        let rising = file.tracks.windows(2).all(|w| w[0].start < w[1].start);
        let last = file.tracks.last().map_or(0, |t| t.start) as f64 / FRAMES_PER_SECOND as f64;
        if !rising || (info.seconds > 0.0 && last >= info.seconds) {
            problem.get_or_insert(Problem::TooLong);
            continue;
        }
        let tracks = file
            .tracks
            .iter()
            .enumerate()
            .map(|(i, t)| Track {
                number: t.number,
                // whatever comes before the first track stays with it, so nothing gets lost
                range: Range { from: if i == 0 { 0 } else { t.start }, to: file.tracks.get(i + 1).map(|n| n.start) },
                title: t.title.clone(),
                performer: t.performer.clone(),
                songwriter: t.songwriter.clone(),
                isrc: t.isrc.clone(),
            })
            .collect();
        let shared = shared_tags(&sheet, &own, total, &dir);
        out.albums.push(Album { sheet: sheet_path.to_path_buf(), audio: audio_path, tracks, info, shared });
    }
    match problem {
        Some(p) if out.albums.is_empty() && out.single.is_empty() => Err(p),
        _ => Ok(out),
    }
}

/// The albums the CUE files of a folder describe. Of several sheets for one audio file the one
/// with the same name goes first.
pub fn in_folder(dir: &Path) -> Vec<Album> {
    let mut sheets: Vec<PathBuf> = std::fs::read_dir(dir).map(|rd| rd.flatten().map(|e| e.path()).filter(|p| is_cue_file(p)).collect()).unwrap_or_default();
    sheets.sort();
    let mut found: Vec<Album> = sheets.iter().filter_map(|s| read(s).ok()).flat_map(|r| r.albums).collect();
    found.sort_by_key(|a| a.sheet.file_stem() != a.audio.file_stem());
    let mut seen = std::collections::HashSet::new();
    found.retain(|a| seen.insert(a.audio.clone()));
    found
}

impl Range {
    /// The samples of the range at `rate`.
    pub fn samples(&self, rate: u32) -> (u64, Option<u64>) {
        (sample_at(self.from, rate), self.to.map(|t| sample_at(t, rate)))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::audio::{Audio, PcmFormat};

    /// A fresh folder for one test.
    pub(crate) fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("psyaudio-cue-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// `secs` seconds of a tone that never repeats, so every sample tells its place.
    pub(crate) fn sweep(secs: f64) -> Audio {
        let rate = 44100;
        let n = (secs * rate as f64) as usize;
        let data = (0..n)
            .flat_map(|i| {
                let t = i as f64 / rate as f64;
                let v = 0.4 * (2.0 * std::f64::consts::PI * (200.0 * t + 150.0 * t * t)).sin();
                [v as f32, (v * 0.5) as f32]
            })
            .collect();
        Audio { rate, channels: 2, bits: 16, float: false, lossless: true, data }
    }

    pub(crate) const SHEET: &str = "PERFORMER \"Band\"\nTITLE \"Album\"\nREM DATE 1999\nFILE \"Album.wav\" WAVE\n TRACK 01 AUDIO\n  TITLE \"One\"\n  INDEX 01 00:00:00\n TRACK 02 AUDIO\n  TITLE \"Two\"\n  PERFORMER \"Guest\"\n  INDEX 01 00:02:37\n TRACK 03 AUDIO\n  TITLE \"What?\"\n  INDEX 01 00:04:10\n";

    pub(crate) fn album(name: &str) -> (PathBuf, PathBuf) {
        let d = folder(name);
        audio::write_wav(&d.join("Album.wav"), &sweep(6.0), PcmFormat::S16).unwrap();
        std::fs::write(d.join("Album.cue"), SHEET).unwrap();
        (d.clone(), d.join("Album.cue"))
    }

    #[test]
    fn tracks_get_their_range_tags_and_name() {
        let (d, cue) = album("tags");
        let a = read(&cue).unwrap().albums.remove(0);
        assert_eq!(a.tracks.iter().map(|t| (t.range.from, t.range.to)).collect::<Vec<_>>(), [(0, Some(187)), (187, Some(310)), (310, None)]);
        assert!((a.seconds(2) - (6.0 - 310.0 / 75.0)).abs() < 0.01, "{}", a.seconds(2));
        let (one, two) = (a.tags(0), a.tags(1));
        assert_eq!((one.get("title"), one.get("artist"), one.get("album artist")), ("One", "Band", "Band"));
        assert_eq!((two.get("artist"), two.get("album"), two.get("year"), two.get("track"), two.get("track_total")), ("Guest", "Album", "1999", "2", "3"));
        // characters a file name cannot hold are left out
        assert_eq!(a.track_path(2), d.join("03 - What.wav"));
        assert_eq!(a.keep_codec(), Some(Codec::Wave));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_converted_file_is_found_when_the_sheet_names_the_wav() {
        let (d, cue) = album("renamed");
        std::fs::rename(d.join("Album.wav"), d.join("ALBUM.FLAC")).unwrap();
        assert_eq!(read(&cue).unwrap().albums[0].audio, d.join("ALBUM.FLAC"));
        // another name altogether: the CUE file's own name counts
        std::fs::rename(d.join("ALBUM.FLAC"), d.join("Rip.flac")).unwrap();
        assert_eq!(read(&cue).err(), Some(Problem::NoAudio("Album.wav".into())));
        std::fs::rename(&cue, d.join("Rip.cue")).unwrap();
        assert_eq!(read(&d.join("Rip.cue")).unwrap().albums[0].audio, d.join("Rip.flac"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn one_file_per_track_is_nothing_to_split() {
        let d = folder("single");
        for n in ["1.wav", "2.wav"] {
            audio::write_wav(&d.join(n), &sweep(1.0), PcmFormat::S16).unwrap();
        }
        std::fs::write(
            d.join("Album.cue"),
            "FILE \"1.wav\" WAVE\n TRACK 01 AUDIO\n  INDEX 01 00:00:00\nFILE \"2.wav\" WAVE\n TRACK 02 AUDIO\n  INDEX 01 00:00:00\n",
        )
        .unwrap();
        let r = read(&d.join("Album.cue")).unwrap();
        assert!(r.albums.is_empty());
        assert_eq!(r.single, [d.join("1.wav"), d.join("2.wav")]);
        assert!(in_folder(&d).is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_sheet_longer_than_the_audio_is_refused() {
        let (d, cue) = album("long");
        audio::write_wav(&d.join("Album.wav"), &sweep(3.0), PcmFormat::S16).unwrap();
        assert_eq!(read(&cue).err(), Some(Problem::TooLong));
        std::fs::write(&cue, "nothing").unwrap();
        assert_eq!(read(&cue).err(), Some(Problem::NoTracks));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_folder_cover_comes_along() {
        let (d, cue) = album("cover");
        let png = b"\x89PNG\r\n\x1a\nrest".to_vec();
        std::fs::write(d.join("back.jpg"), b"\xFF\xD8\xFFback").unwrap();
        std::fs::write(d.join("Cover.png"), &png).unwrap();
        assert_eq!(read(&cue).unwrap().albums[0].tags(0).front_cover().map(|a| a.data.clone()), Some(png));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn of_several_sheets_the_one_named_like_the_audio_wins() {
        let (d, cue) = album("several");
        std::fs::copy(&cue, d.join("A first.cue")).unwrap();
        let found = in_folder(&d);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].sheet, cue);
        let _ = std::fs::remove_dir_all(&d);
    }
}

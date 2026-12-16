//! Tracks of an album kept as one file with a CUE file: what the window names them by, and the
//! jobs made from that.

use psyaudio_core::convert::Job;
use psyaudio_core::cue::{self, Album};
use serde::Deserialize;
use std::path::PathBuf;

/// A track as the window names it: its CUE file, the audio file and its place in the sheet.
#[derive(Clone, Deserialize)]
pub struct CueRef {
    sheet: String,
    audio: String,
    track: usize,
    /// Stay in the source's format.
    #[serde(default)]
    keep: bool,
}

/// Reads each CUE file once, however many of its tracks are asked for.
#[derive(Default)]
pub struct Sheets(Vec<Album>);

impl Sheets {
    /// The job for one track, read anew from the CUE file.
    pub fn job(&mut self, r: &CueRef, id: usize, root: Option<PathBuf>) -> Result<Job, String> {
        let (sheet, audio) = (PathBuf::from(&r.sheet), PathBuf::from(&r.audio));
        let known = |albums: &[Album]| albums.iter().position(|a| a.sheet == sheet && a.audio == audio);
        if known(&self.0).is_none() {
            self.0.extend(cue::read(&sheet).map_err(|e| e.text())?.albums);
        }
        known(&self.0).and_then(|i| self.0[i].job(r.track, id, root, r.keep)).ok_or_else(|| cue::Problem::NoTracks.text())
    }
}

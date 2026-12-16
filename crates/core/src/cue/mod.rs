//! Albums kept as one audio file with a CUE file: reading the sheet, finding the audio file it
//! belongs to, and cutting the tracks out of it.

mod album;
pub mod mp3;
mod parse;
#[cfg(test)]
mod run_tests;

pub use album::{in_folder, read, Album, Problem, Track};

/// CUE times count CD frames: 75 in a second.
pub const FRAMES_PER_SECOND: u32 = 75;

/// A track's part of the audio file, in CD frames. Without `to` it runs to the end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Range {
    pub from: u32,
    pub to: Option<u32>,
}

/// The sample a CD frame falls on at `rate`, rounded (exact at 44.1 kHz).
pub fn sample_at(frame: u32, rate: u32) -> u64 {
    (frame as u64 * rate as u64 + FRAMES_PER_SECOND as u64 / 2) / FRAMES_PER_SECOND as u64
}

pub fn is_cue_file(p: &std::path::Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("cue"))
}

#[cfg(test)]
pub(crate) use album::tests::{album as album_for_tests, sweep as sweep_for_tests};

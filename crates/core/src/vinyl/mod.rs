//! Digitizing vinyl and cassette: a recorded side is split into its tracks.
//!
//! [`gaps`] finds the pauses of a side from its levels, robust against crackle and tape hiss;
//! [`align`] chooses among them the cuts that fit the track lengths of the album, or takes the
//! pauses alone when no lengths are known.
//!
//! [`capture`] records a side from an input of the computer, with [`meter`] for the level and
//! [`raw`] for the file; [`side`] takes a file recorded elsewhere instead. [`album`] finds the
//! album with its tracks per side at MusicBrainz and Discogs. [`wave`] reads a recorded side for
//! checking its cuts, [`review`] gives the cuts to check.

pub mod album;
pub mod align;
pub mod capture;
pub mod clean;
pub mod gaps;
pub mod meter;
pub mod noise;
pub mod raw;
pub mod review;
pub mod save;
pub mod side;
pub mod wave;

#[cfg(test)]
pub(crate) mod fixtures;

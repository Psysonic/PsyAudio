//! Digitizing vinyl and cassette: a recorded side is split into its tracks.
//!
//! [`gaps`] finds the pauses of a side from its levels, robust against crackle and tape hiss;
//! [`align`] chooses among them the cuts that fit the track lengths of the album, or takes the
//! pauses alone when no lengths are known.

pub mod align;
pub mod gaps;

#[cfg(test)]
pub(crate) mod fixtures;

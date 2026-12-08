//! A recorded side as the following steps see it: a lossless file with its length and format,
//! from a live recording or a file recorded elsewhere ("side from file").

use std::path::{Path, PathBuf};

use symphonia::core::codecs::{CodecType, CODEC_TYPE_NULL};

/// A side ready to be cut into tracks.
#[derive(Debug, Clone, PartialEq)]
pub struct Side {
    pub path: PathBuf,
    pub secs: f64,
    pub rate: u32,
    pub channels: u16,
}

/// Why a file cannot be a side.
#[derive(Debug, Clone, PartialEq)]
pub enum SideError {
    /// Not an audio file, damaged, or without a known length.
    Unreadable(String),
    /// MP3, AAC and the like: cutting and cleaning them would lose quality twice.
    Lossy,
}

/// PCM (WAV, AIFF), FLAC and ALAC keep every sample; everything else was compressed with loss.
pub fn is_lossless(codec: CodecType) -> bool {
    use symphonia::core::codecs::*;
    codec == CODEC_TYPE_FLAC
        || codec == CODEC_TYPE_ALAC
        || matches!(
            codec,
            CODEC_TYPE_PCM_S8
                | CODEC_TYPE_PCM_S16LE
                | CODEC_TYPE_PCM_S16BE
                | CODEC_TYPE_PCM_S24LE
                | CODEC_TYPE_PCM_S24BE
                | CODEC_TYPE_PCM_S32LE
                | CODEC_TYPE_PCM_S32BE
                | CODEC_TYPE_PCM_U8
                | CODEC_TYPE_PCM_U16LE
                | CODEC_TYPE_PCM_U16BE
                | CODEC_TYPE_PCM_U24LE
                | CODEC_TYPE_PCM_U24BE
                | CODEC_TYPE_PCM_U32LE
                | CODEC_TYPE_PCM_U32BE
                | CODEC_TYPE_PCM_F32LE
                | CODEC_TYPE_PCM_F32BE
                | CODEC_TYPE_PCM_F64LE
                | CODEC_TYPE_PCM_F64BE
        )
}

/// Reads length and format of a file recorded elsewhere, without decoding it.
pub fn from_file(path: &Path) -> Result<Side, SideError> {
    use symphonia::core::formats::FormatOptions;
    use symphonia::core::io::MediaSourceStream;
    use symphonia::core::meta::MetadataOptions;
    use symphonia::core::probe::Hint;

    let file = std::fs::File::open(path).map_err(|e| SideError::Unreadable(e.to_string()))?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let probed = symphonia::default::get_probe()
        .format(&hint, mss, &FormatOptions::default(), &MetadataOptions::default())
        .map_err(|e| SideError::Unreadable(e.to_string()))?;
    let track =
        probed.format.tracks().iter().find(|t| t.codec_params.codec != CODEC_TYPE_NULL).ok_or_else(|| SideError::Unreadable("no audio track".into()))?;
    let p = &track.codec_params;
    if !is_lossless(p.codec) {
        return Err(SideError::Lossy);
    }
    let rate = p.sample_rate.ok_or_else(|| SideError::Unreadable("no sample rate".into()))?;
    let frames = p.n_frames.ok_or_else(|| SideError::Unreadable("no length".into()))?;
    let channels = p.channels.map(|c| c.count() as u16).unwrap_or(2);
    Ok(Side { path: path.to_path_buf(), secs: frames as f64 / rate as f64, rate, channels })
}

/// Where a new side is recorded: the temporary folder, a new name for every side.
pub fn new_path(dir: &Path, stamp: u64) -> PathBuf {
    dir.join(format!("PsyAudio side {stamp}.wav"))
}

/// A side file PsyAudio recorded itself (in `dir`, named by [`new_path`]).
pub fn is_own(dir: &Path, p: &Path) -> bool {
    p.parent() == Some(dir) && p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("PsyAudio side ") && n.ends_with(".wav"))
}

/// A recorded side the user does not keep goes to the recycle bin, so a mistake can be undone;
/// only PsyAudio's own side files are taken. Tests delete directly, leaving the bin alone.
pub fn discard(dir: &Path, p: &Path) -> Result<(), String> {
    if !is_own(dir, p) {
        return Err(format!("not a recorded side: {}", p.display()));
    }
    #[cfg(test)]
    return std::fs::remove_file(p).map_err(|e| e.to_string());
    #[cfg(not(test))]
    trash::delete(p).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vinyl::raw::RawWriter;
    use symphonia::core::codecs::{CODEC_TYPE_AAC, CODEC_TYPE_FLAC, CODEC_TYPE_MP3, CODEC_TYPE_PCM_S24LE, CODEC_TYPE_VORBIS};

    fn temp(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("psyaudio-side-{}-{name}", std::process::id()))
    }

    #[test]
    fn a_wav_recorded_elsewhere_becomes_a_side_with_its_length() {
        let path = temp("a.wav");
        let mut w = RawWriter::create(&path, 2, 1000).unwrap();
        w.write(&vec![0.1; 2 * 2500]).unwrap();
        w.finish().unwrap();
        let s = from_file(&path).unwrap();
        assert_eq!((s.rate, s.channels), (1000, 2));
        assert!((s.secs - 2.5).abs() < 1e-9);
    }

    #[test]
    fn a_file_that_is_no_audio_is_refused() {
        let path = temp("notes.wav");
        std::fs::write(&path, b"not a recording").unwrap();
        assert!(matches!(from_file(&path), Err(SideError::Unreadable(_))));
        assert!(matches!(from_file(&temp("missing.flac")), Err(SideError::Unreadable(_))));
    }

    #[test]
    fn only_lossless_codecs_make_a_side() {
        assert!(is_lossless(CODEC_TYPE_FLAC));
        assert!(is_lossless(CODEC_TYPE_PCM_S24LE));
        assert!(!is_lossless(CODEC_TYPE_MP3));
        assert!(!is_lossless(CODEC_TYPE_AAC));
        assert!(!is_lossless(CODEC_TYPE_VORBIS));
    }

    #[test]
    fn a_new_side_gets_its_own_name_and_only_own_sides_are_discarded() {
        let dir = std::env::temp_dir().join(format!("psyaudio-discard-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let own = new_path(&dir, 42);
        assert_eq!(own, dir.join("PsyAudio side 42.wav"));
        std::fs::write(&own, b"x").unwrap();
        let other = dir.join("Album.wav");
        std::fs::write(&other, b"x").unwrap();
        assert!(discard(&dir, &other).is_err());
        assert!(other.exists());
        assert!(!is_own(&dir, &dir.join("PsyAudio side 42.flac")));
        assert!(!is_own(Path::new("/home/user/tmp"), &own));
        discard(&dir, &own).unwrap();
        assert!(!own.exists());
    }
}

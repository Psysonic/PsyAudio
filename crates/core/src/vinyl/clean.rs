//! Cleaning a side: FFmpeg removes clicks (`adeclick`) and lowers the hiss (`afftdn`, tuned for
//! records). One strength stands for both; each can also be set on its own. A stretch of the
//! side is written cleaned (or as it is) into a WAV for listening and for saving a track.

use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};

/// The strength chosen for a side.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub enum Strength {
    Off,
    Mild,
    Medium,
    Strong,
}

/// What the cleaning does: clicks removed (0 off, 1 light to 3 strong) and the hiss lowered by
/// this many dB (0 off).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct Clean {
    pub declick: u8,
    pub denoise_db: u8,
}

/// Highest noise reduction offered.
pub const MAX_DENOISE_DB: u8 = 30;

impl Clean {
    pub const OFF: Clean = Clean { declick: 0, denoise_db: 0 };

    pub fn from_strength(s: Strength) -> Clean {
        match s {
            Strength::Off => Clean::OFF,
            Strength::Mild => Clean { declick: 1, denoise_db: 6 },
            Strength::Medium => Clean { declick: 2, denoise_db: 12 },
            Strength::Strong => Clean { declick: 3, denoise_db: 20 },
        }
    }

    pub fn is_off(&self) -> bool {
        self.declick == 0 && self.denoise_db == 0
    }
}

/// The FFmpeg filter chain, `None` when nothing is cleaned. A lower `adeclick` threshold finds
/// more clicks; `afftdn` with the vinyl noise type follows the noise as it changes (`tn`).
pub fn filter(c: Clean) -> Option<String> {
    let mut parts = Vec::new();
    let threshold = match c.declick {
        0 => None,
        1 => Some("4"),
        2 => Some("2"),
        _ => Some("1.5"),
    };
    if let Some(t) = threshold {
        parts.push(format!("adeclick=t={t}"));
    }
    if c.denoise_db > 0 {
        parts.push(format!("afftdn=nr={}:nt=v:tn=1", c.denoise_db.min(MAX_DENOISE_DB)));
    }
    (!parts.is_empty()).then(|| parts.join(","))
}

/// The FFmpeg arguments that write seconds `from` to `to` of `side` as a 24-bit WAV, cleaned
/// with `filter` when there is one.
pub fn extract_args(side: &Path, from: f64, to: f64, filter: Option<&str>, out: &Path) -> Vec<String> {
    let mut a: Vec<String> = ["-hide_banner", "-nostdin", "-loglevel", "error", "-y"].iter().map(|s| s.to_string()).collect();
    a.extend(["-ss".into(), format!("{:.6}", from.max(0.0)), "-to".into(), format!("{:.6}", to.max(from))]);
    a.extend(["-i".into(), side.to_string_lossy().into_owned()]);
    if let Some(f) = filter {
        a.extend(["-af".into(), f.to_string()]);
    }
    a.extend(["-map_metadata".into(), "-1".into(), "-c:a".into(), "pcm_s24le".into(), out.to_string_lossy().into_owned()]);
    a
}

/// Writes seconds `from` to `to` of `side` into `out` (see [`extract_args`]); stops FFmpeg when
/// `cancel` is set.
pub fn extract(ffmpeg: &Path, side: &Path, from: f64, to: f64, filter: Option<&str>, out: &Path, cancel: &AtomicBool) -> Result<(), String> {
    let mut cmd = Command::new(ffmpeg);
    cmd.args(extract_args(side, from, to, filter, out)).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::piped());
    crate::audio::hidden(&mut cmd);
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            if status.success() {
                return Ok(());
            }
            let mut why = String::new();
            if let Some(mut err) = child.stderr.take() {
                use std::io::Read;
                let _ = err.read_to_string(&mut why);
            }
            return Err(why.trim().to_string());
        }
        if cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = std::fs::remove_file(out);
            return Err("cancelled".into());
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vinyl::fixtures::{self, side, track, Aging, CLEAN};
    use crate::vinyl::wave;

    #[test]
    fn every_strength_has_its_filter() {
        assert_eq!(filter(Clean::from_strength(Strength::Off)), None);
        assert_eq!(filter(Clean::from_strength(Strength::Mild)).unwrap(), "adeclick=t=4,afftdn=nr=6:nt=v:tn=1");
        assert_eq!(filter(Clean::from_strength(Strength::Medium)).unwrap(), "adeclick=t=2,afftdn=nr=12:nt=v:tn=1");
        assert_eq!(filter(Clean::from_strength(Strength::Strong)).unwrap(), "adeclick=t=1.5,afftdn=nr=20:nt=v:tn=1");
    }

    #[test]
    fn clicks_and_hiss_can_be_cleaned_alone() {
        assert_eq!(filter(Clean { declick: 2, denoise_db: 0 }).unwrap(), "adeclick=t=2");
        assert_eq!(filter(Clean { declick: 0, denoise_db: 99 }).unwrap(), "afftdn=nr=30:nt=v:tn=1");
        assert!(Clean::OFF.is_off());
    }

    #[test]
    fn the_strength_comes_from_the_window_as_a_word() {
        let s: Strength = serde_json::from_str("\"medium\"").unwrap();
        assert_eq!(s, Strength::Medium);
        let c: Clean = serde_json::from_str(r#"{"declick":1,"denoise_db":9}"#).unwrap();
        assert_eq!(c, Clean { declick: 1, denoise_db: 9 });
    }

    #[test]
    fn the_stretch_is_cut_with_the_filter_in_between() {
        let a = extract_args(Path::new("side.wav"), 61.5, 90.25, Some("adeclick=t=2"), Path::new("out.wav"));
        let at = |k: &str| a.iter().position(|x| x == k).unwrap();
        assert_eq!(a[at("-ss") + 1], "61.500000");
        assert_eq!(a[at("-to") + 1], "90.250000");
        assert!(at("-ss") < at("-i"), "seek before the input");
        assert_eq!(a[at("-af") + 1], "adeclick=t=2");
        assert_eq!(a.last().unwrap(), "out.wav");
        assert!(!extract_args(Path::new("s.wav"), 0.0, 1.0, None, Path::new("o.wav")).contains(&"-af".to_string()));
    }

    fn wav(dir: &Path, samples: &[f32]) -> std::path::PathBuf {
        let p = dir.join("side.wav");
        let spec = hound::WavSpec { channels: 2, sample_rate: fixtures::RATE, bits_per_sample: 24, sample_format: hound::SampleFormat::Int };
        let mut w = hound::WavWriter::create(&p, spec).unwrap();
        for s in samples {
            w.write_sample((s.clamp(-1.0, 1.0) * 8_388_607.0) as i32).unwrap();
        }
        w.finalize().unwrap();
        p
    }

    /// Runs the real FFmpeg on a crackling side: the cleaned stretch has its length and at most
    /// half the clicks (measured: 91 before, 34 after on the strongest setting at the test sides'
    /// low sample rate). Skipped where no FFmpeg is installed.
    #[test]
    fn ffmpeg_removes_most_clicks_of_a_crackling_side() {
        let Some(ff) = crate::audio::find_tool("", "ffmpeg") else { return };
        let dir = std::env::temp_dir().join(format!("psyaudio-clean-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let s = side(&[track(20.0)], 2.0, Aging { crackle_per_s: 8.0, hiss_db: Some(-45.0), ..CLEAN });
        let src = wav(&dir, &s.samples);
        let count = |p: &Path| wave::read(p).unwrap().clicks.iter().map(|c| *c as u32).sum::<u32>();
        let raw = dir.join("raw.wav");
        extract(&ff, &src, 4.0, 14.0, None, &raw, &AtomicBool::new(false)).unwrap();
        let cleaned = dir.join("clean.wav");
        let f = filter(Clean::from_strength(Strength::Strong)).unwrap();
        extract(&ff, &src, 4.0, 14.0, Some(&f), &cleaned, &AtomicBool::new(false)).unwrap();
        let w = wave::read(&cleaned).unwrap();
        assert!((w.secs - 10.0).abs() < 0.05, "{} s", w.secs);
        let (before, after) = (count(&raw), count(&cleaned));
        assert!(before >= 40, "{before} clicks before");
        assert!(after * 2 <= before, "{before} clicks before, {after} after");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

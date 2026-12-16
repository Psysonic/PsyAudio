//! Albums split by a whole converter run.

use super::album::tests::{album, sweep};
use super::{read, Album};
use crate::audio::{self, PcmFormat};
use crate::convert::{plan_from_settings, start, Job, Msg, Plan};
use crate::dsp::Effect;
use crate::encode::Codec;
use crate::ffmpeg::FfmpegSet;
use crate::settings::{OutputMode, Settings};
use crate::tags;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::sync::{mpsc::channel, Arc};

fn plan(dir: &Path, codec: Codec, effects: Vec<Effect>, ff: Option<&Path>) -> Plan {
    let s = Settings {
        output_mode: OutputMode::SingleFolder,
        output_folder: dir.join("out").to_string_lossy().into_owned(),
        name_scheme: vec!["filename".into()],
        effects,
        threads: 3,
        ..Settings::default()
    };
    let set = ff.map(FfmpegSet::only).unwrap_or_default();
    plan_from_settings(&s, codec, set)
}

fn jobs(a: &Album, keep: bool) -> Vec<Job> {
    (0..a.tracks.len()).filter_map(|i| a.job(i, i, None, keep)).collect()
}

/// The written files in track order, or the first error.
fn run(plan: Plan, jobs: Vec<Job>) -> Result<Vec<PathBuf>, String> {
    let (tx, rx) = channel();
    let mut out = vec![PathBuf::new(); jobs.len()];
    start(plan, jobs, Arc::new(AtomicBool::new(false)), tx);
    for msg in rx {
        match msg {
            Msg::Done { id, outputs, .. } => out[id] = outputs[0].clone(),
            Msg::Failed(_, e) | Msg::Skipped(_, e) => return Err(e),
            Msg::Finished => break,
            _ => {}
        }
    }
    Ok(out)
}

fn names(files: &[PathBuf]) -> Vec<String> {
    files.iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect()
}

fn pcm(p: &Path, ff: Option<&Path>) -> audio::Audio {
    audio::decode(p, ff, &AtomicBool::new(false), &|_| {}).unwrap()
}

/// Kept as WAV the tracks are the album again, bit by bit; effects stay out and the source stays
/// where it is, even with "delete source file".
#[test]
fn a_wav_album_is_split_bit_for_bit() {
    let (d, cue) = album("keep-wav");
    let a = read(&cue).unwrap().albums.remove(0);
    let effects = vec![Effect::Fade { in_ms: 500, out_ms: 500 }, Effect::DeleteSource];
    let files = run(plan(&d, Codec::Opus, effects, None), jobs(&a, true)).unwrap();
    assert_eq!(names(&files), ["01 - One.wav", "02 - Two.wav", "03 - What.wav"]);
    let joined: Vec<f32> = files.iter().flat_map(|f| pcm(f, None).data).collect();
    assert_eq!(joined, pcm(&a.audio, None).data);
    assert_eq!(pcm(&files[0], None).frames(), 187 * 588);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn an_mp3_album_keeps_its_sound_and_gets_tags_and_cover() {
    let Some(ff) = audio::find_tool("", "ffmpeg") else { return };
    let (d, cue) = album("keep-mp3");
    assert!(Command::new(&ff).args(["-v", "error", "-i"]).arg(d.join("Album.wav")).args(["-b:a", "192k"]).arg(d.join("Album.mp3")).status().unwrap().success());
    std::fs::remove_file(d.join("Album.wav")).unwrap();
    std::fs::write(d.join("cover.png"), b"\x89PNG\r\n\x1a\nrest").unwrap();
    let a = read(&cue).unwrap().albums.remove(0);
    assert!(a.lossy());
    let files = run(plan(&d, Codec::Flac, vec![], Some(&ff)), jobs(&a, true)).unwrap();
    assert_eq!(names(&files), ["01 - One.mp3", "02 - Two.mp3", "03 - What.mp3"]);
    let (t, info) = tags::read(&files[1]);
    assert_eq!((t.get("title"), t.get("artist"), t.get("album artist"), t.get("track"), t.get("track_total")), ("Two", "Guest", "Band", "2", "3"));
    assert_eq!(t.art.len(), 1);
    // the tag reader rounds it from size and length
    assert!(info.bitrate.is_some_and(|b| b.abs_diff(192) <= 2), "{:?}", info.bitrate);
    assert!((info.seconds - a.seconds(1)).abs() < 0.1, "{} for {}", info.seconds, a.seconds(1));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn converted_tracks_are_cut_exactly() {
    let Some(ff) = audio::find_tool("", "ffmpeg") else { return };
    let (d, cue) = album("convert");
    let a = read(&cue).unwrap().albums.remove(0);
    for codec in [Codec::Opus, Codec::Flac] {
        let files = run(plan(&d, codec, vec![], Some(&ff)), jobs(&a, false)).unwrap();
        for (i, f) in files.iter().enumerate() {
            let got = pcm(f, Some(&ff)).seconds();
            assert!((got - a.seconds(i)).abs() < 0.001, "{codec:?} track {i}: {got} for {}", a.seconds(i));
            assert_eq!(tags::read(f).0.get("album"), "Album");
        }
    }
    let _ = std::fs::remove_dir_all(&d);
}

/// Tools that write into the source would give the whole album the tags of one track.
#[test]
fn tools_that_write_into_the_source_refuse_a_track() {
    let (d, cue) = album("tools");
    let a = read(&cue).unwrap().albums.remove(0);
    let before = std::fs::read(&a.audio).unwrap();
    for codec in [Codec::TagUpdate, Codec::TagFromFilename, Codec::ReplayGainOnly] {
        assert!(run(plan(&d, codec, vec![], None), jobs(&a, false)).is_err(), "{codec:?}");
    }
    assert_eq!(std::fs::read(&a.audio).unwrap(), before);
    let _ = std::fs::remove_dir_all(&d);
}

/// "Files already exist" asks about the tracks, not about the whole file.
#[test]
fn existing_tracks_are_found_before_the_run() {
    let (d, cue) = album("existing");
    let a = read(&cue).unwrap().albums.remove(0);
    let p = plan(&d, Codec::Opus, vec![], None);
    std::fs::create_dir_all(d.join("out")).unwrap();
    audio::write_wav(&d.join("out").join("02 - Two.wav"), &sweep(1.0), PcmFormat::S16).unwrap();
    let found = crate::files::existing_outputs(&p, &jobs(&a, true), &Default::default());
    assert_eq!(names(&found), ["02 - Two.wav"]);
    let _ = std::fs::remove_dir_all(&d);
}

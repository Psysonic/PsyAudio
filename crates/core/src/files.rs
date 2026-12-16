//! The file list: folders expanded to audio files, and outputs that already exist.

use crate::audio;
use crate::convert::{Job, Plan};
use crate::cue::{self, Album};
use crate::tags::{self, Info, Tags};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// Files and folders as dropped or picked, each with its root folder: a folder becomes its
/// audio files (sorted per folder, each folder walked once even through a junction that loops
/// back) with the folder as root unless `root` is given; other files keep `root`.
pub fn expand_paths(paths: &[PathBuf], root: Option<&Path>) -> Vec<(PathBuf, Option<PathBuf>)> {
    let mut found = Vec::new();
    for p in paths {
        if p.is_dir() {
            let mut seen = HashSet::new();
            let mut stack = vec![p.clone()];
            while let Some(d) = stack.pop() {
                if !seen.insert(std::fs::canonicalize(&d).unwrap_or_else(|_| d.clone())) {
                    continue;
                }
                if let Ok(rd) = std::fs::read_dir(&d) {
                    let mut entries: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
                    entries.sort();
                    for e in entries {
                        if e.is_dir() {
                            stack.push(e);
                        } else if audio::is_audio_file(&e) {
                            found.push((e, Some(root.map(Path::to_path_buf).unwrap_or_else(|| p.clone()))));
                        }
                    }
                }
            }
        } else if audio::is_audio_file(p) {
            found.push((p.clone(), root.map(Path::to_path_buf)));
        }
    }
    found
}

/// A file for the converter's list.
pub struct Added {
    pub path: PathBuf,
    pub root: Option<PathBuf>,
    /// The tracks a CUE file beside it finds in it.
    pub album: Option<Album>,
}

/// [`expand_paths`] for the converter's list: a CUE file stands for its audio files, and an
/// audio file with a matching CUE file beside it comes with its tracks. Also returns what was
/// wrong with a CUE file that was opened itself.
pub fn add_paths(paths: &[PathBuf], root: Option<&Path>) -> (Vec<Added>, Vec<String>) {
    let mut albums: HashMap<PathBuf, Album> = HashMap::new();
    let mut files = Vec::new();
    let mut problems = Vec::new();
    for p in paths {
        if !cue::is_cue_file(p) {
            files.extend(expand_paths(std::slice::from_ref(p), root));
            continue;
        }
        match cue::read(p) {
            Ok(read) => {
                for album in read.albums {
                    files.push((album.audio.clone(), root.map(Path::to_path_buf)));
                    albums.insert(album.audio.clone(), album);
                }
                files.extend(read.single.into_iter().map(|p| (p, root.map(Path::to_path_buf))));
            }
            Err(e) => problems.push(e.text()),
        }
    }
    let mut seen_dirs = HashSet::new();
    let mut seen_files = HashSet::new();
    files.retain(|(p, _)| seen_files.insert(p.clone()));
    for (p, _) in &files {
        let dir = p.parent().map(Path::to_path_buf).unwrap_or_default();
        if seen_dirs.insert(dir.clone()) {
            for album in cue::in_folder(&dir) {
                // a CUE file opened by hand goes before another one in the folder
                albums.entry(album.audio.clone()).or_insert(album);
            }
        }
    }
    let added = files.into_iter().map(|(path, root)| Added { album: albums.remove(&path), path, root }).collect();
    (added, problems)
}

/// The outputs of a run that already exist, for the question "overwrite?". Tags are only read
/// when the names are built from them (not for a batch with its folder structure, nor for "keep
/// path"); tags already loaded for the list (`known`) are reused.
pub fn existing_outputs(plan: &Plan, jobs: &[Job], known: &HashMap<PathBuf, (Tags, Info)>) -> Vec<PathBuf> {
    let need_tags = plan.names_need_tags();
    let mut existing = Vec::new();
    let positions = crate::convert::folder_positions(jobs.iter().map(Job::path));
    for j in jobs {
        let plan = &*plan.for_job(j);
        let codecs = plan.outputs();
        if codecs.is_empty() {
            continue;
        }
        let (t, i) = match (known.get(&j.src), &j.tags) {
            (_, Some(t)) => (t.clone(), Info::default()),
            (Some(x), None) => x.clone(),
            (None, None) if need_tags => tags::read(&j.src),
            (None, None) => (Tags::default(), Info::default()),
        };
        for c in codecs {
            let d = plan.destination(j.path(), j.root.as_deref(), &t, &i, c, crate::convert::position_of(&positions, j.path()));
            if d.exists() {
                existing.push(d);
            }
        }
    }
    existing
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn an_album_comes_with_its_tracks_however_it_is_opened() {
        let (dir, cue) = crate::cue::album_for_tests("opened");
        let audio = dir.join("Album.wav");
        for open in [&cue, &audio, &dir] {
            let (added, problems) = add_paths(std::slice::from_ref(open), None);
            assert!(problems.is_empty());
            assert_eq!(added.len(), 1, "{open:?}");
            assert_eq!(added[0].path, audio);
            assert_eq!(added[0].album.as_ref().map(|a| a.tracks.len()), Some(3), "{open:?}");
        }
        // both at once are still one album
        assert_eq!(add_paths(&[cue.clone(), audio.clone()], None).0.len(), 1);
        std::fs::remove_file(&audio).unwrap();
        let (added, problems) = add_paths(&[cue], None);
        assert!(added.is_empty());
        assert_eq!(problems.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn folders_expand_sorted_and_only_audio() {
        let dir = std::env::temp_dir().join(format!("psyaudio-expand-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("c")).unwrap();
        for f in ["b.flac", "a.mp3", "x.txt", "c/d.wav"] {
            std::fs::write(dir.join(f), b"").unwrap();
        }
        let got = expand_paths(std::slice::from_ref(&dir), None);
        let want: Vec<(PathBuf, Option<PathBuf>)> = ["a.mp3", "b.flac", "c/d.wav"].iter().map(|f| (dir.join(f), Some(dir.clone()))).collect();
        assert_eq!(got, want);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

//! The converter list: adding files and folders, reading their tags in the background.

use psyaudio_core::cue::Album;
use psyaudio_core::encode::Codec;
use psyaudio_core::{audio, files, tags};
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use tauri::ipc::Channel;

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Serialize)]
pub struct FileEntry {
    id: u64,
    path: String,
    root: Option<String>,
    size: u64,
    /// The tracks a CUE file finds in this file.
    album: Option<AlbumEntry>,
}

/// An album kept as one file.
#[derive(Serialize)]
pub struct AlbumEntry {
    sheet: String,
    /// The format its tracks can stay in without losing quality.
    keep: Option<Codec>,
    /// Converting its tracks costs quality.
    lossy: bool,
    tracks: Vec<TrackEntry>,
}

#[derive(Serialize)]
pub struct TrackEntry {
    id: u64,
    path: String,
    size: u64,
    tags: BTreeMap<String, String>,
    info: tags::Info,
    cover: bool,
}

/// What was added, and what was wrong with a CUE file.
#[derive(Serialize)]
pub struct AddedFiles {
    files: Vec<FileEntry>,
    problems: Vec<String>,
}

fn next_id() -> u64 {
    NEXT_ID.fetch_add(1, Ordering::Relaxed)
}

fn album_entry(a: &Album, size: u64) -> AlbumEntry {
    let tracks = (0..a.tracks.len())
        .map(|i| {
            let t = a.tags(i);
            let seconds = a.seconds(i);
            TrackEntry {
                id: next_id(),
                path: a.track_path(i).to_string_lossy().into_owned(),
                // its share of the file
                size: if a.info.seconds > 0.0 { (size as f64 * seconds / a.info.seconds) as u64 } else { 0 },
                cover: !t.art.is_empty(),
                tags: t.fields,
                info: tags::Info { seconds, ..a.info.clone() },
            }
        })
        .collect();
    AlbumEntry { sheet: a.sheet.to_string_lossy().into_owned(), keep: a.keep_codec(), lossy: a.lossy(), tracks }
}

#[derive(Clone, Serialize)]
pub struct FileInfo {
    id: u64,
    tags: BTreeMap<String, String>,
    info: tags::Info,
    cover: bool,
}

/// Files, folders and CUE files → audio files with their root folder, albums with their tracks.
#[tauri::command]
pub async fn add_paths(paths: Vec<String>, root: Option<String>) -> Result<AddedFiles, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
        let (added, problems) = files::add_paths(&paths, root.map(PathBuf::from).as_deref());
        let files = added
            .into_iter()
            .map(|f| {
                let size = std::fs::metadata(&f.path).map(|m| m.len()).unwrap_or(0);
                FileEntry {
                    id: next_id(),
                    size,
                    path: f.path.to_string_lossy().into_owned(),
                    root: f.root.map(|r| r.to_string_lossy().into_owned()),
                    album: f.album.map(|a| album_entry(&a, size)),
                }
            })
            .collect();
        AddedFiles { files, problems }
    })
    .await
    .map_err(|e| e.to_string())
}

/// Reads tags and length of each file on a worker thread; each file reports on its own.
#[tauri::command]
pub fn read_file_info(items: Vec<(u64, String)>, on: Channel<FileInfo>) {
    std::thread::spawn(move || {
        for (id, path) in items {
            let (t, info) = tags::read(Path::new(&path));
            let cover = !t.art.is_empty();
            if on.send(FileInfo { id, tags: t.fields, info, cover }).is_err() {
                break;
            }
        }
    });
}

fn open_in_file_manager(dir: &Path) {
    let _ = audio::open_external(dir.as_os_str());
}

/// Opens the folder a file lies in (Explorer, the desktop's file manager, Finder).
#[tauri::command]
pub fn reveal_folder(path: String) {
    if let Some(dir) = Path::new(&path).parent() {
        open_in_file_manager(dir);
    }
}

/// Opens the folder a file lies in with the file selected (Explorer, the desktop's file
/// manager over D-Bus, Finder).
#[tauri::command]
pub fn reveal_file(app: tauri::AppHandle, path: String) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    app.opener().reveal_item_in_dir(&path).map_err(|e| e.to_string())
}

/// Opens a folder, creating it first (the converter's target folder may not exist yet).
#[tauri::command]
pub fn open_folder(path: String) -> Result<(), String> {
    let dir = Path::new(&path);
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    open_in_file_manager(dir);
    Ok(())
}

/// The extensions PsyAudio reads, for the file dialog.
#[tauri::command]
pub fn input_extensions() -> Vec<&'static str> {
    audio::INPUT_EXTENSIONS.to_vec()
}

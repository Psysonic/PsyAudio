//! Where a rip writes, so that no rip overwrites another: two rips running at once into the same
//! album folder share it while their files have different names (two discs of one album in two
//! drives), and get folders of their own when a file would be written twice (the same disc twice).
//! The log, the CUE file and the folder image never silently replace a file that is already there.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// One running rip: its album folder and the names of the files it writes there.
struct Held {
    id: u64,
    folder: PathBuf,
    files: Vec<String>,
}

/// The running rips.
static IN_USE: Mutex<Vec<Held>> = Mutex::new(Vec::new());
static NEXT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

fn key(p: &Path) -> String {
    let s = p.to_string_lossy().replace('/', "\\");
    if cfg!(windows) {
        s.to_lowercase()
    } else {
        s
    }
}

/// `folder` with " (n)" after its name.
fn numbered(folder: &Path, n: u32) -> PathBuf {
    let name = folder.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    folder.with_file_name(format!("{name} ({n})"))
}

/// The album folder a running rip holds; released when dropped (also when the rip panics).
#[derive(Debug)]
pub struct FolderClaim {
    id: u64,
    folder: PathBuf,
}

impl FolderClaim {
    /// The folder the rip writes into.
    pub fn folder(&self) -> &Path {
        &self.folder
    }
}

impl Drop for FolderClaim {
    fn drop(&mut self) {
        let mut in_use = IN_USE.lock().unwrap_or_else(|e| e.into_inner());
        in_use.retain(|h| h.id != self.id);
    }
}

/// Claims `wanted` for a rip that writes `files` (file names) there. The rip shares the folder
/// with other running rips as long as none of them writes a file of the same name; otherwise it
/// gets "<folder> (2)" (or the next number) instead: one no other rip holds and that does not
/// exist yet.
pub fn claim(wanted: &Path, files: &[String]) -> FolderClaim {
    let mut in_use = IN_USE.lock().unwrap_or_else(|e| e.into_inner());
    let names: Vec<String> = files.iter().map(|f| key(Path::new(f))).collect();
    let same = |h: &Held, p: &Path| key(&h.folder) == key(p);
    let clash = in_use.iter().any(|h| same(h, wanted) && h.files.iter().any(|f| names.contains(f)));
    let mut folder = wanted.to_path_buf();
    if clash {
        let mut n = 2;
        loop {
            folder = numbered(wanted, n);
            if !in_use.iter().any(|h| same(h, &folder)) && !folder.exists() {
                break;
            }
            n += 1;
        }
    }
    let id = NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    in_use.push(Held { id, folder: folder.clone(), files: names });
    FolderClaim { id, folder }
}

/// Writes `bytes` to `path` without replacing another file: an existing file with the same
/// content stays as it is, a different one is kept and the new file gets " (2)" (or the next
/// number) before its extension. Returns where the content is now.
pub fn write_beside(path: &Path, bytes: &[u8]) -> std::io::Result<PathBuf> {
    let mut target = path.to_path_buf();
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let ext = path.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    let mut n = 2;
    while target.exists() {
        if std::fs::read(&target).is_ok_and(|old| old == bytes) {
            return Ok(target);
        }
        target = path.with_file_name(format!("{stem} ({n}){ext}"));
        n += 1;
    }
    std::fs::write(&target, bytes)?;
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("psyaudio-ripfolder-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn names(n: &[&str]) -> Vec<String> {
        n.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn two_discs_of_one_album_share_its_folder() {
        let d = dir("discs");
        let album = d.join("Band").join("Album");
        let one = claim(&album, &names(&["01-1 Song.flac", "02-1 Song.flac"]));
        let two = claim(&album, &names(&["01-2 Song.flac", "02-2 Song.flac"]));
        assert_eq!(one.folder(), album);
        assert_eq!(two.folder(), album, "no file is written twice, so both discs go into the album folder");
        let again = claim(&album, &names(&["02-2 Song.flac"]));
        assert_eq!(again.folder(), d.join("Band").join("Album (2)"), "the same disc twice gets a folder of its own");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn two_rips_into_one_album_folder_get_two_folders() {
        let d = dir("claim");
        let album = d.join("Band").join("Album");
        let files = names(&["01 Song.flac"]);
        let first = claim(&album, &files);
        let second = claim(&album, &files);
        assert_eq!(first.folder(), album);
        assert_eq!(second.folder(), d.join("Band").join("Album (2)"));
        let third = claim(&album, &files);
        assert_eq!(third.folder(), d.join("Band").join("Album (3)"));
        drop(first);
        assert_eq!(claim(&album, &files).folder(), album, "a finished rip frees its folder");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_second_folder_skips_one_left_by_an_earlier_rip() {
        let d = dir("skip");
        let album = d.join("Album");
        std::fs::create_dir_all(d.join("Album (2)")).unwrap();
        let _first = claim(&album, &names(&["a.flac"]));
        assert_eq!(claim(&album, &names(&["a.flac"])).folder(), d.join("Album (3)"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn folder_names_compare_like_the_file_system() {
        let d = dir("case");
        let _first = claim(&d.join("Album"), &names(&["a.flac"]));
        let other = claim(&d.join(if cfg!(windows) { "ALBUM" } else { "Album" }), &names(&[if cfg!(windows) { "A.FLAC" } else { "a.flac" }]));
        assert_eq!(other.folder().file_name().unwrap(), if cfg!(windows) { "ALBUM (2)" } else { "Album (2)" });
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn side_files_never_replace_another_file() {
        let d = dir("beside");
        let log = d.join("Album.log");
        assert_eq!(write_beside(&log, b"first rip").unwrap(), log);
        assert_eq!(write_beside(&log, b"first rip").unwrap(), log, "the same content is not written twice");
        assert_eq!(write_beside(&log, b"second rip").unwrap(), d.join("Album (2).log"));
        assert_eq!(std::fs::read(&log).unwrap(), b"first rip", "the earlier log is kept");
        assert_eq!(write_beside(&log, b"third rip").unwrap(), d.join("Album (3).log"));
        let _ = std::fs::remove_dir_all(&d);
    }
}

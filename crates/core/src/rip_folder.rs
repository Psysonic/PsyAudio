//! Where a rip writes, so that no rip overwrites another: two rips running at once into the same
//! album folder (two discs of one album in two drives) get folders of their own, and the log, the
//! CUE file and the folder image never silently replace a file that is already there.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// The album folders running rips write into.
static IN_USE: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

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
        let k = key(&self.folder);
        if let Some(i) = in_use.iter().position(|p| key(p) == k) {
            in_use.remove(i);
        }
    }
}

/// Claims `wanted` for a rip. When another running rip writes there, the rip gets
/// "<folder> (2)" (or the next number) instead: one no other rip holds and that does not exist yet.
pub fn claim(wanted: &Path) -> FolderClaim {
    let mut in_use = IN_USE.lock().unwrap_or_else(|e| e.into_inner());
    let taken = |p: &Path, in_use: &[PathBuf]| in_use.iter().any(|q| key(q) == key(p));
    let mut folder = wanted.to_path_buf();
    if taken(&folder, &in_use) {
        let mut n = 2;
        loop {
            folder = numbered(wanted, n);
            if !taken(&folder, &in_use) && !folder.exists() {
                break;
            }
            n += 1;
        }
    }
    in_use.push(folder.clone());
    FolderClaim { folder }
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

    #[test]
    fn two_rips_into_one_album_folder_get_two_folders() {
        let d = dir("claim");
        let album = d.join("Band").join("Album");
        let first = claim(&album);
        let second = claim(&album);
        assert_eq!(first.folder(), album);
        assert_eq!(second.folder(), d.join("Band").join("Album (2)"));
        let third = claim(&album);
        assert_eq!(third.folder(), d.join("Band").join("Album (3)"));
        drop(first);
        assert_eq!(claim(&album).folder(), album, "a finished rip frees its folder");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_second_folder_skips_one_left_by_an_earlier_rip() {
        let d = dir("skip");
        let album = d.join("Album");
        std::fs::create_dir_all(d.join("Album (2)")).unwrap();
        let _first = claim(&album);
        assert_eq!(claim(&album).folder(), d.join("Album (3)"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn folder_names_compare_like_the_file_system() {
        let d = dir("case");
        let _first = claim(&d.join("Album"));
        let other = claim(&d.join(if cfg!(windows) { "ALBUM" } else { "Album" }));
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

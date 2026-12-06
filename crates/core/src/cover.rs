//! Cover pictures for a rip: the one chosen by hand, checked before it is used, and the name of
//! the picture file saved next to the tracks.

use crate::i18n::{t, tf};
use crate::settings::FolderArt;
use std::path::Path;

/// A larger picture is refused: it would be copied into every track.
pub const MAX_BYTES: usize = 16 * 1024 * 1024;

/// The picture formats every tag format PsyAudio writes can hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageKind {
    Jpeg,
    Png,
}

impl ImageKind {
    /// From the file's first bytes, not from its name.
    pub fn detect(data: &[u8]) -> Option<ImageKind> {
        if data.starts_with(&[0xFF, 0xD8, 0xFF]) {
            Some(ImageKind::Jpeg)
        } else if data.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
            Some(ImageKind::Png)
        } else {
            None
        }
    }

    pub fn mime(self) -> &'static str {
        match self {
            ImageKind::Jpeg => "image/jpeg",
            ImageKind::Png => "image/png",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            ImageKind::Jpeg => "jpg",
            ImageKind::Png => "png",
        }
    }
}

/// Whether a dropped or chosen file is offered as a cover, judged by its name.
pub fn looks_like_picture(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| ["jpg", "jpeg", "jfif", "png"].iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// Checks the bytes of a picture chosen as cover.
fn too_large() -> String {
    tf(t("The picture is larger than {mb} MB. Choose a smaller one."), &[("mb", (MAX_BYTES / (1024 * 1024)).to_string())])
}

pub fn check(data: &[u8]) -> Result<ImageKind, String> {
    if data.len() > MAX_BYTES {
        return Err(too_large());
    }
    ImageKind::detect(data).ok_or_else(|| t("This file is not a JPEG or PNG picture. Choose a JPEG or PNG file.").to_string())
}

/// Reads and checks a picture file chosen as cover.
pub fn load(path: &Path) -> Result<(Vec<u8>, ImageKind), String> {
    let size = std::fs::metadata(path).map_err(|_| t("The picture could not be read.").to_string())?.len();
    if size > MAX_BYTES as u64 {
        return Err(too_large());
    }
    let data = std::fs::read(path).map_err(|_| t("The picture could not be read.").to_string())?;
    let kind = check(&data)?;
    Ok((data, kind))
}

/// The name of the picture saved in the album folder: the chosen name with the picture's own
/// extension, so a PNG never ends up in a file called .jpg.
pub fn folder_file_name(name: FolderArt, data: &[u8]) -> String {
    let base = match name {
        FolderArt::Folder => "folder",
        FolderArt::Cover => "cover",
    };
    format!("{base}.{}", ImageKind::detect(data).unwrap_or(ImageKind::Jpeg).extension())
}

/// Which cover a disc gets: the one from MusicBrainz, one chosen by hand, or none.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Choice {
    /// Whatever the lookup finds.
    #[default]
    Lookup,
    Own(Vec<u8>),
    Removed,
}

impl Choice {
    /// The cover the rip writes.
    pub fn effective<'a>(&'a self, looked_up: Option<&'a [u8]>) -> Option<&'a [u8]> {
        match self {
            Choice::Lookup => looked_up,
            Choice::Own(data) => Some(data),
            Choice::Removed => None,
        }
    }

    /// "Remove": a picture chosen by hand gives way to the looked-up one; that one goes entirely.
    pub fn remove(&mut self) {
        *self = match self {
            Choice::Own(_) => Choice::Lookup,
            _ => Choice::Removed,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const JPEG: &[u8] = &[0xFF, 0xD8, 0xFF, 0xE0, 0, 16, b'J', b'F', b'I', b'F'];
    const PNG: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0];

    #[test]
    fn pictures_are_recognised_by_their_content() {
        assert_eq!(check(JPEG), Ok(ImageKind::Jpeg));
        assert_eq!(check(PNG), Ok(ImageKind::Png));
        assert!(check(b"GIF89a....").is_err());
        assert!(check(b"").is_err());
        // a PNG signature cut short is not a PNG
        assert!(check(&PNG[..4]).is_err());
    }

    #[test]
    fn a_picture_too_large_is_refused() {
        let mut big = JPEG.to_vec();
        big.resize(MAX_BYTES + 1, 0);
        assert!(check(&big).is_err());
        big.truncate(MAX_BYTES);
        assert_eq!(check(&big), Ok(ImageKind::Jpeg));
    }

    #[test]
    fn the_folder_picture_keeps_its_own_extension() {
        assert_eq!(folder_file_name(FolderArt::Folder, JPEG), "folder.jpg");
        assert_eq!(folder_file_name(FolderArt::Cover, JPEG), "cover.jpg");
        assert_eq!(folder_file_name(FolderArt::Folder, PNG), "folder.png");
        assert_eq!(folder_file_name(FolderArt::Cover, PNG), "cover.png");
    }

    #[test]
    fn picture_names_are_offered_by_extension() {
        for ok in ["a.jpg", "b.JPEG", "c.png", "d.jfif"] {
            assert!(looks_like_picture(Path::new(ok)), "{ok}");
        }
        for no in ["a.flac", "b.gif", "c", "d.jpg.txt"] {
            assert!(!looks_like_picture(Path::new(no)), "{no}");
        }
    }

    #[test]
    fn an_own_picture_wins_and_removing_steps_back() {
        let found: &[u8] = b"looked up";
        let mut c = Choice::default();
        assert_eq!(c.effective(Some(found)), Some(found));
        assert_eq!(c.effective(None), None);

        c = Choice::Own(b"mine".to_vec());
        assert_eq!(c.effective(Some(found)), Some(&b"mine"[..]));

        c.remove();
        assert_eq!(c, Choice::Lookup, "removing the own picture brings back the looked-up one");
        c.remove();
        assert_eq!(c, Choice::Removed);
        assert_eq!(c.effective(Some(found)), None, "a removed cover stays away when the lookup answers");
        c.remove();
        assert_eq!(c, Choice::Removed);
    }

    #[test]
    fn loading_checks_the_file() {
        let dir = std::env::temp_dir().join(format!("psyaudio-cover-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let good = dir.join("front.png");
        std::fs::write(&good, PNG).unwrap();
        assert_eq!(load(&good).unwrap(), (PNG.to_vec(), ImageKind::Png));
        let wrong = dir.join("front.jpg");
        std::fs::write(&wrong, b"not a picture").unwrap();
        assert!(load(&wrong).is_err());
        assert!(load(&dir.join("missing.jpg")).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

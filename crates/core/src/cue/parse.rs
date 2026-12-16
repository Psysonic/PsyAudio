//! The text of a CUE file.

use super::FRAMES_PER_SECOND;

#[derive(Debug, Default, PartialEq)]
pub struct Sheet {
    pub title: String,
    pub performer: String,
    pub songwriter: String,
    pub genre: String,
    pub date: String,
    pub disc: String,
    pub discs: String,
    pub files: Vec<File>,
}

/// One FILE of the sheet with the tracks that begin in it.
#[derive(Debug, Default, PartialEq)]
pub struct File {
    pub name: String,
    pub tracks: Vec<Track>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Track {
    pub number: u32,
    pub title: String,
    pub performer: String,
    pub songwriter: String,
    pub isrc: String,
    /// INDEX 01 in CD frames from the start of the file.
    pub start: u32,
}

/// The bytes 0x80–0x9F of Windows-1252, where it differs from Latin-1.
const CP1252: [char; 32] = [
    '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š',
    '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
];

/// CUE files name no encoding: a byte order mark decides, then UTF-8 if the bytes are valid,
/// else the Western Windows code page older programs wrote.
pub fn decode(bytes: &[u8]) -> String {
    let utf16 = |rest: &[u8], unit: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = rest.as_chunks::<2>().0.iter().map(|c| unit(*c)).collect();
        String::from_utf16_lossy(&units)
    };
    match bytes {
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        [0xFF, 0xFE, rest @ ..] => utf16(rest, u16::from_le_bytes),
        [0xFE, 0xFF, rest @ ..] => utf16(rest, u16::from_be_bytes),
        _ => match std::str::from_utf8(bytes) {
            Ok(s) => s.to_string(),
            Err(_) => bytes.iter().map(|&b| if (0x80..0xA0).contains(&b) { CP1252[b as usize - 0x80] } else { b as char }).collect(),
        },
    }
}

/// The first word of a line and the rest.
fn word(s: &str) -> (&str, &str) {
    let s = s.trim();
    match s.find(char::is_whitespace) {
        Some(i) => (&s[..i], s[i..].trim()),
        None => (s, ""),
    }
}

/// A value with or without quotes; without them it is the whole rest of the line.
fn value(s: &str) -> String {
    match s.strip_prefix('"') {
        Some(q) => q.rfind('"').map_or(q, |end| &q[..end]).trim().to_string(),
        None => s.trim().to_string(),
    }
}

/// The name in `FILE "name" WAVE`: without quotes the last word is the type.
fn file_name(s: &str) -> String {
    if s.starts_with('"') {
        return value(s);
    }
    s.rsplit_once(char::is_whitespace).map_or(s, |(name, _)| name).trim().to_string()
}

/// `mm:ss:ff` in CD frames (the minutes may pass 99).
fn time(s: &str) -> Option<u32> {
    let mut parts = s.trim().split(':').map(|p| p.parse::<u32>().ok());
    let (m, sec, f) = (parts.next()??, parts.next()??, parts.next()??);
    if parts.next().is_some() || sec > 59 || f >= FRAMES_PER_SECOND {
        return None;
    }
    m.checked_mul(60)?.checked_add(sec)?.checked_mul(FRAMES_PER_SECOND)?.checked_add(f)
}

pub fn parse(text: &str) -> Sheet {
    let mut sheet = Sheet::default();
    // the track whose lines are being read, and whether it is an audio track
    let mut current: Option<(Track, bool)> = None;
    for line in text.lines() {
        let (key, rest) = word(line);
        match key.to_ascii_uppercase().as_str() {
            "FILE" => sheet.files.push(File { name: file_name(rest), tracks: Vec::new() }),
            "TRACK" => {
                let (number, mode) = word(rest);
                current = number.parse().ok().map(|number| (Track { number, ..Track::default() }, mode.eq_ignore_ascii_case("AUDIO")));
            }
            "INDEX" => {
                let (index, at) = word(rest);
                // a track lies in the file its INDEX 01 stands under; its pregap may still belong
                // to the file before
                if let (Ok(1), Some(start), Some((track, true)), Some(file)) = (index.parse::<u32>(), time(at), &mut current, sheet.files.last_mut()) {
                    track.start = start;
                    file.tracks.push(track.clone());
                }
            }
            "TITLE" => *current.as_mut().map_or(&mut sheet.title, |c| &mut c.0.title) = value(rest),
            "PERFORMER" => *current.as_mut().map_or(&mut sheet.performer, |c| &mut c.0.performer) = value(rest),
            "SONGWRITER" => *current.as_mut().map_or(&mut sheet.songwriter, |c| &mut c.0.songwriter) = value(rest),
            "ISRC" => {
                if let Some((track, _)) = &mut current {
                    track.isrc = value(rest);
                }
            }
            "REM" if current.is_none() => {
                let (name, v) = word(rest);
                let slot = match name.to_ascii_uppercase().as_str() {
                    "GENRE" => &mut sheet.genre,
                    "DATE" => &mut sheet.date,
                    "DISCNUMBER" => &mut sheet.disc,
                    "TOTALDISCS" => &mut sheet.discs,
                    _ => continue,
                };
                *slot = value(v);
            }
            _ => {}
        }
    }
    sheet
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALBUM: &str = "REM GENRE Rock\r\nREM DATE 1999\r\nREM DISCNUMBER 2\r\nPERFORMER \"Band\"\r\nTITLE \"Album\"\r\nFILE \"Band - Album.wav\" WAVE\r\n  TRACK 01 AUDIO\r\n    TITLE \"One \"\"live\"\"\"\r\n    PERFORMER \"Band\"\r\n    INDEX 01 00:00:00\r\n  TRACK 02 AUDIO\r\n    TITLE Two words\r\n    PERFORMER \"Guest\"\r\n    ISRC ABCDE9912345\r\n    INDEX 00 03:58:10\r\n    INDEX 01 04:00:37\r\n";

    #[test]
    fn album_and_tracks_are_read() {
        let s = parse(ALBUM);
        assert_eq!((s.performer.as_str(), s.title.as_str(), s.genre.as_str(), s.date.as_str(), s.disc.as_str()), ("Band", "Album", "Rock", "1999", "2"));
        assert_eq!(s.files.len(), 1);
        assert_eq!(s.files[0].name, "Band - Album.wav");
        let t = &s.files[0].tracks;
        assert_eq!((t[0].number, t[0].start), (1, 0));
        assert_eq!((t[1].title.as_str(), t[1].performer.as_str(), t[1].isrc.as_str()), ("Two words", "Guest", "ABCDE9912345"));
        assert_eq!(t[1].start, (4 * 60) * 75 + 37);
    }

    #[test]
    fn a_track_belongs_to_the_file_of_its_first_index() {
        // gaps kept at the end of the file before: INDEX 00 there, INDEX 01 in the next file
        let s = parse("FILE \"1.wav\" WAVE\n TRACK 01 AUDIO\n  INDEX 01 00:00:00\n TRACK 02 AUDIO\n  TITLE \"B\"\n  INDEX 00 03:00:00\nFILE \"2.wav\" WAVE\n  INDEX 01 00:00:00\n");
        assert_eq!(s.files.iter().map(|f| f.tracks.len()).collect::<Vec<_>>(), [1, 1]);
        assert_eq!(s.files[1].tracks[0].title, "B");
    }

    #[test]
    fn data_tracks_and_broken_times_are_left_out() {
        let s = parse("FILE disc image.bin BINARY\n TRACK 01 MODE1/2352\n  INDEX 01 00:00:00\n TRACK 02 AUDIO\n  INDEX 01 00:61:00\n TRACK 03 AUDIO\n  INDEX 01 120:00:74\n");
        assert_eq!(s.files[0].name, "disc image.bin");
        assert_eq!(s.files[0].tracks.iter().map(|t| (t.number, t.start)).collect::<Vec<_>>(), [(3, 120 * 60 * 75 + 74)]);
    }

    #[test]
    fn every_usual_encoding_is_read() {
        let text = "TITLE \"Über – Ä\"";
        let mut utf8 = vec![0xEF, 0xBB, 0xBF];
        utf8.extend(text.as_bytes());
        let mut le = vec![0xFF, 0xFE];
        le.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
        let cp1252 = b"TITLE \"\xDCber \x96 \xC4\"";
        for bytes in [text.as_bytes(), &utf8, &le, cp1252] {
            assert_eq!(parse(&decode(bytes)).title, "Über – Ä");
        }
    }
}

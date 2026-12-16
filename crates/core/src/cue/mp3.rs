//! Cutting an MP3 without encoding it again, exact to the sample.
//!
//! An MP3 is a row of frames of 1152 samples, and a frame needs the ones before it: its data may
//! begin in theirs (the bit reservoir) and its sound overlaps the frame before. Copying just the
//! frames of a track damages its first 50 ms. So the frame before the cut comes along, with a
//! silent frame before it that carries the earlier data it needs, and the info frame at the start
//! says how many samples to skip at both ends: the field encoders use for their own padding and
//! players use to play albums without gaps.

use super::Range;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

/// Samples a decoder is late by; the info frame's delay does not count them.
const DECODER_DELAY: u64 = 529;

const BITRATES_V1: [u32; 15] = [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320];
const BITRATES_V2: [u32; 15] = [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160];

#[derive(Clone, Copy, Debug)]
struct Header {
    bytes: [u8; 4],
    /// MPEG 1, else 2 or 2.5.
    v1: bool,
    rate: u32,
    crc: bool,
    mono: bool,
    len: usize,
}

impl Header {
    fn parse(b: &[u8]) -> Option<Header> {
        let bytes: [u8; 4] = b.get(..4)?.try_into().ok()?;
        // sync, layer III
        if bytes[0] != 0xFF || bytes[1] & 0xE0 != 0xE0 || (bytes[1] >> 1) & 3 != 1 {
            return None;
        }
        let version = (bytes[1] >> 3) & 3;
        let v1 = version == 3;
        let (bitrate, rate) = ((bytes[2] >> 4) as usize, ((bytes[2] >> 2) & 3) as usize);
        if version == 1 || bitrate == 0 || bitrate == 15 || rate == 3 {
            return None;
        }
        let rate = [44100, 48000, 32000][rate]
            / match version {
                3 => 1,
                2 => 2,
                _ => 4,
            };
        let kbps = if v1 { BITRATES_V1 } else { BITRATES_V2 }[bitrate];
        let len = frame_len(v1, kbps, rate) + ((bytes[2] >> 1) & 1) as usize;
        Some(Header { bytes, v1, rate, crc: bytes[1] & 1 == 0, mono: bytes[3] >> 6 == 3, len })
    }
    fn samples(&self) -> u64 {
        if self.v1 {
            1152
        } else {
            576
        }
    }
    fn side_info(&self) -> usize {
        match (self.v1, self.mono) {
            (true, false) => 32,
            (true, true) | (false, false) => 17,
            (false, true) => 9,
        }
    }
    /// Whether two frames belong to the same stream.
    fn same_stream(&self, o: &Header) -> bool {
        self.v1 == o.v1 && self.rate == o.rate && self.mono == o.mono
    }
}

fn frame_len(v1: bool, kbps: u32, rate: u32) -> usize {
    ((if v1 { 144_000 } else { 72_000 }) * kbps / rate) as usize
}

struct Frame {
    at: usize,
    head: Header,
}

impl Frame {
    fn data_start(&self) -> usize {
        4 + if self.head.crc { 2 } else { 0 }
    }
    /// How many bytes before this frame its data begins.
    fn reservoir(&self, file: &[u8]) -> usize {
        let b = &file[self.at + self.data_start()..];
        if self.head.v1 {
            (b[0] as usize) << 1 | (b[1] as usize) >> 7
        } else {
            b[0] as usize
        }
    }
    /// Bytes of sound data the frame holds.
    fn capacity(&self) -> usize {
        self.head.len.saturating_sub(self.data_start() + self.head.side_info())
    }
}

/// What the info frame of an encoder says: samples to skip at the start and the end.
#[derive(Clone, Copy, Default)]
struct Padding {
    start: u64,
    end: u64,
}

struct Stream<'a> {
    file: &'a [u8],
    frames: Vec<Frame>,
    padding: Option<Padding>,
    /// Constant bit rate.
    cbr: bool,
}

fn after_id3v2(file: &[u8]) -> usize {
    let mut at = 0;
    while let Some(h) = file.get(at..at + 10).filter(|h| h.starts_with(b"ID3")) {
        let size = h[6..10].iter().fold(0usize, |n, b| n << 7 | (b & 0x7F) as usize);
        at += 10 + size + if h[5] & 0x10 != 0 { 10 } else { 0 };
    }
    at.min(file.len())
}

/// The info frame ("Xing", "Info" or "VBRI") at the start: `Some(None)` without padding values.
fn info_frame(frame: &[u8], head: &Header) -> Option<Option<Padding>> {
    if frame.get(36..40) == Some(b"VBRI") {
        return Some(None);
    }
    let at = 4 + head.side_info();
    let tag = frame.get(at..)?;
    if !tag.starts_with(b"Xing") && !tag.starts_with(b"Info") {
        return None;
    }
    let flags = *tag.get(7)?;
    let ext = 8 + [(1, 4), (2, 4), (4, 100), (8, 4)].iter().filter(|(bit, _)| flags & bit != 0).map(|(_, n)| n).sum::<usize>();
    let padding = tag.get(ext..ext + 24).filter(|e| e[0] != 0).map(|e| {
        let (delay, pad) = ((e[21] as u64) << 4 | (e[22] as u64) >> 4, (e[22] as u64 & 15) << 8 | e[23] as u64);
        Padding { start: delay + DECODER_DELAY, end: pad.saturating_sub(DECODER_DELAY) }
    });
    Some(padding)
}

impl<'a> Stream<'a> {
    fn read(file: &'a [u8]) -> Option<Stream<'a>> {
        let mut at = after_id3v2(file);
        let mut frames: Vec<Frame> = Vec::new();
        let mut stream: Option<Header> = None;
        let mut padding = None;
        while at + 4 <= file.len() {
            let head =
                Header::parse(&file[at..]).filter(|h| at + h.len <= file.len() && h.len > 4 + 2 + h.side_info() && stream.is_none_or(|s| s.same_stream(h)));
            // right behind a frame a header is enough; elsewhere the next one has to follow, so
            // bytes of a tag that look like a header are passed over
            let expected = frames.last().is_some_and(|f| f.at + f.head.len == at);
            let next = |h: &Header| at + h.len == file.len() || Header::parse(&file[at + h.len..]).is_some_and(|n| n.same_stream(h));
            let Some(head) = head.filter(|h| expected || next(h)) else {
                at += 1;
                continue;
            };
            if stream.is_none() {
                stream = Some(head);
                if let Some(p) = info_frame(&file[at..at + head.len], &head) {
                    padding = p;
                    at += head.len;
                    continue;
                }
            }
            frames.push(Frame { at, head });
            at += head.len;
        }
        if frames.is_empty() {
            return None;
        }
        let cbr = frames.iter().all(|f| f.head.bytes[2] >> 4 == frames[0].head.bytes[2] >> 4);
        Some(Stream { file, frames, padding, cbr })
    }

    /// The last `n` bytes of sound data before frame `i` (zeros where the file has none).
    fn data_before(&self, i: usize, n: usize) -> Vec<u8> {
        let mut back = Vec::with_capacity(n);
        for f in self.frames[..i].iter().rev() {
            if back.len() >= n {
                break;
            }
            let end = f.at + f.head.len;
            back.extend(self.file[end - f.capacity()..end].iter().rev().take(n - back.len()));
        }
        back.resize(n, 0);
        back.reverse();
        back
    }
}

/// An empty frame like `head` with room for at least `need` bytes: header without CRC, the rest
/// zero, which decodes as silence.
fn blank_frame(head: &Header, need: usize) -> Vec<u8> {
    let table = if head.v1 { &BITRATES_V1 } else { &BITRATES_V2 };
    let index = (1..15).find(|&i| frame_len(head.v1, table[i], head.rate) >= need).unwrap_or(14);
    let mut f = vec![0u8; frame_len(head.v1, table[index], head.rate)];
    f[..4].copy_from_slice(&head.bytes);
    f[1] |= 1; // no CRC
    f[2] = (index as u8) << 4 | head.bytes[2] & 0x0C;
    f
}

/// A silent frame that ends with `data`, for the frame after it to find.
fn carrier(head: &Header, data: &[u8]) -> Vec<u8> {
    let mut f = blank_frame(head, 4 + head.side_info() + data.len());
    let at = f.len() - data.len();
    f[at..].copy_from_slice(data);
    f
}

fn crc16(data: &[u8], mut crc: u16) -> u16 {
    for &b in data {
        crc ^= b as u16;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { crc >> 1 ^ 0xA001 } else { crc >> 1 };
        }
    }
    crc
}

/// The info frame for `music`, whose frames begin at `starts`, with the samples to skip at both
/// ends.
fn write_info(head: &Header, starts: &[usize], music: &[u8], cbr: bool, delay: u64, padding: u64) -> Vec<u8> {
    let tag_at = 4 + head.side_info();
    // flags, frames, bytes, seek table, quality, then 36 bytes about the encoder
    let mut f = blank_frame(head, tag_at + 8 + 4 + 4 + 100 + 4 + 36);
    let total = f.len() + music.len();
    let t = &mut f[tag_at..];
    t[..4].copy_from_slice(if cbr { b"Info" } else { b"Xing" });
    t[7] = 0x0F;
    t[8..12].copy_from_slice(&(starts.len() as u32).to_be_bytes());
    t[12..16].copy_from_slice(&(total as u32).to_be_bytes());
    for i in 0..100 {
        t[16 + i] = (starts[i * starts.len() / 100] as u64 * 256 / music.len().max(1) as u64).min(255) as u8;
    }
    // players look for an encoder's name here before they trust the two values
    t[120..124].copy_from_slice(b"LAME");
    t[120 + 21] = (delay >> 4) as u8;
    t[120 + 22] = ((delay & 15) << 4 | padding >> 8) as u8;
    t[120 + 23] = padding as u8;
    t[120 + 28..120 + 32].copy_from_slice(&(total as u32).to_be_bytes());
    t[120 + 32..120 + 34].copy_from_slice(&crc16(music, 0).to_be_bytes());
    let crc_at = tag_at + 120 + 34;
    let crc = crc16(&f[..crc_at], 0);
    f[crc_at..crc_at + 2].copy_from_slice(&crc.to_be_bytes());
    f
}

/// The bytes of a new MP3 holding `range` of `file`, and its length in seconds. `None` when the
/// file is no MP3 this can read or the range lies behind its end.
pub fn cut_bytes(file: &[u8], range: Range) -> Option<(Vec<u8>, f64)> {
    let s = Stream::read(file)?;
    let head = s.frames[0].head;
    let per = head.samples();
    let total = s.frames.len() as u64 * per;
    let own = s.padding.unwrap_or_default();
    let end_of_music = total.saturating_sub(own.end);
    let (from, to) = range.samples(head.rate);
    let start = own.start + from;
    let end = to.map_or(end_of_music, |t| (own.start + t).min(end_of_music));
    if start >= end {
        return None;
    }
    let first = (start / per) as usize;
    let last = ((end - 1) / per) as usize;
    // the frame before carries the overlap (with half as many samples two of them)
    let lead = first.saturating_sub(if per == 1152 { 1 } else { 2 });
    let mut music = Vec::new();
    let mut starts = Vec::new();
    let earlier = s.frames[lead].reservoir(file);
    if earlier > 0 {
        starts.push(0);
        music = carrier(&head, &s.data_before(lead, earlier));
    }
    let before = starts.len() as u64 * per;
    for f in &s.frames[lead..=last] {
        starts.push(music.len());
        music.extend_from_slice(&file[f.at..f.at + f.head.len]);
    }
    // a decoder drops its own delay in any case; before it there is no music
    let skip = (before + start - lead as u64 * per).max(DECODER_DELAY);
    let rest = (last as u64 + 1) * per - end;
    let mut out = write_info(&head, &starts, &music, s.cbr, skip - DECODER_DELAY, rest + DECODER_DELAY);
    out.append(&mut music);
    Some((out, (end - start) as f64 / head.rate as f64))
}

/// Writes `range` of the MP3 `src` to `out`; returns its length in seconds.
pub fn cut(src: &Path, range: Range, out: &Path, cancel: &AtomicBool) -> Result<f64, String> {
    use crate::i18n::{t, tf};
    let file = std::fs::read(src).map_err(|e| tf(t("Cannot open file: {e}"), &[("e", e.to_string())]))?;
    if cancel.load(Ordering::Relaxed) {
        return Err(t("cancelled").into());
    }
    let (bytes, seconds) = cut_bytes(&file, range).ok_or(t("This MP3 cannot be split without re-encoding. Choose “Convert”."))?;
    std::fs::write(out, bytes).map_err(|_| t("Error writing the output file").to_string())?;
    Ok(seconds)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::{self, PcmFormat};
    use crate::cue::album::tests::{folder, sweep};
    use std::process::Command;

    /// What a player hears: FFmpeg skips the samples the info frame names.
    fn heard(ff: &Path, file: &Path) -> Vec<f32> {
        let out = Command::new(ff).args(["-v", "error", "-i"]).arg(file).args(["-f", "f32le", "-"]).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        out.stdout.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect()
    }

    /// The tracks of a cut MP3, put one after the other, are the whole file again, sample by
    /// sample: no gap, no repeat and no damaged block at any cut.
    #[test]
    fn the_pieces_add_up_to_the_whole() {
        let Some(ff) = audio::find_tool("", "ffmpeg") else { return };
        let d = folder("mp3");
        audio::write_wav(&d.join("a.wav"), &sweep(9.0), PcmFormat::S16).unwrap();
        for (name, args) in [
            ("cbr192", &["-b:a", "192k"][..]),
            ("cbr320", &["-b:a", "320k"]),
            ("vbr", &["-q:a", "5"]),
            ("low", &["-ar", "22050", "-b:a", "48k"]),
            ("mono48", &["-ar", "48000", "-ac", "1", "-b:a", "96k"]),
        ] {
            let src = d.join(format!("{name}.mp3"));
            let ok = Command::new(&ff).args(["-v", "error", "-y", "-i"]).arg(d.join("a.wav")).args(args).arg(&src).status().unwrap().success();
            assert!(ok, "{name}");
            let whole = heard(&ff, &src);
            let mut joined = Vec::new();
            for (i, (from, to)) in [(0, Some(1)), (1, Some(203)), (203, Some(421)), (421, None)].into_iter().enumerate() {
                let out = d.join(format!("{name}-{i}.mp3"));
                cut(&src, Range { from, to }, &out, &AtomicBool::new(false)).unwrap();
                joined.extend(heard(&ff, &out));
            }
            assert_eq!(joined.len(), whole.len(), "{name}: length");
            let worst = joined.iter().zip(&whole).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
            assert!(worst < 1e-4, "{name}: differs by {worst}");
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn what_is_no_mp3_is_refused() {
        assert!(cut_bytes(b"ID3\x04\0\0\0\0\0\x05hello and no frames", Range { from: 0, to: None }).is_none());
        assert!(cut_bytes(&[], Range { from: 0, to: None }).is_none());
    }
}

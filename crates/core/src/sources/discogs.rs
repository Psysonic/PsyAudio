//! Discogs, as in PsyTags: a personal token (free at discogs.com/settings/developers), searched by
//! artist and album, every release checked against the disc: same number of tracks, every length
//! known and within a few seconds of the table of contents. Discogs has no disc ids, so the names
//! come from the user or from another source. Only texts are taken, never pictures (covers there
//! are mostly photos by users). Discogs allows 60 requests a minute with a token.

use crate::cdrip::{DiscMeta, Toc};
use crate::i18n::t;
use serde_json::Value;
use std::time::{Duration, Instant};

const API: &str = "https://api.discogs.com";
/// Releases fetched per lookup at most: a lookup stays a few seconds.
const MAX_RELEASES: usize = 5;
/// A track may be this many seconds longer or shorter than on the disc.
pub const TOLERANCE_S: i64 = 3;
const INTERVAL: Duration = Duration::from_millis(1050);

/// Percent-encoding for a query value.
fn escape(v: &str) -> String {
    v.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'.' | b'-' | b'_' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// The search for CD releases by artist and album; without an artist by album alone (Discogs'
/// artist filter misses some names, PsyTags asks again like this).
pub fn search_url(artist: &str, album: &str) -> String {
    let mut q = format!("{API}/database/search?type=release&format=CD&per_page=10&release_title={}", escape(album.trim()));
    if !artist.trim().is_empty() {
        q += &format!("&artist={}", escape(artist.trim()));
    }
    q
}

/// The release ids of a search answer, best first.
pub fn search_ids(json: &Value) -> Vec<u64> {
    json["results"].as_array().map(|a| a.iter().filter_map(|r| r["id"].as_u64()).collect()).unwrap_or_default()
}

/// "Band (2)" → "Band": Discogs numbers artists with the same name.
fn clean_name(name: &str) -> String {
    let n = name.trim();
    if let Some(open) = n.rfind(" (") {
        let tail = &n[open + 2..];
        if tail.ends_with(')') && tail[..tail.len() - 1].bytes().all(|b| b.is_ascii_digit()) && tail.len() > 1 {
            return n[..open].to_string();
        }
    }
    n.to_string()
}

/// The credit line: names (or the name as printed, `anv`) with their joins.
fn artists(v: &Value) -> String {
    let Some(list) = v.as_array() else { return String::new() };
    let mut out = String::new();
    for (i, a) in list.iter().enumerate() {
        let anv = a["anv"].as_str().unwrap_or("").trim();
        out += &clean_name(if anv.is_empty() { a["name"].as_str().unwrap_or("") } else { anv });
        let join = a["join"].as_str().unwrap_or("").trim();
        if i + 1 < list.len() {
            out += &match join {
                "" | "," => ", ".to_string(),
                j => format!(" {j} "),
            };
        }
    }
    out
}

/// "4:05" or "1:02:03" in seconds; None when Discogs has no length.
fn seconds(d: &str) -> Option<i64> {
    let parts: Vec<&str> = d.trim().split(':').collect();
    if parts.len() < 2 || parts.iter().any(|p| p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit())) {
        return None;
    }
    Some(parts.iter().fold(0i64, |acc, p| acc * 60 + p.parse::<i64>().unwrap_or(0)))
}

/// The medium of a position: "2-05", "CD2-5" and "2.5" are on disc 2, "5" on disc 1.
fn medium(position: &str) -> u32 {
    let p = position.trim();
    match p.find(['-', '.']) {
        Some(i) => p[..i].chars().filter(char::is_ascii_digit).collect::<String>().parse().unwrap_or(1),
        None => 1,
    }
}

/// The lengths of the disc's audio tracks in seconds.
pub fn disc_lengths(toc: &Toc) -> Vec<i64> {
    toc.audio_tracks().iter().filter_map(|tr| toc.span(tr.number)).map(|(a, b)| ((b - a) as i64 + 37) / 75).collect()
}

/// A release as track info for the disc, if one of its media fits: the number of tracks, and
/// (with `strict`, the automatic lookup) every length within [`TOLERANCE_S`].
pub fn fit(release: &Value, lengths: &[i64], strict: bool) -> Option<DiscMeta> {
    let tracks: Vec<&Value> = release["tracklist"].as_array()?.iter().filter(|tr| tr["type_"].as_str().unwrap_or("track") == "track").collect();
    let mut media: Vec<u32> = tracks.iter().map(|tr| medium(tr["position"].as_str().unwrap_or(""))).collect();
    let numbers = media.clone();
    media.dedup();
    let album_artist = artists(&release["artists"]);
    for &m in &media {
        let on: Vec<&&Value> = tracks.iter().zip(&numbers).filter(|(_, &n)| n == m).map(|(tr, _)| tr).collect();
        if on.len() != lengths.len() {
            continue;
        }
        let fits = on.iter().zip(lengths).all(|(tr, &len)| match seconds(tr["duration"].as_str().unwrap_or("")) {
            Some(s) => (s - len).abs() <= TOLERANCE_S,
            None => !strict,
        });
        if !fits {
            continue;
        }
        let label = &release["labels"][0];
        return Some(DiscMeta {
            source: "Discogs".into(),
            artist: album_artist.clone(),
            album: release["title"].as_str().unwrap_or("").trim().to_string(),
            year: release["year"].as_u64().filter(|y| *y > 0).map(|y| y.to_string()).unwrap_or_default(),
            genre: release["genres"][0].as_str().unwrap_or("").to_string(),
            disc: m,
            disc_total: media.len() as u32,
            label: clean_name(label["name"].as_str().unwrap_or("")),
            catalog: label["catno"].as_str().filter(|c| *c != "none").unwrap_or("").to_string(),
            tracks: on
                .iter()
                .map(|tr| {
                    let a = artists(&tr["artists"]);
                    (tr["title"].as_str().unwrap_or("").trim().to_string(), if a.is_empty() { album_artist.clone() } else { a }, String::new())
                })
                .collect(),
            ..DiscMeta::default()
        });
    }
    None
}

/// Requests with the token in a header (an address ends up in messages), at most one per
/// [`INTERVAL`]; "too many requests" waits and tries once more.
struct Client {
    agent: ureq::Agent,
    token: String,
    last: Option<Instant>,
}

impl Client {
    fn new(token: &str) -> Client {
        let agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(15))).http_status_as_error(false).build().into();
        Client { agent, token: token.trim().to_string(), last: None }
    }

    fn get(&mut self, url: &str) -> Result<Value, String> {
        for attempt in 0..2 {
            if let Some(last) = self.last {
                std::thread::sleep(INTERVAL.saturating_sub(last.elapsed()));
            }
            self.last = Some(Instant::now());
            let mut resp = self
                .agent
                .get(url)
                .header("User-Agent", crate::USER_AGENT)
                .header("Authorization", &format!("Discogs token={}", self.token))
                .call()
                .map_err(|_| t("Discogs not reachable").to_string())?;
            match resp.status().as_u16() {
                200 => {
                    let text = resp.body_mut().read_to_string().map_err(|e| e.to_string())?;
                    return serde_json::from_str(&text).map_err(|e| e.to_string());
                }
                401 | 403 => return Err(t("Discogs does not accept the token. Check it in the settings.").into()),
                429 if attempt == 0 => std::thread::sleep(Duration::from_secs(5)),
                429 => return Err(t("Discogs is busy right now; try again in a minute").into()),
                404 => return Ok(Value::Null),
                _ => return Err(t("Discogs not reachable").into()),
            }
        }
        Err(t("Discogs not reachable").into())
    }
}

/// Whether Discogs takes the token; its user name when it does.
pub fn verify_token(token: &str) -> Result<String, String> {
    if token.trim().is_empty() {
        return Err(t("Enter the token first").into());
    }
    let json = Client::new(token).get(&format!("{API}/oauth/identity"))?;
    Ok(json["username"].as_str().unwrap_or("").to_string())
}

/// Searches Discogs for the disc by artist and album and keeps the releases that fit it.
/// `strict` (the automatic lookup) needs every track length to fit; a search by hand only the
/// number of tracks.
pub fn lookup(toc: &Toc, token: &str, artist: &str, album: &str, strict: bool) -> Result<Vec<DiscMeta>, String> {
    if album.trim().is_empty() && artist.trim().is_empty() {
        return Ok(Vec::new());
    }
    let mut client = Client::new(token);
    let mut ids = search_ids(&client.get(&search_url(artist, album))?);
    if ids.is_empty() && !artist.trim().is_empty() && !album.trim().is_empty() {
        ids = search_ids(&client.get(&search_url("", album))?);
    }
    let lengths = disc_lengths(toc);
    let mut out = Vec::new();
    for id in ids.into_iter().take(MAX_RELEASES) {
        let release = client.get(&format!("{API}/releases/{id}"))?;
        if let Some(meta) = fit(&release, &lengths, strict) {
            out.push(meta);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cdrip::TocTrack;
    use serde_json::json;

    fn release() -> Value {
        json!({
            "title": "Album",
            "year": 2004,
            "artists": [{"name": "Band (2)", "anv": "", "join": "&"}, {"name": "Other", "anv": "Oth.", "join": ""}],
            "labels": [{"name": "Label (3)", "catno": "LBL 001"}],
            "genres": ["Rock"],
            "tracklist": [
                {"position": "1-1", "type_": "track", "title": "One", "duration": "4:05"},
                {"position": "", "type_": "heading", "title": "Bonus", "duration": ""},
                {"position": "1-2", "type_": "track", "title": "Two", "duration": "3:00", "artists": [{"name": "Guest", "join": ""}]},
                {"position": "2-1", "type_": "track", "title": "Three", "duration": "10:00"},
            ],
        })
    }

    #[test]
    fn names_lengths_and_media() {
        assert_eq!(clean_name("Band (2)"), "Band");
        assert_eq!(clean_name("Band (Live)"), "Band (Live)");
        assert_eq!(seconds("4:05"), Some(245));
        assert_eq!(seconds("1:02:03"), Some(3723));
        assert_eq!(seconds(""), None);
        assert_eq!(seconds("abc"), None);
        assert_eq!((medium("1-1"), medium("CD2-5"), medium("2.5"), medium("7"), medium("A1")), (1, 2, 2, 1, 1));
    }

    #[test]
    fn the_medium_that_fits_the_disc() {
        let m = fit(&release(), &[246, 178], true).expect("disc 1 fits within 3 s");
        assert_eq!(m.source, "Discogs");
        assert_eq!((m.artist.as_str(), m.album.as_str(), m.year.as_str()), ("Band & Oth.", "Album", "2004"));
        assert_eq!((m.label.as_str(), m.catalog.as_str(), m.genre.as_str()), ("Label", "LBL 001", "Rock"));
        assert_eq!((m.disc, m.disc_total), (1, 2));
        assert_eq!(m.tracks[0], ("One".into(), "Band & Oth.".into(), String::new()));
        assert_eq!(m.tracks[1].1, "Guest");
        assert!(m.release_id.is_empty(), "never a cover from Discogs");
        assert_eq!(fit(&release(), &[600], true).map(|m| m.disc), Some(2));
    }

    #[test]
    fn lengths_off_or_unknown() {
        assert!(fit(&release(), &[250, 178], true).is_none(), "5 s off");
        assert!(fit(&release(), &[246, 178, 10], true).is_none(), "other number of tracks");
        let mut r = release();
        r["tracklist"][0]["duration"] = json!("");
        assert!(fit(&r, &[246, 178], true).is_none(), "the automatic needs every length");
        assert!(fit(&r, &[246, 178], false).is_some(), "by hand the number of tracks is enough");
    }

    #[test]
    fn search_addresses_and_answers() {
        let u = search_url("Band & Co", "Album: Live");
        assert!(u.starts_with("https://api.discogs.com/database/search?type=release&format=CD"));
        assert!(u.contains("release_title=Album%3A%20Live") && u.ends_with("&artist=Band%20%26%20Co"), "{u}");
        assert!(!search_url("", "Album").contains("artist="));
        assert_eq!(search_ids(&json!({"results": [{"id": 5}, {"id": 7}]})), [5, 7]);
        assert!(search_ids(&json!({})).is_empty());
    }

    #[test]
    fn disc_lengths_from_the_toc() {
        let toc =
            Toc { tracks: vec![TocTrack { number: 1, lba: 0, audio: true }, TocTrack { number: 2, lba: 75 * 245, audio: true }], leadout: 75 * 245 + 75 * 180 };
        assert_eq!(disc_lengths(&toc), [245, 180]);
    }
}

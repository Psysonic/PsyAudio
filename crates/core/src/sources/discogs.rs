//! Discogs, as in PsyTags: a personal token (free at discogs.com/settings/developers), searched by
//! artist and album, every release checked against the disc: same number of tracks, every length
//! known and within a few seconds of the table of contents. Discogs has no disc ids, so the names
//! come from the user or from another source, or the user pastes the address of a release. When
//! Discogs knows the album only on vinyl or cassette, those releases are offered too, marked so.
//! Only texts are taken, never pictures (covers there are mostly photos by users). Discogs allows
//! 60 requests a minute with a token.

use crate::cdrip::{DiscMeta, Toc};
use crate::i18n::t;
use serde_json::Value;
use std::time::{Duration, Instant};

pub(crate) const API: &str = "https://api.discogs.com";
/// Releases fetched per lookup at most: a lookup stays a few seconds.
const MAX_RELEASES: usize = 5;
/// A track may be this many seconds longer or shorter than on the disc.
pub const TOLERANCE_S: i64 = 3;
const INTERVAL: Duration = Duration::from_millis(1050);

/// Percent-encoding for a query value.
pub(crate) fn escape(v: &str) -> String {
    v.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'.' | b'-' | b'_' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// The search for releases by artist and album, CDs only or (`cd_only` false) every format;
/// without an artist by album alone (Discogs' artist filter misses some names, PsyTags asks again
/// like this).
pub fn search_url(artist: &str, album: &str, cd_only: bool) -> String {
    let format = if cd_only { "&format=CD" } else { "" };
    let mut q = format!("{API}/database/search?type=release{format}&per_page=10&release_title={}", escape(album.trim()));
    if !artist.trim().is_empty() {
        q += &format!("&artist={}", escape(artist.trim()));
    }
    q
}

/// The release ids of a search answer, best first.
pub fn search_ids(json: &Value) -> Vec<u64> {
    json["results"].as_array().map(|a| a.iter().filter_map(|r| r["id"].as_u64()).collect()).unwrap_or_default()
}

/// A release or master page of Discogs, as pasted by the user.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Address {
    Release(u64),
    Master(u64),
}

/// Reads a Discogs address: "https://www.discogs.com/release/32730183-Various-Jazz-Christmas",
/// ".../master/1495326-…", "[r32730183]", "m1495326" or the bare number of a release.
pub fn parse_address(text: &str) -> Option<Address> {
    let t = text.trim().trim_matches(|c| c == '[' || c == ']').to_ascii_lowercase();
    let number = |s: &str| -> Option<u64> { s.chars().take_while(char::is_ascii_digit).collect::<String>().parse().ok() };
    for (key, kind) in [("/release/", Address::Release as fn(u64) -> Address), ("/master/", Address::Master)] {
        if let Some(i) = t.find(key) {
            return number(&t[i + key.len()..]).map(kind);
        }
    }
    if t.contains('/') {
        return None;
    }
    let (kind, rest): (fn(u64) -> Address, &str) = match t.chars().next()? {
        'r' => (Address::Release, &t[1..]),
        'm' => (Address::Master, &t[1..]),
        _ => (Address::Release, t.as_str()),
    };
    (rest.chars().all(|c| c.is_ascii_digit()) && !rest.is_empty()).then(|| number(rest)).flatten().map(kind)
}

/// The medium of a release when it is not a CD: "Vinyl", "Cassette"; "" for a CD.
fn not_a_cd(release: &Value) -> String {
    let names: Vec<&str> = release["formats"].as_array().map(|a| a.iter().filter_map(|f| f["name"].as_str()).collect()).unwrap_or_default();
    if names.is_empty() || names.iter().any(|n| n.eq_ignore_ascii_case("CD") || n.eq_ignore_ascii_case("CDr")) {
        String::new()
    } else {
        names[0].to_string()
    }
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
pub(crate) fn artists(v: &Value) -> String {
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
pub(crate) fn seconds(d: &str) -> Option<i64> {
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
        let fits =
            !strict || on.iter().zip(lengths).all(|(tr, &len)| seconds(tr["duration"].as_str().unwrap_or("")).is_some_and(|s| (s - len).abs() <= TOLERANCE_S));
        if !fits {
            continue;
        }
        return Some(medium_meta(release, &on, m, media.len() as u32, &album_artist));
    }
    None
}

/// The track info of medium `m` of a release, its tracks `on` in order.
fn medium_meta(release: &Value, on: &[&&Value], m: u32, disc_total: u32, album_artist: &str) -> DiscMeta {
    let label = &release["labels"][0];
    DiscMeta {
        source: "Discogs".into(),
        artist: album_artist.to_string(),
        album: release["title"].as_str().unwrap_or("").trim().to_string(),
        year: release["year"].as_u64().filter(|y| *y > 0).map(|y| y.to_string()).unwrap_or_default(),
        genre: release["genres"][0].as_str().unwrap_or("").to_string(),
        disc: m,
        disc_total,
        label: clean_name(label["name"].as_str().unwrap_or("")),
        catalog: label["catno"].as_str().filter(|c| *c != "none").unwrap_or("").to_string(),
        format: not_a_cd(release),
        tracks: on
            .iter()
            .map(|tr| {
                let a = artists(&tr["artists"]);
                (tr["title"].as_str().unwrap_or("").trim().to_string(), if a.is_empty() { album_artist.to_string() } else { a }, String::new())
            })
            .collect(),
        ..DiscMeta::default()
    }
}

/// Requests with the token in a header (an address ends up in messages), at most one per
/// [`INTERVAL`]; "too many requests" waits and tries once more.
pub(crate) struct Client {
    agent: ureq::Agent,
    token: String,
    last: Option<Instant>,
}

impl Client {
    pub(crate) fn new(token: &str) -> Client {
        let agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(15))).http_status_as_error(false).build().into();
        Client { agent, token: token.trim().to_string(), last: None }
    }

    pub(crate) fn get(&mut self, url: &str) -> Result<Value, String> {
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
/// number of tracks. Without a fitting CD the other formats are searched (an album that Discogs
/// lists only on vinyl or cassette, with the same tracks).
pub fn lookup(toc: &Toc, token: &str, artist: &str, album: &str, strict: bool) -> Result<Vec<DiscMeta>, String> {
    if album.trim().is_empty() && artist.trim().is_empty() {
        return Ok(Vec::new());
    }
    let mut client = Client::new(token);
    let lengths = disc_lengths(toc);
    let mut tried = Vec::new();
    for cd_only in [true, false] {
        let mut ids = search_ids(&client.get(&search_url(artist, album, cd_only))?);
        if ids.is_empty() && !artist.trim().is_empty() && !album.trim().is_empty() {
            ids = search_ids(&client.get(&search_url("", album, cd_only))?);
        }
        let mut out = Vec::new();
        let fresh: Vec<u64> = ids.into_iter().filter(|id| !tried.contains(id)).take(MAX_RELEASES).collect();
        tried.extend(&fresh);
        for id in fresh {
            let release = client.get(&format!("{API}/releases/{id}"))?;
            if let Some(meta) = fit(&release, &lengths, strict) {
                out.push(meta);
            }
        }
        if !out.is_empty() {
            return Ok(out);
        }
    }
    Ok(Vec::new())
}

/// One release of a search by hand, as the results window lists it: what tells editions apart,
/// the tracks of the medium closest to the disc, and the track info when it fits the disc.
#[derive(Clone, Debug)]
pub struct Hit {
    pub id: u64,
    pub artist: String,
    pub album: String,
    pub year: String,
    pub country: String,
    /// The formats as Discogs names them: "CD", "2×CD", "Vinyl"; "" when it has none.
    pub format: String,
    pub label: String,
    pub catalog: String,
    /// The tracks of the medium closest to the disc: title and length in seconds, if known.
    pub tracks: Vec<(String, Option<i64>)>,
    /// The track info for the disc; None when the number of tracks does not fit.
    pub meta: Option<DiscMeta>,
    /// When it does not fit: the track info of the closest medium, its tracks taken in order
    /// (another edition with a track more or fewer, chosen by hand all the same).
    pub in_order: Option<DiscMeta>,
}

/// "2×CD + DVD" from a release's formats.
fn formats(release: &Value) -> String {
    let Some(list) = release["formats"].as_array() else { return String::new() };
    list.iter()
        .filter_map(|f| {
            let name = f["name"].as_str()?.trim();
            let qty: u32 = f["qty"].as_str().and_then(|q| q.trim().parse().ok()).unwrap_or(1);
            Some(if qty > 1 { format!("{qty}×{name}") } else { name.to_string() })
        })
        .collect::<Vec<_>>()
        .join(" + ")
}

/// A release as a line of the results window, checked against the disc by its number of tracks.
pub fn hit(id: u64, release: &Value, lengths: &[i64]) -> Hit {
    let tracks: Vec<&Value> =
        release["tracklist"].as_array().map(|a| a.iter().filter(|tr| tr["type_"].as_str().unwrap_or("track") == "track").collect()).unwrap_or_default();
    let numbers: Vec<u32> = tracks.iter().map(|tr| medium(tr["position"].as_str().unwrap_or(""))).collect();
    let mut media = numbers.clone();
    media.dedup();
    let count = |m: u32| numbers.iter().filter(|&&n| n == m).count();
    let closest = media.iter().copied().min_by_key(|&m| (count(m) as i64 - lengths.len() as i64).abs()).unwrap_or(1);
    let label = &release["labels"][0];
    let meta = fit(release, lengths, false);
    let in_order = if meta.is_some() || tracks.is_empty() {
        None
    } else {
        let on: Vec<&&Value> = tracks.iter().zip(&numbers).filter(|(_, &n)| n == closest).map(|(tr, _)| tr).collect();
        Some(medium_meta(release, &on, closest, media.len() as u32, &artists(&release["artists"])))
    };
    Hit {
        id,
        artist: artists(&release["artists"]),
        album: release["title"].as_str().unwrap_or("").trim().to_string(),
        year: release["year"].as_u64().filter(|y| *y > 0).map(|y| y.to_string()).unwrap_or_default(),
        country: release["country"].as_str().unwrap_or("").trim().to_string(),
        format: formats(release),
        label: clean_name(label["name"].as_str().unwrap_or("")),
        catalog: label["catno"].as_str().filter(|c| *c != "none").unwrap_or("").to_string(),
        tracks: tracks
            .iter()
            .zip(&numbers)
            .filter(|(_, &n)| n == closest)
            .map(|(tr, _)| (tr["title"].as_str().unwrap_or("").trim().to_string(), seconds(tr["duration"].as_str().unwrap_or(""))))
            .collect(),
        meta,
        in_order,
    }
}

/// Searches Discogs by artist and album for the results window: every release found (CDs first;
/// the other formats too when no CD fits), the fitting ones first.
pub fn search(toc: &Toc, token: &str, artist: &str, album: &str) -> Result<Vec<Hit>, String> {
    if album.trim().is_empty() && artist.trim().is_empty() {
        return Ok(Vec::new());
    }
    let mut client = Client::new(token);
    let lengths = disc_lengths(toc);
    let mut hits: Vec<Hit> = Vec::new();
    for cd_only in [true, false] {
        let mut ids = search_ids(&client.get(&search_url(artist, album, cd_only))?);
        if ids.is_empty() && !artist.trim().is_empty() && !album.trim().is_empty() {
            ids = search_ids(&client.get(&search_url("", album, cd_only))?);
        }
        let fresh: Vec<u64> = ids.into_iter().filter(|id| hits.iter().all(|h| h.id != *id)).take(MAX_RELEASES).collect();
        for id in fresh {
            let release = client.get(&format!("{API}/releases/{id}"))?;
            if !release.is_null() {
                hits.push(hit(id, &release, &lengths));
            }
        }
        if hits.iter().any(|h| h.meta.is_some()) {
            break;
        }
    }
    hits.sort_by_key(|h| h.meta.is_none());
    Ok(hits)
}

/// The release behind a pasted address (a master gives its main release), as one line of the
/// results window, fitting the disc or not.
pub fn search_address(toc: &Toc, token: &str, address: Address) -> Result<Vec<Hit>, String> {
    let mut client = Client::new(token);
    let unknown = || t("Discogs does not know this address").to_string();
    let id = match address {
        Address::Release(id) => id,
        Address::Master(id) => client.get(&format!("{API}/masters/{id}"))?["main_release"].as_u64().ok_or_else(unknown)?,
    };
    let release = client.get(&format!("{API}/releases/{id}"))?;
    if release.is_null() {
        return Err(unknown());
    }
    Ok(vec![hit(id, &release, &disc_lengths(toc))])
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
        assert!(fit(&release(), &[300, 100], false).is_some(), "by hand also with other lengths: the window shows them");
    }

    #[test]
    fn search_addresses_and_answers() {
        let u = search_url("Band & Co", "Album: Live", true);
        assert!(u.starts_with("https://api.discogs.com/database/search?type=release&format=CD"));
        assert!(u.contains("release_title=Album%3A%20Live") && u.ends_with("&artist=Band%20%26%20Co"), "{u}");
        assert!(!search_url("", "Album", true).contains("artist="));
        assert!(!search_url("Band", "Album", false).contains("format="), "the second search takes every format");
        assert_eq!(search_ids(&json!({"results": [{"id": 5}, {"id": 7}]})), [5, 7]);
        assert!(search_ids(&json!({})).is_empty());
    }

    #[test]
    fn pasted_addresses() {
        assert_eq!(parse_address("https://www.discogs.com/release/32730183-Various-Jazz-Christmas"), Some(Address::Release(32730183)));
        assert_eq!(parse_address(" https://www.discogs.com/de/master/1495326-Band-The-Best-Of "), Some(Address::Master(1495326)));
        assert_eq!(parse_address("discogs.com/sell/release/42?ev=rb"), Some(Address::Release(42)));
        assert_eq!(parse_address("[r32730183]"), Some(Address::Release(32730183)));
        assert_eq!(parse_address("m1495326"), Some(Address::Master(1495326)));
        assert_eq!(parse_address("32730183"), Some(Address::Release(32730183)));
        for no in ["", "Jazz Christmas", "https://www.discogs.com/artist/123", "r12x", "https://example.org/x"] {
            assert_eq!(parse_address(no), None, "{no}");
        }
    }

    #[test]
    fn vinyl_and_cassette_are_marked() {
        let mut r = release();
        assert_eq!(fit(&r, &[246, 178], true).unwrap().format, "", "no formats: taken as a CD");
        r["formats"] = json!([{"name": "Vinyl"}]);
        r["tracklist"] = json!([
            {"position": "A1", "type_": "track", "title": "One", "duration": "4:05"},
            {"position": "B1", "type_": "track", "title": "Two", "duration": "3:00"},
        ]);
        let m = fit(&r, &[246, 178], true).expect("the sides of a record are one medium");
        assert_eq!((m.format.as_str(), m.disc, m.disc_total), ("Vinyl", 1, 1));
        r["formats"] = json!([{"name": "CD"}, {"name": "Vinyl"}]);
        assert_eq!(fit(&r, &[246, 178], true).unwrap().format, "", "a box with a CD counts as CD");
    }

    #[test]
    fn disc_lengths_from_the_toc() {
        let toc =
            Toc { tracks: vec![TocTrack { number: 1, lba: 0, audio: true }, TocTrack { number: 2, lba: 75 * 245, audio: true }], leadout: 75 * 245 + 75 * 180 };
        assert_eq!(disc_lengths(&toc), [245, 180]);
    }

    #[test]
    fn a_hit_tells_editions_apart_and_says_whether_it_fits() {
        let mut r = release();
        r["country"] = json!("Germany");
        r["formats"] = json!([{"name": "CD", "qty": "2"}, {"name": "DVD", "qty": "1"}]);
        let h = hit(7, &r, &[246, 178]);
        assert_eq!((h.id, h.country.as_str(), h.format.as_str()), (7, "Germany", "2×CD + DVD"));
        assert_eq!(
            (h.artist.as_str(), h.album.as_str(), h.year.as_str(), h.label.as_str(), h.catalog.as_str()),
            ("Band & Oth.", "Album", "2004", "Label", "LBL 001")
        );
        assert_eq!(h.tracks, [("One".to_string(), Some(245)), ("Two".to_string(), Some(180))], "disc 1, without the heading");
        assert_eq!(h.meta.map(|m| m.disc), Some(1));
    }

    #[test]
    fn a_hit_that_does_not_fit_shows_the_closest_medium() {
        // a disc of one track: disc 2 of the release has one, disc 1 has two
        let h = hit(1, &release(), &[100]);
        assert_eq!(h.tracks, [("Three".to_string(), Some(600))]);
        assert!(h.meta.is_some(), "by hand the number of tracks is enough");
        let h = hit(1, &release(), &[1, 2, 3, 4, 5]);
        assert_eq!(h.tracks.len(), 2, "no medium has five tracks: the one closest to it");
        assert!(h.meta.is_none());
        let empty = hit(2, &json!({"title": "Album"}), &[100]);
        assert!(empty.tracks.is_empty() && empty.meta.is_none() && empty.format.is_empty());
        assert!(empty.in_order.is_none());
    }

    #[test]
    fn a_release_with_another_number_of_tracks_can_still_be_taken_in_order() {
        // another edition with one track more or fewer: its closest medium, track by track
        let h = hit(1, &release(), &[1, 2, 3, 4, 5]);
        assert!(h.meta.is_none());
        let m = h.in_order.expect("taken in order");
        assert_eq!((m.disc, m.album.as_str(), m.label.as_str()), (1, "Album", "Label"));
        let titles: Vec<&str> = m.tracks.iter().map(|t| t.0.as_str()).collect();
        assert_eq!(titles, ["One", "Two"]);
        assert_eq!(m.tracks[1].1, "Guest");
        assert!(hit(7, &release(), &[246, 178]).in_order.is_none(), "a release that fits needs no second way");
    }
}

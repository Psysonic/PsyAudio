//! Finding the album of a record or tape: MusicBrainz and Discogs searched by barcode, catalogue
//! number or names, every hit with its tracks per side and their lengths as the source lists them.
//!
//! A side comes from the letter of the position ("A1", "B3"). Where a source numbers the tracks
//! without letters, each medium is split into two sides at the middle of its running time and the
//! split is marked as a guess, so the page asks to check it.

use serde_json::Value;
use std::time::{Duration, Instant};

use crate::i18n::t;
use crate::sources::discogs;

/// Which media the search keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Media {
    Vinyl,
    Cassette,
    Both,
}

/// What kind a medium is, from the format name of the source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Vinyl,
    Cassette,
    Other,
}

pub fn kind(format: &str) -> Kind {
    let f = format.to_ascii_lowercase();
    if f.contains("vinyl") || f.contains("lp") || f.contains("flexi") || f.contains("acetate") || f.contains("shellac") {
        Kind::Vinyl
    } else if f.contains("cassette") {
        Kind::Cassette
    } else {
        Kind::Other
    }
}

fn wanted(k: Kind, media: Media) -> bool {
    match media {
        Media::Vinyl => k == Kind::Vinyl,
        Media::Cassette => k == Kind::Cassette,
        Media::Both => k != Kind::Other,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AlbumTrack {
    /// As printed: "A1", "B3"; for a guessed side the number of the track.
    pub position: String,
    pub title: String,
    pub artist: String,
    /// Length as the source lists it; None when it has none.
    pub secs: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AlbumSide {
    /// "A", "B", "C" …
    pub name: String,
    pub tracks: Vec<AlbumTrack>,
    /// The source has no side letters: the split into sides is PsyAudio's guess.
    pub guessed: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Album {
    pub source: String,
    pub release_id: String,
    pub artist: String,
    pub album: String,
    pub year: String,
    pub country: String,
    pub label: String,
    pub catalog: String,
    /// "Vinyl", "2× Vinyl", "Cassette".
    pub format: String,
    pub sides: Vec<AlbumSide>,
}

impl Album {
    /// Tracks without a length, on every side.
    pub fn missing_lengths(&self) -> usize {
        self.sides.iter().flat_map(|s| &s.tracks).filter(|t| t.secs.is_none()).count()
    }

    pub fn track_count(&self) -> usize {
        self.sides.iter().map(|s| s.tracks.len()).sum()
    }
}

/// What the user typed: a barcode (8 to 14 digits, spaces allowed) or anything else, which is
/// searched as catalogue number and as names.
#[derive(Debug, Clone, PartialEq)]
pub enum Query {
    Barcode(String),
    Text(String),
}

pub fn query(text: &str) -> Query {
    let digits: String = text.chars().filter(|c| !c.is_whitespace() && *c != '-').collect();
    if (8..=14).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit()) {
        Query::Barcode(digits)
    } else {
        Query::Text(text.trim().to_string())
    }
}

/// The side letter of a position: "A1" → "A", "b" → "B", "AA2" → "AA"; None for "1" or "".
pub fn side_letter(position: &str) -> Option<String> {
    let letters: String = position.trim().chars().take_while(char::is_ascii_alphabetic).collect();
    (!letters.is_empty() && letters.len() <= 2).then(|| letters.to_ascii_uppercase())
}

/// The name of the n-th side (0 → "A").
fn side_name(n: usize) -> String {
    let mut s = String::new();
    let mut n = n;
    loop {
        s.insert(0, (b'A' + (n % 26) as u8) as char);
        if n < 26 {
            break;
        }
        n = n / 26 - 1;
    }
    s
}

/// The tracks of one medium into sides: by the letters of their positions, or (without letters)
/// two sides split where half the running time is reached. `first` is the number of sides before
/// this medium, for the names of guessed sides.
pub fn sides_of(tracks: Vec<AlbumTrack>, first: usize) -> Vec<AlbumSide> {
    if tracks.is_empty() {
        return Vec::new();
    }
    if tracks.iter().all(|t| side_letter(&t.position).is_some()) {
        let mut sides: Vec<AlbumSide> = Vec::new();
        for t in tracks {
            let name = side_letter(&t.position).unwrap_or_default();
            match sides.iter_mut().find(|s| s.name == name) {
                Some(s) => s.tracks.push(t),
                None => sides.push(AlbumSide { name, tracks: vec![t], guessed: false }),
            }
        }
        return sides;
    }
    // without letters: half the time on each side; with lengths missing, half the tracks
    let n = tracks.len();
    let split = if tracks.iter().all(|t| t.secs.is_some()) {
        let total: f64 = tracks.iter().filter_map(|t| t.secs).sum();
        let mut sum = 0.0;
        let mut at = n;
        for (i, t) in tracks.iter().enumerate() {
            let before = sum;
            sum += t.secs.unwrap_or(0.0);
            if sum >= total / 2.0 {
                // the track that crosses the middle goes where it leaves the halves closer
                at = if (total / 2.0 - before) < (sum - total / 2.0) { i } else { i + 1 };
                break;
            }
        }
        at.clamp(1, n.max(2) - 1)
    } else {
        n.div_ceil(2)
    };
    let mut rest = tracks;
    let second = rest.split_off(split.min(rest.len()));
    let mut out = vec![AlbumSide { name: side_name(first), tracks: rest, guessed: true }];
    if !second.is_empty() {
        out.push(AlbumSide { name: side_name(first + 1), tracks: second, guessed: true });
    }
    out
}

// ---------------------------------------------------------------- MusicBrainz

const MB: &str = "https://musicbrainz.org/ws/2";
/// Releases fetched per search at most from each source: a search stays a few seconds.
pub const MAX_RELEASES: usize = 5;

/// The release search: barcode, or catalogue number and names.
pub fn musicbrainz_search_url(q: &Query) -> String {
    let lucene = match q {
        Query::Barcode(b) => format!("barcode:{b}"),
        // the words unquoted: quoted, "Band Album" would have to be the title
        Query::Text(t) => format!("catno:\"{}\" OR {}", t.replace(['\\', '"'], ""), lucene_words(t)),
    };
    format!("{MB}/release?query={}&limit=25&fmt=json", discogs::escape(&lucene))
}

/// Words for a Lucene query, with its operator characters escaped.
fn lucene_words(text: &str) -> String {
    let mut out = String::new();
    for c in text.trim().chars() {
        if "+-&|!(){}[]^\"~*?:\\/".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// The ids of the releases of a search answer with at least one medium of the wanted kind.
pub fn musicbrainz_ids(json: &Value, media: Media) -> Vec<String> {
    json["releases"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter(|r| r["media"].as_array().is_some_and(|m| m.iter().any(|m| wanted(kind(m["format"].as_str().unwrap_or("")), media))))
                .filter_map(|r| r["id"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

fn credit(v: &Value) -> String {
    v.as_array()
        .map(|a| a.iter().map(|c| format!("{}{}", c["name"].as_str().unwrap_or(""), c["joinphrase"].as_str().unwrap_or(""))).collect::<String>())
        .unwrap_or_default()
}

/// "2× Vinyl" for two media of one kind; the first name when they differ.
fn format_line(kinds: &[Kind]) -> String {
    let word = |k: Kind| match k {
        Kind::Vinyl => "Vinyl",
        Kind::Cassette => "Cassette",
        Kind::Other => "Other",
    };
    match kinds {
        [] => String::new(),
        [k] => word(*k).to_string(),
        [k, ..] if kinds.iter().all(|x| x == k) => format!("{}× {}", kinds.len(), word(*k)),
        [k, ..] => word(*k).to_string(),
    }
}

/// A release looked up with `inc=recordings+artist-credits+labels`, its media of the wanted kind.
pub fn musicbrainz_album(rel: &Value, media: Media) -> Option<Album> {
    let artist = credit(&rel["artist-credit"]);
    let mut sides = Vec::new();
    let mut kinds = Vec::new();
    for m in rel["media"].as_array()? {
        let k = kind(m["format"].as_str().unwrap_or(""));
        if !wanted(k, media) {
            continue;
        }
        kinds.push(k);
        let tracks: Vec<AlbumTrack> = m["tracks"]
            .as_array()
            .map(|ts| {
                ts.iter()
                    .map(|t| {
                        let a = credit(&t["artist-credit"]);
                        AlbumTrack {
                            position: t["number"].as_str().unwrap_or("").to_string(),
                            title: t["title"].as_str().unwrap_or("").to_string(),
                            artist: if a.is_empty() { artist.clone() } else { a },
                            secs: t["length"].as_f64().map(|ms| (ms / 1000.0).round()),
                        }
                    })
                    .collect()
            })
            .unwrap_or_default();
        let before = sides.len();
        sides.extend(sides_of(tracks, before));
    }
    if sides.is_empty() {
        return None;
    }
    let label = &rel["label-info"][0];
    Some(Album {
        source: "MusicBrainz".into(),
        release_id: rel["id"].as_str().unwrap_or("").to_string(),
        artist,
        album: rel["title"].as_str().unwrap_or("").to_string(),
        year: rel["date"].as_str().unwrap_or("").chars().take(4).collect(),
        country: rel["country"].as_str().unwrap_or("").to_string(),
        label: label["label"]["name"].as_str().unwrap_or("").to_string(),
        catalog: label["catalog-number"].as_str().unwrap_or("").to_string(),
        format: format_line(&kinds),
        sides,
    })
}

/// Requests per address when MusicBrainz is busy.
const RETRIES: u32 = 4;

/// MusicBrainz allows one request a second.
const MB_INTERVAL: Duration = Duration::from_millis(1100);

fn musicbrainz_get(url: &str, last: &mut Option<Instant>) -> Result<Value, String> {
    if let Some(l) = *last {
        std::thread::sleep(MB_INTERVAL.saturating_sub(l.elapsed()));
    }
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(15))).http_status_as_error(false).build().into();
    for attempt in 0..RETRIES {
        *last = Some(Instant::now());
        let mut resp = agent
            .get(url)
            .header("User-Agent", crate::USER_AGENT)
            .header("Accept", "application/json")
            .call()
            .map_err(|_| t("MusicBrainz not reachable").to_string())?;
        match resp.status().as_u16() {
            200 => {
                let text = resp.body_mut().read_to_string().map_err(|e| e.to_string())?;
                return serde_json::from_str(&text).map_err(|e| e.to_string());
            }
            // MusicBrainz answers 503 when it is busy, often every other request: again after a
            // growing pause
            503 if attempt + 1 < RETRIES => std::thread::sleep(Duration::from_millis(1500 << attempt)),
            503 => return Err(t("MusicBrainz is busy right now; try again in a minute").into()),
            _ => return Err(t("MusicBrainz not reachable").into()),
        }
    }
    Err(t("MusicBrainz not reachable").into())
}

pub fn search_musicbrainz(q: &Query, media: Media) -> Result<Vec<Album>, String> {
    let mut last = None;
    let found = musicbrainz_get(&musicbrainz_search_url(q), &mut last)?;
    let mut out = Vec::new();
    for id in musicbrainz_ids(&found, media).into_iter().take(MAX_RELEASES) {
        let rel = musicbrainz_get(&format!("{MB}/release/{id}?inc=recordings+artist-credits+labels&fmt=json"), &mut last)?;
        out.extend(musicbrainz_album(&rel, media));
    }
    Ok(out)
}

// ---------------------------------------------------------------- Discogs

/// The release search: barcode, catalogue number or names, of the wanted media.
pub fn discogs_search_urls(q: &Query, media: Media) -> Vec<String> {
    let base = format!("{}/database/search?type=release&per_page=10", discogs::API);
    let formats: &[&str] = match media {
        Media::Vinyl => &["&format=Vinyl"],
        Media::Cassette => &["&format=Cassette"],
        Media::Both => &[""],
    };
    let mut urls = Vec::new();
    for f in formats {
        match q {
            Query::Barcode(b) => urls.push(format!("{base}{f}&barcode={}", discogs::escape(b))),
            Query::Text(t) => {
                urls.push(format!("{base}{f}&catno={}", discogs::escape(t)));
                urls.push(format!("{base}{f}&q={}", discogs::escape(t)));
            }
        }
    }
    urls
}

/// A Discogs release, its tracks per side.
pub fn discogs_album(id: u64, rel: &Value, media: Media) -> Option<Album> {
    let kinds: Vec<Kind> = rel["formats"]
        .as_array()
        .map(|a| {
            a.iter()
                .flat_map(|f| std::iter::repeat_n(kind(f["name"].as_str().unwrap_or("")), f["qty"].as_str().and_then(|q| q.parse().ok()).unwrap_or(1)))
                .collect()
        })
        .unwrap_or_default();
    if !kinds.iter().any(|k| wanted(*k, media)) {
        return None;
    }
    let artist = discogs::artists(&rel["artists"]);
    let tracks: Vec<AlbumTrack> = rel["tracklist"]
        .as_array()?
        .iter()
        .filter(|t| t["type_"].as_str().unwrap_or("track") == "track")
        .map(|t| {
            let a = discogs::artists(&t["artists"]);
            AlbumTrack {
                position: t["position"].as_str().unwrap_or("").trim().to_string(),
                title: t["title"].as_str().unwrap_or("").to_string(),
                artist: if a.is_empty() { artist.clone() } else { a },
                secs: discogs::seconds(t["duration"].as_str().unwrap_or("")).map(|s| s as f64),
            }
        })
        .collect();
    let sides = sides_of(tracks, 0);
    if sides.is_empty() {
        return None;
    }
    let label = &rel["labels"][0];
    Some(Album {
        source: "Discogs".into(),
        release_id: id.to_string(),
        artist,
        album: rel["title"].as_str().unwrap_or("").to_string(),
        year: rel["year"].as_u64().filter(|y| *y > 0).map(|y| y.to_string()).unwrap_or_default(),
        country: rel["country"].as_str().unwrap_or("").to_string(),
        label: label["name"].as_str().unwrap_or("").to_string(),
        catalog: label["catno"].as_str().filter(|c| *c != "none").unwrap_or("").to_string(),
        format: format_line(&kinds.into_iter().filter(|k| wanted(*k, media)).collect::<Vec<_>>()),
        sides,
    })
}

pub fn search_discogs(q: &Query, media: Media, token: &str) -> Result<Vec<Album>, String> {
    let mut client = discogs::Client::new(token);
    let mut ids: Vec<u64> = Vec::new();
    for url in discogs_search_urls(q, media) {
        for id in discogs::search_ids(&client.get(&url)?) {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        if ids.len() >= MAX_RELEASES {
            break;
        }
    }
    let mut out = Vec::new();
    for id in ids.into_iter().take(MAX_RELEASES) {
        let rel = client.get(&format!("{}/releases/{id}", discogs::API))?;
        out.extend(discogs_album(id, &rel, media));
    }
    Ok(out)
}

/// What a search over both sources found, and what failed on the way.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Found {
    pub albums: Vec<Album>,
    /// Per source that failed, the reason in words.
    pub failed: Vec<(String, String)>,
    /// Discogs was not asked: no token in the settings.
    pub discogs_skipped: bool,
}

/// Searches MusicBrainz and (with a token) Discogs; a source that fails does not stop the other.
pub fn search(text: &str, media: Media, discogs_token: &str) -> Found {
    let q = query(text);
    let mut found = Found::default();
    if matches!(&q, Query::Text(t) if t.is_empty()) {
        return found;
    }
    match search_musicbrainz(&q, media) {
        Ok(a) => found.albums.extend(a),
        Err(e) => found.failed.push(("MusicBrainz".into(), e)),
    }
    if discogs_token.trim().is_empty() {
        found.discogs_skipped = true;
    } else {
        match search_discogs(&q, media, discogs_token) {
            Ok(a) => found.albums.extend(a),
            Err(e) => found.failed.push(("Discogs".into(), e)),
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn tr(position: &str, secs: Option<f64>) -> AlbumTrack {
        AlbumTrack { position: position.into(), title: format!("Title {position}"), artist: "Band".into(), secs }
    }

    #[test]
    fn a_barcode_is_told_from_names_and_catalogue_numbers() {
        assert_eq!(query("4 006381 333931"), Query::Barcode("4006381333931".into()));
        assert_eq!(query("ABC 1234"), Query::Text("ABC 1234".into()));
        assert_eq!(query("1234"), Query::Text("1234".into()));
        assert_eq!(query(" Band Album "), Query::Text("Band Album".into()));
    }

    #[test]
    fn side_letters_come_from_the_position() {
        assert_eq!(side_letter("A1"), Some("A".into()));
        assert_eq!(side_letter("b"), Some("B".into()));
        assert_eq!(side_letter("AA2"), Some("AA".into()));
        assert_eq!(side_letter("3"), None);
        assert_eq!(side_letter(""), None);
    }

    #[test]
    fn tracks_with_letters_go_to_their_sides_in_order() {
        let s = sides_of(vec![tr("A1", Some(200.0)), tr("A2", None), tr("B1", Some(180.0))], 0);
        assert_eq!(s.len(), 2);
        assert_eq!((s[0].name.as_str(), s[0].tracks.len(), s[0].guessed), ("A", 2, false));
        assert_eq!((s[1].name.as_str(), s[1].tracks.len()), ("B", 1));
    }

    #[test]
    fn without_letters_a_medium_is_split_at_half_its_running_time() {
        let t = vec![tr("1", Some(300.0)), tr("2", Some(300.0)), tr("3", Some(500.0)), tr("4", Some(100.0)), tr("5", Some(400.0))];
        let s = sides_of(t, 2);
        assert_eq!(s.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["C", "D"]);
        assert!(s.iter().all(|s| s.guessed));
        // 1600 s in all: 300+300+500 = 1100 crosses 800 closer after track 2 (600) than after 3
        assert_eq!(s[0].tracks.len(), 2);
        let s = sides_of(vec![tr("1", None), tr("2", Some(100.0)), tr("3", None)], 0);
        assert_eq!((s[0].tracks.len(), s[1].tracks.len()), (2, 1), "half the tracks without lengths");
    }

    #[test]
    fn one_track_without_letters_is_one_side() {
        let s = sides_of(vec![tr("1", Some(1200.0))], 0);
        assert_eq!(s.len(), 1);
    }

    #[test]
    fn side_names_go_past_z() {
        assert_eq!(side_name(0), "A");
        assert_eq!(side_name(25), "Z");
        assert_eq!(side_name(26), "AA");
    }

    #[test]
    fn media_kinds_come_from_the_format_names() {
        assert_eq!(kind("12\" Vinyl"), Kind::Vinyl);
        assert_eq!(kind("Vinyl"), Kind::Vinyl);
        assert_eq!(kind("Cassette"), Kind::Cassette);
        assert_eq!(kind("CD"), Kind::Other);
        assert_eq!(kind("Digital Media"), Kind::Other);
    }

    #[test]
    fn the_musicbrainz_search_asks_for_the_barcode_or_the_catalogue_number_and_names() {
        let u = musicbrainz_search_url(&Query::Barcode("4006381333931".into()));
        assert!(u.contains("query=barcode%3A4006381333931"), "{u}");
        let u = musicbrainz_search_url(&Query::Text("ABC 1234".into()));
        assert!(u.contains("catno%3A%22ABC%201234%22%20OR%20ABC%201234"), "{u}");
        assert_eq!(lucene_words("AC/DC: Live!"), "AC\\/DC\\: Live\\!");
    }

    #[test]
    fn musicbrainz_hits_without_a_wanted_medium_are_left_out() {
        let j = json!({ "releases": [
            { "id": "r-cd", "media": [{ "format": "CD" }] },
            { "id": "r-lp", "media": [{ "format": "12\" Vinyl" }] },
            { "id": "r-mc", "media": [{ "format": "Cassette" }] },
        ]});
        assert_eq!(musicbrainz_ids(&j, Media::Vinyl), ["r-lp"]);
        assert_eq!(musicbrainz_ids(&j, Media::Both), ["r-lp", "r-mc"]);
    }

    fn mb_release() -> Value {
        json!({
            "id": "release-1", "title": "Album", "date": "1979-05-01", "country": "DE",
            "artist-credit": [{ "name": "Band", "joinphrase": "" }],
            "label-info": [{ "catalog-number": "ABC 1234", "label": { "name": "Label" } }],
            "media": [
                { "format": "CD", "tracks": [{ "number": "1", "title": "Bonus", "length": 1000 }] },
                { "format": "12\" Vinyl", "tracks": [
                    { "number": "A1", "title": "One", "length": 222_400 },
                    { "number": "A2", "title": "Two", "length": null },
                    { "number": "B1", "title": "Three", "length": 245_000,
                      "artist-credit": [{ "name": "Guest", "joinphrase": "" }] },
                ]},
            ],
        })
    }

    #[test]
    fn a_musicbrainz_release_brings_its_sides_with_lengths_and_names() {
        let a = musicbrainz_album(&mb_release(), Media::Vinyl).unwrap();
        assert_eq!(
            (a.artist.as_str(), a.album.as_str(), a.year.as_str(), a.catalog.as_str(), a.format.as_str()),
            ("Band", "Album", "1979", "ABC 1234", "Vinyl")
        );
        assert_eq!(a.sides.len(), 2, "the CD medium is left out");
        assert_eq!(a.sides[0].tracks[0].secs, Some(222.0));
        assert_eq!(a.missing_lengths(), 1);
        assert_eq!(a.sides[1].tracks[0].artist, "Guest");
        assert!(musicbrainz_album(&mb_release(), Media::Cassette).is_none());
    }

    #[test]
    fn the_discogs_search_asks_with_the_format_and_tries_the_catalogue_number_first() {
        let u = discogs_search_urls(&Query::Text("ABC 1234".into()), Media::Vinyl);
        assert_eq!(u.len(), 2);
        assert!(u[0].contains("&format=Vinyl&catno=ABC%201234"), "{}", u[0]);
        assert!(u[1].contains("&q=ABC%201234"));
        let u = discogs_search_urls(&Query::Barcode("4006381333931".into()), Media::Both);
        assert_eq!(u.len(), 1);
        assert!(u[0].ends_with("&barcode=4006381333931") && !u[0].contains("format="));
    }

    fn discogs_release() -> Value {
        json!({
            "title": "Album", "year": 1980, "country": "UK",
            "artists": [{ "name": "Band (2)", "anv": "", "join": "" }],
            "labels": [{ "name": "Label", "catno": "ABC 1234 MC" }],
            "formats": [{ "name": "Cassette", "qty": "1" }],
            "tracklist": [
                { "type_": "heading", "position": "", "title": "Side One" },
                { "type_": "track", "position": "A1", "title": "One", "duration": "3:42" },
                { "type_": "track", "position": "A2", "title": "Two", "duration": "" },
                { "type_": "track", "position": "B1", "title": "Three", "duration": "5:01" },
            ],
        })
    }

    #[test]
    fn a_discogs_release_brings_its_sides_and_skips_headings() {
        let a = discogs_album(42, &discogs_release(), Media::Both).unwrap();
        assert_eq!(
            (a.source.as_str(), a.release_id.as_str(), a.artist.as_str(), a.year.as_str(), a.format.as_str()),
            ("Discogs", "42", "Band", "1980", "Cassette")
        );
        assert_eq!(a.catalog, "ABC 1234 MC");
        assert_eq!(a.track_count(), 3);
        assert_eq!(a.sides[0].tracks[0].secs, Some(222.0));
        assert_eq!(a.missing_lengths(), 1);
        assert!(discogs_album(42, &discogs_release(), Media::Vinyl).is_none());
    }

    #[test]
    fn two_records_are_named_as_two() {
        assert_eq!(format_line(&[Kind::Vinyl, Kind::Vinyl]), "2× Vinyl");
        assert_eq!(format_line(&[Kind::Cassette]), "Cassette");
    }

    #[test]
    fn an_empty_search_asks_nobody() {
        assert_eq!(search("  ", Media::Both, "token"), Found::default());
    }

    /// Needs the network and a search text in `PSYAUDIO_ALBUM_QUERY`:
    /// `cargo test -p psyaudio-core -- --ignored searches_musicbrainz --nocapture`.
    #[test]
    #[ignore]
    fn searches_musicbrainz_for_a_record() {
        let text = std::env::var("PSYAUDIO_ALBUM_QUERY").expect("PSYAUDIO_ALBUM_QUERY");
        let found = search(&text, Media::Vinyl, "");
        println!("{:#?}", found.albums.iter().map(|a| (&a.album, &a.format, a.sides.len(), a.missing_lengths())).collect::<Vec<_>>());
        assert!(found.failed.is_empty(), "{:?}", found.failed);
        assert!(!found.albums.is_empty());
    }
}

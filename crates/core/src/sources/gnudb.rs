//! gnudb.org, the free CDDB: titles by the disc's table of contents. As its guide for programs
//! asks: a `cddb query` with the TOC first, then a `cddb read` with the id the query returns
//! (never the freedb id), protocol level 6 (UTF-8), and the user's own e-mail address in the
//! `hello` (entered in the settings). One disc per lookup, nothing kept: gnudb allows personal,
//! non-commercial use and no copies of its data.

use crate::cdrip::{DiscMeta, Toc};
use crate::i18n::t;
use std::time::Duration;

const CGI: &str = "https://gnudb.gnudb.org/~cddb/cddb.cgi";
/// More entries than this for one disc are not read: one lookup stays a handful of requests.
const MAX_READS: usize = 3;

/// An address that looks like one: something@host.tld, no spaces.
pub fn valid_email(email: &str) -> bool {
    let e = email.trim();
    let Some((user, host)) = e.split_once('@') else { return false };
    !user.is_empty() && host.contains('.') && !host.starts_with('.') && !host.ends_with('.') && !e.contains(char::is_whitespace) && !host.contains('@')
}

/// Escapes a value for the cgi: letters, digits and `.-_` stay, the rest as %XX.
fn escape(v: &str) -> String {
    v.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'.' | b'-' | b'_' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// `hello=user+host+PsyAudio+1.1.0`: the user's address split at the @, then the program.
pub fn hello(email: &str) -> Option<String> {
    let e = email.trim();
    if !valid_email(e) {
        return None;
    }
    let (user, host) = e.split_once('@')?;
    Some(format!("{}+{}+PsyAudio+{}", escape(user), escape(host), env!("CARGO_PKG_VERSION")))
}

/// `cddb query <freedb id> <tracks> <offset>… <seconds>`, offsets in frames from the disc start.
pub fn query_command(toc: &Toc) -> String {
    let mut cmd = format!("cddb+query+{:08x}+{}", crate::cdrip::freedb_id(toc), toc.tracks.len());
    for t in &toc.tracks {
        cmd += &format!("+{}", t.lba + 150);
    }
    cmd + &format!("+{}", (toc.leadout + 150) / 75)
}

fn url(cmd: &str, hello: &str) -> String {
    format!("{CGI}?cmd={cmd}&hello={hello}&proto=6")
}

/// One entry a query found: category, gnudb id, "Artist / Album".
#[derive(Clone, Debug, PartialEq)]
pub struct Match {
    pub category: String,
    pub id: String,
    pub title: String,
}

fn match_line(line: &str) -> Option<Match> {
    let mut it = line.splitn(3, ' ');
    let category = it.next()?.to_string();
    let id = it.next()?.to_string();
    let title = it.next().unwrap_or("").trim().to_string();
    let safe = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric());
    (safe(&category) && safe(&id)).then_some(Match { category, id, title })
}

/// The query's answer: 200 one entry; 210/211 a list up to "."; 202 none.
pub fn parse_query(reply: &str) -> Result<Vec<Match>, String> {
    let mut lines = reply.lines().map(str::trim_end);
    let first = lines.next().unwrap_or("");
    let code = first.get(..3).unwrap_or("");
    match code {
        "200" => Ok(match_line(first.get(4..).unwrap_or("")).into_iter().collect()),
        "210" | "211" => Ok(lines.take_while(|l| *l != ".").filter_map(match_line).collect()),
        "202" => Ok(Vec::new()),
        _ => Err(why(code)),
    }
}

/// A reply code in words.
fn why(code: &str) -> String {
    match code {
        "429" => t("gnudb is busy right now; try again in a while").into(),
        "403" => t("gnudb has a broken entry for this disc").into(),
        "401" => t("gnudb no longer has this entry").into(),
        _ => t("gnudb did not understand the request").into(),
    }
}

/// An entry (`cddb read`) as track info. `audio` is the number of audio tracks; the entry names
/// every track of the disc, data tracks too.
pub fn parse_read(reply: &str, toc: &Toc) -> Result<DiscMeta, String> {
    let mut lines = reply.lines().map(str::trim_end);
    let first = lines.next().unwrap_or("");
    if !first.starts_with("210") {
        return Err(why(first.get(..3).unwrap_or("")));
    }
    let mut fields: Vec<(String, String)> = Vec::new();
    for line in lines.take_while(|l| *l != ".") {
        if line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else { continue };
        // a long value goes on in a line with the same key
        match fields.iter_mut().find(|(k, _)| k == key) {
            Some((_, v)) => v.push_str(value),
            None => fields.push((key.to_string(), value.to_string())),
        }
    }
    let get = |k: &str| fields.iter().find(|(key, _)| key == k).map(|(_, v)| v.trim().to_string()).unwrap_or_default();
    let dtitle = get("DTITLE");
    let (artist, album) = match dtitle.split_once(" / ") {
        Some((a, b)) => (a.trim().to_string(), b.trim().to_string()),
        None => (dtitle.clone(), dtitle.clone()),
    };
    let various = artist.to_lowercase().starts_with("various");
    let tracks = toc
        .tracks
        .iter()
        .enumerate()
        .filter(|(_, tr)| tr.audio)
        .map(|(i, _)| {
            let title = get(&format!("TTITLE{i}"));
            match title.split_once(" / ") {
                Some((a, ti)) if various => (ti.trim().to_string(), a.trim().to_string(), String::new()),
                _ => (title, artist.clone(), String::new()),
            }
        })
        .collect();
    let year = get("DYEAR");
    Ok(DiscMeta {
        source: "gnudb".into(),
        artist,
        album,
        year: if year.len() == 4 && year.bytes().all(|b| b.is_ascii_digit()) { year } else { String::new() },
        genre: get("DGENRE"),
        disc: 1,
        disc_total: 1,
        tracks,
        ..DiscMeta::default()
    })
}

fn get(agent: &ureq::Agent, url: &str) -> Result<String, String> {
    let mut resp = agent.get(url).header("User-Agent", crate::USER_AGENT).call().map_err(|e| match e {
        ureq::Error::StatusCode(429) => why("429"),
        ureq::Error::Timeout(_) => t("gnudb did not answer in time").to_string(),
        _ => t("gnudb not reachable").to_string(),
    })?;
    resp.body_mut().read_to_string().map_err(|e| e.to_string())
}

/// Looks the disc up: one query, then at most [`MAX_READS`] entries. No entry is no error.
pub fn lookup(toc: &Toc, email: &str) -> Result<Vec<DiscMeta>, String> {
    let hello = hello(email).ok_or_else(|| t("gnudb needs your e-mail address (Settings)").to_string())?;
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(10))).build().into();
    let found = parse_query(&get(&agent, &url(&query_command(toc), &hello))?)?;
    let mut out: Vec<DiscMeta> = Vec::new();
    for m in found.iter().take(MAX_READS) {
        let reply = get(&agent, &url(&format!("cddb+read+{}+{}", m.category, m.id), &hello))?;
        let meta = parse_read(&reply, toc)?;
        if !out.iter().any(|o| o.artist == meta.artist && o.album == meta.album && o.tracks == meta.tracks) {
            out.push(meta);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cdrip::TocTrack;

    fn toc() -> Toc {
        Toc {
            tracks: vec![
                TocTrack { number: 1, lba: 0, audio: true },
                TocTrack { number: 2, lba: 15000, audio: true },
                TocTrack { number: 3, lba: 30000, audio: false },
            ],
            leadout: 40000,
        }
    }

    #[test]
    fn email_and_hello() {
        assert!(valid_email(" someone@example.org "));
        for bad in ["", "someone", "@example.org", "someone@example", "some one@example.org", "a@b@c.d", "a@.org"] {
            assert!(!valid_email(bad), "{bad}");
        }
        let h = hello("first.last+tag@mail.example.org").unwrap();
        assert!(h.starts_with("first.last%2Btag+mail.example.org+PsyAudio+"), "{h}");
        assert_eq!(hello("nope"), None);
    }

    #[test]
    fn the_query_names_every_track_in_frames() {
        let id = format!("{:08x}", crate::cdrip::freedb_id(&toc()));
        assert_eq!(query_command(&toc()), format!("cddb+query+{id}+3+150+15150+30150+535"));
        assert!(url("cddb+query", "h").ends_with("?cmd=cddb+query&hello=h&proto=6"));
    }

    #[test]
    fn query_answers() {
        assert_eq!(
            parse_query("200 rock 9a09340d Band / Album\r\n").unwrap(),
            vec![Match { category: "rock".into(), id: "9a09340d".into(), title: "Band / Album".into() }]
        );
        let list = parse_query("211 Found inexact matches, list follows\nrock aa01 Band / Album\nmisc bb02 Band / Album (Live)\n.\n").unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[1].id, "bb02");
        assert_eq!(parse_query("210 Found exact matches\ndata cc03 X / Y\n.\n").unwrap()[0].category, "data");
        assert!(parse_query("202 No match found\n").unwrap().is_empty());
        assert!(parse_query("429 Too Many Requests").unwrap_err().contains("busy"));
        // nothing odd reaches the next request's address
        assert!(parse_query("200 rock 9a0&x=1 Band / Album").unwrap().is_empty());
    }

    #[test]
    fn an_entry_as_track_info() {
        let reply = "210 rock aa01 CD database entry follows\n# xmcd\nDISCID=aa01\nDTITLE=Band / Al\nDTITLE=bum\nDYEAR=2001\nDGENRE=Rock\nTTITLE0=One\nTTITLE1=Two\nTTITLE2=Data\nEXTD=\n.\n";
        let m = parse_read(reply, &toc()).unwrap();
        assert_eq!((m.artist.as_str(), m.album.as_str(), m.year.as_str(), m.genre.as_str()), ("Band", "Album", "2001", "Rock"));
        assert_eq!(m.source, "gnudb");
        assert!(m.release_id.is_empty(), "no cover from gnudb");
        let titles: Vec<&str> = m.tracks.iter().map(|t| t.0.as_str()).collect();
        assert_eq!(titles, ["One", "Two"], "the data track is left out");
    }

    #[test]
    fn a_compilation_names_the_artist_per_track() {
        let reply = "210 misc bb02 x\nDTITLE=Various Artists / Mix\nDYEAR=n/a\nTTITLE0=Band A / One\nTTITLE1=Two\n.\n";
        let m = parse_read(reply, &toc()).unwrap();
        assert_eq!(m.tracks[0], ("One".into(), "Band A".into(), String::new()));
        assert_eq!(m.tracks[1].1, "Various Artists");
        assert_eq!(m.year, "", "only a four-digit year is taken");
        assert!(parse_read("401 No such CD entry in database.", &toc()).is_err());
    }
}

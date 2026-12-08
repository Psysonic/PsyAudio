//! Covers picked by hand on COV, the cover search at covers.musichoarders.xyz.
//!
//! COV searches many shops and streaming services at once. Its rules allow programs to open the
//! site with a search filled in and to receive the cover the user clicks, but not to query it on
//! their own; so this is never part of an automatic run.
//!
//! The handover is COV's remote protocol over HTTP: the site is opened with `remote.port` set to
//! a port on this machine. It then asks `/lifeline` and keeps that request open; answering it
//! closes the page. A click on a cover is a POST to `/remote/pick` with the result as JSON; the
//! answer's text, if it is not OK, is shown on the site as an error.

use std::io::{ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, SyncSender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const NAME: &str = "COV";
pub const SITE: &str = "https://covers.musichoarders.xyz";
/// Only the site itself may hand over a cover.
const ORIGIN: &str = SITE;
/// How long a click waits for the program's answer.
const PICK_WAIT: Duration = Duration::from_secs(120);
/// Without a connected page this long, the tab counts as closed (a reload connects again at once).
const RELOAD_GRACE: Duration = Duration::from_secs(3);
/// The smallest cover side taken, in pixels.
pub const MIN_SIDE: u32 = 500;

fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// The site with the search filled in and started, connected to `port`.
pub fn site_url(artist: &str, album: &str, port: u16, text: &str) -> String {
    let agent = format!("PsyAudio/{}", env!("CARGO_PKG_VERSION"));
    let port = port.to_string();
    let query: Vec<String> = [("artist", artist.trim()), ("album", album.trim()), ("remote.port", &port), ("remote.agent", &agent), ("remote.text", text)]
        .iter()
        .filter(|(_, v)| !v.is_empty())
        .map(|(k, v)| format!("{k}={}", encode(v)))
        .collect();
    format!("{SITE}/?{}", query.join("&"))
}

/// The address of the big cover in a pick message; None if there is none that can be loaded.
pub fn image_url(message: &serde_json::Value) -> Option<String> {
    message.get("bigCoverUrl")?.as_str().filter(|u| u.starts_with("https://")).map(str::to_string)
}

/// COV names its sources by lowercase IDs; the names as the site shows them.
const SOURCE_NAMES: &[(&str, &str)] = &[
    ("amazonmusic", "Amazon Music"),
    ("applemusic", "Apple Music"),
    ("bandcamp", "Bandcamp"),
    ("beatport", "Beatport"),
    ("deezer", "Deezer"),
    ("discogs", "Discogs"),
    ("fanarttv", "Fanart.tv"),
    ("itunes", "iTunes"),
    ("lastfm", "Last.fm"),
    ("musicbrainz", "MusicBrainz"),
    ("qobuz", "Qobuz"),
    ("soundcloud", "SoundCloud"),
    ("spotify", "Spotify"),
    ("tidal", "TIDAL"),
];

/// Where COV found the cover, e.g. "Amazon Music"; "" if the message does not say.
pub fn source_name(message: &serde_json::Value) -> String {
    let Some(source) = message.get("source").and_then(|s| s.as_str()).map(str::trim).filter(|s| !s.is_empty()) else {
        return String::new();
    };
    if let Some((_, name)) = SOURCE_NAMES.iter().find(|(id, _)| id.eq_ignore_ascii_case(source)) {
        return (*name).to_string();
    }
    let mut c = source.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

/// Width and height of a JPEG or PNG picture, from its header.
pub fn image_size(data: &[u8]) -> Option<(u32, u32)> {
    if data.starts_with(b"\x89PNG\r\n\x1a\n") && data.len() >= 24 && &data[12..16] == b"IHDR" {
        let n = |i: usize| u32::from_be_bytes([data[i], data[i + 1], data[i + 2], data[i + 3]]);
        return Some((n(16), n(20)));
    }
    if !data.starts_with(&[0xFF, 0xD8]) {
        return None;
    }
    let mut i = 2;
    while i + 9 < data.len() {
        if data[i] != 0xFF {
            i += 1;
            continue;
        }
        let marker = data[i + 1];
        if marker == 0xFF || marker == 0x01 || (0xD0..=0xD8).contains(&marker) {
            i += if marker == 0xFF { 1 } else { 2 };
            continue;
        }
        let len = u16::from_be_bytes([data[i + 2], data[i + 3]]) as usize;
        // start of frame (baseline, progressive, …), not DHT, JPG or DAC
        if (0xC0..=0xCF).contains(&marker) && ![0xC4, 0xC8, 0xCC].contains(&marker) {
            let h = u16::from_be_bytes([data[i + 5], data[i + 6]]) as u32;
            let w = u16::from_be_bytes([data[i + 7], data[i + 8]]) as u32;
            return Some((w, h));
        }
        i += 2 + len;
    }
    None
}

/// Why a picked cover is refused (shown on COV's page), or None to take it.
pub fn refusal(data: &[u8]) -> Option<String> {
    use crate::i18n::{t, tf};
    if let Err(why) = crate::cover::check(data) {
        return Some(why);
    }
    let Some((w, h)) = image_size(data) else {
        return Some(t("No readable picture").to_string());
    };
    (w < MIN_SIDE || h < MIN_SIDE)
        .then(|| tf(t("Cover too small ({0}×{1}, at least {2})"), &[("0", w.to_string()), ("1", h.to_string()), ("2", MIN_SIDE.to_string())]))
}

/// A cover the user clicked. `reply` answers the site: None takes it, a text refuses it.
pub struct Pick {
    pub data: Vec<u8>,
    pub source: String,
    answer: SyncSender<Option<String>>,
}

impl Pick {
    pub fn reply(&self, error: Option<String>) {
        let _ = self.answer.try_send(error);
    }
}

type Fetch = dyn Fn(&str) -> Result<Vec<u8>, String> + Send + Sync;

struct Pages {
    open: u32,
    seen: bool,
    left: Instant,
}

struct Shared {
    done: AtomicBool,
    pages: Mutex<Pages>,
    picks: Mutex<Sender<Pick>>,
    fetch: Box<Fetch>,
}

/// The local end of the handover, for one album at a time.
pub struct Bridge {
    port: u16,
    shared: Arc<Shared>,
    picks: Receiver<Pick>,
}

impl Bridge {
    /// Listens on a free port of 127.0.0.1; `fetch` loads the picked cover.
    pub fn start(fetch: Box<Fetch>) -> std::io::Result<Bridge> {
        let listener = TcpListener::bind(("127.0.0.1", 0))?;
        listener.set_nonblocking(true)?;
        let port = listener.local_addr()?.port();
        let (tx, picks) = mpsc::channel();
        let shared = Arc::new(Shared {
            done: AtomicBool::new(false),
            pages: Mutex::new(Pages { open: 0, seen: false, left: Instant::now() }),
            picks: Mutex::new(tx),
            fetch,
        });
        let s = shared.clone();
        std::thread::spawn(move || {
            while !s.done.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((conn, _)) => {
                        let s = s.clone();
                        std::thread::spawn(move || handle(conn, &s));
                    }
                    Err(e) if e.kind() == ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(30)),
                    Err(_) => std::thread::sleep(Duration::from_millis(30)),
                }
            }
        });
        Ok(Bridge { port, shared, picks })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// The next cover clicked, waiting at most `wait`.
    pub fn next_pick(&self, wait: Duration) -> Option<Pick> {
        self.picks.recv_timeout(wait).ok()
    }

    /// True once the site was open and no page has been connected for a moment.
    pub fn tab_closed(&self) -> bool {
        let p = self.shared.pages.lock().unwrap_or_else(|e| e.into_inner());
        p.seen && p.open == 0 && p.left.elapsed() > RELOAD_GRACE
    }
}

impl Drop for Bridge {
    /// Closes the page (its lifeline is answered) and stops listening.
    fn drop(&mut self) {
        self.shared.done.store(true, Ordering::Relaxed);
    }
}

/// One request: method, path, Origin and body.
struct Request {
    method: String,
    path: String,
    origin: Option<String>,
    body: Vec<u8>,
}

fn read_request(conn: &mut TcpStream) -> Option<Request> {
    conn.set_read_timeout(Some(Duration::from_secs(10))).ok()?;
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let head_end = loop {
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i + 4;
        }
        if buf.len() > 64 * 1024 {
            return None;
        }
        let n = conn.read(&mut chunk).ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).into_owned();
    let mut lines = head.split("\r\n");
    let mut first = lines.next()?.split(' ');
    let (method, path) = (first.next()?.to_string(), first.next()?.to_string());
    let mut origin = None;
    let mut length = 0usize;
    for line in lines {
        let Some((k, v)) = line.split_once(':') else { continue };
        match k.trim().to_ascii_lowercase().as_str() {
            "origin" => origin = Some(v.trim().to_string()),
            "content-length" => length = v.trim().parse().unwrap_or(0),
            _ => {}
        }
    }
    let length = length.min(1_000_000);
    let mut body = buf[head_end..].to_vec();
    while body.len() < length {
        let n = conn.read(&mut chunk).ok()?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..n]);
    }
    body.truncate(length);
    Some(Request { method, path, origin, body })
}

fn respond(conn: &mut TcpStream, allowed: bool, status: u16, text: &str) {
    let reason = match status {
        200 => "OK",
        204 => "No Content",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        409 => "Conflict",
        502 => "Bad Gateway",
        _ => "Gateway Timeout",
    };
    let mut head = format!("HTTP/1.1 {status} {reason}\r\n");
    if allowed {
        head += &format!(
            "Access-Control-Allow-Origin: {ORIGIN}\r\nAccess-Control-Allow-Methods: GET, POST, OPTIONS\r\nAccess-Control-Allow-Headers: Content-Type\r\nAccess-Control-Allow-Private-Network: true\r\nVary: Origin\r\n"
        );
    }
    head += &format!("Content-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", text.len());
    let _ = conn.set_nonblocking(false);
    let _ = conn.write_all(head.as_bytes());
    let _ = conn.write_all(text.as_bytes());
    let _ = conn.flush();
}

/// True if the browser closed the connection (the tab was closed).
fn hung_up(conn: &TcpStream) -> bool {
    let mut b = [0u8; 1];
    match conn.peek(&mut b) {
        Ok(0) => true,
        Ok(_) => false,
        Err(e) => e.kind() != ErrorKind::WouldBlock,
    }
}

fn handle(mut conn: TcpStream, s: &Shared) {
    let Some(req) = read_request(&mut conn) else { return };
    let allowed = req.origin.as_deref() == Some(ORIGIN);
    match (req.method.as_str(), req.path.as_str()) {
        ("OPTIONS", _) => respond(&mut conn, allowed, if allowed { 204 } else { 403 }, ""),
        ("GET", "/lifeline") if allowed => {
            {
                let mut p = s.pages.lock().unwrap_or_else(|e| e.into_inner());
                p.open += 1;
                p.seen = true;
            }
            let _ = conn.set_nonblocking(true);
            let mut closed = false;
            while !s.done.load(Ordering::Relaxed) {
                if hung_up(&conn) {
                    closed = true;
                    break;
                }
                std::thread::sleep(Duration::from_millis(250));
            }
            if !closed {
                respond(&mut conn, true, 200, "ok");
            }
            let mut p = s.pages.lock().unwrap_or_else(|e| e.into_inner());
            p.open = p.open.saturating_sub(1);
            p.left = Instant::now();
        }
        ("POST", "/remote/pick") if allowed => {
            let (status, text) = picked(s, &req.body);
            respond(&mut conn, true, status, &text);
        }
        _ => respond(&mut conn, allowed, 404, ""),
    }
}

fn picked(s: &Shared, body: &[u8]) -> (u16, String) {
    let Ok(message) = serde_json::from_slice::<serde_json::Value>(body) else {
        return (400, "Unreadable message".into());
    };
    let Some(url) = image_url(&message) else {
        return (400, "No cover address".into());
    };
    let data = match (s.fetch)(&url) {
        Ok(d) => d,
        Err(e) => return (502, e.lines().next().unwrap_or_default().to_string()),
    };
    let (answer, reply) = mpsc::sync_channel(1);
    let pick = Pick { data, source: source_name(&message), answer };
    if s.picks.lock().unwrap_or_else(|e| e.into_inner()).send(pick).is_err() {
        return (504, "PsyAudio did not answer".into());
    }
    match reply.recv_timeout(PICK_WAIT) {
        Ok(None) => (200, String::new()),
        Ok(Some(error)) => (409, error),
        Err(_) => (504, "PsyAudio did not answer".into()),
    }
}

/// Loads a picked cover. Shops refuse programs that do not look like a browser.
pub fn fetch_cover(url: &str) -> Result<Vec<u8>, String> {
    const BROWSER: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36";
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(30))).build().into();
    let mut resp = agent.get(url).header("User-Agent", BROWSER).call().map_err(|e| e.to_string())?;
    resp.body_mut().with_config().limit(30 * 1024 * 1024).read_to_vec().map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(w: u32, h: u32) -> Vec<u8> {
        let mut d = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        d.extend_from_slice(&w.to_be_bytes());
        d.extend_from_slice(&h.to_be_bytes());
        d.extend_from_slice(&[8, 2, 0, 0, 0]);
        d
    }

    fn jpeg(w: u16, h: u16) -> Vec<u8> {
        let mut d = vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 4, 0, 0, 0xFF, 0xC0, 0, 11, 8];
        d.extend_from_slice(&h.to_be_bytes());
        d.extend_from_slice(&w.to_be_bytes());
        d.extend_from_slice(&[1, 1, 0x11, 0, 0xFF, 0xD9]);
        d
    }

    #[test]
    fn the_site_opens_with_the_search_and_the_port() {
        let url = site_url(" Band ", "Album & Co", 51234, "");
        assert_eq!(url, format!("{SITE}/?artist=Band&album=Album%20%26%20Co&remote.port=51234&remote.agent=PsyAudio%2F{}", env!("CARGO_PKG_VERSION")));
        assert!(!site_url("", "Album", 1, "").contains("artist="), "empty fields are left out");
    }

    #[test]
    fn a_pick_names_its_cover_and_where_it_comes_from() {
        let m = serde_json::json!({"bigCoverUrl": "https://example.com/big.jpg", "source": "amazonmusic"});
        assert_eq!(image_url(&m).as_deref(), Some("https://example.com/big.jpg"));
        assert_eq!(source_name(&m), "Amazon Music");
        assert_eq!(source_name(&serde_json::json!({"source": "newshop"})), "Newshop");
        assert_eq!(source_name(&serde_json::json!({})), "");
        assert_eq!(image_url(&serde_json::json!({"bigCoverUrl": "http://example.com/a.jpg"})), None, "only https");
    }

    #[test]
    fn picture_sizes_are_read_from_the_header() {
        assert_eq!(image_size(&png(1400, 1200)), Some((1400, 1200)));
        assert_eq!(image_size(&jpeg(600, 500)), Some((600, 500)));
        assert_eq!(image_size(b"GIF89a"), None);
    }

    #[test]
    fn small_and_unreadable_covers_are_refused() {
        assert_eq!(refusal(&png(1000, 1000)), None);
        assert!(refusal(&jpeg(300, 300)).unwrap().contains("300"));
        assert!(refusal(b"<html>").is_some());
    }

    fn send(port: u16, request: &str) -> String {
        let mut c = TcpStream::connect(("127.0.0.1", port)).unwrap();
        c.write_all(request.as_bytes()).unwrap();
        let mut out = String::new();
        let _ = c.read_to_string(&mut out);
        out
    }

    #[test]
    fn a_click_on_the_site_hands_over_the_cover_and_its_answer() {
        let bridge = Bridge::start(Box::new(|url| if url.ends_with("big.png") { Ok(png(1200, 1200)) } else { Err("gone".into()) })).unwrap();
        let port = bridge.port();
        let body = r#"{"bigCoverUrl":"https://example.com/big.png","source":"qobuz"}"#;
        let post = format!(
            "POST /remote/pick HTTP/1.1\r\nHost: x\r\nOrigin: {SITE}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        );
        let site = std::thread::spawn(move || send(port, &post));
        let pick = bridge.next_pick(Duration::from_secs(5)).expect("the click arrives");
        assert_eq!(pick.source, "Qobuz");
        assert_eq!(image_size(&pick.data), Some((1200, 1200)));
        pick.reply(Some("Cover too small".into()));
        let answer = site.join().unwrap();
        assert!(answer.starts_with("HTTP/1.1 409"), "{answer}");
        assert!(answer.contains(&format!("Access-Control-Allow-Origin: {SITE}")));
        assert!(answer.ends_with("Cover too small"));
    }

    #[test]
    fn other_sites_cannot_hand_over_anything() {
        let bridge = Bridge::start(Box::new(|_| Ok(Vec::new()))).unwrap();
        let body = r#"{"bigCoverUrl":"https://example.com/big.png"}"#;
        let post = format!("POST /remote/pick HTTP/1.1\r\nOrigin: https://evil.example\r\nContent-Length: {}\r\n\r\n{body}", body.len());
        let answer = send(bridge.port(), &post);
        assert!(answer.starts_with("HTTP/1.1 404"), "{answer}");
        assert!(!answer.contains("Access-Control-Allow-Origin"));
        assert!(bridge.next_pick(Duration::from_millis(100)).is_none());
        let pre = send(bridge.port(), &format!("OPTIONS /remote/pick HTTP/1.1\r\nOrigin: {SITE}\r\nAccess-Control-Request-Private-Network: true\r\n\r\n"));
        assert!(pre.starts_with("HTTP/1.1 204") && pre.contains("Access-Control-Allow-Private-Network: true"), "{pre}");
    }

    #[test]
    fn the_lifeline_shows_whether_the_tab_is_open_and_closes_it() {
        let bridge = Bridge::start(Box::new(|_| Ok(Vec::new()))).unwrap();
        let port = bridge.port();
        assert!(!bridge.tab_closed(), "not yet opened is not closed");
        let page = std::thread::spawn(move || send(port, &format!("GET /lifeline HTTP/1.1\r\nOrigin: {SITE}\r\n\r\n")));
        let start = Instant::now();
        while bridge.shared.pages.lock().unwrap().open == 0 && start.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(!bridge.tab_closed(), "an open page");
        drop(bridge);
        let answer = page.join().unwrap();
        assert!(answer.starts_with("HTTP/1.1 200") && answer.ends_with("ok"), "stopping answers the lifeline: {answer}");
    }

    #[test]
    fn a_closed_tab_counts_after_a_moment() {
        let bridge = Bridge::start(Box::new(|_| Ok(Vec::new()))).unwrap();
        {
            let mut p = bridge.shared.pages.lock().unwrap();
            p.seen = true;
            p.left = Instant::now() - RELOAD_GRACE - Duration::from_millis(10);
        }
        assert!(bridge.tab_closed());
        bridge.shared.pages.lock().unwrap().left = Instant::now();
        assert!(!bridge.tab_closed(), "a reload gets a moment to connect again");
    }
}

//! "What's new" of a release from GitHub: the `whats-new.md` asset that every release carries
//! (written from WHATS_NEW.md by the release workflow), kept per version in the cache folder so
//! it is fetched once. The app falls back to the text built into it when this gives nothing.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

const DOWNLOADS: &str = "https://github.com/Psysonic/PsyAudio/releases/download/v";
const RELEASES: &str = "https://github.com/Psysonic/PsyAudio/releases/tag/v";
/// More is not a release note: anything bigger is ignored.
pub const MAX_BYTES: u64 = 64 * 1024;

/// "1.1.0" or "1.1.0-rc.2"; nothing else is put into an address or a file name.
pub fn valid_version(version: &str) -> bool {
    let (core, pre) = match version.split_once('-') {
        Some((core, pre)) => (core, Some(pre)),
        None => (version, None),
    };
    let number = |s: &str| !s.is_empty() && s.len() <= 6 && s.bytes().all(|b| b.is_ascii_digit());
    let parts: Vec<&str> = core.split('.').collect();
    if parts.len() != 3 || !parts.iter().all(|n| number(n)) {
        return false;
    }
    match pre {
        None => true,
        Some(pre) => pre.strip_prefix("rc.").is_some_and(number),
    }
}

/// The release page of `version` on GitHub.
pub fn release_page(version: &str) -> Option<String> {
    valid_version(version).then(|| format!("{RELEASES}{version}"))
}

/// The `whats-new.md` asset of the release of `version`.
pub fn asset_url(version: &str) -> Option<String> {
    valid_version(version).then(|| format!("{DOWNLOADS}{version}/whats-new.md"))
}

/// Where the text of `version` is kept: `<cache>/whats-new/<version>.md`.
pub fn cache_file(cache: &Path, version: &str) -> Option<PathBuf> {
    valid_version(version).then(|| cache.join("whats-new").join(format!("{version}.md")))
}

/// The highlights of `version`: from the cache, else fetched (and kept); None when neither
/// gives any text. `fetch` gets the asset's address.
pub fn highlights(cache: &Path, version: &str, fetch: impl Fn(&str) -> Option<String>) -> Option<String> {
    let file = cache_file(cache, version)?;
    if let Ok(text) = std::fs::read_to_string(&file) {
        if !text.trim().is_empty() {
            return Some(text.trim().to_string());
        }
    }
    let text = fetch(&asset_url(version)?)?.trim().to_string();
    if text.is_empty() {
        return None;
    }
    // a cache that cannot be written only means fetching again next time
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir).and_then(|_| std::fs::write(&file, &text));
    }
    Some(text)
}

/// GET of a small text file: None on any failure, a status other than 200 or more than
/// [`MAX_BYTES`].
pub fn fetch_text(url: &str) -> Option<String> {
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(10))).build().into();
    let mut resp = agent.get(url).header("User-Agent", crate::USER_AGENT).call().ok()?;
    if resp.status() != 200 {
        return None;
    }
    let mut buf = Vec::new();
    resp.body_mut().as_reader().take(MAX_BYTES + 1).read_to_end(&mut buf).ok()?;
    if buf.len() as u64 > MAX_BYTES {
        return None;
    }
    String::from_utf8(buf).ok()
}

/// The cache folder of PsyAudio (`%LOCALAPPDATA%\PsyAudio` on Windows).
pub fn cache_dir() -> PathBuf {
    dirs::cache_dir().unwrap_or_else(std::env::temp_dir).join("PsyAudio")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("psyaudio-whats-new-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn only_versions_make_addresses() {
        assert_eq!(asset_url("1.1.0").as_deref(), Some("https://github.com/Psysonic/PsyAudio/releases/download/v1.1.0/whats-new.md"));
        assert_eq!(release_page("1.1.0-rc.2").as_deref(), Some("https://github.com/Psysonic/PsyAudio/releases/tag/v1.1.0-rc.2"));
        for bad in ["", "1.1", "1.1.0.0", "v1.1.0", "1.1.x", "1.1.0-beta", "1.1.0/../../x", "1.1.0 & calc", "..\\1.1.0"] {
            assert!(!valid_version(bad), "{bad}");
            assert_eq!(asset_url(bad), None, "{bad}");
            assert_eq!(cache_file(Path::new("c"), bad), None, "{bad}");
        }
    }

    #[test]
    fn fetched_once_then_from_the_cache() {
        let dir = temp("once");
        let calls = Cell::new(0);
        let fetch = |url: &str| {
            calls.set(calls.get() + 1);
            assert!(url.ends_with("/v1.1.0/whats-new.md"));
            Some("## Highlights\n\n- Drives\n".to_string())
        };
        assert_eq!(highlights(&dir, "1.1.0", fetch).as_deref(), Some("## Highlights\n\n- Drives"));
        assert_eq!(highlights(&dir, "1.1.0", fetch).as_deref(), Some("## Highlights\n\n- Drives"));
        assert_eq!(calls.get(), 1, "the second look reads the cache");
        assert!(dir.join("whats-new").join("1.1.0.md").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Against GitHub (cargo test -- --ignored): a release without the asset gives None, the
    /// README of the repository comes back as text.
    #[test]
    #[ignore = "network"]
    fn fetch_text_against_github() {
        assert_eq!(fetch_text(&asset_url("1.0.0").unwrap()), None, "1.0.0 has no whats-new.md");
        let readme = fetch_text("https://raw.githubusercontent.com/Psysonic/PsyAudio/main/README.md");
        assert!(readme.is_some_and(|t| t.contains("PsyAudio")));
    }

    #[test]
    fn nothing_fetched_or_empty_gives_none_and_keeps_nothing() {
        let dir = temp("none");
        assert_eq!(highlights(&dir, "1.1.0", |_| None), None);
        assert_eq!(highlights(&dir, "1.1.0", |_| Some("  \n".into())), None);
        assert!(!dir.join("whats-new").join("1.1.0.md").exists());
        // another version is kept apart
        assert_eq!(highlights(&dir, "1.2.0", |_| Some("- new".into())).as_deref(), Some("- new"));
        assert_eq!(highlights(&dir, "1.1.0", |_| None), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

//! A release on GitHub: its page, opened from "What's new" and the update dialog, and its
//! `whats-new.md`, which "What's new" shows before the text built into the app.

use psyaudio_core::{audio, whats_new};

/// Opens the release page of `version` in the browser; nothing else can be opened through it.
#[tauri::command]
pub fn open_release_page(version: String) -> Result<(), String> {
    let url = whats_new::release_page(&version).ok_or_else(|| format!("not a version: {version}"))?;
    audio::open_external(url.as_ref())
}

/// The highlights of `version` from its release (kept per version in the cache folder); None
/// without a connection or without the asset, then the app shows its own text.
#[tauri::command]
pub async fn whats_new_highlights(version: String) -> Option<String> {
    tauri::async_runtime::spawn_blocking(move || whats_new::highlights(&whats_new::cache_dir(), &version, whats_new::fetch_text)).await.ok().flatten()
}

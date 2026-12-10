//! Commands the frontend calls.

use crate::state::AppState;
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Manager, State};

/// Shows the window and returns the files PsyAudio was started with; later files arrive as
/// `files-added` events.
#[tauri::command]
pub fn frontend_ready(app: AppHandle, state: State<'_, AppState>) -> Vec<String> {
    state.frontend_ready.store(true, Ordering::Relaxed);
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.set_focus();
    }
    let files = std::mem::take(&mut *state.startup_files.lock().unwrap_or_else(|e| e.into_inner()));
    files.iter().map(|p| p.to_string_lossy().into_owned()).collect()
}

/// Writes a problem the window ran into to the terminal (stderr), where someone who started
/// PsyAudio from one can see and copy it; the window's own console is out of reach there.
#[tauri::command]
pub fn log_problem(text: String) {
    eprintln!("{}", problem_line(&text));
}

/// Longest problem text written, in characters.
const PROBLEM_MAX: usize = 2000;

/// One line for the terminal: marked as coming from the window, line breaks joined, cut short.
fn problem_line(text: &str) -> String {
    let joined = text.trim().lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" | ");
    let cut: String = joined.chars().take(PROBLEM_MAX).collect();
    format!("PsyAudio window: {cut}")
}

/// Adds or removes "Convert with PsyAudio" in Explorer or Dolphin; returns the message.
/// Async, so the window keeps drawing while one key per extension is written.
#[tauri::command]
pub async fn file_manager_menu(add: bool) -> String {
    psyaudio_core::integration::file_manager_menu(add)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_problem_becomes_one_marked_line_of_bounded_length() {
        assert_eq!(problem_line("  playback failed: NotSupportedError\n  at play\n\n"), "PsyAudio window: playback failed: NotSupportedError | at play");
        let long = "x".repeat(PROBLEM_MAX + 500);
        assert_eq!(problem_line(&long).chars().count(), "PsyAudio window: ".len() + PROBLEM_MAX);
    }
}

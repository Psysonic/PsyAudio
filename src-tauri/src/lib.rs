//! The PsyAudio window: starts Tauri, hands files over between instances and from drops.

mod batch_cmd;
mod cd_cmd;
mod close;
mod commands;
mod cue_cmd;
mod effects_cmd;
mod files_cmd;
mod jobs;
mod linux_webkit;
#[cfg(target_os = "macos")]
mod mac_menu;
mod naming_cmd;
mod release_cmd;
mod run_cmd;
mod settings_cmd;
mod state;
mod tools_cmd;
mod vinyl_cmd;

use serde::Serialize;
use state::AppState;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use tauri::{AppHandle, DragDropEvent, Emitter, Manager, WindowEvent};

/// The files on a command line: the program itself and `--…` switches are skipped, relative
/// paths are taken from `cwd` (the Explorer menu and a terminal both start with a working folder).
pub fn file_args(args: impl IntoIterator<Item = OsString>, cwd: &Path) -> Vec<PathBuf> {
    args.into_iter()
        .skip(1)
        .filter(|a| !a.to_string_lossy().starts_with("--"))
        .map(|a| {
            let p = PathBuf::from(a);
            if p.is_absolute() {
                p
            } else {
                cwd.join(p)
            }
        })
        .collect()
}

/// The files among the URLs the Finder hands over ("Open With", the Dock icon, `open -a`).
pub fn paths_from_urls(urls: &[tauri::Url]) -> Vec<PathBuf> {
    urls.iter().filter(|u| u.scheme() == "file").filter_map(|u| u.to_file_path().ok()).collect()
}

#[derive(Clone, Serialize)]
struct FilesAdded {
    paths: Vec<String>,
    source: &'static str,
}

#[derive(Clone, Serialize)]
struct DragState {
    active: bool,
}

/// Hands files to the frontend, or keeps them until it listens.
fn send_files(app: &AppHandle, files: Vec<PathBuf>, source: &'static str) {
    if files.is_empty() {
        return;
    }
    let state = app.state::<AppState>();
    if state.frontend_ready.load(Ordering::Relaxed) {
        let paths = files.iter().map(|p| p.to_string_lossy().into_owned()).collect();
        let _ = app.emit_to("main", "files-added", FilesAdded { paths, source });
    } else if let Ok(mut f) = state.startup_files.lock() {
        f.extend(files);
    }
}

pub fn run() {
    // first, before any thread: it may set WebKit variables in the process environment
    #[cfg(target_os = "linux")]
    linux_webkit::apply();

    let args: Vec<OsString> = std::env::args_os().collect();
    // the Windows installer is still copying the files: quit before loading anything; it starts
    // PsyAudio itself when it is done
    if psyaudio_core::setup_guard::must_quit(&args) {
        return;
    }
    let demo = state::Demo::from_args(&args);
    let state = AppState { demo: demo.clone(), ..AppState::default() };
    if let Ok(mut f) = state.startup_files.lock() {
        *f = file_args(args, &std::env::current_dir().unwrap_or_default());
    }

    #[cfg(target_os = "linux")]
    if demo.is_none() {
        psyaudio_core::integration::register_window_icon();
    }

    let mut builder = tauri::Builder::default();
    // first, so a second start hands its files over before anything else runs; the sample mode
    // runs on its own, next to a PsyAudio that is already open
    if demo.is_none() {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, args, cwd| {
            send_files(app, file_args(args.into_iter().map(OsString::from), Path::new(&cwd)), "instance");
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.show();
                let _ = w.set_focus();
            }
        }));
    }
    // macOS: ⌘Q asks like the close button (the system's Quit item would end PsyAudio at once)
    #[cfg(target_os = "macos")]
    {
        builder = builder.menu(mac_menu::build).on_menu_event(mac_menu::on_event);
    }
    builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        // new versions: the release's latest.json, each download checked against the public key
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            commands::frontend_ready,
            commands::log_problem,
            commands::file_manager_menu,
            settings_cmd::load_settings,
            settings_cmd::save_settings,
            settings_cmd::demo_state,
            files_cmd::add_paths,
            files_cmd::read_file_info,
            files_cmd::reveal_folder,
            files_cmd::open_folder,
            files_cmd::reveal_file,
            files_cmd::input_extensions,
            tools_cmd::encode_options,
            tools_cmd::tool_status,
            tools_cmd::codec_problems,
            tools_cmd::plan_requirement,
            tools_cmd::estimate_kbps,
            tools_cmd::set_language,
            naming_cmd::naming_options,
            naming_cmd::preview_name,
            naming_cmd::tags_from_name,
            effects_cmd::effect_catalogue,
            effects_cmd::effect_lines,
            run_cmd::check_existing,
            run_cmd::start_conversion,
            run_cmd::cancel_conversion,
            run_cmd::clear_run_title,
            batch_cmd::scan_folder,
            batch_cmd::first_folder,
            tools_cmd::programs,
            settings_cmd::reset_settings,
            settings_cmd::system_info,
            cd_cmd::list_drives,
            cd_cmd::read_disc,
            cd_cmd::lookup_disc,
            vinyl_cmd::vinyl_inputs,
            vinyl_cmd::vinyl_start,
            vinyl_cmd::vinyl_stop,
            vinyl_cmd::vinyl_side_from_file,
            vinyl_cmd::vinyl_discard,
            vinyl_cmd::vinyl_search_album,
            vinyl_cmd::vinyl_review,
            vinyl_cmd::vinyl_snippet,
            vinyl_cmd::vinyl_clean_sample,
            vinyl_cmd::vinyl_save,
            vinyl_cmd::vinyl_cancel_save,
            vinyl_cmd::vinyl_preview_name,
            cd_cmd::search_discogs,
            cd_cmd::verify_discogs_token,
            cd_cmd::open_discogs_tokens,
            cd_cmd::open_discogs_release,
            cd_cmd::set_own_cover,
            cd_cmd::pick_cover_on_cov,
            cd_cmd::cancel_cov,
            cd_cmd::remove_cover,
            cd_cmd::choose_release,
            cd_cmd::eject,
            cd_cmd::measure_drive,
            cd_cmd::open_ctdb_page,
            tools_cmd::open_ffmpeg_download,
            release_cmd::open_release_page,
            release_cmd::whats_new_highlights,
            cd_cmd::start_rip,
            cd_cmd::cancel_rip,
            cd_cmd::preview_rip_name,
            close::confirm_close,
        ])
        .setup(|app| {
            let _ = app.state::<AppState>().bundled_ffmpeg.set(tools_cmd::bundled_ffmpeg_dir(app.handle()));
            // show the window even if the frontend never reports ready
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_secs(4));
                if !handle.state::<AppState>().frontend_ready.load(Ordering::Relaxed) {
                    if let Some(w) = handle.get_webview_window("main") {
                        let _ = w.show();
                    }
                }
            });
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                close::on_close_requested(window, api);
            }
            if let WindowEvent::DragDrop(drag) = event {
                let app = window.app_handle();
                match drag {
                    DragDropEvent::Enter { .. } => {
                        let _ = window.emit_to("main", "drag-state", DragState { active: true });
                    }
                    DragDropEvent::Drop { paths, .. } => {
                        let _ = window.emit_to("main", "drag-state", DragState { active: false });
                        send_files(app, paths.clone(), "drop");
                    }
                    DragDropEvent::Leave => {
                        let _ = window.emit_to("main", "drag-state", DragState { active: false });
                    }
                    _ => {}
                }
            }
        })
        .build(tauri::generate_context!())
        .expect("failed to start PsyAudio")
        .run(|app, event| {
            // an exit request without a code (the last window gone) asks like the close button;
            // ⌘Q on macOS comes through the menu (mac_menu)
            if let tauri::RunEvent::ExitRequested { code, api, .. } = &event {
                close::on_exit_requested(app, *code, api);
            }
            // macOS hands files over as an event: "Open With", the Dock icon, the Finder quick action
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Opened { urls } = event {
                send_files(app, paths_from_urls(&urls), "instance");
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.unminimize();
                    let _ = w.show();
                    let _ = w.set_focus();
                }
            }
        });
}

#[cfg(test)]
mod tests {
    /// Every command the window can call must be listed in build.rs and granted to the main
    /// window in capabilities/main.json; a missing one only shows at run time ("… not allowed").
    #[test]
    fn every_registered_command_is_allowed() {
        let lib = include_str!("lib.rs");
        let build = include_str!("../build.rs");
        let granted = include_str!("../capabilities/main.json");
        let start = lib.find("generate_handler![").expect("handler list") + "generate_handler![".len();
        let list = &lib[start..start + lib[start..].find(']').expect("end of list")];
        let names: Vec<&str> = list.split(',').filter_map(|e| e.trim().rsplit("::").next()).filter(|n| !n.is_empty()).collect();
        assert!(names.len() > 30, "found only {names:?}");
        let missing: Vec<&&str> = names.iter().filter(|n| !build.contains(&format!("\"{n}\""))).collect();
        assert!(missing.is_empty(), "registered but not allowed in build.rs: {missing:?}");
        let not_granted: Vec<&&str> = names.iter().filter(|n| !granted.contains(&format!("\"allow-{}\"", n.replace('_', "-")))).collect();
        assert!(not_granted.is_empty(), "not granted in capabilities/main.json: {not_granted:?}");
    }

    /// The in-app updater checks every download against this key: a placeholder would let no
    /// update in, and a key of another app none of PsyAudio's.
    #[test]
    fn updater_has_a_public_key_and_asks_this_repository() {
        use base64::Engine;
        let conf: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let updater = &conf["plugins"]["updater"];
        let key = updater["pubkey"].as_str().unwrap_or_default();
        let text = base64::engine::general_purpose::STANDARD.decode(key).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
        assert!(text.starts_with("untrusted comment: minisign public key"), "not a minisign public key: {key}");
        assert_eq!(updater["endpoints"][0], "https://github.com/Psysonic/PsyAudio/releases/latest/download/latest.json");
        let granted = include_str!("../capabilities/main.json");
        for p in ["updater:allow-check", "updater:allow-download-and-install", "process:allow-restart"] {
            assert!(granted.contains(p), "{p} missing in capabilities/main.json");
        }
    }

    /// Listening plays WAV bytes through a blob URL; without `media-src blob:` the policy falls
    /// back to `default-src 'self'` and WebKitGTK refuses the source (media error 4). The build
    /// inlines small font files as data URLs, so `font-src` needs `data:`.
    #[test]
    fn content_policy_lets_blob_audio_and_inlined_fonts_load() {
        let conf: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let csp = &conf["app"]["security"]["csp"];
        for (directive, source) in [("media-src", "blob:"), ("font-src", "data:")] {
            let value = csp[directive].as_str().unwrap_or_default();
            assert!(value.split_whitespace().any(|s| s == source), "{directive} must allow {source}, is {value:?}");
        }
    }

    use super::*;
    use std::ffi::OsString;
    use std::path::Path;

    /// Finder hands over file URLs; percent-encoded names come back intact, other schemes are left out.
    #[test]
    fn paths_from_urls_keeps_files_only() {
        let abs = std::env::temp_dir().join("Ä [live] b.mp3");
        let file = tauri::Url::from_file_path(&abs).unwrap();
        let web = tauri::Url::parse("https://example.org/a.mp3").unwrap();
        assert_eq!(paths_from_urls(&[file, web]), vec![abs]);
    }

    /// Every extension PsyAudio reads can be opened from the Finder: macOS knows it as audio, or
    /// Info.plist declares it (as audio or as a document type of its own).
    #[test]
    fn info_plist_covers_every_input_extension() {
        // measured with UTType on macOS 15: these conform to public.audio already
        const KNOWN_AUDIO: &[&str] =
            &["mp3", "mp2", "flac", "wav", "wave", "aif", "aiff", "aifc", "m4a", "m4b", "aac", "ogg", "oga", "wma", "caf", "ac3", "amr", "au", "snd", "w64"];
        // macOS types these as video; PsyAudio offers itself for those types too
        const OTHER_TYPES: &[(&str, &str)] = &[("mp4", "public.mpeg-4"), ("webm", "org.webmproject.webm")];
        // .spx belongs to System Information reports on macOS: not offered, drop it into the window
        const LEFT_OUT: &[&str] = &["spx"];
        let plist = include_str!("../Info.plist");
        assert!(plist.contains("<string>public.audio</string>"));
        for ext in psyaudio_core::audio::INPUT_EXTENSIONS {
            let declared = plist.contains(&format!("<string>{ext}</string>"));
            let other = OTHER_TYPES.iter().any(|(e, uti)| e == ext && plist.contains(&format!("<string>{uti}</string>")));
            assert!(KNOWN_AUDIO.contains(ext) || declared || other || LEFT_OUT.contains(ext), "{ext} is not covered");
        }
    }

    fn os(list: &[&str]) -> Vec<OsString> {
        list.iter().map(OsString::from).collect()
    }

    #[test]
    fn file_args_skips_program_and_flags() {
        let cwd = Path::new(r"C:\x");
        assert_eq!(file_args(os(&["PsyAudio.exe", "--demo", "a.flac"]), cwd), vec![cwd.join("a.flac")]);
    }

    #[test]
    fn file_args_keeps_special_characters() {
        let cwd = std::env::temp_dir();
        let name = "Ä [live] b.mp3";
        let abs = cwd.join(name);
        let got = file_args(vec![OsString::from("PsyAudio"), abs.clone().into_os_string(), OsString::from(name)], &cwd);
        assert_eq!(got, vec![abs.clone(), abs]);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn file_args_survives_non_utf8() {
        use std::os::unix::ffi::OsStringExt;
        let bad = OsString::from_vec(vec![0x66, 0xff]);
        let got = file_args(vec![OsString::from("PsyAudio"), bad], Path::new("/tmp"));
        assert_eq!(got.len(), 1);
    }
}

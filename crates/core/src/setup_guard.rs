//! While the Windows installer copies PsyAudio's files (an update, a new install), PsyAudio must
//! not start from half-copied files. The installer holds a named mutex for as long as it runs
//! (`SetupMutex` in packaging/psyaudio.iss); a PsyAudio started then (from the Explorer, the Start
//! menu) quits at once, before it loads anything. The installer starts PsyAudio itself when it is
//! done, with [`AFTER_SETUP`]: all files are in place by then.

/// The mutex the installer holds, in the session and globally (`SetupMutex=` in the .iss).
pub const MUTEX: &str = "PsyAudioSetupRunning";
/// The switch with which the installer starts PsyAudio after copying.
pub const AFTER_SETUP: &str = "--after-setup";

/// True when PsyAudio must quit at once: the installer is copying its files, and this start was
/// not made by the installer after it finished.
pub fn must_quit<S: AsRef<std::ffi::OsStr>>(args: &[S]) -> bool {
    if args.iter().any(|a| a.as_ref() == AFTER_SETUP) {
        return false;
    }
    mutex_exists(MUTEX) || mutex_exists(&format!("Global\\{MUTEX}"))
}

/// Whether a mutex of that name exists (Windows); never elsewhere.
#[cfg(windows)]
pub fn mutex_exists(name: &str) -> bool {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE};
    let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: `wide` is a NUL-terminated UTF-16 string that lives for the call; a handle it
    // returns is closed right away.
    unsafe {
        let h = OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, 0, wide.as_ptr());
        if h.is_null() {
            return false;
        }
        CloseHandle(h);
        true
    }
}

#[cfg(not(windows))]
pub fn mutex_exists(_name: &str) -> bool {
    false
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::CreateMutexW;

    fn hold(name: &str) -> windows_sys::Win32::Foundation::HANDLE {
        let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
        // SAFETY: as in mutex_exists; the caller closes the handle
        unsafe { CreateMutexW(std::ptr::null(), 0, wide.as_ptr()) }
    }

    #[test]
    fn a_held_mutex_is_seen_and_a_closed_one_is_gone() {
        let name = format!("PsyAudioTestMutex-{}", std::process::id());
        assert!(!mutex_exists(&name));
        let h = hold(&name);
        assert!(!h.is_null());
        assert!(mutex_exists(&name), "the setup's mutex is seen while it is held");
        // SAFETY: the handle came from CreateMutexW above
        unsafe { CloseHandle(h) };
        assert!(!mutex_exists(&name), "gone once the setup ends");
    }

    #[test]
    fn psyaudio_quits_only_while_the_setup_runs_and_not_when_the_setup_starts_it() {
        let args = ["PsyAudio.exe"];
        let after = ["PsyAudio.exe", AFTER_SETUP];
        assert!(!must_quit(&args), "no setup running");
        let h = hold(MUTEX);
        assert!(must_quit(&args), "started from the Explorer while the setup copies");
        assert!(!must_quit(&after), "started by the setup when it is done");
        // SAFETY: the handle came from CreateMutexW above
        unsafe { CloseHandle(h) };
    }
}

#[cfg(all(test, not(windows)))]
mod tests {
    use super::*;

    #[test]
    fn nothing_to_wait_for_elsewhere() {
        assert!(!must_quit(&["psyaudio"]));
    }
}

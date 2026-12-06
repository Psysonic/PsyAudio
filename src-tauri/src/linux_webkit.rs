//! Linux with the proprietary NVIDIA driver: WebKitGTK's DMA-BUF renderer can leave the window
//! empty (X11) or kill the connection to strict Wayland compositors. `webkit2gtk-nvidia-quirk`
//! detects that setup and sets the matching WebKit/NVIDIA variable before the webview starts;
//! everyone else keeps GPU acceleration. `PSYAUDIO_WEBKIT_GPU_ACCEL=1` turns the workaround off.

use std::ffi::OsStr;

/// The variable that keeps WebKit's GPU path untouched, even on NVIDIA.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) const GPU_ACCEL_VAR: &str = "PSYAUDIO_WEBKIT_GPU_ACCEL";

/// Whether the automatic NVIDIA workaround may run, given the value of [`GPU_ACCEL_VAR`].
/// Unset, empty, `0`, `false`, `no` or `off` leave it on; any other value keeps GPU acceleration.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn workaround_allowed(gpu_accel: Option<&OsStr>) -> bool {
    match gpu_accel.and_then(OsStr::to_str) {
        None => gpu_accel.is_none(),
        Some(v) => {
            let v = v.trim();
            v.is_empty() || ["0", "false", "no", "off"].iter().any(|off| v.eq_ignore_ascii_case(off))
        }
    }
}

/// Applies the workaround when NVIDIA needs it. Call first in `run`, before any thread starts:
/// it changes the process environment. The crate leaves an existing manual setting
/// (`WEBKIT_DISABLE_DMABUF_RENDERER` and the like) alone.
#[cfg(target_os = "linux")]
pub(crate) fn apply() {
    use webkit2gtk_nvidia_quirk::{apply_workaround_with_options, ApplyWorkaroundOptions};
    if workaround_allowed(std::env::var_os(GPU_ACCEL_VAR).as_deref()) {
        apply_workaround_with_options(ApplyWorkaroundOptions::default());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;

    fn allowed(v: Option<&str>) -> bool {
        workaround_allowed(v.map(OsStr::new))
    }

    #[test]
    fn unset_or_switched_off_keeps_the_workaround() {
        assert!(allowed(None));
        for v in ["", " ", "0", "false", "FALSE", "no", "off", " Off "] {
            assert!(allowed(Some(v)), "{v:?}");
        }
    }

    #[test]
    fn switched_on_keeps_gpu_acceleration() {
        for v in ["1", "true", "yes", "on", "ON"] {
            assert!(!allowed(Some(v)), "{v:?}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_value_that_is_not_text_counts_as_switched_on() {
        use std::os::unix::ffi::OsStringExt;
        let raw = OsString::from_vec(vec![0xff, 0xfe]);
        assert!(!workaround_allowed(Some(&raw)));
    }

    #[cfg(windows)]
    #[test]
    fn a_value_that_is_not_text_counts_as_switched_on() {
        use std::os::windows::ffi::OsStringExt;
        let raw = OsString::from_wide(&[0xD800]);
        assert!(!workaround_allowed(Some(&raw)));
    }
}

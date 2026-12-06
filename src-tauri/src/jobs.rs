//! The work running in the background: one conversion, and one rip (or offset measurement) per
//! CD drive, all side by side.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn second_conversion_is_refused_while_one_runs() {
        let jobs = Jobs::default();
        let first = jobs.begin_conversion().expect("first run starts");
        assert!(jobs.begin_conversion().is_err());
        first.finish();
        assert!(jobs.begin_conversion().is_ok(), "a finished run makes room");
    }

    #[test]
    fn rip_may_run_during_conversion() {
        let jobs = Jobs::default();
        let _conversion = jobs.begin_conversion().unwrap();
        assert!(jobs.begin_rip('G').is_ok());
        assert!(jobs.busy());
    }

    #[test]
    fn two_drives_rip_at_once_but_one_drive_only_once() {
        let jobs = Jobs::default();
        let g = jobs.begin_rip('G').expect("drive G starts");
        let h = jobs.begin_rip('H').expect("drive H starts while G runs");
        assert!(jobs.begin_rip('G').is_err(), "a drive rips one disc at a time");
        assert!(jobs.rip_busy('G') && jobs.rip_busy('H') && !jobs.rip_busy('I'));
        assert!(jobs.busy_with(Kind::Rip));

        jobs.cancel_rip('G');
        assert!(g.cancel.load(Ordering::SeqCst), "the cancel reaches drive G");
        assert!(!h.cancel.load(Ordering::SeqCst), "and only drive G");

        g.finish();
        assert!(!jobs.rip_busy('G') && jobs.busy_with(Kind::Rip), "H still runs");
        assert!(jobs.begin_rip('G').is_ok(), "G is free again");
    }

    #[test]
    fn cancelling_all_rips_reaches_every_drive() {
        let jobs = Jobs::default();
        let g = jobs.begin_rip('G').unwrap();
        let h = jobs.begin_rip('H').unwrap();
        let conversion = jobs.begin_conversion().unwrap();
        jobs.cancel(Kind::Rip);
        assert!(g.cancel.load(Ordering::SeqCst) && h.cancel.load(Ordering::SeqCst));
        assert!(!conversion.cancel.load(Ordering::SeqCst));
        g.finish();
        h.finish();
        assert!(!jobs.busy_with(Kind::Rip));
        assert!(jobs.busy(), "the conversion still runs");
    }
}

/// What kind of work runs: the conversion, or any rip.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Conversion,
    Rip,
}

/// One running piece of work: its stop switch and whether it is over.
#[derive(Clone, Default)]
pub struct RunHandle {
    pub cancel: Arc<AtomicBool>,
    pub done: Arc<AtomicBool>,
}

impl RunHandle {
    pub fn finish(&self) {
        self.done.store(true, Ordering::SeqCst);
    }
    pub fn running(&self) -> bool {
        !self.done.load(Ordering::SeqCst)
    }
}

#[derive(Default)]
pub struct Jobs {
    conversion: Mutex<Option<RunHandle>>,
    /// The rip or offset measurement of each drive.
    rips: Mutex<HashMap<char, RunHandle>>,
}

impl Jobs {
    /// Starts the conversion, or says why not (one at a time).
    pub fn begin_conversion(&self) -> Result<RunHandle, String> {
        let mut slot = self.conversion.lock().unwrap_or_else(|e| e.into_inner());
        if slot.as_ref().is_some_and(RunHandle::running) {
            return Err(psyaudio_core::i18n::t("A conversion is already running – wait for it or cancel it").to_string());
        }
        let handle = RunHandle::default();
        *slot = Some(handle.clone());
        Ok(handle)
    }

    /// Starts a rip or measurement on `drive`, or says why not (one per drive at a time).
    pub fn begin_rip(&self, drive: char) -> Result<RunHandle, String> {
        let mut rips = self.rips.lock().unwrap_or_else(|e| e.into_inner());
        if rips.get(&drive).is_some_and(RunHandle::running) {
            return Err(psyaudio_core::i18n::t("A rip is already running – wait or cancel it first").to_string());
        }
        let handle = RunHandle::default();
        rips.insert(drive, handle.clone());
        Ok(handle)
    }

    /// `drive` is ripping or being measured.
    pub fn rip_busy(&self, drive: char) -> bool {
        self.rips.lock().unwrap_or_else(|e| e.into_inner()).get(&drive).is_some_and(RunHandle::running)
    }

    /// Asks the rip of `drive` to stop.
    pub fn cancel_rip(&self, drive: char) {
        if let Some(h) = self.rips.lock().unwrap_or_else(|e| e.into_inner()).get(&drive) {
            h.cancel.store(true, Ordering::SeqCst);
        }
    }

    /// Work of this kind is running (for rips: on any drive).
    pub fn busy_with(&self, kind: Kind) -> bool {
        match kind {
            Kind::Conversion => self.conversion.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(RunHandle::running),
            Kind::Rip => self.rips.lock().unwrap_or_else(|e| e.into_inner()).values().any(RunHandle::running),
        }
    }

    /// Asks the running work of this kind to stop (for rips: on every drive).
    pub fn cancel(&self, kind: Kind) {
        match kind {
            Kind::Conversion => {
                if let Some(h) = self.conversion.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
                    h.cancel.store(true, Ordering::SeqCst);
                }
            }
            Kind::Rip => {
                for h in self.rips.lock().unwrap_or_else(|e| e.into_inner()).values() {
                    h.cancel.store(true, Ordering::SeqCst);
                }
            }
        }
    }

    /// Some work is running (closing the window would stop it).
    pub fn busy(&self) -> bool {
        self.busy_with(Kind::Conversion) || self.busy_with(Kind::Rip)
    }
}

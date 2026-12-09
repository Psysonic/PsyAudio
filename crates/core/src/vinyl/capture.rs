//! Recording from an input of the computer (line-in, USB turntable, audio interface).
//!
//! The device delivers samples on its own thread; they go through a channel to a worker
//! thread that measures the level, writes the raw WAV and watches for the end of the side, so
//! the device thread never waits for the disk. The worker reports about twenty times a second
//! through a callback, which the app turns into events for the page.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, SizedSample};

use super::meter::{advice, Advice, Meter};
use super::raw::{RawWriter, SilenceEnd, SILENCE_DB, SILENCE_SECS};

/// An input the user can record from.
#[derive(Debug, Clone, PartialEq)]
pub struct Input {
    /// Stable id, kept in the settings.
    pub id: String,
    pub name: String,
    pub default: bool,
    /// The rate the device itself runs at, when the audio system says (the sound server
    /// converts any other rate, so a higher one only adds size, not sound).
    pub native_rate: Option<u32>,
}

/// The rate to record at: the wanted one, but 48 kHz instead of more when the device itself
/// runs slower (a USB turntable at 48 kHz gives nothing more at 96 kHz, only a file twice the size).
pub fn fit_rate(want: u32, native: Option<u32>) -> u32 {
    match native {
        Some(n) if want > 48_000 && n < want => 48_000,
        _ => want,
    }
}

/// Why recording could not start or stopped.
#[derive(Debug, Clone, PartialEq)]
pub enum CaptureError {
    /// No input, or the chosen one is gone.
    NoDevice,
    /// The system does not let the app use the input (macOS privacy settings).
    Denied,
    /// Another program holds the input.
    Busy,
    /// The input offers no format PsyAudio can record.
    Unsupported,
    /// Anything else; the text goes to the log.
    Other(String),
}

impl From<cpal::Error> for CaptureError {
    fn from(e: cpal::Error) -> Self {
        use cpal::ErrorKind::*;
        match e.kind() {
            DeviceNotAvailable | HostUnavailable => CaptureError::NoDevice,
            PermissionDenied => CaptureError::Denied,
            DeviceBusy => CaptureError::Busy,
            UnsupportedConfig | InvalidInput => CaptureError::Unsupported,
            _ => CaptureError::Other(e.to_string()),
        }
    }
}

/// Every input of the default audio system, the default one marked.
pub fn inputs() -> Result<Vec<Input>, CaptureError> {
    let host = cpal::default_host();
    let default = host.default_input_device().and_then(|d| d.id().ok()).map(|id| id.to_string());
    let mut list = Vec::new();
    for d in host.input_devices()? {
        let (Ok(id), Ok(desc)) = (d.id(), d.description()) else { continue };
        let id = id.to_string();
        let native_rate = d.default_input_config().ok().map(|c| c.sample_rate());
        list.push(Input { default: default.as_deref() == Some(id.as_str()), name: desc.name().to_string(), id, native_rate });
    }
    Ok(list)
}

/// One format an input offers, as cpal lists it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Offer {
    pub channels: u16,
    pub min_rate: u32,
    pub max_rate: u32,
    pub format: SampleFormat,
}

/// The format chosen to record in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Choice {
    /// Index into the offers.
    pub offer: usize,
    pub rate: u32,
    pub channels: u16,
    pub format: SampleFormat,
}

fn format_rank(f: SampleFormat) -> Option<u8> {
    match f {
        SampleFormat::F32 => Some(0),
        SampleFormat::I32 => Some(1),
        SampleFormat::I24 => Some(2),
        SampleFormat::I16 => Some(3),
        _ => None,
    }
}

/// Picks what to record in: the wanted rate if offered, else 48 kHz, else 44.1 kHz; stereo
/// before mono; the format with the most resolution. None when nothing is usable.
pub fn choose(offers: &[Offer], want_rate: u32) -> Option<Choice> {
    let rates = [want_rate, 48_000, 44_100];
    offers
        .iter()
        .enumerate()
        .filter_map(|(i, o)| {
            let fr = format_rank(o.format)?;
            if o.channels == 0 {
                return None;
            }
            let (rr, rate) = rates
                .iter()
                .enumerate()
                .find(|(_, &r)| o.min_rate <= r && r <= o.max_rate)
                .map(|(k, &r)| (k, r))
                .unwrap_or((rates.len(), o.max_rate.min(96_000).max(o.min_rate)));
            let channels = o.channels.min(2);
            let cr = if channels == 2 { 0 } else { 1 };
            Some(((rr, cr, fr), Choice { offer: i, rate, channels: o.channels, format: o.format }))
        })
        .min_by_key(|(k, _)| *k)
        .map(|(_, c)| c)
}

/// What the worker reports while it runs.
#[derive(Debug, Clone, PartialEq)]
pub struct Update {
    /// Peak of every recorded channel since the last update, in dBFS.
    pub peak_db: Vec<f64>,
    pub max_db: f64,
    pub advice: Advice,
    /// Seconds into the recording of every clip so far.
    pub clips: Vec<f64>,
    pub secs: f64,
    /// The side ended by itself (silence after the music).
    pub ended: bool,
}

/// What the worker reports: levels while it runs, then once how it ended.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Level(Update),
    Done(Done),
}

/// How a recording ended.
#[derive(Debug, Clone, PartialEq)]
pub struct Done {
    /// The raw WAV, None for a test run.
    pub path: Option<PathBuf>,
    pub secs: f64,
    pub clips: Vec<f64>,
    pub rate: u32,
    pub channels: u16,
    pub error: Option<CaptureError>,
}

/// A running recording or test run; [`Recorder::stop`] ends it.
pub struct Recorder {
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<Done>>,
}

/// Clips closer than this (in seconds) are one spot to listen to.
const CLIP_MERGE: f64 = 0.1;

/// Seconds between two updates.
const UPDATE_EVERY: Duration = Duration::from_millis(50);

impl Recorder {
    /// Starts recording from `input` (None: the default input). With `file`, the samples go to
    /// a raw WAV there and the side ends by itself after the silence that follows the music;
    /// without, it is a test run that only measures the level. `on_event` gets the levels and,
    /// last, how it ended; a start that fails is only returned as the error.
    pub fn start(input: Option<&str>, want_rate: u32, file: Option<&Path>, on_event: impl Fn(Event) + Send + 'static) -> Result<Recorder, CaptureError> {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let input = input.map(str::to_string);
        let path = file.map(Path::to_path_buf);
        let (ready_tx, ready_rx) = mpsc::channel::<Result<(), CaptureError>>();
        // the stream lives on the worker thread: on some systems it may not change threads
        let worker = std::thread::spawn(move || {
            let opened = open(input.as_deref(), want_rate, path.as_deref());
            let (stream, rx, err_rx, mut job, rate, channels) = match opened {
                Ok(o) => {
                    let _ = ready_tx.send(Ok(()));
                    o
                }
                Err(e) => {
                    let _ = ready_tx.send(Err(e.clone()));
                    return Done { error: Some(e), ..Done::failed("") };
                }
            };
            let mut last = Instant::now();
            loop {
                match rx.recv_timeout(UPDATE_EVERY) {
                    Ok(block) => job.take(&block),
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
                if let Ok(e) = err_rx.try_recv() {
                    job.error = Some(e);
                }
                let ended = path.is_some() && job.end.ended();
                if last.elapsed() >= UPDATE_EVERY || ended {
                    last = Instant::now();
                    on_event(Event::Level(job.update(ended)));
                }
                if ended || job.error.is_some() || flag.load(Ordering::Relaxed) {
                    break;
                }
            }
            drop(stream);
            // samples still in the channel belong to the side
            while let Ok(block) = rx.try_recv() {
                job.take(&block);
            }
            let done = job.finish(path, rate, channels);
            on_event(Event::Done(done.clone()));
            done
        });
        match ready_rx.recv() {
            Ok(Ok(())) => {}
            Ok(Err(e)) => {
                let _ = worker.join();
                return Err(e);
            }
            Err(_) => return Err(CaptureError::Other("recording thread ended at the start".into())),
        }
        Ok(Recorder { stop, worker: Some(worker) })
    }

    /// Ends the recording and waits for the file to be closed.
    pub fn stop(mut self) -> Done {
        self.stop.store(true, Ordering::Relaxed);
        self.join()
    }

    /// Waits until the side ends by itself (or fails).
    pub fn wait(mut self) -> Done {
        self.join()
    }

    pub fn finished(&self) -> bool {
        self.worker.as_ref().is_none_or(JoinHandle::is_finished)
    }

    fn join(&mut self) -> Done {
        self.worker.take().map(|w| w.join().unwrap_or_else(|_| Done::failed("recording thread panicked"))).unwrap_or_else(|| Done::failed("already stopped"))
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Done {
    /// The recorded side, when the recording wrote a file and did not fail at the start.
    pub fn side(&self) -> Option<super::side::Side> {
        let path = self.path.clone()?;
        (self.secs > 0.0).then_some(super::side::Side { path, secs: self.secs, rate: self.rate, channels: self.channels })
    }

    fn failed(why: &str) -> Done {
        Done { path: None, secs: 0.0, clips: Vec::new(), rate: 0, channels: 0, error: Some(CaptureError::Other(why.to_string())) }
    }
}

/// The worker's part: level, file and end of side.
struct Job {
    meter: Meter,
    end: SilenceEnd,
    writer: Option<RawWriter>,
    error: Option<CaptureError>,
}

impl Job {
    fn take(&mut self, block: &[f32]) {
        self.meter.feed(block);
        self.end.feed(block);
        if let Some(w) = self.writer.as_mut() {
            if let Err(e) = w.write(block) {
                self.error = Some(CaptureError::Other(e));
            }
        }
    }

    /// The times of the clips; both channels clipping at once is one spot.
    fn clips(&self) -> Vec<f64> {
        let mut at: Vec<f64> = self.meter.clips().iter().map(|c| c.at).collect();
        at.sort_by(f64::total_cmp);
        at.dedup_by(|b, a| *b - *a < CLIP_MERGE);
        at
    }

    fn update(&mut self, ended: bool) -> Update {
        let r = self.meter.read();
        Update { advice: advice(r.max_db, r.clips), peak_db: r.peak_db, max_db: r.max_db, clips: self.clips(), secs: self.meter.secs(), ended }
    }

    fn finish(mut self, path: Option<PathBuf>, rate: u32, channels: u16) -> Done {
        if let Some(w) = self.writer.take() {
            if let Err(e) = w.finish() {
                self.error.get_or_insert(CaptureError::Other(e));
            }
        }
        Done { path, secs: self.meter.secs(), clips: self.clips(), rate, channels, error: self.error }
    }
}

type Opened = (cpal::Stream, mpsc::Receiver<Vec<f32>>, mpsc::Receiver<CaptureError>, Job, u32, u16);

/// Opens the input, chooses its format, creates the raw file and starts the stream.
fn open(input: Option<&str>, want_rate: u32, file: Option<&Path>) -> Result<Opened, CaptureError> {
    let host = cpal::default_host();
    let device = match input {
        Some(id) => host.device_by_id(&id.parse().map_err(|_| CaptureError::NoDevice)?),
        None => host.default_input_device(),
    }
    .ok_or(CaptureError::NoDevice)?;
    let want_rate = fit_rate(want_rate, device.default_input_config().ok().map(|c| c.sample_rate()));
    let ranges: Vec<_> = device.supported_input_configs()?.collect();
    let offers: Vec<Offer> = ranges
        .iter()
        .map(|r| Offer { channels: r.channels(), min_rate: r.min_sample_rate(), max_rate: r.max_sample_rate(), format: r.sample_format() })
        .collect();
    let choice = choose(&offers, want_rate).ok_or(CaptureError::Unsupported)?;
    let config: cpal::StreamConfig = ranges[choice.offer].with_sample_rate(choice.rate).into();
    let channels = config.channels;
    let writer = match file {
        Some(p) => Some(RawWriter::create(p, channels, choice.rate).map_err(CaptureError::Other)?),
        None => None,
    };
    let (tx, rx) = mpsc::channel::<Vec<f32>>();
    let (err_tx, err_rx) = mpsc::channel::<CaptureError>();
    let stream = build(&device, &config, choice.format, tx, err_tx)?;
    stream.play()?;
    let job = Job {
        meter: Meter::new(channels as usize, choice.rate),
        end: SilenceEnd::new(channels as usize, choice.rate, SILENCE_DB, SILENCE_SECS),
        writer,
        error: None,
    };
    Ok((stream, rx, err_rx, job, choice.rate, channels))
}

fn build(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    format: SampleFormat,
    tx: mpsc::Sender<Vec<f32>>,
    err: mpsc::Sender<CaptureError>,
) -> Result<cpal::Stream, CaptureError> {
    match format {
        SampleFormat::F32 => stream::<f32>(device, config, tx, err),
        SampleFormat::I32 => stream::<i32>(device, config, tx, err),
        SampleFormat::I24 => stream::<cpal::I24>(device, config, tx, err),
        SampleFormat::I16 => stream::<i16>(device, config, tx, err),
        _ => Err(CaptureError::Unsupported),
    }
}

fn stream<T: SizedSample>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    tx: mpsc::Sender<Vec<f32>>,
    err: mpsc::Sender<CaptureError>,
) -> Result<cpal::Stream, CaptureError>
where
    f32: cpal::FromSample<T>,
{
    let on_data = move |data: &[T], _: &cpal::InputCallbackInfo| {
        let block: Vec<f32> = data.iter().map(|s| s.to_sample::<f32>()).collect();
        let _ = tx.send(block);
    };
    let on_err = move |e: cpal::Error| {
        // a short dropout is no reason to stop; a lost device is
        if !matches!(e.kind(), cpal::ErrorKind::Xrun | cpal::ErrorKind::RealtimeDenied) {
            let _ = err.send(e.into());
        }
    };
    Ok(device.build_input_stream(*config, on_data, on_err, None)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_slower_than_96_khz_records_at_48() {
        assert_eq!(fit_rate(96_000, Some(48_000)), 48_000);
        assert_eq!(fit_rate(96_000, Some(44_100)), 48_000);
        assert_eq!(fit_rate(96_000, Some(96_000)), 96_000);
        assert_eq!(fit_rate(96_000, Some(192_000)), 96_000);
        assert_eq!(fit_rate(96_000, None), 96_000);
        assert_eq!(fit_rate(48_000, Some(44_100)), 48_000);
    }

    /// Linux records through the sound server (PipeWire via its PulseAudio side, or PulseAudio)
    /// where one runs, cpal's default host then, with ALSA left for systems without one. Both
    /// must be built in; `available_hosts` would only list the ones running right now.
    #[cfg(target_os = "linux")]
    #[test]
    fn linux_builds_the_sound_server_host_beside_alsa() {
        assert!(cpal::ALL_HOSTS.contains(&cpal::HostId::PulseAudio), "{:?}", cpal::ALL_HOSTS);
        assert!(cpal::ALL_HOSTS.contains(&cpal::HostId::Alsa), "{:?}", cpal::ALL_HOSTS);
    }

    const fn offer(channels: u16, min_rate: u32, max_rate: u32, format: SampleFormat) -> Offer {
        Offer { channels, min_rate, max_rate, format }
    }

    #[test]
    fn the_wanted_rate_wins_when_offered() {
        let offers = [offer(2, 44_100, 48_000, SampleFormat::F32), offer(2, 96_000, 96_000, SampleFormat::I24)];
        let c = choose(&offers, 96_000).unwrap();
        assert_eq!((c.offer, c.rate, c.format), (1, 96_000, SampleFormat::I24));
    }

    #[test]
    fn without_the_wanted_rate_48_khz_then_44_1_khz() {
        let offers = [offer(2, 44_100, 44_100, SampleFormat::F32), offer(2, 8_000, 48_000, SampleFormat::I16)];
        assert_eq!(choose(&offers, 96_000).unwrap().rate, 48_000);
        let offers = [offer(2, 44_100, 44_100, SampleFormat::F32)];
        assert_eq!(choose(&offers, 96_000).unwrap().rate, 44_100);
    }

    #[test]
    fn stereo_before_mono_and_float_before_integers() {
        let offers = [offer(1, 48_000, 48_000, SampleFormat::F32), offer(2, 48_000, 48_000, SampleFormat::I16), offer(2, 48_000, 48_000, SampleFormat::F32)];
        assert_eq!(choose(&offers, 48_000).unwrap().offer, 2);
        let offers = [offer(2, 48_000, 48_000, SampleFormat::I16), offer(2, 48_000, 48_000, SampleFormat::I32)];
        assert_eq!(choose(&offers, 48_000).unwrap().format, SampleFormat::I32);
    }

    #[test]
    fn an_odd_rate_only_is_taken_as_it_is() {
        let offers = [offer(2, 32_000, 32_000, SampleFormat::I16)];
        assert_eq!(choose(&offers, 48_000).unwrap().rate, 32_000);
    }

    #[test]
    fn formats_that_cannot_be_recorded_are_left_out() {
        let offers = [offer(2, 48_000, 48_000, SampleFormat::U8), offer(0, 48_000, 48_000, SampleFormat::F32)];
        assert!(choose(&offers, 48_000).is_none());
    }

    #[test]
    fn the_worker_writes_the_side_and_ends_it_after_the_silence() {
        let path = std::env::temp_dir().join(format!("psyaudio-job-{}.wav", std::process::id()));
        let rate = 100;
        let mut job = Job {
            meter: Meter::new(2, rate),
            end: SilenceEnd::new(2, rate, SILENCE_DB, 1.0),
            writer: Some(RawWriter::create(&path, 2, rate).unwrap()),
            error: None,
        };
        job.take(&vec![0.3; 2 * 300]);
        job.take(&[1.0; 2 * 2]); // a clip
        job.take(&vec![0.0; 2 * 100]);
        assert!(job.end.ended());
        let u = job.update(true);
        assert_eq!(u.advice, Advice::Over);
        assert_eq!(u.clips, vec![3.0]);
        let done = job.finish(Some(path.clone()), rate, 2);
        assert!(done.error.is_none());
        assert!((done.secs - 4.02).abs() < 1e-9);
        assert_eq!(hound::WavReader::open(&path).unwrap().duration(), 402);
        let side = done.side().unwrap();
        assert_eq!((side.rate, side.channels), (rate, 2));
        assert_eq!(super::super::side::from_file(&path).unwrap(), side);
    }

    /// Needs an input on the machine: `cargo test -p psyaudio-core -- --ignored records_from`.
    #[test]
    #[ignore]
    fn records_from_the_default_input() {
        println!("{:?}", inputs().unwrap());
        let path = std::env::temp_dir().join("psyaudio-live.wav");
        let updates = Arc::new(std::sync::Mutex::new(0usize));
        let seen = updates.clone();
        let r = Recorder::start(None, 48_000, Some(&path), move |e| {
            if let Event::Level(u) = e {
                *seen.lock().unwrap() += 1;
                if u.secs < 0.2 {
                    println!("{u:?}");
                }
            }
        })
        .unwrap();
        std::thread::sleep(Duration::from_secs(2));
        let done = r.stop();
        println!("{done:?}, {} updates", updates.lock().unwrap());
        assert!(done.error.is_none());
        assert!(done.secs > 1.5);
        let wav = hound::WavReader::open(&path).unwrap();
        assert_eq!(wav.spec().sample_rate, done.rate);
    }
}

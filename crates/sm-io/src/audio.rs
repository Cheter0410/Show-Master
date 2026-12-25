//! Audio device handling and the LTC real-time generator.

use serde::Serialize;
use sm_audio::{
    default_backends, engine_with_generators, Controller, DeviceInfo, EngineConfig, OutputStream,
    RtGenerator, StreamRequest,
};
use sm_core::model::AudioSettings;
use sm_timecode::{LtcEncoder, TcTransport};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::Arc;

/// Lock-free LTC settings shared with the audio thread.
#[derive(Default)]
pub struct LtcShared {
    pub enabled: AtomicBool,
    pub channel: AtomicUsize,
    gain_bits: AtomicU32,
}

impl LtcShared {
    pub fn set_gain(&self, gain: f32) {
        self.gain_bits.store(gain.to_bits(), Ordering::Relaxed);
    }
    fn gain(&self) -> f32 {
        f32::from_bits(self.gain_bits.load(Ordering::Relaxed))
    }
}

const LTC_CHUNK: usize = 1024;

/// Writes LTC onto one device channel, sample-locked to the engine clock.
/// Runs on the audio thread: no allocation, no locks.
struct LtcGenerator {
    encoder: LtcEncoder,
    rx: rtrb::Consumer<TcTransport>,
    shared: Arc<LtcShared>,
    buf: [f32; LTC_CHUNK],
}

impl RtGenerator for LtcGenerator {
    fn render(&mut self, start_frame: u64, out: &mut [f32], channels: usize) {
        while let Ok(t) = self.rx.pop() {
            self.encoder.set_transport(t);
        }
        let channel = self.shared.channel.load(Ordering::Relaxed);
        if !self.shared.enabled.load(Ordering::Relaxed) || channels == 0 || channel >= channels {
            return;
        }
        let gain = self.shared.gain();
        let mut frame = start_frame;
        for block in out.chunks_mut(LTC_CHUNK * channels) {
            let n = block.len() / channels;
            let Some(buf) = self.buf.get_mut(..n) else {
                return;
            };
            self.encoder.render(frame, buf, gain);
            for (dst, src) in block.chunks_exact_mut(channels).zip(buf.iter()) {
                if let Some(slot) = dst.get_mut(channel) {
                    *slot = *src;
                }
            }
            frame += n as u64;
        }
    }
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct DeviceEntry {
    pub backend: String,
    pub id: String,
    pub name: String,
    pub max_output_channels: usize,
    pub sample_rates: Vec<u32>,
    pub is_default: bool,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct AudioStatus {
    pub backend: String,
    pub device: String,
    pub sample_rate: u32,
    pub channels: usize,
    pub buffer_frames: Option<u32>,
    /// True when running on the silent null output.
    pub is_null: bool,
    pub error: Option<String>,
    /// About the device set-up (e.g. its sample rate was switched).
    pub note: Option<String>,
    pub devices: Vec<DeviceEntry>,
}

/// An open output stream with its engine controller.
pub struct AudioSystem {
    pub controller: Controller,
    stream: Box<dyn OutputStream>,
    ltc_tx: rtrb::Producer<TcTransport>,
    pub ltc: Arc<LtcShared>,
    status: AudioStatus,
}

fn is_null(name: &str) -> bool {
    name.to_ascii_lowercase().contains("null")
}

pub fn list_devices() -> Vec<DeviceEntry> {
    // Asking CoreAudio for every device takes a while and several askers at once block each other
    // (one engine per test when the tests run in parallel). So one asks at a time, and a list that
    // is less than a second old is handed out again.
    static LAST: std::sync::Mutex<Option<(std::time::Instant, Vec<DeviceEntry>)>> =
        std::sync::Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, list)) = last.as_ref() {
        if at.elapsed() < std::time::Duration::from_secs(1) {
            return list.clone();
        }
    }
    let out = enumerate_devices();
    *last = Some((std::time::Instant::now(), out.clone()));
    out
}

fn enumerate_devices() -> Vec<DeviceEntry> {
    let mut out = Vec::new();
    for b in default_backends() {
        let backend = b.name().to_string();
        for d in b.devices() {
            let DeviceInfo {
                id,
                name,
                max_output_channels,
                sample_rates,
                is_default,
                ..
            } = d;
            out.push(DeviceEntry {
                backend: backend.clone(),
                id,
                name,
                max_output_channels,
                sample_rates,
                is_default,
            });
        }
    }
    out
}

impl AudioSystem {
    /// Open the configured device. Falls back to other backends and finally
    /// to the null output, so the show clock always runs; the reason for a
    /// fallback is kept in `status().error`.
    pub fn open(settings: &AudioSettings) -> Self {
        let mut first_error: Option<String> = None;
        let wanted = settings.backend.as_deref();
        let backends = default_backends();
        // Preferred backend first, then the rest; the null backend is last in the list.
        let mut order: Vec<usize> = (0..backends.len()).collect();
        if let Some(w) = wanted {
            order.sort_by_key(|i| {
                !backends
                    .get(*i)
                    .is_some_and(|b| b.name().eq_ignore_ascii_case(w))
            });
        }
        for i in order {
            let Some(backend) = backends.get(i) else {
                continue;
            };
            let preferred = wanted.is_none_or(|w| backend.name().eq_ignore_ascii_case(w));
            let null = is_null(backend.name());
            let channels = usize::from(settings.channels.max(1));
            let (tx, rx) = rtrb::RingBuffer::new(64);
            let ltc = Arc::new(LtcShared::default());
            let generator = LtcGenerator {
                encoder: LtcEncoder::new(settings.sample_rate),
                rx,
                shared: ltc.clone(),
                buf: [0.0; LTC_CHUNK],
            };
            let (controller, renderer) = engine_with_generators(
                EngineConfig::new(settings.sample_rate, channels),
                vec![Box::new(generator)],
            );
            let req = StreamRequest {
                device_id: if preferred && !null {
                    settings.device.clone()
                } else {
                    None
                },
                sample_rate: settings.sample_rate,
                channels,
                buffer_frames: settings.buffer_frames,
            };
            match backend.open(req, renderer) {
                Ok(stream) => {
                    let info = stream.info();
                    if null && first_error.is_none() && wanted.is_none_or(|w| !is_null(w)) {
                        first_error = Some("no audio device available".into());
                    }
                    let status = AudioStatus {
                        backend: info.backend,
                        device: info.device_name,
                        sample_rate: info.sample_rate,
                        channels: info.channels,
                        buffer_frames: info.buffer_frames,
                        is_null: null,
                        error: first_error,
                        note: info.note,
                        devices: list_devices(),
                    };
                    tracing::info!(backend = %status.backend, device = %status.device, rate = status.sample_rate, channels = status.channels, "audio stream open");
                    return Self {
                        controller,
                        stream,
                        ltc_tx: tx,
                        ltc,
                        status,
                    };
                }
                Err(e) => {
                    tracing::warn!("audio backend {}: {e}", backend.name());
                    if first_error.is_none() {
                        first_error = Some(format!("{}: {e}", backend.name()));
                    }
                }
            }
        }
        // Unreachable in practice (the null backend cannot fail), but never panic:
        // run without a stream; the clock then stands still and the UI shows the error.
        let (tx, _rx) = rtrb::RingBuffer::new(1);
        let (controller, renderer) = engine_with_generators(
            EngineConfig::new(settings.sample_rate, usize::from(settings.channels.max(1))),
            Vec::new(),
        );
        let status = AudioStatus {
            backend: "none".into(),
            device: String::new(),
            sample_rate: settings.sample_rate,
            channels: usize::from(settings.channels),
            buffer_frames: None,
            is_null: true,
            error: first_error.or(Some("no audio backend".into())),
            note: None,
            devices: Vec::new(),
        };
        Self {
            controller,
            stream: Box::new(Dead(renderer)),
            ltc_tx: tx,
            ltc: Arc::new(LtcShared::default()),
            status,
        }
    }

    /// An audio system without a device: the caller drives the returned
    /// renderer itself (offline bounce, tests).
    pub fn offline(settings: &AudioSettings) -> (Self, sm_audio::Renderer) {
        let channels = usize::from(settings.channels.max(1));
        let (tx, rx) = rtrb::RingBuffer::new(64);
        let ltc = Arc::new(LtcShared::default());
        let generator = LtcGenerator {
            encoder: LtcEncoder::new(settings.sample_rate),
            rx,
            shared: ltc.clone(),
            buf: [0.0; LTC_CHUNK],
        };
        let (controller, renderer) = engine_with_generators(
            EngineConfig::new(settings.sample_rate, channels),
            vec![Box::new(generator)],
        );
        let status = AudioStatus {
            backend: "offline".into(),
            device: "offline".into(),
            sample_rate: settings.sample_rate,
            channels,
            buffer_frames: None,
            is_null: true,
            error: None,
            note: None,
            devices: Vec::new(),
        };
        let system = Self {
            controller,
            stream: Box::new(Offline),
            ltc_tx: tx,
            ltc,
            status,
        };
        (system, renderer)
    }

    /// Driven by the caller instead of a device, see [`AudioSystem::offline`].
    pub fn is_offline(&self) -> bool {
        self.status.backend == "offline"
    }

    /// The open stream reported an error (device unplugged, driver failure).
    pub fn stream_failed(&self) -> bool {
        self.stream.error().is_some()
    }

    pub fn status(&self) -> AudioStatus {
        let mut s = self.status.clone();
        if let Some(e) = self.stream.error() {
            s.error = Some(e);
        }
        s
    }

    pub fn cpu_load(&self) -> f32 {
        self.stream.cpu_load()
    }

    /// The newest (engine sample, instant it is heard), see
    /// [`sm_audio::OutputStream::heard`].
    pub fn heard(&self) -> Option<(u64, std::time::Instant)> {
        self.stream.heard()
    }

    pub fn set_transport(&mut self, t: TcTransport) {
        if self.ltc_tx.push(t).is_err() {
            tracing::warn!("LTC transport queue full");
        }
    }
}

struct Dead(#[allow(dead_code)] sm_audio::Renderer);
impl OutputStream for Dead {
    fn info(&self) -> sm_audio::StreamInfo {
        sm_audio::StreamInfo {
            backend: "none".into(),
            device_name: String::new(),
            sample_rate: 0,
            channels: 0,
            buffer_frames: None,
            note: None,
        }
    }
    fn cpu_load(&self) -> f32 {
        0.0
    }
    fn error(&self) -> Option<String> {
        Some("no audio backend".into())
    }
}

struct Offline;
impl OutputStream for Offline {
    fn info(&self) -> sm_audio::StreamInfo {
        sm_audio::StreamInfo {
            backend: "offline".into(),
            device_name: "offline".into(),
            sample_rate: 0,
            channels: 0,
            buffer_frames: None,
            note: None,
        }
    }
    fn cpu_load(&self) -> f32 {
        0.0
    }
    fn error(&self) -> Option<String> {
        None
    }
}

/// Keeps an up-to-date device list on its own thread, so that neither the
/// engine nor the window ever waits for a (sometimes slow) device scan.
pub struct DeviceWatcher {
    devices: Arc<std::sync::Mutex<Option<Vec<DeviceEntry>>>>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl DeviceWatcher {
    pub fn new(interval: std::time::Duration) -> Self {
        let devices = Arc::new(std::sync::Mutex::new(None));
        let stop = Arc::new(AtomicBool::new(false));
        let (d, st) = (devices.clone(), stop.clone());
        let thread = std::thread::Builder::new()
            .name("sm-devices".into())
            .spawn(move || {
                while !st.load(Ordering::Relaxed) {
                    let list = list_devices();
                    if let Ok(mut g) = d.lock() {
                        *g = Some(list);
                    }
                    let until = std::time::Instant::now() + interval;
                    while std::time::Instant::now() < until && !st.load(Ordering::Relaxed) {
                        std::thread::sleep(std::time::Duration::from_millis(100));
                    }
                }
            })
            .ok();
        Self {
            devices,
            stop,
            thread,
        }
    }

    /// The latest scan, `None` before the first one finished.
    pub fn devices(&self) -> Option<Vec<DeviceEntry>> {
        self.devices.lock().ok().and_then(|g| g.clone())
    }
}

impl Drop for DeviceWatcher {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Should the output be reopened? Yes when the device the show wants is
/// available and either the running stream failed (device lost) or we are on
/// the silent fallback while nothing plays.
pub fn should_reconnect(
    wanted: &AudioSettings,
    status: &AudioStatus,
    stream_failed: bool,
    devices: &[DeviceEntry],
    cues_running: bool,
) -> bool {
    if wanted.backend.as_deref().is_some_and(is_null) {
        return false; // the show asks for the silent output
    }
    let backend_ok = |d: &DeviceEntry| {
        !is_null(&d.backend)
            && wanted
                .backend
                .as_deref()
                .is_none_or(|b| d.backend.eq_ignore_ascii_case(b))
    };
    let available = devices
        .iter()
        .any(|d| backend_ok(d) && wanted.device.as_deref().is_none_or(|id| d.id == id));
    if !available {
        return false;
    }
    stream_failed || (status.is_null && !cues_running)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dev(backend: &str, id: &str) -> DeviceEntry {
        DeviceEntry {
            backend: backend.into(),
            id: id.into(),
            name: id.into(),
            max_output_channels: 2,
            sample_rates: vec![48_000],
            is_default: true,
        }
    }

    fn status(is_null: bool) -> AudioStatus {
        AudioStatus {
            backend: String::new(),
            device: String::new(),
            sample_rate: 48_000,
            channels: 2,
            buffer_frames: None,
            is_null,
            error: None,
            note: None,
            devices: vec![],
        }
    }

    #[test]
    fn reconnect_rules() {
        let any = AudioSettings::default();
        let usb = AudioSettings {
            backend: Some("CoreAudio".into()),
            device: Some("USB".into()),
            ..AudioSettings::default()
        };
        let null = AudioSettings {
            backend: Some("null".into()),
            ..AudioSettings::default()
        };
        let real = [dev("CoreAudio", "USB"), dev("Null", "null")];
        let only_null = [dev("Null", "null")];
        // Device lost and back: reconnect even while cues "run" (they are silent anyway).
        assert!(should_reconnect(&usb, &status(false), true, &real, true));
        // Fallback to silence at start, device appears: only when nothing plays.
        assert!(should_reconnect(&any, &status(true), false, &real, false));
        assert!(!should_reconnect(&any, &status(true), false, &real, true));
        // Wanted device not there (yet).
        assert!(!should_reconnect(
            &usb,
            &status(true),
            true,
            &only_null,
            false
        ));
        assert!(!should_reconnect(
            &usb,
            &status(true),
            false,
            &[dev("CoreAudio", "Other")],
            false
        ));
        // Healthy stream: nothing to do.
        assert!(!should_reconnect(&usb, &status(false), false, &real, false));
        // The show wants the silent output.
        assert!(!should_reconnect(&null, &status(true), false, &real, false));
    }
}

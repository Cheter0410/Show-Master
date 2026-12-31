//! The show runtime: one thread that owns the document, the cue engine and
//! all I/O. Every action in the system - hotkey, desktop UI, iPad, Stream
//! Deck, OSC - arrives here as a command on one bus, and every state change
//! leaves as a published state diff, tick or log entry.

use crate::diff::diff;
use crate::doc::{Document, EditCommand, MediaInfo, MediaProbe};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sm_core::checks::{Line, Screen, Status};
use sm_core::engine::{Command, Engine, Event, EventKind};
use sm_core::model::{Show, LAYOUTS};
use sm_core::preflight::{self, Issue};
use sm_core::showfile;
use sm_io::Io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::sync::{broadcast, oneshot};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    View,
    Control,
    Admin,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Edit,
    /// Like Live (the dashboard, no structural edits, quick edits allowed),
    /// for rehearsing a nearly finished show: the timecode follows jumps in
    /// audio cues, test lists are there, rehearsal controls and notes.
    Rehearsal,
    Live,
}

/// Application-level commands.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum SysCommand {
    SetMode {
        mode: Mode,
        #[serde(default)]
        force: bool,
    },
    RunPreflight,
    /// Rehearsal: a marker where the audio cue plays now (`cue`, or the
    /// audio cue started last).
    AddMarker {
        #[serde(default)]
        cue: Option<u64>,
    },
    /// Rehearsal: a note, with the time, the cue and where it was.
    RehearsalNote {
        text: String,
    },
    /// Rehearsal only: say every output's name on it, with a subwoofer test at the end, on the main
    /// ones (`on`: start or stop; without it, whichever fits).
    ChannelTest {
        #[serde(default)]
        on: Option<bool>,
        /// Only this output (from 1, as in `test_outputs`), over and over.
        #[serde(default)]
        output: Option<usize>,
    },
    /// Rehearsal only: look whether everything the show needs is there, also on the network.
    RunChecks,
    /// Rehearsal only: send timecode for a minute, without starting any cue.
    TimecodeTest {
        on: bool,
    },
    /// Rehearsal only: the test picture of a Lantern or Beamweave (`app` and `target` as in
    /// `screens`).
    TestPicture {
        app: String,
        target: String,
        on: bool,
    },
    NewShow {
        #[serde(default)]
        force: bool,
    },
    OpenShow {
        path: String,
        #[serde(default)]
        force: bool,
    },
    SaveShow {
        #[serde(default)]
        path: Option<String>,
        /// Put the show into its own folder: `<dir>/<name>/<name>.smshow`
        /// (not nested again when `<dir>` already is that folder).
        #[serde(default)]
        folder: bool,
        /// Bring the media into the show folder's `media/`: "copy" or "move".
        #[serde(default)]
        media: Option<String>,
    },
    CollectMedia,
    Recover {
        accept: bool,
    },
    /// Pair a device by QR code; the result carries the token.
    CreatePairing {
        role: Role,
        #[serde(default)]
        name: String,
    },
    RevokePairing {
        id: u64,
    },
    RevokeAllPairings,
    /// Main / backup computer settings of this machine.
    SetLink {
        role: crate::link::LinkRole,
        #[serde(default)]
        peer: String,
        #[serde(default)]
        key: String,
        #[serde(default)]
        auto_takeover: Option<bool>,
    },
    /// Show Pulse's problems on this machine (empty address: Pulse runs here).
    SetPulse {
        enabled: bool,
        #[serde(default)]
        address: String,
    },
    /// Backup: run on its own now (unmutes outputs, accepts commands).
    LinkTakeOver,
    /// Backup: follow the main again.
    LinkFollowMain,
    /// A message from the main computer (only via `/api/link` with the key).
    LinkApply {
        msg: Value,
    },
    KickClient {
        id: u64,
    },
    RtpConnect {
        addr: String,
    },
    ClearLog,
    SetNotes {
        text: String,
    },
    ResetClip,
    /// Ask the update server for a newer version now.
    CheckUpdate,
    /// Download and install the available update, then restart.
    InstallUpdate,
    /// Bring the desktop window to the front (sent by a second program start).
    RaiseWindow,
    /// Shut the application down.
    Quit {
        #[serde(default)]
        force: bool,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum AnyCommand {
    Engine(Command),
    Edit(EditCommand),
    Sys(SysCommand),
}

/// Parse a command document from any transport (WS, HTTP, OSC, hotkey).
pub fn parse_command(v: Value) -> Result<AnyCommand, String> {
    let name = v
        .get("cmd")
        .and_then(Value::as_str)
        .ok_or("missing field 'cmd'")?
        .to_string();
    fn unknown(e: &serde_json::Error) -> bool {
        e.to_string().starts_with("unknown variant")
    }
    match serde_json::from_value::<Command>(v.clone()) {
        Ok(c) => return Ok(AnyCommand::Engine(c)),
        Err(e) if !unknown(&e) => return Err(format!("{name}: {e}")),
        Err(_) => {}
    }
    match serde_json::from_value::<EditCommand>(v.clone()) {
        Ok(c) => return Ok(AnyCommand::Edit(c)),
        Err(e) if !unknown(&e) => return Err(format!("{name}: {e}")),
        Err(_) => {}
    }
    match serde_json::from_value::<SysCommand>(v) {
        Ok(c) => Ok(AnyCommand::Sys(c)),
        Err(e) if !unknown(&e) => Err(format!("{name}: {e}")),
        Err(_) => Err(format!("unknown command '{name}'")),
    }
}

impl AnyCommand {
    /// Minimum role needed. Enforced here, on the server, for every transport.
    pub fn required_role(&self) -> Role {
        match self {
            AnyCommand::Engine(_) => Role::Control,
            AnyCommand::Sys(SysCommand::SetNotes { .. } | SysCommand::ResetClip) => Role::Control,
            // The tablet: quick cue edits, Edit/Live and saving to the show's own file.
            AnyCommand::Edit(c) if c.is_quick_edit() => Role::Control,
            AnyCommand::Sys(
                SysCommand::SetMode { .. }
                | SysCommand::AddMarker { .. }
                | SysCommand::RehearsalNote { .. }
                | SysCommand::ChannelTest { .. }
                | SysCommand::RunChecks
                | SysCommand::TimecodeTest { .. }
                | SysCommand::TestPicture { .. }
                | SysCommand::RunPreflight,
            ) => Role::Control,
            AnyCommand::Sys(SysCommand::SaveShow {
                path: None,
                folder: false,
                media: None,
            }) => Role::Control,
            AnyCommand::Edit(_) | AnyCommand::Sys(_) => Role::Admin,
        }
    }
}

pub struct Request {
    pub command: AnyCommand,
    pub role: Role,
    pub origin: String,
    pub reply: Option<oneshot::Sender<Result<Value, String>>>,
}

#[derive(Serialize, Clone, Debug)]
pub struct ClientInfo {
    pub id: u64,
    pub role: Role,
    pub addr: String,
    pub since_ms: u64,
    pub agent: String,
    /// Name of the paired device this client logged in as ("" = PIN / local).
    #[serde(default)]
    pub device: String,
    /// The token the client uses (never published).
    #[serde(skip)]
    pub token: String,
}

#[derive(Serialize, Clone, Debug)]
pub struct LogEntry {
    pub time_ms: u64,
    pub level: &'static str,
    pub message: String,
}

/// Messages fanned out to all connected clients.
#[derive(Clone, Debug)]
pub enum Outbound {
    /// Pre-serialised `patch` message and its revision; `public` has the
    /// remote PINs removed and is what non-admin clients receive.
    Patch {
        rev: u64,
        admin: Arc<str>,
        public: Arc<str>,
    },
    Tick(Arc<str>),
    Log(Arc<str>),
    Kick(u64),
}

#[derive(Default)]
pub struct Published {
    pub rev: u64,
    pub state: Value,
    pub tick: Value,
    pub log_tail: Vec<LogEntry>,
}

/// Handle used by the server (and tests) to talk to the runtime.
#[derive(Clone)]
pub struct Handle {
    tx: mpsc::Sender<Request>,
    pub published: Arc<RwLock<Published>>,
    pub events: broadcast::Sender<Outbound>,
    pub clients: Arc<Mutex<Vec<ClientInfo>>>,
    /// Signalled when the application should exit (Quit command, update installed).
    pub quit: Arc<tokio::sync::Notify>,
    /// Set together with `quit`; polled by the desktop window.
    pub quit_requested: Arc<std::sync::atomic::AtomicBool>,
    /// Set when another program start asks the window to come to the front.
    pub raise: Arc<std::sync::atomic::AtomicBool>,
    /// Port tablets should use, set by whoever opened the web server (0 =
    /// unknown, use the configured port). 80 when the standard web port could
    /// be opened, so addresses need no `:port`.
    pub web_port: Arc<std::sync::atomic::AtomicU16>,
    /// Devices paired by QR code (per machine, see `pairing.rs`).
    pub pairings: Arc<Mutex<crate::pairing::Pairings>>,
    /// Main / backup computer link (per machine, see `link.rs`).
    pub link: Arc<Mutex<crate::link::Link>>,
    /// Pulse's light and problems (per machine, see `pulse.rs`).
    pub pulse: Arc<Mutex<crate::pulse::PulseWatch>>,
    /// PIN logins of remote clients: token -> role (also mirrored to a
    /// backup computer so tablets can move there without a new login).
    pub sessions: Arc<Mutex<std::collections::HashMap<String, Role>>>,
    stop: Arc<std::sync::atomic::AtomicBool>,
}

impl Handle {
    /// Send a command and wait for its result.
    pub async fn command(
        &self,
        command: AnyCommand,
        role: Role,
        origin: &str,
    ) -> Result<Value, String> {
        let rx = self.begin(command, role, origin)?;
        rx.await.map_err(|_| "runtime stopped".to_string())?
    }

    /// Queue a command now; its result comes over the returned channel. Commands take effect
    /// in the order of these calls. Never blocks.
    pub fn begin(
        &self,
        command: AnyCommand,
        role: Role,
        origin: &str,
    ) -> Result<oneshot::Receiver<Result<Value, String>>, String> {
        if role < command.required_role() {
            return Err("forbidden".into());
        }
        let (reply, rx) = oneshot::channel();
        self.tx
            .send(Request {
                command,
                role,
                origin: origin.to_string(),
                reply: Some(reply),
            })
            .map_err(|_| "runtime stopped".to_string())?;
        Ok(rx)
    }

    /// Fire-and-forget (OSC, hotkeys from non-async contexts).
    pub fn post(&self, command: AnyCommand, role: Role, origin: &str) -> Result<(), String> {
        if role < command.required_role() {
            return Err("forbidden".into());
        }
        self.tx
            .send(Request {
                command,
                role,
                origin: origin.to_string(),
                reply: None,
            })
            .map_err(|_| "runtime stopped".to_string())
    }

    /// Ask the whole application to exit (window, server, engine).
    pub fn request_quit(&self) {
        self.quit_requested
            .store(true, std::sync::atomic::Ordering::SeqCst);
        self.quit.notify_one();
    }

    /// A plain-text bundle for support: system, recent log (from the log file
    /// when available), tick and state (remote PINs removed).
    pub fn diagnostics(&self) -> String {
        let (state, tick, log) = match self.published.read() {
            Ok(p) => (
                redact_state(p.state.clone()),
                p.tick.clone(),
                p.log_tail.clone(),
            ),
            Err(_) => (Value::Null, Value::Null, Vec::new()),
        };
        let mut out = format!(
            "Show Master {VERSION} diagnostics\nos: {} {}\n",
            std::env::consts::OS,
            std::env::consts::ARCH
        );
        let log_file = state["log_file"].as_str().map(PathBuf::from);
        let file_tail = log_file
            .as_ref()
            .and_then(|p| std::fs::read(p).ok())
            .map(|bytes| {
                // The last 512 KB are plenty and keep the bundle mailable.
                let start = bytes.len().saturating_sub(512 * 1024);
                String::from_utf8_lossy(bytes.get(start..).unwrap_or_default()).into_owned()
            });
        match (log_file, file_tail) {
            (Some(path), Some(tail)) => {
                out.push_str(&format!(
                    "log file: {}\n\n== log file (end) ==\n{tail}",
                    path.display()
                ));
            }
            _ => {
                out.push_str("\n== log ==\n");
                for e in log {
                    out.push_str(&format!("{} [{}] {}\n", e.time_ms, e.level, e.message));
                }
            }
        }
        out.push_str("\n== tick ==\n");
        out.push_str(&serde_json::to_string_pretty(&tick).unwrap_or_default());
        out.push_str("\n\n== state ==\n");
        out.push_str(&serde_json::to_string_pretty(&state).unwrap_or_default());
        out.push('\n');
        out
    }

    /// Stop the runtime thread (it autosaves on the way out). Join it afterwards.
    pub fn shutdown(&self) {
        self.stop.store(true, std::sync::atomic::Ordering::SeqCst);
    }

    pub fn state(&self) -> Value {
        self.published
            .read()
            .map(|p| p.state.clone())
            .unwrap_or(Value::Null)
    }

    pub fn tick(&self) -> Value {
        self.published
            .read()
            .map(|p| p.tick.clone())
            .unwrap_or(Value::Null)
    }
}

#[derive(Default)]
pub struct Config {
    pub show_path: Option<PathBuf>,
    /// Port override; `None` = the show's `settings.remote.port`.
    pub port: Option<u16>,
    /// MIDI backend override (tests).
    pub midi_backend: Option<Box<dyn sm_io::midi::MidiBackend>>,
    /// Use this show instead of loading `show_path` (tests, recovery).
    pub show: Option<Show>,
    /// Look for a newer version at start-up (the only internet access there is).
    pub update_check: bool,
    /// The log file this process writes (shown in the UI, read for diagnostics).
    pub log_file: Option<PathBuf>,
    /// MIDI input backend override (tests, virtual ports).
    pub midi_input_backend: Option<Box<dyn sm_io::midi_in::MidiInputBackend>>,
    /// Audio input backend override for LTC input (tests, virtual devices).
    pub audio_input_backend: Option<Box<dyn sm_audio::input::AudioInputBackend>>,
    /// mDNS/Bonjour status (sm-mdns, run by the binary): returns
    /// `{ "mdns": {...}, "discovered": [...] }` for the state document. Must not block.
    pub net_status: Option<NetStatusFn>,
    /// Per-machine data (paired devices); `None` = kept in memory only.
    pub data_dir: Option<PathBuf>,
}

/// See [`Config::net_status`].
pub type NetStatusFn = Arc<dyn Fn() -> Value + Send + Sync>;

struct Probe;
impl MediaProbe for Probe {
    fn probe(&self, path: &Path) -> Option<MediaInfo> {
        let info = sm_audio::probe(path).ok()?;
        Some(MediaInfo {
            duration: info.duration_seconds,
            channels: info.channels as u16,
            sample_rate: info.sample_rate,
        })
    }
}

pub(crate) fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

const PIN_PARENT: [&str; 3] = ["show", "settings", "remote"];
const PIN_KEYS: [&str; 2] = ["control_pin", "view_pin"];

/// Blank the remote PINs inside `value`, which sits at `path` in the state document.
fn redact_at(path: &[Value], value: &mut Value) {
    if path.len() > PIN_PARENT.len()
        || !path
            .iter()
            .zip(PIN_PARENT)
            .all(|(a, b)| a.as_str() == Some(b))
    {
        return;
    }
    let mut cur = value;
    for key in PIN_PARENT.iter().skip(path.len()) {
        match cur.get_mut(*key) {
            Some(next) => cur = next,
            None => return,
        }
    }
    for k in PIN_KEYS {
        if let Some(pin) = cur.get_mut(k) {
            // Clients only need to know whether a PIN is set.
            *pin = Value::from(if pin.as_str().is_some_and(|s| !s.is_empty()) {
                "****"
            } else {
                ""
            });
        }
    }
}

/// The state document as non-admin clients may see it.
pub fn redact_state(mut state: Value) -> Value {
    redact_at(&[], &mut state);
    state
}

fn redact_ops(ops: Vec<Value>) -> Vec<Value> {
    ops.into_iter()
        .map(|mut op| {
            let path: Vec<Value> = op
                .get("p")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let is_pin = path.len() == 4
                && path
                    .last()
                    .and_then(Value::as_str)
                    .is_some_and(|k| PIN_KEYS.contains(&k))
                && path
                    .iter()
                    .zip(PIN_PARENT)
                    .all(|(a, b)| a.as_str() == Some(b));
            if let Some(v) = op.get_mut("v") {
                if is_pin {
                    *v = Value::from(if v.as_str().is_some_and(|s| !s.is_empty()) {
                        "****"
                    } else {
                        ""
                    });
                } else {
                    redact_at(&path, v);
                }
            }
            op
        })
        .collect()
}

/// The timecode test ends by itself.
const TC_TEST: Duration = Duration::from_secs(60);
const LOG_CAP: usize = 2000;
const LOG_TAIL: usize = 300;
const TICK_INTERVAL: Duration = Duration::from_millis(50);
const LOOP_INTERVAL: Duration = Duration::from_millis(2);

struct Runtime {
    doc: Document,
    engine: Engine,
    io: Io,
    mode: Mode,
    preflight: Vec<Issue>,
    recovery: Option<Show>,
    updater: Option<crate::update::Updater>,
    log: Vec<LogEntry>,
    new_log: Vec<LogEntry>,
    handle: Handle,
    port_override: Option<u16>,
    log_file: Option<PathBuf>,
    net_status: Option<NetStatusFn>,
    /// The port the server actually listens on (set by the binary after bind).
    urls: (Option<Instant>, Vec<String>),
    state_dirty: bool,
    /// External outputs muted (backup computer in standby).
    ext_muted: bool,
    /// CPU load of the whole process (status bar).
    cpu_meter: sm_audio::priority::CpuMeter,
    /// Incoming MIDI: mapping state, last message, when the UI last saw it.
    inputs: crate::inputs::InputState,
    last_state: Value,
    rev: u64,
    lookahead: u64,
    /// Writes the show file and the autosave (see `saver.rs`).
    saver: crate::saver::Saver,
    /// What the autosave file holds.
    autosaved: Option<Arc<Show>>,
    /// The request just handled queued a save: its answer comes with the result.
    save_queued: bool,
    /// Who waits for the queued saves, in order.
    save_replies: Vec<Option<oneshot::Sender<Result<Value, String>>>>,
    /// Makes the channel test (see `channel_test.rs`).
    channel_test: crate::channel_test::Maker,
    checks: crate::checks::Checks,
    /// When the timecode test ends by itself.
    tc_test_until: Option<Instant>,
    /// The test pictures that were switched on here.
    test_pictures: Vec<Screen>,
}

/// Start the runtime thread. Returns the handle and the join handle.
pub fn spawn(config: Config) -> (Handle, std::thread::JoinHandle<()>) {
    let (tx, rx) = mpsc::channel::<Request>();
    let (events, _) = broadcast::channel(1024);
    let handle = Handle {
        tx,
        published: Arc::new(RwLock::new(Published::default())),
        events,
        clients: Arc::new(Mutex::new(Vec::new())),
        quit: Arc::new(tokio::sync::Notify::new()),
        quit_requested: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        raise: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        web_port: Arc::new(std::sync::atomic::AtomicU16::new(0)),
        pairings: Arc::new(Mutex::new(crate::pairing::Pairings::load(
            config.data_dir.as_ref().map(|d| d.join("pairings.json")),
        ))),
        link: Arc::new(Mutex::new(crate::link::Link::load(
            config.data_dir.as_ref().map(|d| d.join("link.json")),
        ))),
        pulse: Arc::new(Mutex::new(crate::pulse::PulseWatch::load(
            config.data_dir.as_ref().map(|d| d.join("pulse.json")),
        ))),
        sessions: Arc::default(),
        stop: Arc::new(std::sync::atomic::AtomicBool::new(false)),
    };
    let h = handle.clone();
    let (ready_tx, ready_rx) = mpsc::channel::<()>();
    let thread = std::thread::Builder::new()
        .name("sm-engine".into())
        .spawn(move || {
            sm_audio::priority::boost_current_thread();
            let mut rt = Runtime::new(config, h);
            rt.publish(true);
            let _ = ready_tx.send(());
            rt.run(rx);
        });
    // Wait until the first state is published so clients never see an empty document.
    let _ = ready_rx.recv_timeout(Duration::from_secs(20));
    match thread {
        Ok(t) => (handle, t),
        Err(e) => {
            tracing::error!("cannot start engine thread: {e}");
            (handle, std::thread::spawn(|| {}))
        }
    }
}

impl Runtime {
    fn new(mut config: Config, handle: Handle) -> Self {
        let mut log = Vec::new();
        let mut note = |level: &'static str, message: String| {
            log.push(LogEntry {
                time_ms: now_ms(),
                level,
                message,
            })
        };
        let mut recovery = None;
        let (show, path) = match (config.show.take(), config.show_path.take()) {
            (Some(show), path) => (show, path),
            (None, Some(path)) => match showfile::load(&path) {
                Ok(show) => {
                    recovery = showfile::recoverable(&path);
                    note("info", format!("Opened {}", path.display()));
                    (show, Some(path))
                }
                Err(e) => {
                    let e = showfile::open_error(&path, &e);
                    note("error", format!("Cannot open {}: {e}", path.display()));
                    // A missing file becomes a new show at that path; a broken one is never overwritten silently.
                    let keep = !path.exists();
                    (Show::default(), keep.then_some(path))
                }
            },
            (None, None) => (Show::default(), None),
        };
        let doc = Document::new(show, path);
        let dir = doc.show_dir().map(Path::to_path_buf);
        let midi = config
            .midi_backend
            .take()
            .unwrap_or_else(sm_io::midi::default_backend);
        let io = if config.midi_input_backend.is_some() || config.audio_input_backend.is_some() {
            Io::with_input_backends(
                &doc.show,
                dir,
                midi,
                config
                    .midi_input_backend
                    .take()
                    .unwrap_or_else(sm_io::midi_in::default_input_backend),
                config
                    .audio_input_backend
                    .take()
                    .unwrap_or_else(sm_audio::input::default_input_backend),
            )
        } else {
            Io::with_midi_backend(&doc.show, dir, midi)
        };
        let engine = Engine::new(doc.show.clone(), io.sample_rate());
        let mut rt = Self {
            doc,
            engine,
            io,
            mode: Mode::Edit,
            preflight: Vec::new(),
            recovery,
            updater: config
                .update_check
                .then(|| crate::update::Updater::new(VERSION)),
            log,
            new_log: Vec::new(),
            handle,
            port_override: config.port,
            log_file: config.log_file.clone(),
            net_status: config.net_status.take(),
            urls: (None, Vec::new()),
            state_dirty: true,
            ext_muted: false,
            cpu_meter: Default::default(),
            inputs: crate::inputs::InputState::default(),
            last_state: Value::Null,
            rev: 0,
            lookahead: 0,
            saver: crate::saver::Saver::new(),
            autosaved: None,
            save_queued: false,
            save_replies: Vec::new(),
            checks: crate::checks::Checks::default(),
            tc_test_until: None,
            test_pictures: Vec::new(),
            channel_test: crate::channel_test::Maker::new(
                config.data_dir.as_ref().map(|d| d.join("speech")),
            ),
        };
        rt.update_lookahead();
        let status = rt.io.audio_status();
        if let Some(e) = &status.error {
            rt.note("warn", format!("Audio: {e}"));
        }
        rt.note(
            "info",
            format!(
                "Audio output: {} / {} @ {}, {} ch",
                status.backend,
                status.device,
                sm_audio::fmt_khz(status.sample_rate),
                status.channels
            ),
        );
        if let Some(n) = &status.note {
            rt.note(
                if n.contains("could not") {
                    "warn"
                } else {
                    "info"
                },
                n.clone(),
            );
        }
        rt
    }

    fn update_lookahead(&mut self) {
        let status = self.io.audio_status();
        let sr = u64::from(status.sample_rate.max(1));
        // One device buffer plus scheduling slack for this thread.
        self.lookahead = u64::from(status.buffer_frames.unwrap_or(512)) + sr * 12 / 1000;
    }

    /// Disconnect every client that logged in with `token` (revoked pairing).
    fn kick_token(&mut self, token: &str) {
        let ids: Vec<u64> = self
            .handle
            .clients
            .lock()
            .map(|c| {
                c.iter()
                    .filter(|c| c.token == token)
                    .map(|c| c.id)
                    .collect()
            })
            .unwrap_or_default();
        for id in ids {
            let _ = self.handle.events.send(Outbound::Kick(id));
        }
    }

    fn control_pin(&self) -> String {
        self.doc.show.settings.remote.control_pin.clone()
    }

    /// The control PIN is no longer `old`: every device that logged in or was paired before has
    /// to log in again. This computer itself stays logged in.
    fn log_out_after(&mut self, old: &str) {
        if self.doc.show.settings.remote.control_pin == old {
            return;
        }
        if let Ok(mut s) = self.handle.sessions.lock() {
            s.clear();
        }
        if let Ok(mut p) = self.handle.pairings.lock() {
            p.revoke_all();
        }
        let ids: Vec<u64> = self
            .handle
            .clients
            .lock()
            .map(|c| {
                c.iter()
                    .filter(|c| c.role < Role::Admin)
                    .map(|c| c.id)
                    .collect()
            })
            .unwrap_or_default();
        for id in ids {
            let _ = self.handle.events.send(Outbound::Kick(id));
        }
        self.note(
            "info",
            "Control PIN changed: all devices are logged out".into(),
        );
    }

    fn note(&mut self, level: &'static str, message: String) {
        match level {
            "error" => tracing::error!("{message}"),
            "warn" => tracing::warn!("{message}"),
            _ => tracing::info!("{message}"),
        }
        let entry = LogEntry {
            time_ms: now_ms(),
            level,
            message,
        };
        self.new_log.push(entry.clone());
        self.log.push(entry);
        if self.log.len() > LOG_CAP {
            self.log.drain(..LOG_CAP / 4);
        }
    }

    fn run(&mut self, rx: mpsc::Receiver<Request>) {
        let mut last_tick = Instant::now();
        let mut last_autosave = Instant::now();
        let mut last_slow = Instant::now();
        loop {
            let first = match rx.recv_timeout(LOOP_INTERVAL) {
                Ok(r) => Some(r),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => break,
            };
            if self.handle.stop.load(std::sync::atomic::Ordering::SeqCst) {
                break;
            }
            // A bug must never take the command bus down mid-show: contain a
            // panic to the request that caused it and keep running.
            let step = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let now = self.io.now() + self.lookahead;
                self.engine.advance(now);
                let mut pending = first;
                while let Some(req) = pending {
                    let result = self.handle_request(req.command, req.role, &req.origin);
                    if std::mem::take(&mut self.save_queued) {
                        // Answered when the file is written.
                        self.save_replies.push(req.reply);
                    } else if let Some(reply) = req.reply {
                        let _ = reply.send(result);
                    }
                    self.state_dirty = true;
                    pending = rx.try_recv().ok();
                }
                self.process_inputs();
                self.pump();
                self.update_standby();
                self.link_sync();
                self.collect_saves();
                self.collect_channel_test();
                self.watch_tests();
            }));
            if step.is_err() {
                self.note(
                    "error",
                    "Internal error in the engine thread - recovered, see log file".into(),
                );
                self.state_dirty = true;
            }
            if last_slow.elapsed() >= Duration::from_secs(1) {
                last_slow = Instant::now();
                self.state_dirty = true; // peers, clients, device errors
                let news = self.handle.pulse.lock().map(|mut p| p.news());
                for (level, text) in news.unwrap_or_default() {
                    self.note(level, text);
                }
                if let Some(reason) = self.io.reconnect_reason(self.any_running()) {
                    self.note("warn", format!("Reconnecting audio: {reason}"));
                    self.reopen_audio();
                }
                if self
                    .updater
                    .as_ref()
                    .is_some_and(|u| u.get() == crate::update::State::Quit)
                {
                    self.note("info", "Update installed - restarting".into());
                    self.publish(false);
                    self.handle.request_quit();
                    self.updater = None;
                }
            }
            if last_tick.elapsed() >= TICK_INTERVAL {
                last_tick = Instant::now();
                self.publish(false);
            }
            if last_autosave.elapsed() >= Duration::from_secs(5) {
                last_autosave = Instant::now();
                self.autosave();
            }
        }
        if self.pictures_off() {
            // The messages go out on a thread of their own.
            std::thread::sleep(Duration::from_millis(100));
        }
        // On the way out: whatever is being written first, then the last state.
        self.saver.wait();
        self.collect_saves();
        self.autosave();
        self.saver.wait();
        self.collect_saves();
    }

    /// Incoming MIDI and timecode: timecode feeds the chaser, mapped MIDI
    /// and MSC become commands on the bus (origin `midi`).
    fn process_inputs(&mut self) {
        let batch = self.io.poll_inputs();
        for (level, m) in batch.log {
            self.note(level, m);
        }
        for ev in batch.tc {
            match ev {
                sm_io::inputs::TcInEvent::Frame(o) => self.engine.external_tc(o),
                sm_io::inputs::TcInEvent::Stopped(f) => self.engine.external_tc_stopped(f),
            }
        }
        let (notes, commands) = self.inputs.handle(&self.doc.show, batch.midi);
        for (level, m) in notes {
            self.note(level, m);
        }
        for c in commands {
            if let Err(e) = self.handle_request(AnyCommand::Engine(c), Role::Control, "midi") {
                self.note("warn", format!("MIDI remote control: {e}"));
            }
        }
        if self.inputs.take_ui_update() {
            self.state_dirty = true;
        }
    }

    /// Move engine output to the I/O layer and collect events.
    fn pump(&mut self) {
        // Voice failures feed back into the engine, which may emit more actions.
        for _ in 0..4 {
            let actions = self.engine.drain_actions();
            if actions.is_empty() {
                break;
            }
            for (voice, message) in self.io.apply(actions) {
                self.engine.voice_error(voice, message);
            }
        }
        let (failed, messages) = self.io.tick(self.engine.now());
        for (voice, message) in failed {
            self.engine.voice_error(voice, message);
        }
        for m in messages {
            let level = if m.contains("UNDERRUN") {
                "error"
            } else {
                "warn"
            };
            self.note(level, m);
        }
        let events = self.engine.drain_events();
        if !events.is_empty() {
            self.state_dirty = true;
        }
        for ev in events {
            self.on_event(ev);
        }
    }

    fn cue_label(&self, id: u64) -> String {
        match self.doc.show.cue(id) {
            Some(c) => match (c.number.is_empty(), c.name.is_empty()) {
                (false, false) => format!("{} \"{}\"", c.number, c.name),
                (false, true) => c.number.clone(),
                (true, false) => format!("\"{}\"", c.name),
                (true, true) => format!("#{id}"),
            },
            None => format!("#{id}"),
        }
    }

    fn on_event(&mut self, ev: Event) {
        let (level, text): (&'static str, String) = match ev.kind {
            EventKind::Go { cue } => ("info", format!("GO cue {}", self.cue_label(cue))),
            EventKind::GoIgnored { reason } => ("warn", format!("GO ignored ({reason})")),
            EventKind::CueTriggered { .. } => return,
            EventKind::CueStarted { cue } => {
                ("info", format!("Cue {} started", self.cue_label(cue)))
            }
            EventKind::CueEnded { cue } => {
                ("info", format!("Cue {} finished", self.cue_label(cue)))
            }
            EventKind::CueStopped { cue } => {
                ("info", format!("Cue {} stopped", self.cue_label(cue)))
            }
            EventKind::CuePaused { cue } => ("info", format!("Cue {} paused", self.cue_label(cue))),
            EventKind::CueResumed { cue } => {
                ("info", format!("Cue {} resumed", self.cue_label(cue)))
            }
            EventKind::LoopReleased { cue, in_secs, name } => (
                "info",
                format!(
                    "Cue {} loop \"{name}\" released - leaves it in {in_secs:.1} s",
                    self.cue_label(cue)
                ),
            ),
            EventKind::CueLoaded { cue, time } => (
                "info",
                format!("Cue {} loaded to {time:.2} s", self.cue_label(cue)),
            ),
            EventKind::CueError { cue, message } => (
                "error",
                format!("Cue {} ERROR: {message}", self.cue_label(cue)),
            ),
            EventKind::CueArmed { cue, armed } => {
                // Runtime arm/disarm is part of the show: keep the document in sync.
                self.doc.touch(|show| {
                    if let Some(c) = show.cue_mut(cue) {
                        c.armed = armed;
                    }
                });
                (
                    "info",
                    format!(
                        "Cue {} {}",
                        self.cue_label(cue),
                        if armed { "armed" } else { "disarmed" }
                    ),
                )
            }
            EventKind::Playhead { .. } => return,
            EventKind::StopAll => ("warn", "STOP ALL".into()),
            EventKind::Panic => ("error", "PANIC".into()),
            EventKind::PausedAll => ("info", "Paused all".into()),
            EventKind::ResumedAll => ("info", "Resumed all".into()),
            EventKind::Reset => ("info", "Reset".into()),
            EventKind::Timecode { action, position } => {
                let level = if action.contains("LOST") {
                    "error"
                } else if action.contains("freewheel") || action.contains("jump") {
                    "warn"
                } else {
                    "info"
                };
                (level, format!("Timecode {action} at {position}"))
            }
            EventKind::Master { .. } => return,
            EventKind::Info { message } => ("warn", message),
        };
        self.note(level, text);
    }

    /// The channel test is for before the rehearsal and before the show: never in Live, and
    /// never into a playing cue.
    fn may_test_channels(&self) -> Result<(), String> {
        self.may_test("the output test")?;
        if self.any_running() {
            return Err("cues are playing - stop them first".into());
        }
        Ok(())
    }

    /// Tests are for before the rehearsal and before the show.
    fn may_test(&self, what: &str) -> Result<(), String> {
        match self.mode {
            Mode::Rehearsal => Ok(()),
            _ => Err(format!("{what} is only available in Rehearsal mode")),
        }
    }

    /// Nothing that was tried out goes on into another mode or another show.
    fn stop_tests(&mut self) {
        self.stop_channel_test();
        self.engine.stop_tc_test();
        self.pictures_off();
        self.checks.clear();
    }

    fn picture(&mut self, screen: &Screen, on: bool) -> Result<(), String> {
        let m = screen.message(on).ok_or("not an address")?;
        let action = sm_core::engine::Action::Osc {
            at: self.io.now(),
            target: m.target(),
            bytes: m.encode()?,
        };
        self.io.apply(vec![action]);
        Ok(())
    }

    /// `true`: there were some.
    fn pictures_off(&mut self) -> bool {
        let on = std::mem::take(&mut self.test_pictures);
        for s in &on {
            let _ = self.picture(s, false);
        }
        !on.is_empty()
    }

    /// The timecode test ends with its time, or when a cue plays.
    fn watch_tests(&mut self) {
        if self.checks.poll() {
            self.state_dirty = true;
        }
        let over = self.tc_test_until.is_some_and(|t| Instant::now() >= t);
        if self.engine.tc_test() && (over || self.any_running()) {
            self.engine.stop_tc_test();
            self.pump();
        }
    }

    fn environment_lines(&self) -> Vec<Line> {
        let link = self
            .handle
            .link
            .lock()
            .map(|l| l.status_json())
            .unwrap_or(Value::Null);
        let connected = link["connected"] == true;
        vec![match link["role"].as_str() {
            Some("main") if connected => Line::new("Backup computer", Status::Ok, "connected"),
            Some("main") => Line::new(
                "Backup computer",
                Status::Error,
                match link["error"].as_str() {
                    Some(e) if !e.is_empty() => format!("not connected: {e}"),
                    _ => "not connected".into(),
                },
            ),
            Some("backup") if connected => Line::new("Main computer", Status::Ok, "connected"),
            Some("backup") => Line::new("Main computer", Status::Error, "not connected"),
            _ => Line::new("Backup computer", Status::Off, "not used"),
        }]
    }

    fn run_checks(&mut self) {
        self.io.midi.rescan();
        self.run_preflight();
        let mut lines = self.with_environment(|show, env| {
            sm_core::checks::lines(show, env, &preflight::check(show, env))
        });
        lines.extend(self.environment_lines());
        self.checks
            .start(lines, sm_core::checks::devices(&self.doc.show));
    }

    fn stop_channel_test(&mut self) {
        self.channel_test.cancel();
        self.io.stop_channel_test();
    }

    /// Play the channel test once it is made, if it still may.
    fn collect_channel_test(&mut self) {
        let Some((test, notes)) = self.channel_test.poll() else {
            return;
        };
        for n in notes {
            self.note("warn", n);
        }
        let played = self
            .may_test_channels()
            .and_then(|()| self.io.play_channel_test(test));
        if let Err(e) = played {
            self.note("warn", format!("Output test: {e}"));
        }
    }

    fn any_running(&self) -> bool {
        !self.engine.snapshot().active.is_empty()
    }

    fn run_preflight(&mut self) {
        self.preflight = self.with_environment(preflight::check);
    }

    fn with_environment<T>(
        &mut self,
        f: impl FnOnce(&Show, &preflight::Environment<'_>) -> T,
    ) -> T {
        let status = self.io.audio_status();
        let ports = self.io.midi.ports();
        let inputs = self.io.input_status();
        let dir = self.doc.show_dir().map(Path::to_path_buf);
        let env = preflight::Environment {
            show_dir: dir.as_deref(),
            audio_device: (!status.is_null).then(|| status.device.clone()),
            audio_channels: status.channels,
            midi_ports: ports,
            midi_inputs: inputs.midi_ports,
            audio_inputs: inputs
                .audio_inputs
                .map(|d| d.into_iter().map(|e| e.id).collect()),
        };
        f(&self.doc.show, &env)
    }

    /// Push the edited show into engine and I/O.
    /// Stop everything and reopen the audio output with the show's settings.
    fn reopen_audio(&mut self) {
        let _ = self.engine.command(Command::StopAll);
        self.pump();
        self.io.reopen_audio(&self.doc.show);
        // Playheads, show clock, master level and timecode go on where they were.
        self.engine.audio_reopened(self.io.sample_rate());
        self.pump();
        self.update_lookahead();
        let status = self.io.audio_status();
        self.note(
            "info",
            format!(
                "Audio output: {} / {} @ {}, {} ch",
                status.backend,
                status.device,
                sm_audio::fmt_khz(status.sample_rate),
                status.channels
            ),
        );
        if let Some(e) = status.error {
            self.note("warn", format!("Audio: {e}"));
        }
        if let Some(n) = status.note {
            let level = if n.contains("could not") {
                "warn"
            } else {
                "info"
            };
            self.note(level, n);
        }
    }

    fn show_changed(&mut self) {
        if self
            .io
            .audio_settings_changed(&self.doc.show.settings.audio)
        {
            self.reopen_audio();
        }
        self.engine.set_show(self.doc.show.clone());
        for w in self.io.configure(&self.doc.show) {
            self.note("warn", w);
        }
    }

    /// Replace the whole document (new / open / recover).
    fn load_document(&mut self, doc: Document) {
        self.stop_tests();
        let _ = self.engine.command(Command::Panic);
        self.pump();
        let master = self.engine.snapshot().master_db;
        self.doc = doc;
        self.autosaved = None;
        self.io
            .set_show_dir(self.doc.show_dir().map(Path::to_path_buf));
        if self
            .io
            .audio_settings_changed(&self.doc.show.settings.audio)
        {
            self.io.reopen_audio(&self.doc.show);
            self.update_lookahead();
        }
        self.engine = Engine::new(self.doc.show.clone(), self.io.sample_rate());
        // Engine time must continue from the device clock, not restart at zero.
        let now = self.io.now() + self.lookahead;
        self.engine.advance(now);
        // The master level belongs to the room, not to the show: what is shown is what plays.
        let _ = self.engine.command(Command::SetMaster { db: master });
        for w in self.io.configure(&self.doc.show) {
            self.note("warn", w);
        }
        self.preflight.clear();
        self.mode = Mode::Edit;
    }

    /// Queue an autosave when there is something new to keep. Written by the save thread: a
    /// slow disk must not hold up the cues.
    fn autosave(&mut self) {
        if !self.doc.dirty || self.saver.busy() {
            return;
        }
        let Some(path) = self.doc.path.clone() else {
            return;
        };
        if self.autosaved.as_deref() == Some(&self.doc.show) {
            return;
        }
        let show = Arc::new(self.doc.show.clone());
        self.autosaved = Some(show.clone());
        self.saver.submit(crate::saver::Job {
            show,
            path,
            auto: true,
        });
    }

    /// Take the results of the save thread.
    fn collect_saves(&mut self) {
        for (job, result) in self.saver.poll() {
            self.state_dirty = true;
            if job.auto {
                if let Err(e) = result {
                    self.autosaved = None; // try again
                    self.note("error", format!("Autosave failed: {e}"));
                }
                continue;
            }
            let reply = match result {
                Ok(()) => {
                    self.autosaved = None; // saving removed the file
                    if self.doc.path.as_ref() == Some(&job.path) {
                        // Edits made meanwhile are still unsaved.
                        self.doc.dirty = self.doc.show != *job.show;
                        self.recovery = None;
                    }
                    self.note("info", format!("Saved {}", job.path.display()));
                    Ok(json!({ "path": job.path, "media": null }))
                }
                Err(e) => {
                    self.note("error", format!("Saving failed: {e}"));
                    Err(e)
                }
            };
            if self.save_replies.is_empty() {
                continue;
            }
            if let Some(tx) = self.save_replies.remove(0) {
                let _ = tx.send(reply);
            }
        }
    }

    fn handle_request(
        &mut self,
        command: AnyCommand,
        role: Role,
        origin: &str,
    ) -> Result<Value, String> {
        if role < command.required_role() {
            return Err("forbidden".into());
        }
        match command {
            AnyCommand::Engine(cmd) => {
                // A backup that follows its main only takes commands from it.
                if origin != "link" && self.handle.link.lock().is_ok_and(|l| l.standby()) {
                    return Err("backup_standby".into());
                }
                // Main computer: mirror every transport command to the backup.
                let mirror = (origin != "link")
                    .then(|| serde_json::to_value(&cmd).ok())
                    .flatten();
                if !matches!(
                    cmd,
                    Command::SetMaster { .. }
                        | Command::SetPlayhead { .. }
                        | Command::Next { .. }
                        | Command::Previous { .. }
                ) {
                    tracing::debug!(?cmd, origin, "command");
                }
                let r = self.engine.command(cmd).map(|_| Value::Null);
                self.pump();
                if let (Ok(_), Some(m)) = (&r, mirror) {
                    if let Ok(link) = self.handle.link.lock() {
                        if link.role() == crate::link::LinkRole::Main {
                            link.forward(m);
                        }
                    }
                }
                r
            }
            AnyCommand::Edit(cmd) => {
                if self.mode == Mode::Live && !cmd.is_live_safe() {
                    return Err("live_mode".into());
                }
                if self.mode == Mode::Rehearsal && !cmd.is_live_safe() && !cmd.is_quick_edit() {
                    return Err("rehearsal_mode".into());
                }
                let pin = self.control_pin();
                let result = self.doc.apply(cmd, &Probe)?;
                self.show_changed();
                self.log_out_after(&pin);
                Ok(result)
            }
            AnyCommand::Sys(cmd) => self.sys(cmd),
        }
    }

    /// Mute / unmute this computer's outputs to match the link state, and
    /// take over when the main went silent.
    fn update_standby(&mut self) {
        let (standby, took_over) = match self.handle.link.lock() {
            Ok(mut l) => {
                let took = l.check_takeover();
                (l.standby(), took)
            }
            Err(_) => return,
        };
        if took_over {
            self.note(
                "error",
                "MAIN COMPUTER LOST - the backup has taken over (outputs active)".into(),
            );
        }
        if standby != self.ext_muted {
            self.ext_muted = standby;
            self.io.set_external_muted(standby);
            self.state_dirty = true;
        }
    }

    /// Main computer: send the show / mode when they changed.
    fn link_sync(&mut self) {
        let Ok(mut link) = self.handle.link.lock() else {
            return;
        };
        if link.role() != crate::link::LinkRole::Main || !link.sync_due() {
            return;
        }
        let show = serde_json::to_value(&self.doc.show).unwrap_or(Value::Null);
        // Older backups take "rehearsal" as Edit.
        let mode = match self.mode {
            Mode::Live => "live",
            Mode::Rehearsal => "rehearsal",
            Mode::Edit => "edit",
        };
        let snap = self.engine.snapshot();
        let heads: serde_json::Map<String, Value> = snap
            .lists
            .iter()
            .map(|l| (l.id.to_string(), json!(l.playhead)))
            .collect();
        let auth = json!({
            "sessions": self.handle.sessions.lock().map(|s| json!(*s)).unwrap_or(Value::Null),
            "pairings": self.handle.pairings.lock().map(|p| json!(p.export())).unwrap_or(Value::Null),
        });
        link.maybe_sync(&show, mode, &Value::Object(heads), &auth);
    }

    /// Backup computer: apply what the main sent.
    fn link_apply(&mut self, msg: &Value) -> Result<Value, String> {
        let late = {
            let mut link = self
                .handle
                .link
                .lock()
                .map_err(|_| "link unavailable".to_string())?;
            if link.role() != crate::link::LinkRole::Backup {
                return Err("not a backup computer".into());
            }
            link.seen();
            link.late_by(msg).filter(|d| *d > crate::link::LATE)
        };
        match msg["kind"].as_str() {
            Some("ping") => Ok(Value::Null),
            Some("cmd") => match parse_command(msg["cmd"].clone())? {
                AnyCommand::Engine(Command::Go { list }) if late.is_some() => {
                    let secs = late.unwrap_or_default().as_secs_f64();
                    self.note(
                        "warn",
                        format!("GO from the main computer arrived {secs:.1} s late"),
                    );
                    let r = self.engine.go_too_late(list).map(|_| Value::Null);
                    self.pump();
                    r
                }
                c @ AnyCommand::Engine(_) => self.handle_request(c, Role::Admin, "link"),
                _ => Err("only transport commands are mirrored".into()),
            },
            Some("sync") => {
                let mut show: Show =
                    serde_json::from_value(msg["show"].clone()).map_err(|e| e.to_string())?;
                // The audio interface belongs to this computer. Taking over the main's would
                // reopen the output (all cues stop) whenever the main sends an edit.
                show.settings.audio = sm_core::model::AudioSettings {
                    channels: show.settings.audio.channels,
                    ..self.doc.show.settings.audio.clone()
                };
                if show != self.doc.show {
                    let pin = self.control_pin();
                    self.doc.show = show;
                    self.doc.dirty = true;
                    self.show_changed();
                    self.log_out_after(&pin);
                }
                let mode = match msg["mode"].as_str() {
                    Some("live") => Mode::Live,
                    Some("rehearsal") => Mode::Rehearsal,
                    _ => Mode::Edit,
                };
                if mode != self.mode {
                    self.sys(SysCommand::SetMode { mode, force: true })?;
                }
                // Logins of the main's tablets work here too (failover).
                if let Some(s) = msg["auth"]["sessions"].as_object() {
                    if let Ok(mut mine) = self.handle.sessions.lock() {
                        for (token, role) in s {
                            if let Ok(role) = serde_json::from_value::<Role>(role.clone()) {
                                mine.insert(token.clone(), role);
                            }
                        }
                    }
                }
                if let Ok(list) = serde_json::from_value::<Vec<crate::pairing::Pairing>>(
                    msg["auth"]["pairings"].clone(),
                ) {
                    if let Ok(mut p) = self.handle.pairings.lock() {
                        p.replace(list);
                    }
                }
                if msg["initial"] == true {
                    if let Some(heads) = msg["playheads"].as_object() {
                        for (list, cue) in heads {
                            if let Ok(list) = list.parse() {
                                let _ = self.engine.command(Command::SetPlayhead {
                                    list: Some(list),
                                    cue: cue.as_u64(),
                                });
                            }
                        }
                        self.pump();
                    }
                    self.note("info", "backup: in sync with the main computer".into());
                }
                Ok(Value::Null)
            }
            _ => Err("unknown link message".into()),
        }
    }

    fn sys(&mut self, cmd: SysCommand) -> Result<Value, String> {
        match cmd {
            SysCommand::SetMode { mode, force } => {
                if mode == self.mode {
                    return Ok(Value::Null);
                }
                match mode {
                    Mode::Live => {
                        self.stop_tests();
                        self.run_preflight();
                        self.mode = Mode::Live;
                        self.engine.set_rehearsal(false);
                        self.engine.set_live(true);
                        self.pump();
                        let errors = self
                            .preflight
                            .iter()
                            .filter(|i| i.severity == preflight::Severity::Error)
                            .count();
                        self.note(
                            if errors > 0 { "warn" } else { "info" },
                            format!(
                                "LIVE mode - pre-flight: {errors} error(s), {} item(s) total",
                                self.preflight.len()
                            ),
                        );
                    }
                    Mode::Edit | Mode::Rehearsal => {
                        // Leaving the show with cues playing needs a yes.
                        if self.mode == Mode::Live && self.any_running() && !force {
                            return Err("cues_running".into());
                        }
                        self.stop_tests();
                        self.mode = mode;
                        self.engine.set_live(false);
                        self.engine.set_rehearsal(mode == Mode::Rehearsal);
                        self.note(
                            "info",
                            if mode == Mode::Rehearsal {
                                "REHEARSAL mode"
                            } else {
                                "EDIT mode"
                            }
                            .into(),
                        );
                    }
                }
                Ok(Value::Null)
            }
            SysCommand::AddMarker { cue } => {
                if self.mode == Mode::Live {
                    return Err("live_mode".into());
                }
                let cue = cue
                    .or_else(|| self.engine.rehearsal_cue())
                    .ok_or("no audio cue is playing")?;
                let pos = self.engine.audio_pos(cue).ok_or("the cue is not playing")?;
                let Some(sm_core::model::CueKind::Audio(a)) =
                    self.doc.show.cue(cue).map(|c| &c.kind)
                else {
                    return Err("not an audio cue".into());
                };
                let time = ((a.start.max(0.0) + pos) * 100.0).round() / 100.0;
                let mut markers = a.markers.clone();
                markers.push(sm_core::model::Marker {
                    name: format!("Marker {}", markers.len() + 1),
                    time,
                });
                markers.sort_by(|x, y| x.time.total_cmp(&y.time));
                let r = self.doc.apply(
                    EditCommand::UpdateCue {
                        cue,
                        patch: json!({ "kind": { "markers": markers } }),
                    },
                    &Probe,
                )?;
                self.show_changed();
                Ok(json!({ "cue": cue, "time": time, "result": r }))
            }
            SysCommand::RunChecks => {
                self.may_test("the show check")?;
                self.run_checks();
                Ok(Value::Null)
            }
            SysCommand::TimecodeTest { on } => {
                if !on {
                    self.engine.stop_tc_test();
                    self.pump();
                    return Ok(Value::Null);
                }
                self.may_test("the timecode test")?;
                let tc = &self.doc.show.timecode;
                if !tc.ltc_enabled && !tc.mtc_enabled {
                    return Err("LTC and MTC are off (Setup > Timecode)".into());
                }
                if self.any_running() {
                    return Err("cues are playing - stop them first".into());
                }
                self.engine.start_tc_test()?;
                self.tc_test_until = Some(Instant::now() + TC_TEST);
                self.pump();
                Ok(Value::Null)
            }
            SysCommand::TestPicture { app, target, on } => {
                let is = |s: &Screen| s.app == app && s.target == target;
                if !on {
                    let (off, rest) = std::mem::take(&mut self.test_pictures)
                        .into_iter()
                        .partition(is);
                    self.test_pictures = rest;
                    for s in &off {
                        self.picture(s, false)?;
                    }
                    return Ok(Value::Null);
                }
                self.may_test("the test picture")?;
                let net = self.net_status.as_ref().map(|f| f()).unwrap_or(Value::Null);
                let screen = self
                    .screens(&net)
                    .into_iter()
                    .find(is)
                    .ok_or("no such Lantern or Beamweave")?;
                self.picture(&screen, true)?;
                if !self.test_pictures.contains(&screen) {
                    self.test_pictures.push(screen);
                }
                Ok(Value::Null)
            }
            SysCommand::ChannelTest { on, output } => {
                let running = self.channel_test.busy() || self.io.channel_test().is_some();
                if !on.unwrap_or(!running || output.is_some()) {
                    self.stop_channel_test();
                    return Ok(Value::Null);
                }
                self.may_test_channels()?;
                let channels = self.io.audio_status().channels;
                let parts = sm_core::channel_test::parts(&self.doc.show.patch.outputs, channels);
                if parts.is_empty() {
                    return Err("the show has no outputs on this audio device".into());
                }
                let only = match output {
                    Some(n) if (1..=parts.len()).contains(&n) => Some(n - 1),
                    Some(n) => return Err(format!("there is no output {n}")),
                    None => None,
                };
                self.stop_channel_test();
                self.channel_test.start(parts, only, self.io.sample_rate());
                Ok(Value::Null)
            }
            SysCommand::RehearsalNote { text } => {
                if self.mode == Mode::Live {
                    return Err("live_mode".into());
                }
                let text = text.trim();
                if text.is_empty() {
                    return Err("the note is empty".into());
                }
                let note = self.rehearsal_note(text);
                let r = self.doc.apply(EditCommand::AddNote { note }, &Probe)?;
                self.show_changed();
                Ok(r)
            }
            SysCommand::RunPreflight => {
                self.io.midi.rescan();
                self.run_preflight();
                Ok(json!({ "issues": self.preflight }))
            }
            SysCommand::NewShow { force } => {
                self.guard_structure(force)?;
                self.load_document(Document::default());
                self.recovery = None;
                self.note("info", "New show".into());
                Ok(Value::Null)
            }
            SysCommand::OpenShow { path, force } => {
                self.guard_structure(force)?;
                let path = PathBuf::from(path);
                let show = showfile::load(&path).map_err(|e| showfile::open_error(&path, &e))?;
                self.recovery = showfile::recoverable(&path);
                self.load_document(Document::new(show, Some(path.clone())));
                self.note("info", format!("Opened {}", path.display()));
                Ok(Value::Null)
            }
            SysCommand::SaveShow {
                path,
                folder,
                media,
            } => {
                let move_media = match media.as_deref() {
                    None | Some("" | "keep") => None,
                    Some("copy") => Some(false),
                    Some("move") => Some(true),
                    Some(other) => return Err(format!("unknown media mode {other}")),
                };
                if move_media.is_some() && self.mode == Mode::Live {
                    return Err("live_mode".into());
                }
                let given = path.filter(|p| !p.is_empty());
                if given.is_none() && move_media.is_none() {
                    // Plain "save", also during the show: written on a thread of its own.
                    let path = self.doc.path.clone().ok_or("path_required")?;
                    self.saver.submit(crate::saver::Job {
                        show: Arc::new(self.doc.show.clone()),
                        path,
                        auto: false,
                    });
                    self.save_queued = true;
                    return Ok(Value::Null);
                }
                self.saver.wait();
                self.collect_saves();
                let fresh = given.is_some();
                let mut path = match given {
                    Some(p) => {
                        let mut p = PathBuf::from(p);
                        if p.extension().is_none() {
                            p.set_extension(showfile::EXTENSION);
                        }
                        p
                    }
                    None => self.doc.path.clone().ok_or("path_required")?,
                };
                let stem = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("Show")
                    .to_string();
                if folder && fresh {
                    let parent = path.parent().map(Path::to_path_buf).unwrap_or_default();
                    if parent.file_name().and_then(|n| n.to_str()) != Some(stem.as_str()) {
                        let file = path
                            .file_name()
                            .map(|f| f.to_os_string())
                            .unwrap_or_default();
                        path = parent.join(&stem).join(file);
                    }
                    if let Some(dir) = path.parent() {
                        std::fs::create_dir_all(dir)
                            .map_err(|e| format!("{}: {e}", dir.display()))?;
                    }
                }
                let before = self.doc.show.name.clone();
                // A show still called "Untitled Show" takes the file's name.
                if fresh
                    && (self.doc.show.name.trim().is_empty()
                        || self.doc.show.name == sm_core::model::Show::default().name)
                {
                    self.doc.show.name = stem.clone();
                }
                // Saving to a new location: media paths stay valid by making them absolute first.
                let old_dir = self.doc.show_dir().map(Path::to_path_buf);
                let new_dir = path.parent().map(Path::to_path_buf);
                self.doc
                    .every_version(|s| rebase_media(s, old_dir.as_deref(), new_dir.as_deref()));
                let mut gathered = json!(null);
                if let (Some(mv), Some(dir)) = (move_media, new_dir.as_deref()) {
                    let (n, errors) = self.gather(dir, mv);
                    for e in &errors {
                        self.note("error", format!("Media: {e}"));
                    }
                    self.note(
                        "info",
                        format!(
                            "{} {n} media file(s) into the show folder, {} problem(s)",
                            if mv { "Moved" } else { "Copied" },
                            errors.len()
                        ),
                    );
                    gathered = json!({ "files": n, "errors": errors, "moved": mv });
                }
                if let Err(e) = showfile::save(&self.doc.show, &path) {
                    // Nothing was saved: the show stays where it was, with paths that fit there.
                    self.doc
                        .every_version(|s| rebase_media(s, new_dir.as_deref(), old_dir.as_deref()));
                    self.doc.show.name = before;
                    self.engine.set_show(self.doc.show.clone());
                    return Err(e.to_string());
                }
                self.doc.path = Some(path.clone());
                self.doc.dirty = false;
                self.autosaved = None;
                self.recovery = None;
                self.io.set_show_dir(new_dir);
                self.engine.set_show(self.doc.show.clone());
                self.note("info", format!("Saved {}", path.display()));
                Ok(json!({ "path": path, "media": gathered }))
            }
            SysCommand::CollectMedia => {
                if self.mode == Mode::Live {
                    return Err("live_mode".into());
                }
                let dir = self
                    .doc
                    .show_dir()
                    .map(Path::to_path_buf)
                    .ok_or("save the show first")?;
                let (copied, errors) = self.gather(&dir, false);
                self.doc.dirty = true;
                self.engine.set_show(self.doc.show.clone());
                for e in &errors {
                    self.note("error", format!("Collect: {e}"));
                }
                self.note(
                    "info",
                    format!(
                        "Collected media: {copied} file(s) copied, {} problem(s)",
                        errors.len()
                    ),
                );
                Ok(json!({ "copied": copied, "errors": errors }))
            }
            SysCommand::Recover { accept } => {
                let recovered = self.recovery.take().ok_or("nothing to recover")?;
                if accept {
                    let path = self.doc.path.clone();
                    let mut doc = Document::new(recovered, path);
                    doc.dirty = true;
                    self.load_document(doc);
                    self.note("warn", "Recovered unsaved changes from autosave".into());
                } else if let Some(p) = &self.doc.path {
                    let _ = std::fs::remove_file(showfile::autosave_path(p));
                }
                Ok(Value::Null)
            }
            SysCommand::KickClient { id } => {
                let _ = self.handle.events.send(Outbound::Kick(id));
                Ok(Value::Null)
            }
            SysCommand::CreatePairing { role, name } => {
                let p = self
                    .handle
                    .pairings
                    .lock()
                    .map_err(|_| "pairings unavailable".to_string())?
                    .create(role, &name);
                self.note("info", format!("device paired: {} ({:?})", p.name, p.role));
                Ok(json!({ "id": p.id, "token": p.token, "role": p.role, "name": p.name }))
            }
            SysCommand::RevokePairing { id } => {
                let token = self
                    .handle
                    .pairings
                    .lock()
                    .map_err(|_| "pairings unavailable".to_string())?
                    .revoke(id)
                    .ok_or("no such paired device")?;
                self.kick_token(&token);
                Ok(Value::Null)
            }
            SysCommand::LinkTakeOver => {
                self.handle
                    .link
                    .lock()
                    .map_err(|_| "link unavailable".to_string())?
                    .take_over();
                self.note(
                    "warn",
                    "BACKUP HAS TAKEN OVER - running on its own, outputs active".into(),
                );
                self.update_standby();
                Ok(Value::Null)
            }
            SysCommand::LinkFollowMain => {
                self.handle
                    .link
                    .lock()
                    .map_err(|_| "link unavailable".to_string())?
                    .follow_main();
                self.note("info", "backup: following the main computer again".into());
                self.update_standby();
                Ok(Value::Null)
            }
            SysCommand::SetLink {
                role,
                peer,
                key,
                auto_takeover,
            } => {
                let mut link = self
                    .handle
                    .link
                    .lock()
                    .map_err(|_| "link unavailable".to_string())?;
                // An empty key keeps the stored one (the UI never sees it).
                let key = if key.is_empty() {
                    link.config().key.clone()
                } else {
                    key
                };
                let auto_takeover = auto_takeover.unwrap_or(link.config().auto_takeover);
                link.set(crate::link::LinkConfig {
                    role,
                    peer,
                    key,
                    auto_takeover,
                })?;
                drop(link);
                self.note("info", format!("backup link: {role:?}"));
                self.update_standby();
                Ok(Value::Null)
            }
            SysCommand::SetPulse { enabled, address } => {
                self.handle
                    .pulse
                    .lock()
                    .map_err(|_| "Pulse unavailable".to_string())?
                    .set(crate::pulse::PulseConfig {
                        enabled,
                        address: address.trim().to_string(),
                    })?;
                Ok(Value::Null)
            }
            SysCommand::LinkApply { msg } => self.link_apply(&msg),
            SysCommand::RevokeAllPairings => {
                let tokens = self
                    .handle
                    .pairings
                    .lock()
                    .map_err(|_| "pairings unavailable".to_string())?
                    .revoke_all();
                for t in tokens {
                    self.kick_token(&t);
                }
                Ok(Value::Null)
            }
            SysCommand::RtpConnect { addr } => {
                self.io.midi.rtp_connect(&addr)?;
                Ok(Value::Null)
            }
            SysCommand::ClearLog => {
                self.log.clear();
                Ok(Value::Null)
            }
            SysCommand::SetNotes { text } => {
                self.doc.touch(|s| s.notes.clone_from(&text));
                Ok(Value::Null)
            }
            SysCommand::CheckUpdate => {
                match &self.updater {
                    Some(u) if !u.busy() => u.recheck(),
                    Some(_) => return Err("an update is being installed".into()),
                    // Switched off at start-up: an explicit request turns it on.
                    None => self.updater = Some(crate::update::Updater::new(VERSION)),
                }
                Ok(Value::Null)
            }
            SysCommand::InstallUpdate => {
                // Never replace the program under a running show.
                if self.mode == Mode::Live {
                    return Err("live_mode".into());
                }
                if self.any_running() {
                    return Err("cues_running".into());
                }
                if self.doc.dirty {
                    return Err("unsaved_changes".into());
                }
                self.updater
                    .as_ref()
                    .ok_or("update check is switched off")?
                    .start()?;
                self.note("info", "Installing update".into());
                Ok(Value::Null)
            }
            SysCommand::RaiseWindow => {
                self.handle
                    .raise
                    .store(true, std::sync::atomic::Ordering::SeqCst);
                Ok(Value::Null)
            }
            SysCommand::Quit { force } => {
                if !force && self.any_running() {
                    return Err("cues_running".into());
                }
                if !force && self.doc.dirty {
                    return Err("unsaved_changes".into());
                }
                self.note("info", "Quit requested".into());
                self.handle.request_quit();
                Ok(Value::Null)
            }
            SysCommand::ResetClip => {
                self.io.reset_clip();
                Ok(Value::Null)
            }
        }
    }

    /// Bring the media into `dir`/media. The undo history follows moved files, or undoing an
    /// earlier edit would bring back paths where nothing is any more.
    fn gather(&mut self, dir: &Path, move_files: bool) -> (usize, Vec<String>) {
        let files = |show: &Show| {
            let mut v = Vec::new();
            show.for_each_cue(|_, c| {
                if let sm_core::model::CueKind::Audio(a) = &c.kind {
                    v.push(a.file.clone());
                }
            });
            v
        };
        let before = files(&self.doc.show);
        let result = showfile::gather_media(&mut self.doc.show, dir, move_files);
        if move_files {
            let moved: std::collections::HashMap<String, String> =
                before.into_iter().zip(files(&self.doc.show)).collect();
            self.doc.every_version(|s| {
                s.for_each_cue_mut(|c| {
                    if let sm_core::model::CueKind::Audio(a) = &mut c.kind {
                        if let Some(new) = moved.get(&a.file) {
                            a.file = new.clone();
                        }
                    }
                })
            });
        }
        result
    }

    /// A rehearsal note: now, the audio cue playing (or the cue standing
    /// by), where it is and the timecode.
    fn rehearsal_note(&self, text: &str) -> sm_core::model::RehearsalNote {
        let snap = self.engine.snapshot();
        let cue = self
            .engine
            .rehearsal_cue()
            .or_else(|| snap.lists.first().and_then(|l| l.playhead));
        let label = cue
            .and_then(|c| self.doc.show.cue(c))
            .map(|c| format!("{} {}", c.number, c.name).trim().to_string())
            .unwrap_or_default();
        let mut pos = Vec::new();
        if let Some(p) = cue.and_then(|c| self.engine.audio_pos(c)) {
            pos.push(minutes_seconds(p));
        }
        if snap.tc.running {
            pos.push(format!("TC {}", snap.tc_position));
        }
        sm_core::model::RehearsalNote {
            id: 0,
            time: chrono::Local::now().format("%H:%M").to_string(),
            cue,
            cue_label: label,
            position: pos.join(" · "),
            text: text.to_string(),
            done: false,
        }
    }

    fn guard_structure(&self, force: bool) -> Result<(), String> {
        if self.mode == Mode::Live {
            return Err("live_mode".into());
        }
        if self.doc.dirty && !force {
            return Err("unsaved_changes".into());
        }
        Ok(())
    }

    fn build_state(&mut self) -> Value {
        let snap = self.engine.snapshot();
        let audio = self.io.audio_status();
        let peers: Vec<Value> = self
            .io
            .midi
            .rtp_peers()
            .iter()
            .map(|p| {
                json!({
                    "name": p.name, "addr": p.addr.to_string(),
                    "state": format!("{:?}", p.state).to_lowercase(),
                    "latency_ms": p.latency_us.map(|u| u as f64 / 1000.0),
                    "lost": p.packets_lost, "recovered": p.recovered,
                })
            })
            .collect();
        let clients = self
            .handle
            .clients
            .lock()
            .map(|c| c.clone())
            .unwrap_or_default();
        let remote = &self.doc.show.settings.remote;
        let port = match self
            .handle
            .web_port
            .load(std::sync::atomic::Ordering::Relaxed)
        {
            0 => self.port_override.unwrap_or(remote.port),
            p => p,
        };
        if self
            .urls
            .0
            .is_none_or(|t| t.elapsed() > Duration::from_secs(5))
        {
            let urls = if remote.enabled {
                crate::http::local_urls(port)
            } else {
                Vec::new()
            };
            self.urls = (Some(Instant::now()), urls);
        }
        let rtp = &self.doc.show.rtp_midi;
        let net = self.net_status.as_ref().map(|f| f()).unwrap_or(Value::Null);
        let screens: Vec<Value> = self
            .screens(&net)
            .iter()
            .map(|s| json!({ "app": s.app, "target": s.target, "name": s.name, "on": self.test_pictures.iter().any(|t| t.app == s.app && t.target == s.target) }))
            .collect();
        let outputs: Vec<String> = sm_core::channel_test::parts(
            &self.doc.show.patch.outputs,
            self.io.audio_status().channels,
        )
        .into_iter()
        .map(|p| p.name)
        .collect();
        json!({
            "version": VERSION,
            "log_file": self.log_file,
            "mode": self.mode,
            "show": self.doc.show,
            "show_path": self.doc.path,
            "dirty": self.doc.dirty,
            "can_undo": self.doc.can_undo(),
            "can_redo": self.doc.can_redo(),
            "recovery_available": self.recovery.is_some(),
            "playheads": snap.lists.iter().map(|l| (l.id.to_string(), json!(l.playhead))).collect::<serde_json::Map<_, _>>(),
            "errors": snap.errors.iter().map(|(k, v)| (k.to_string(), json!(v))).collect::<serde_json::Map<_, _>>(),
            "loaded": snap.loaded.iter().map(|(k, v)| (k.to_string(), json!(v))).collect::<serde_json::Map<_, _>>(),
            "paused_all": snap.paused_all,
            "master_db": snap.master_db,
            "audio": audio,
            "midi": {
                "ports": self.io.midi.ports(),
                "rtp": { "enabled": rtp.enabled, "name": rtp.session_name, "port": self.io.midi.rtp_local_port().unwrap_or(rtp.port), "peers": peers, "discovered": net.get("discovered").cloned().unwrap_or_else(|| json!([])) },
            },
            "remote": { "urls": self.urls.1, "port": port, "clients": clients,
                        "pairings": self.handle.pairings.lock().map(|p| p.public()).unwrap_or(Value::Null),
                        "link": self.handle.link.lock().map(|l| l.status_json()).unwrap_or(Value::Null), "mdns": net.get("mdns").cloned().unwrap_or(Value::Null) },
            "pulse": self.handle.pulse.lock().map(|p| p.json()).unwrap_or(Value::Null),
            "lanterns": net.get("lanterns").cloned().unwrap_or_else(|| json!([])),
            "beamweaves": net.get("beamweaves").cloned().unwrap_or_else(|| json!([])),
            "inputs": self.inputs.json(self.io.input_status(), snap.tc_status, snap.tc_speed),
            "preflight": self.preflight,
            "checks": self.checks.json(),
            "test_outputs": outputs,
            "screens": screens,
            "layouts": LAYOUTS,
            "update": self.updater.as_ref().map(|u| u.json()).unwrap_or_else(|| crate::update::disabled_json(VERSION)),
        })
    }

    /// Every Lantern and Beamweave the show or the network knows.
    fn screens(&self, net: &Value) -> Vec<Screen> {
        let found: Vec<(&str, String, String)> =
            [("lanterns", "Lantern"), ("beamweaves", "Beamweave")]
                .into_iter()
                .flat_map(|(key, app)| {
                    let list = net[key].as_array().cloned().unwrap_or_default();
                    list.into_iter().filter_map(move |v| {
                        Some((app, v["name"].as_str()?.into(), v["addr"].as_str()?.into()))
                    })
                })
                .collect();
        sm_core::checks::screens(&self.doc.show, &found)
    }

    fn build_tick(&mut self) -> Value {
        let snap = self.engine.snapshot();
        let meters = self.io.meters();
        let status = self.io.status();
        let test = match self.io.channel_test() {
            Some(s) => json!({ "output": s.index + 1, "name": s.name, "sub": s.sub }),
            None if self.channel_test.busy() => json!({ "output": 0, "name": "", "sub": false }),
            None => Value::Null,
        };
        let tc = &self.doc.show.timecode;
        let alarms: Vec<&str> = match snap.show_elapsed {
            Some(t) => self
                .doc
                .show
                .settings
                .timer_alarms
                .iter()
                .filter(|a| t >= a.at && t < a.at + 10.0)
                .map(|a| a.label.as_str())
                .collect(),
            None => Vec::new(),
        };
        json!({
            "t": "tick",
            "frame": snap.frame,
            "wall_ms": now_ms(),
            "show_elapsed": snap.show_elapsed,
            "tc": { "position": snap.tc_position, "running": snap.tc.running, "rate": snap.tc.rate, "ltc": tc.ltc_enabled, "mtc": tc.mtc_enabled,
                    "source": crate::inputs::tc_source_name(tc), "status": snap.tc_status },
            "active": snap.active,
            "next_auto": snap.next_auto,
            "meters": { "peak": meters.peak, "rms": meters.rms, "clip": meters.clip },
            "cpu": status.cpu, "process_cpu": self.cpu_meter.sample(), "underruns": status.underruns, "voices": status.voices,
            "alarms": alarms,
            "channel_test": test,
            "tc_test": self.engine.tc_test(),
        })
    }

    fn publish(&mut self, force: bool) {
        let tick = self.build_tick();
        let tick_text: Arc<str> = tick.to_string().into();
        let mut patch = None;
        if self.state_dirty || force {
            self.state_dirty = false;
            let state = self.build_state();
            let ops = diff(&self.last_state, &state);
            if !ops.is_empty() {
                self.rev += 1;
                let admin: Arc<str> = json!({ "t": "patch", "rev": self.rev, "ops": ops })
                    .to_string()
                    .into();
                let public: Arc<str> =
                    json!({ "t": "patch", "rev": self.rev, "ops": redact_ops(ops) })
                        .to_string()
                        .into();
                patch = Some(Outbound::Patch {
                    rev: self.rev,
                    admin,
                    public,
                });
                self.last_state = state;
            }
        }
        let log = std::mem::take(&mut self.new_log);
        if let Ok(mut p) = self.handle.published.write() {
            p.tick = tick;
            if patch.is_some() {
                p.rev = self.rev;
                p.state = self.last_state.clone();
            }
            if !log.is_empty() || p.log_tail.len() > self.log.len() {
                let from = self.log.len().saturating_sub(LOG_TAIL);
                p.log_tail = self
                    .log
                    .get(from..)
                    .map(<[LogEntry]>::to_vec)
                    .unwrap_or_default();
            }
        }
        // Order matters for clients: patch first, then the tick that refers to it.
        if let Some(p) = patch {
            let _ = self.handle.events.send(p);
        }
        if !log.is_empty() {
            let text: Arc<str> = json!({ "t": "log", "entries": log }).to_string().into();
            let _ = self.handle.events.send(Outbound::Log(text));
        }
        let _ = self.handle.events.send(Outbound::Tick(tick_text));
    }
}

/// Media paths that were relative to `old` (or absolute), for a show file in `new`.
fn rebase_media(show: &mut Show, old: Option<&Path>, new: Option<&Path>) {
    if old == new {
        return;
    }
    show.for_each_cue_mut(|c| {
        if let sm_core::model::CueKind::Audio(a) = &mut c.kind {
            if !a.file.is_empty() {
                let abs = showfile::resolve_media(old, &a.file);
                a.file = showfile::relativize_media(new, &abs);
            }
        }
    });
}

/// `secs` as "m:ss.s", rounded to a tenth (59.96 s is "1:00.0").
fn minutes_seconds(secs: f64) -> String {
    let tenths = (secs.max(0.0) * 10.0).round() as u64;
    format!("{}:{:02}.{}", tenths / 600, tenths % 600 / 10, tenths % 10)
}

#[cfg(test)]
mod tests {
    use super::minutes_seconds;

    #[test]
    fn positions_round_into_the_next_minute() {
        assert_eq!(minutes_seconds(0.0), "0:00.0");
        assert_eq!(minutes_seconds(59.96), "1:00.0");
        assert_eq!(minutes_seconds(83.44), "1:23.4");
        assert_eq!(minutes_seconds(-3.0), "0:00.0");
    }
}

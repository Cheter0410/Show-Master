//! The show data model. This is exactly what is persisted in a showfile.

use serde::{Deserialize, Serialize};
use sm_timecode::{FrameRate, Timecode};
use std::collections::BTreeMap;

pub type CueId = u64;
pub type ListId = u64;

/// Current showfile schema version. Bump together with a migration step in
/// [`crate::showfile`].
pub const SCHEMA_VERSION: u32 = 5;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Show {
    pub schema_version: u32,
    pub name: String,
    /// Next free id for cues and lists.
    pub next_id: u64,
    pub settings: ShowSettings,
    pub patch: OutputPatch,
    pub midi_ports: Vec<MidiPortAlias>,
    pub rtp_midi: RtpMidiSettings,
    pub timecode: TimecodeSettings,
    /// Stage manager memo shown on the dashboard.
    pub notes: String,
    /// Hotkey map: key combination (e.g. `Space`, `Ctrl+KeyS`) -> action name.
    pub hotkeys: BTreeMap<String, String>,
    /// MIDI input: listened ports, remote-control mapping, MSC receive.
    #[serde(default)]
    pub midi_input: MidiInputSettings,
    pub cue_lists: Vec<CueList>,
    /// Notes taken in rehearsal ("light too late"), to work through later.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rehearsal_notes: Vec<RehearsalNote>,
}

/// A note taken in rehearsal, with where the show was at that moment.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct RehearsalNote {
    pub id: u64,
    /// Wall clock when it was taken ("20:41").
    pub time: String,
    /// The cue that was playing (or standing by).
    pub cue: Option<CueId>,
    /// "12 Song" at that moment (the cue may be renamed or deleted later).
    pub cue_label: String,
    /// Where in that cue ("1:23.4") and the timecode, if it was running.
    pub position: String,
    pub text: String,
    pub done: bool,
}

impl Default for Show {
    fn default() -> Self {
        let mut show = Self {
            schema_version: SCHEMA_VERSION,
            name: "Untitled Show".into(),
            next_id: 1,
            settings: ShowSettings::default(),
            patch: OutputPatch::stereo(),
            midi_ports: Vec::new(),
            rtp_midi: RtpMidiSettings::default(),
            timecode: TimecodeSettings::default(),
            notes: String::new(),
            hotkeys: default_hotkeys(),
            midi_input: MidiInputSettings::default(),
            cue_lists: Vec::new(),
            rehearsal_notes: Vec::new(),
        };
        let id = show.alloc_id();
        show.cue_lists.push(CueList {
            id,
            name: "Main".into(),
            tc_jump: TcJumpPolicy::Skip,
            cues: Vec::new(),
            test: false,
            light: false,
        });
        show
    }
}

pub fn default_hotkeys() -> BTreeMap<String, String> {
    [
        ("Space", "go"),
        ("Escape", "panic"),
        ("ArrowDown", "next"),
        ("ArrowUp", "previous"),
        ("KeyP", "toggle_pause"),
        ("KeyS", "stop_all"),
        ("KeyR", "reset"),
        ("KeyV", "preview"),
        ("KeyL", "toggle_mode"),
        ("Ctrl+KeyZ", "undo"),
        ("Ctrl+Shift+KeyZ", "redo"),
        ("Ctrl+KeyS", "save"),
        ("Ctrl+KeyD", "duplicate"),
        ("Delete", "delete"),
        ("Ctrl+KeyF", "find"),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect()
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct ShowSettings {
    /// A second GO within this window after the previous one is ignored.
    pub go_debounce_ms: u32,
    /// PANIC fade time; 0 = hard cut.
    pub panic_fade_ms: u32,
    /// Fade time for a normal "Stop All".
    pub stop_fade_ms: u32,
    /// Require the panic hotkey to be tapped twice.
    pub panic_double_tap: bool,
    pub double_tap_ms: u32,
    /// Ask for confirmation before the app quits or reloads in live mode.
    pub quit_lock: bool,
    pub high_contrast: bool,
    pub audio: AudioSettings,
    pub remote: RemoteSettings,
    pub timer_alarms: Vec<TimerAlarm>,
    /// Sent right after PANIC (after MIDI All Notes Off): e.g. a blackout
    /// to the lighting desk or "stop all" to a video server.
    pub panic_send: Vec<PanicMessage>,
    /// Pre-roll of a jump to a marker (seconds): playback starts this much
    /// before the marker, so band and click have a run-up.
    #[serde(skip_serializing_if = "is_zero")]
    pub preroll: f64,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

/// An extra message sent on PANIC.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PanicMessage {
    Midi {
        /// Port alias or device name.
        port: String,
        message: crate::midi::MidiMessage,
    },
    Osc(crate::osc::OscMessage),
}

impl Default for ShowSettings {
    fn default() -> Self {
        Self {
            go_debounce_ms: 250,
            panic_fade_ms: 0,
            stop_fade_ms: 500,
            panic_double_tap: false,
            double_tap_ms: 600,
            quit_lock: true,
            high_contrast: false,
            audio: AudioSettings::default(),
            remote: RemoteSettings::default(),
            timer_alarms: Vec::new(),
            panic_send: Vec::new(),
            preroll: 0.0,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct AudioSettings {
    /// Backend name (e.g. `cpal`, `null`); `None` = first backend with a device.
    pub backend: Option<String>,
    /// Device id as reported by the backend; `None` = system default.
    pub device: Option<String>,
    pub sample_rate: u32,
    pub buffer_frames: Option<u32>,
    /// Number of device output channels to open.
    pub channels: u16,
}

impl Default for AudioSettings {
    fn default() -> Self {
        Self {
            backend: None,
            device: None,
            sample_rate: 48_000,
            buffer_frames: Some(256),
            channels: 2,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct RemoteSettings {
    /// Serve the web UI to other devices on the local network.
    pub enabled: bool,
    pub port: u16,
    /// PIN granting full control from a remote device.
    pub control_pin: String,
    /// PIN granting read-only access; empty = view-only needs no PIN.
    pub view_pin: String,
    /// Optional OSC command listener (UDP), 0 = disabled.
    pub osc_port: u16,
    /// Advertise the web interface via mDNS/Bonjour (`showmaster.local`).
    /// Local-link multicast only; access by IP always works.
    pub mdns: bool,
}

impl Default for RemoteSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            port: 7400,
            control_pin: "1234".into(),
            view_pin: String::new(),
            osc_port: 0,
            mdns: true,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct TimerAlarm {
    /// Show running time in seconds at which the alarm is raised.
    pub at: f64,
    pub label: String,
}

/// Named logical outputs mapped to device channels, plus reusable groups.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct OutputPatch {
    pub outputs: Vec<OutputDef>,
    pub groups: Vec<OutputGroup>,
}

impl OutputPatch {
    /// Device channels the patch needs open: the highest channel used, plus one.
    pub fn channels_needed(&self) -> u16 {
        self.outputs
            .iter()
            .map(|o| o.channel.saturating_add(1))
            .max()
            .unwrap_or(0)
    }

    pub fn stereo() -> Self {
        Self::from_layout("stereo").unwrap_or_default()
    }

    /// Build a patch from a named layout template, device channels 0..n.
    pub fn from_layout(layout: &str) -> Option<Self> {
        let names = layout_channels(layout)?;
        Some(Self {
            outputs: names
                .iter()
                .enumerate()
                .map(|(i, n)| OutputDef {
                    name: (*n).to_string(),
                    channel: i as u16,
                })
                .collect(),
            groups: vec![OutputGroup {
                name: layout.to_string(),
                layout: Some(layout.to_string()),
                outputs: (0..names.len() as u16).collect(),
            }],
        })
    }
}

/// Speaker names of the built-in layout templates.
pub fn layout_channels(layout: &str) -> Option<&'static [&'static str]> {
    Some(match layout {
        "mono" => &["M"],
        "stereo" => &["L", "R"],
        "lcr" => &["L", "R", "C"],
        "quad" => &["L", "R", "Ls", "Rs"],
        "5.1" => &["L", "R", "C", "LFE", "Ls", "Rs"],
        "7.1" => &["L", "R", "C", "LFE", "Lss", "Rss", "Lrs", "Rrs"],
        _ => return None,
    })
}

pub const LAYOUTS: [&str; 6] = ["mono", "stereo", "lcr", "quad", "5.1", "7.1"];

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct OutputDef {
    pub name: String,
    /// Zero-based device channel.
    pub channel: u16,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct OutputGroup {
    pub name: String,
    /// Layout template this group follows (`5.1`, ...) or `None` for a free set.
    pub layout: Option<String>,
    /// Indices into [`OutputPatch::outputs`].
    pub outputs: Vec<u16>,
}

/// A stable show-level name for a MIDI destination, so cues survive
/// re-patching on a different machine.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct MidiPortAlias {
    pub name: String,
    /// System port name, or `rtp:<session name>` for the built-in RTP-MIDI session.
    pub device: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct RtpMidiSettings {
    pub enabled: bool,
    pub session_name: String,
    pub port: u16,
    /// Peers (`ip:port`) we actively invite.
    pub connect_to: Vec<String>,
    pub journal: bool,
    /// Advertise the session via mDNS/Bonjour (`_apple-midi._udp`) and list
    /// other sessions found on the local network.
    pub advertise: bool,
}

impl Default for RtpMidiSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            session_name: "Show Master".into(),
            port: 5004,
            connect_to: Vec::new(),
            journal: false,
            advertise: true,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum TcMode {
    /// Runs only when started explicitly (timecode cue or command).
    #[default]
    Freerun,
    /// Starts with the first GO, pauses/stops with the show transport.
    Transport,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct TimecodeSettings {
    pub rate: FrameRate,
    /// Start offset used when the generator is started without a position.
    pub start: Timecode,
    pub mode: TcMode,
    pub ltc_enabled: bool,
    /// Zero-based device channel carrying LTC.
    pub ltc_channel: u16,
    pub ltc_level_db: f32,
    pub mtc_enabled: bool,
    /// MIDI port alias (or device name) for MTC.
    pub mtc_port: String,
    /// Where the engine's timecode comes from (internal generator or chase).
    #[serde(default)]
    pub source: TcSource,
    /// External timecode input (used when `source` is `external`).
    #[serde(default)]
    pub input: TcInputSettings,
    /// Free run: the Pause button (pause all) also pauses the generator and
    /// Resume continues it. Follow transport always does.
    #[serde(default)]
    pub pause_with_transport: bool,
}

impl Default for TimecodeSettings {
    fn default() -> Self {
        Self {
            rate: FrameRate::F25,
            start: Timecode::new(1, 0, 0, 0),
            mode: TcMode::Freerun,
            ltc_enabled: false,
            ltc_channel: 1,
            ltc_level_db: -12.0,
            mtc_enabled: false,
            mtc_port: String::new(),
            source: TcSource::Generator,
            input: TcInputSettings::default(),
            pause_with_transport: false,
        }
    }
}

/// Source of the engine's timecode.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum TcSource {
    /// The built-in generator (timecode cues, `tc_*` commands, transport mode).
    #[default]
    Generator,
    /// Chase an incoming timecode (MTC or LTC, see [`TcInputSettings`]).
    External,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum TcInputKind {
    /// MIDI timecode from a MIDI input port.
    #[default]
    Mtc,
    /// Linear timecode from an audio input channel.
    Ltc,
}

/// External timecode input and chase behaviour.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct TcInputSettings {
    pub kind: TcInputKind,
    /// MTC: port alias or device name (`rtp:<session>` for RTP-MIDI peers);
    /// empty = any MIDI input port that is open.
    pub mtc_port: String,
    /// LTC: audio input device id; `None` = the system's default input.
    pub ltc_device: Option<String>,
    /// LTC: zero-based input channel.
    pub ltc_channel: u16,
    /// Consecutive valid frames needed before the engine locks.
    pub lock_frames: u32,
    /// How long the timecode keeps running on its own after the input
    /// stops before it is reported lost and stops (milliseconds).
    pub freewheel_ms: u32,
    /// Delay of the input path (converter, interface) in ms: frames are
    /// taken as having started this much earlier. Negative = later.
    pub latency_ms: i32,
}

impl Default for TcInputSettings {
    fn default() -> Self {
        Self {
            kind: TcInputKind::Mtc,
            mtc_port: String::new(),
            ltc_device: None,
            ltc_channel: 0,
            lock_frames: 4,
            freewheel_ms: 2000,
            latency_ms: 0,
        }
    }
}

/// Which MIDI input ports are listened to for remote control and MSC.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum MidiInputMode {
    /// No port (the MTC input port is still opened when chasing MTC).
    #[default]
    None,
    /// Every system input port (except "Through" loopbacks) and RTP-MIDI peers.
    All,
    /// The ports in [`MidiInputSettings::ports`].
    Selected,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct MidiInputSettings {
    pub mode: MidiInputMode,
    /// Port aliases or device names for `selected` (`rtp:<session>` = RTP-MIDI peers).
    pub ports: Vec<String>,
    /// Remote-control mapping; empty = incoming MIDI does nothing.
    pub mappings: Vec<MidiMapping>,
    pub msc: MscInputSettings,
}

impl Default for MidiInputSettings {
    fn default() -> Self {
        Self {
            mode: MidiInputMode::None,
            ports: Vec::new(),
            mappings: Vec::new(),
            msc: MscInputSettings::default(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum MidiTriggerKind {
    #[default]
    NoteOn,
    ControlChange,
    ProgramChange,
}

/// What a mapped MIDI message does (a transport command).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum MidiMapAction {
    #[default]
    Go,
    StopAll,
    Panic,
    TogglePause,
    PauseAll,
    ResumeAll,
    Next,
    Previous,
    Reset,
    /// Move the playhead to the cue `cue_number`.
    GotoNumber,
    /// Fire the cue `cue_number` without moving the playhead.
    StartCue,
    /// Release the loop of cue `cue_number` (empty: every cue playing a loop); with
    /// `loop_name` only that loop.
    ReleaseLoop,
}

impl MidiMapAction {
    pub const ALL: [MidiMapAction; 12] = [
        MidiMapAction::Go,
        MidiMapAction::StopAll,
        MidiMapAction::Panic,
        MidiMapAction::TogglePause,
        MidiMapAction::PauseAll,
        MidiMapAction::ResumeAll,
        MidiMapAction::Next,
        MidiMapAction::Previous,
        MidiMapAction::Reset,
        MidiMapAction::GotoNumber,
        MidiMapAction::StartCue,
        MidiMapAction::ReleaseLoop,
    ];

    /// The action needs a cue number.
    pub fn needs_cue(self) -> bool {
        matches!(self, MidiMapAction::GotoNumber | MidiMapAction::StartCue)
    }
}

/// One remote-control mapping: trigger message -> action.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct MidiMapping {
    /// Port alias or device name; empty = any listened port.
    pub port: String,
    pub kind: MidiTriggerKind,
    /// MIDI channel 1-16; 0 = any channel.
    pub channel: u8,
    /// Note, controller or program number.
    pub number: u8,
    /// Note-on: minimum velocity. Controller: the mapping fires when the
    /// value rises to or above this threshold. Ignored for program change.
    pub min_value: u8,
    pub action: MidiMapAction,
    /// Cue number for `goto_number` / `start_cue` / `release_loop`.
    pub cue_number: String,
    /// `release_loop`: only the loop with this name.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub loop_name: String,
}

impl Default for MidiMapping {
    fn default() -> Self {
        Self {
            port: String::new(),
            kind: MidiTriggerKind::NoteOn,
            channel: 0,
            number: 60,
            min_value: 1,
            action: MidiMapAction::Go,
            cue_number: String::new(),
            loop_name: String::new(),
        }
    }
}

/// MIDI Show Control receive.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct MscInputSettings {
    pub enabled: bool,
    /// Device id 0-111 this show answers to; 127 = answer to every id.
    /// Messages sent to the all-call id 127 are always accepted.
    pub device_id: u8,
    /// Command format: 0x10 sound (default), 0x7F all types (any format is
    /// accepted). Messages sent with format 0x7F are always accepted.
    pub command_format: u8,
}

impl Default for MscInputSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            device_id: 1,
            command_format: 0x10,
        }
    }
}

/// What happens to timecode-triggered cues when the timecode jumps.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum TcJumpPolicy {
    /// Forward jump: fire every cue whose trigger was jumped over. Backward: nothing.
    Fire,
    /// Jumped-over cues are not fired; cues only fire when their time is reached.
    #[default]
    Skip,
    /// Bring the list into the state it would have at the new position: cues
    /// that would be playing are started at the right offset, cues triggered
    /// later than the new position are stopped.
    Chase,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct CueList {
    pub id: ListId,
    pub name: String,
    pub tc_jump: TcJumpPolicy,
    pub cues: Vec<Cue>,
    /// A test list (test tones, sound check, talkback): only in Edit and
    /// rehearsal. In Live it is hidden and none of its cues can be started.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub test: bool,
    /// A test list whose cues are the light buttons of Rehearsal mode (work
    /// light, a test run on the console).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub light: bool,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ContinueMode {
    #[default]
    DoNotContinue,
    /// Fire the next cue when this cue's post-wait has elapsed.
    AutoContinue,
    /// Fire the next cue when this cue has finished.
    AutoFollow,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Cue {
    pub id: CueId,
    pub number: String,
    pub name: String,
    pub notes: String,
    pub color: String,
    /// Seconds between trigger and action.
    pub pre_wait: f64,
    /// Seconds between action and auto-continue.
    pub post_wait: f64,
    /// The post-wait goes back with the cue's loops: at every loop end it is
    /// put off by the pass, so it ends at the same place in the audio.
    pub post_wait_loops: bool,
    pub continue_mode: ContinueMode,
    pub armed: bool,
    pub tc_trigger: Option<Timecode>,
    pub kind: CueKind,
}

impl Default for Cue {
    fn default() -> Self {
        Self {
            id: 0,
            number: String::new(),
            name: String::new(),
            notes: String::new(),
            color: String::new(),
            pre_wait: 0.0,
            post_wait: 0.0,
            post_wait_loops: false,
            continue_mode: ContinueMode::DoNotContinue,
            armed: true,
            tc_trigger: None,
            kind: CueKind::Memo,
        }
    }
}

impl Cue {
    /// Duration of the cue's action in seconds; `None` = open-ended.
    pub fn action_duration(&self) -> Option<f64> {
        match &self.kind {
            CueKind::Audio(a) => a.duration(),
            CueKind::Fade(f) => Some(f.duration.max(0.0)),
            CueKind::Group(_) => None,
            _ => Some(0.0),
        }
    }

    pub fn children(&self) -> &[Cue] {
        match &self.kind {
            CueKind::Group(g) => &g.children,
            _ => &[],
        }
    }

    pub fn type_name(&self) -> &'static str {
        match &self.kind {
            CueKind::Audio(_) => "audio",
            CueKind::Fade(_) => "fade",
            CueKind::Midi(_) => "midi",
            CueKind::Osc(_) => "osc",
            CueKind::Http(_) => "http",
            CueKind::Music(_) => "music",
            CueKind::Timecode(_) => "timecode",
            CueKind::Control(_) => "control",
            CueKind::Group(_) => "group",
            CueKind::Memo => "memo",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum CueKind {
    Audio(AudioCue),
    Fade(FadeCue),
    Midi(MidiCue),
    /// Send one OSC message over UDP.
    Osc(crate::osc::OscMessage),
    /// Send one plain HTTP request.
    Http(crate::http_cue::HttpRequest),
    /// Steer Apple Music or Spotify on this Mac (walk-in / walk-out music).
    Music(crate::music::MusicCue),
    Timecode(TimecodeCue),
    Control(ControlCue),
    Group(GroupCue),
    Memo,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Curve {
    Linear,
    EqualPower,
    SCurve,
    /// Soft start, soft end, even change in loudness (the default).
    #[default]
    Smooth,
}

impl Curve {
    /// Level at `x` (0..1) of a fade from `from` to `to`: what the mixer plays
    /// (`FadeCurve::gain` in sm-audio), for the engine to know a level mid-fade.
    pub fn gain(self, from: f32, to: f32, x: f32) -> f32 {
        use std::f32::consts::{FRAC_PI_2, PI};
        let smooth = x * x * x * (x * (x * 6.0 - 15.0) + 10.0);
        let shape = match self {
            Curve::Linear => x,
            Curve::EqualPower if to >= from => (x * FRAC_PI_2).sin(),
            Curve::EqualPower => 1.0 - (x * FRAC_PI_2).cos(),
            Curve::SCurve => 0.5 - 0.5 * (x * PI).cos(),
            Curve::Smooth => {
                let (a, b) = (from.max(0.0).sqrt(), to.max(0.0).sqrt());
                let v = a + (b - a) * smooth;
                return v * v;
            }
        };
        from + (to - from) * shape
    }
}

/// One routing matrix cell: source channel -> logical output, level in dB.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Default)]
pub struct Crosspoint {
    pub src: u16,
    /// Index into [`OutputPatch::outputs`].
    pub out: u16,
    pub db: f32,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct AudioCue {
    /// Media path, relative to the showfile directory when possible.
    pub file: String,
    /// BLAKE3 hash of the media file (hex), filled by "collect show folder".
    pub hash: Option<String>,
    /// Cached media info (filled when the file is assigned).
    pub file_duration: Option<f64>,
    pub channels: u16,
    /// Start point in seconds.
    pub start: f64,
    /// End point in seconds; `None` = end of file.
    pub end: Option<f64>,
    pub gain_db: f32,
    pub fade_in: f64,
    pub fade_out: f64,
    pub fade_curve: Curve,
    /// Number of passes; 0 = loop forever.
    pub loop_count: u32,
    /// Routing matrix; empty = default routing (channel i -> output i, mono -> outputs 1+2).
    pub routing: Vec<Crosspoint>,
    /// Native sample rate of the file (cached like `file_duration`); makes
    /// releasing a vamp sample-accurate.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_rate: Option<u32>,
    /// Loops (vamps): each part loops until it is released (GO, "Release loop", MIDI, OSC,
    /// a hotkey) or after its number of passes; then playback runs on to the next loop or the
    /// end. In file order; see [`AudioCue::active_loops`].
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub loops: Vec<Loop>,
    /// Jump targets (verse, chorus, bar 33): one tap jumps there, with the
    /// show's pre-roll. In file order.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub markers: Vec<Marker>,
}

/// A jump target inside an audio cue, in seconds of file time.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Marker {
    pub name: String,
    pub time: f64,
}

/// A loop inside an audio cue, in seconds of file time.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Loop {
    /// Shown in Live and on the remote; MIDI / OSC / Control cues can release a loop by name.
    pub name: String,
    pub start: f64,
    pub end: f64,
    /// Crossfade at the loop end (seconds): the audio after the loop end fades out while the
    /// loop start fades in, so the jump back is not heard. 0 = hard jump.
    pub crossfade: f64,
    /// GO releases this loop (instead of starting the next cue) while it plays.
    pub release_on_go: bool,
    /// Passes before the loop releases itself; 0 = until released.
    pub passes: u32,
    /// A release leaves the loop right away (crossfade to the audio after the loop end)
    /// instead of at the end of the pass.
    pub immediate: bool,
    /// A running timecode generator jumps back with every loop, so it
    /// keeps matching the audio (and timecode triggers in the loop fire
    /// again each pass).
    pub timecode: bool,
}

impl Default for Loop {
    fn default() -> Self {
        Self {
            name: String::new(),
            start: 0.0,
            end: 0.0,
            crossfade: 0.0,
            release_on_go: true,
            passes: 0,
            immediate: false,
            timecode: true,
        }
    }
}

impl Loop {
    /// The name, or "Loop n" (1-based) when it has none.
    pub fn label(&self, index: usize) -> String {
        let n = self.name.trim();
        if n.is_empty() {
            format!("Loop {}", index + 1)
        } else {
            n.to_string()
        }
    }
}

impl Default for AudioCue {
    fn default() -> Self {
        Self {
            file: String::new(),
            hash: None,
            file_duration: None,
            channels: 2,
            start: 0.0,
            end: None,
            gain_db: 0.0,
            fade_in: 0.0,
            fade_out: 0.0,
            fade_curve: Curve::Smooth,
            loop_count: 1,
            routing: Vec::new(),
            file_rate: None,
            loops: Vec::new(),
            markers: Vec::new(),
        }
    }
}

impl AudioCue {
    /// Length of one pass in seconds, if known.
    pub fn region(&self) -> Option<f64> {
        let end = self.end.or(self.file_duration)?;
        Some((end - self.start.max(0.0)).max(0.0))
    }

    /// The loops that play: inside the cue's region, at least 10 ms long, in file order and
    /// not overlapping (a loop starting inside the one before it starts at its end). Names
    /// are filled in ("Loop n") where empty.
    pub fn active_loops(&self) -> Vec<Loop> {
        let start = self.start.max(0.0);
        let end = self.end.or(self.file_duration).unwrap_or(f64::INFINITY);
        let mut named: Vec<Loop> = self
            .loops
            .iter()
            .enumerate()
            .filter(|(_, l)| l.start.is_finite() && l.end.is_finite())
            .map(|(i, l)| Loop {
                name: l.label(i),
                ..l.clone()
            })
            .collect();
        named.sort_by(|a, b| a.start.total_cmp(&b.start));
        let mut out: Vec<Loop> = Vec::new();
        for l in named {
            let from = out.last().map_or(start, |p| p.end).max(start);
            let (a, b) = (l.start.max(from), l.end.min(end));
            if b - a >= 0.01 {
                out.push(Loop {
                    start: a,
                    end: b,
                    crossfade: l.crossfade.clamp(0.0, 10.0),
                    ..l
                });
            }
        }
        out
    }

    /// Total length in seconds; `None` = unknown or open-ended (looping
    /// forever, or a loop that is released by hand).
    pub fn duration(&self) -> Option<f64> {
        let loops = self.active_loops();
        if loops.is_empty() {
            return self.play_through_duration();
        }
        if loops.iter().any(|l| l.passes == 0) {
            return None;
        }
        let extra: f64 = loops
            .iter()
            .map(|l| f64::from(l.passes - 1) * (l.end - l.start))
            .sum();
        Some(self.region()? + extra)
    }

    /// Length ignoring the loops (also the length once they are all released
    /// before the cue started).
    pub fn play_through_duration(&self) -> Option<f64> {
        if self.loop_count == 0 {
            return None;
        }
        Some(self.region()? * f64::from(self.loop_count))
    }

    /// Effective routing: explicit crosspoints, or the default mapping.
    pub fn effective_routing(&self, outputs: usize) -> Vec<Crosspoint> {
        if !self.routing.is_empty() {
            return self.routing.clone();
        }
        if self.channels <= 1 {
            (0..outputs.min(2) as u16)
                .map(|out| Crosspoint {
                    src: 0,
                    out,
                    db: 0.0,
                })
                .collect()
        } else {
            (0..self.channels.min(outputs as u16))
                .map(|i| Crosspoint {
                    src: i,
                    out: i,
                    db: 0.0,
                })
                .collect()
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct FadeCue {
    pub target: Option<CueId>,
    pub duration: f64,
    pub curve: Curve,
    /// New cue level in dB; `None` = leave the master level alone.
    pub gain_db: Option<f32>,
    /// Crosspoint levels to fade to.
    pub crosspoints: Vec<Crosspoint>,
    /// Stop the target when the fade completes.
    pub stop_target: bool,
}

impl Default for FadeCue {
    fn default() -> Self {
        Self {
            target: None,
            duration: 3.0,
            curve: Curve::Smooth,
            gain_db: Some(-120.0),
            crosspoints: Vec::new(),
            stop_target: true,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct MidiCue {
    /// Port alias or device name.
    pub port: String,
    pub message: crate::midi::MidiMessage,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum TcAction {
    /// Start the generator at `from` (or the configured start offset).
    #[default]
    Start,
    StartFrom {
        from: Timecode,
    },
    Stop,
    Pause,
    Resume,
    Relocate {
        to: Timecode,
    },
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct TimecodeCue {
    pub tc: TcAction,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ControlAction {
    Start,
    #[default]
    Stop,
    Pause,
    Resume,
    LoadToTime,
    Arm,
    Disarm,
    GoTo,
    Reset,
    /// Release the target's current loop (all of its loops' semantics: at the end of the
    /// pass, or right away for an "immediate" loop). With `loop_name`, only that loop.
    ReleaseLoop,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct ControlCue {
    pub action: ControlAction,
    pub target: Option<CueId>,
    /// Position for `LoadToTime` (seconds), fade time for `Stop`.
    pub time: f64,
    /// `ReleaseLoop`: only the loop with this name (empty = the one playing).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub loop_name: String,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum GroupMode {
    /// Start all children together.
    #[default]
    Parallel,
    /// Play children one after another.
    Playlist,
    /// Play one randomly chosen child.
    Random,
    /// Just a list: nothing fires by itself. The playhead steps into the
    /// group, and every cue in it takes its own GO, as if it were in the
    /// cue list directly (the group only bundles and labels them).
    List,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct GroupCue {
    pub mode: GroupMode,
    pub children: Vec<Cue>,
}

// ---------------------------------------------------------------------------
// Tree helpers
// ---------------------------------------------------------------------------

fn find_in(cues: &[Cue], id: CueId) -> Option<&Cue> {
    for c in cues {
        if c.id == id {
            return Some(c);
        }
        if let Some(found) = find_in(c.children(), id) {
            return Some(found);
        }
    }
    None
}

fn find_in_mut(cues: &mut [Cue], id: CueId) -> Option<&mut Cue> {
    for c in cues {
        if c.id == id {
            return Some(c);
        }
        if let CueKind::Group(g) = &mut c.kind {
            if let Some(found) = find_in_mut(&mut g.children, id) {
                return Some(found);
            }
        }
    }
    None
}

fn walk<'a>(cues: &'a [Cue], f: &mut dyn FnMut(&'a Cue)) {
    for c in cues {
        f(c);
        walk(c.children(), f);
    }
}

fn walk_mut(cues: &mut [Cue], f: &mut dyn FnMut(&mut Cue)) {
    for c in cues {
        f(c);
        if let CueKind::Group(g) = &mut c.kind {
            walk_mut(&mut g.children, f);
        }
    }
}

impl CueList {
    /// Index of a top-level cue.
    pub fn index_of(&self, id: CueId) -> Option<usize> {
        self.cues.iter().position(|c| c.id == id)
    }

    /// The cues GO steps through, in order: the top-level cues, with every
    /// list-mode group replaced by its cues (the group itself is no step).
    pub fn steps(&self) -> Vec<&Cue> {
        fn walk<'a>(cues: &'a [Cue], out: &mut Vec<&'a Cue>) {
            for c in cues {
                match &c.kind {
                    CueKind::Group(g) if g.mode == GroupMode::List => walk(&g.children, out),
                    _ => out.push(c),
                }
            }
        }
        let mut out = Vec::new();
        walk(&self.cues, &mut out);
        out
    }

    /// Position of a cue among [`Self::steps`].
    pub fn step_index(&self, id: CueId) -> Option<usize> {
        self.steps().iter().position(|c| c.id == id)
    }

    /// Whether `id` can take the playhead: a step, or a list-mode group
    /// (which stands for its first cue).
    pub fn first_step_of(&self, id: CueId) -> Option<CueId> {
        let steps = self.steps();
        if steps.iter().any(|c| c.id == id) {
            return Some(id);
        }
        // A list-mode group: its first step (found by position in the tree).
        fn find(cues: &[Cue], id: CueId) -> Option<&Cue> {
            cues.iter().find_map(|c| {
                if c.id == id {
                    Some(c)
                } else {
                    find(c.children(), id)
                }
            })
        }
        let g = find(&self.cues, id)?;
        let inner: Vec<CueId> = {
            let mut v = Vec::new();
            fn ids(c: &Cue, v: &mut Vec<CueId>) {
                v.push(c.id);
                c.children().iter().for_each(|k| ids(k, v));
            }
            ids(g, &mut v);
            v
        };
        match &g.kind {
            CueKind::Group(gr) if gr.mode == GroupMode::List => {
                steps.iter().find(|c| inner.contains(&c.id)).map(|c| c.id)
            }
            _ => None,
        }
    }
}

impl Show {
    /// Open at least as many output channels as the patch uses: outputs on channel 3 and up
    /// stay silent while the device is opened with 2 (a patch made for a bigger interface).
    pub fn fit_audio_channels(&mut self) {
        let a = &mut self.settings.audio;
        a.channels = a.channels.max(self.patch.channels_needed()).clamp(1, 128);
    }

    pub fn alloc_id(&mut self) -> u64 {
        let id = self.next_id.max(1);
        self.next_id = id + 1;
        id
    }

    pub fn list(&self, id: ListId) -> Option<&CueList> {
        self.cue_lists.iter().find(|l| l.id == id)
    }

    pub fn list_mut(&mut self, id: ListId) -> Option<&mut CueList> {
        self.cue_lists.iter_mut().find(|l| l.id == id)
    }

    /// Find a cue anywhere (including inside groups) with its list id.
    pub fn find(&self, id: CueId) -> Option<(ListId, &Cue)> {
        self.cue_lists
            .iter()
            .find_map(|l| find_in(&l.cues, id).map(|c| (l.id, c)))
    }

    pub fn cue(&self, id: CueId) -> Option<&Cue> {
        self.find(id).map(|(_, c)| c)
    }

    pub fn cue_mut(&mut self, id: CueId) -> Option<&mut Cue> {
        self.cue_lists
            .iter_mut()
            .find_map(|l| find_in_mut(&mut l.cues, id))
    }

    /// Visit every cue, depth first.
    pub fn for_each_cue<'a>(&'a self, mut f: impl FnMut(ListId, &'a Cue)) {
        for l in &self.cue_lists {
            let id = l.id;
            walk(&l.cues, &mut |c| f(id, c));
        }
    }

    pub fn for_each_cue_mut(&mut self, mut f: impl FnMut(&mut Cue)) {
        for l in &mut self.cue_lists {
            walk_mut(&mut l.cues, &mut f);
        }
    }

    /// Find a cue by its (user-assigned) number.
    pub fn find_by_number(&self, number: &str) -> Option<(ListId, &Cue)> {
        let number = number.trim();
        let mut found = None;
        self.for_each_cue(|l, c| {
            if found.is_none() && !c.number.is_empty() && c.number == number {
                found = Some((l, c));
            }
        });
        found
    }

    /// Resolve a MIDI port alias to its device name (or pass the name through).
    pub fn resolve_midi_port<'a>(&'a self, name: &'a str) -> &'a str {
        self.midi_ports
            .iter()
            .find(|p| p.name == name)
            .map(|p| p.device.as_str())
            .unwrap_or(name)
    }

    /// Every list and cue gets an id of its own: missing ones, and those used twice or
    /// impossible in a file edited by hand (the first one keeps its id).
    pub fn assign_missing_ids(&mut self) {
        // Ids travel as JSON numbers: larger ones are not exact in a browser.
        const MAX_ID: u64 = 1 << 53;
        let usable = |id: u64| id != 0 && id < MAX_ID;
        let mut max = 0;
        self.for_each_cue(|_, c| max = max.max(if usable(c.id) { c.id } else { 0 }));
        for l in &self.cue_lists {
            max = max.max(if usable(l.id) { l.id } else { 0 });
        }
        let known = if self.next_id < MAX_ID {
            self.next_id
        } else {
            0
        };
        let mut next = known.max(max + 1);
        let mut fix = |id: &mut u64, seen: &mut std::collections::HashSet<u64>| {
            if !usable(*id) || !seen.insert(*id) {
                *id = next;
                seen.insert(next);
                next += 1;
            }
        };
        let mut seen = Default::default();
        for l in &mut self.cue_lists {
            fix(&mut l.id, &mut seen);
        }
        let mut seen = Default::default();
        self.for_each_cue_mut(|c| fix(&mut c.id, &mut seen));
        self.next_id = next;
    }
}

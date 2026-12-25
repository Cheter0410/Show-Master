//! Outgoing OSC messages (OSC cues, extra PANIC messages): model, argument
//! text format for the editors and the OSC 1.0 wire encoding.
//!
//! Only plain messages over UDP are sent (no bundles, no TCP/SLIP): that is
//! what mixing desks, QLab, Resolume, TouchDesigner, Companion etc. accept.

use serde::{Deserialize, Serialize};

/// One argument. In the showfile: a JSON number (integer -> `i`, with a
/// fraction -> `f`), `true`/`false` (`T`/`F`) or a string (`s`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(untagged)]
pub enum OscArg {
    Int(i32),
    Float(f32),
    Bool(bool),
    String(String),
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct OscMessage {
    /// IP address or host name of the receiver.
    pub host: String,
    /// UDP port of the receiver.
    pub port: u16,
    /// OSC address pattern, e.g. `/cue/12/start`.
    pub address: String,
    pub args: Vec<OscArg>,
}

impl Default for OscMessage {
    fn default() -> Self {
        Self {
            host: "127.0.0.1".into(),
            port: 8000,
            address: "/go".into(),
            args: Vec::new(),
        }
    }
}

/// Lantern (the presentation player) listens for OSC on this UDP port.
pub const LANTERN_PORT: u16 = 53_100;

/// What a Lantern cue tells the presentation to do. A Lantern cue is an
/// OSC cue with one of these messages (address `/lantern/...`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LanternAction {
    /// Next slide.
    Go,
    Back,
    /// Slide number (from 1).
    Slide(i32),
    First,
    BlackoutOn,
    BlackoutOff,
    BlackoutToggle,
    /// Back to black before the first slide.
    Clear,
}

impl LanternAction {
    /// The choices of the editor (the slide number is edited separately).
    pub const ALL: [LanternAction; 8] = [
        LanternAction::Go,
        LanternAction::Back,
        LanternAction::Slide(1),
        LanternAction::First,
        LanternAction::BlackoutOn,
        LanternAction::BlackoutOff,
        LanternAction::BlackoutToggle,
        LanternAction::Clear,
    ];

    pub fn label(self) -> String {
        match self {
            LanternAction::Go => "GO (next slide)".into(),
            LanternAction::Back => "Back".into(),
            LanternAction::Slide(n) => format!("Slide {n}"),
            LanternAction::First => "First slide".into(),
            LanternAction::BlackoutOn => "Blackout on".into(),
            LanternAction::BlackoutOff => "Blackout off".into(),
            LanternAction::BlackoutToggle => "Blackout toggle".into(),
            LanternAction::Clear => "Clear (black)".into(),
        }
    }

    /// Same choice, ignoring the slide number.
    pub fn same_kind(self, other: LanternAction) -> bool {
        std::mem::discriminant(&self) == std::mem::discriminant(&other)
    }

    pub fn address_args(self) -> (&'static str, Vec<OscArg>) {
        match self {
            LanternAction::Go => ("/lantern/go", vec![]),
            LanternAction::Back => ("/lantern/back", vec![]),
            LanternAction::Slide(n) => ("/lantern/slide", vec![OscArg::Int(n.max(1))]),
            LanternAction::First => ("/lantern/first", vec![]),
            LanternAction::BlackoutOn => ("/lantern/blackout", vec![OscArg::Int(1)]),
            LanternAction::BlackoutOff => ("/lantern/blackout", vec![OscArg::Int(0)]),
            LanternAction::BlackoutToggle => ("/lantern/blackout", vec![]),
            LanternAction::Clear => ("/lantern/clear", vec![]),
        }
    }
}

/// Beamweave (projection mapping) listens for OSC on this UDP port.
pub const BEAMWEAVE_PORT: u16 = 9000;

/// What a Beamweave cue tells the projections to do. A Beamweave cue is an OSC cue with one of
/// these messages (address `/beamweave/...`).
#[derive(Clone, Debug, PartialEq)]
pub enum BeamweaveAction {
    /// Next scene.
    Go,
    Back,
    /// Scene number (from 1) or name.
    Scene(String),
    First,
    BlackoutOn,
    BlackoutOff,
    BlackoutToggle,
    /// Brightness of everything (0 to 1), reached in this many seconds.
    Master(f32, f32),
    Play,
    Pause,
    Restart,
    /// Fade to an empty picture, back before the first scene.
    Clear,
}

impl BeamweaveAction {
    /// The choices of the editor (scene, level and time are edited separately).
    pub fn all() -> [BeamweaveAction; 12] {
        [
            BeamweaveAction::Go,
            BeamweaveAction::Back,
            BeamweaveAction::Scene("1".into()),
            BeamweaveAction::First,
            BeamweaveAction::BlackoutOn,
            BeamweaveAction::BlackoutOff,
            BeamweaveAction::BlackoutToggle,
            BeamweaveAction::Master(1.0, 0.0),
            BeamweaveAction::Play,
            BeamweaveAction::Pause,
            BeamweaveAction::Restart,
            BeamweaveAction::Clear,
        ]
    }

    /// The choice in the editor's list.
    pub fn choice(&self) -> &'static str {
        match self {
            BeamweaveAction::Go => "GO (next scene)",
            BeamweaveAction::Back => "Back",
            BeamweaveAction::Scene(_) => "Go to scene",
            BeamweaveAction::First => "First scene",
            BeamweaveAction::BlackoutOn => "Blackout on",
            BeamweaveAction::BlackoutOff => "Blackout off",
            BeamweaveAction::BlackoutToggle => "Blackout toggle",
            BeamweaveAction::Master(..) => "Master level",
            BeamweaveAction::Play => "Play videos",
            BeamweaveAction::Pause => "Pause videos",
            BeamweaveAction::Restart => "Videos from the start",
            BeamweaveAction::Clear => "Clear (empty picture)",
        }
    }

    pub fn address_args(&self) -> (&'static str, Vec<OscArg>) {
        match self {
            BeamweaveAction::Go => ("/beamweave/go", vec![]),
            BeamweaveAction::Back => ("/beamweave/back", vec![]),
            BeamweaveAction::Scene(s) => (
                "/beamweave/scene",
                vec![match s.trim().parse::<i32>() {
                    Ok(n) => OscArg::Int(n.max(1)),
                    Err(_) => OscArg::String(s.trim().into()),
                }],
            ),
            BeamweaveAction::First => ("/beamweave/first", vec![]),
            BeamweaveAction::BlackoutOn => ("/beamweave/blackout", vec![OscArg::Int(1)]),
            BeamweaveAction::BlackoutOff => ("/beamweave/blackout", vec![OscArg::Int(0)]),
            BeamweaveAction::BlackoutToggle => ("/beamweave/blackout", vec![]),
            BeamweaveAction::Master(level, secs) => (
                "/beamweave/master",
                vec![
                    OscArg::Float(level.clamp(0.0, 1.0)),
                    OscArg::Float(secs.max(0.0)),
                ],
            ),
            BeamweaveAction::Play => ("/beamweave/play", vec![]),
            BeamweaveAction::Pause => ("/beamweave/pause", vec![]),
            BeamweaveAction::Restart => ("/beamweave/restart", vec![]),
            BeamweaveAction::Clear => ("/beamweave/clear", vec![]),
        }
    }
}

/// Maestro (the click) listens for OSC on this UDP port once its remote
/// control is switched on.
pub const MAESTRO_PORT: u16 = 7481;

/// What a Maestro cue tells the click to do. A Maestro cue is an OSC cue
/// with one of these messages (address `/maestro/...`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MaestroAction {
    /// Start song number n of the set list (from 1).
    Start(i32),
    /// Start the selected song.
    Go,
    Stop,
    Next,
    Previous,
    /// Stop, and ignore the timecode until RESUME.
    Panic,
    Resume,
}

impl MaestroAction {
    /// The choices of the editor (the song number is edited separately).
    pub const ALL: [MaestroAction; 7] = [
        MaestroAction::Start(1),
        MaestroAction::Go,
        MaestroAction::Stop,
        MaestroAction::Next,
        MaestroAction::Previous,
        MaestroAction::Panic,
        MaestroAction::Resume,
    ];

    pub fn label(self) -> String {
        match self {
            MaestroAction::Start(n) => format!("Start song {n}"),
            MaestroAction::Go => "GO (selected song)".into(),
            MaestroAction::Stop => "Stop".into(),
            MaestroAction::Next => "Select next song".into(),
            MaestroAction::Previous => "Select previous song".into(),
            MaestroAction::Panic => "PANIC (stop, ignore timecode)".into(),
            MaestroAction::Resume => "Resume timecode".into(),
        }
    }

    /// Same choice, ignoring the song number.
    pub fn same_kind(self, other: MaestroAction) -> bool {
        std::mem::discriminant(&self) == std::mem::discriminant(&other)
    }

    pub fn address_args(self) -> (&'static str, Vec<OscArg>) {
        match self {
            MaestroAction::Start(n) => ("/maestro/start", vec![OscArg::Int(n.max(1))]),
            MaestroAction::Go => ("/maestro/go", vec![]),
            MaestroAction::Stop => ("/maestro/stop", vec![]),
            MaestroAction::Next => ("/maestro/next", vec![]),
            MaestroAction::Previous => ("/maestro/previous", vec![]),
            MaestroAction::Panic => ("/maestro/panic", vec![]),
            MaestroAction::Resume => ("/maestro/resume", vec![]),
        }
    }
}

impl OscMessage {
    /// A message for Maestro on this computer.
    pub fn maestro(action: MaestroAction) -> Self {
        let (address, args) = action.address_args();
        Self {
            host: "127.0.0.1".into(),
            port: MAESTRO_PORT,
            address: address.into(),
            args,
        }
    }

    /// The Maestro action this message is, if it is one.
    pub fn maestro_action(&self) -> Option<MaestroAction> {
        let first = self.args.first().and_then(|a| match a {
            OscArg::Int(i) => Some(*i),
            OscArg::Float(f) => Some(f.round() as i32),
            OscArg::Bool(b) => Some(i32::from(*b)),
            OscArg::String(s) => s.trim().parse().ok(),
        });
        Some(match self.address.trim_end_matches('/') {
            "/maestro/start" => MaestroAction::Start(first.unwrap_or(1)),
            "/maestro/go" => MaestroAction::Go,
            "/maestro/stop" => MaestroAction::Stop,
            "/maestro/next" => MaestroAction::Next,
            "/maestro/previous" => MaestroAction::Previous,
            "/maestro/panic" => MaestroAction::Panic,
            "/maestro/resume" => MaestroAction::Resume,
            _ => return None,
        })
    }

    /// A message for Beamweave on this computer.
    pub fn beamweave(action: &BeamweaveAction) -> Self {
        let (address, args) = action.address_args();
        Self {
            host: "127.0.0.1".into(),
            port: BEAMWEAVE_PORT,
            address: address.into(),
            args,
        }
    }

    /// The Beamweave action this message is, if it is one.
    pub fn beamweave_action(&self) -> Option<BeamweaveAction> {
        let num = |i: usize| match self.args.get(i)? {
            OscArg::Int(n) => Some(*n as f32),
            OscArg::Float(f) => Some(*f),
            OscArg::Bool(b) => Some(f32::from(u8::from(*b))),
            OscArg::String(s) => s.trim().parse().ok(),
        };
        Some(match self.address.trim_end_matches('/') {
            "/beamweave/go" | "/beamweave/next" => BeamweaveAction::Go,
            "/beamweave/back" | "/beamweave/prev" => BeamweaveAction::Back,
            "/beamweave/scene" => BeamweaveAction::Scene(match self.args.first() {
                Some(OscArg::String(s)) => s.clone(),
                _ => (num(0).unwrap_or(1.0).round().max(1.0) as i32).to_string(),
            }),
            "/beamweave/first" => BeamweaveAction::First,
            "/beamweave/blackout" => match num(0) {
                None => BeamweaveAction::BlackoutToggle,
                Some(0.0) => BeamweaveAction::BlackoutOff,
                Some(_) => BeamweaveAction::BlackoutOn,
            },
            "/beamweave/master" => {
                BeamweaveAction::Master(num(0).unwrap_or(1.0), num(1).unwrap_or(0.0))
            }
            "/beamweave/play" => BeamweaveAction::Play,
            "/beamweave/pause" => BeamweaveAction::Pause,
            "/beamweave/restart" => BeamweaveAction::Restart,
            "/beamweave/clear" => BeamweaveAction::Clear,
            _ => return None,
        })
    }

    /// A message for Lantern on this computer.
    pub fn lantern(action: LanternAction) -> Self {
        let (address, args) = action.address_args();
        Self {
            host: "127.0.0.1".into(),
            port: LANTERN_PORT,
            address: address.into(),
            args,
        }
    }

    /// The Lantern action this message is, if it is one.
    pub fn lantern_action(&self) -> Option<LanternAction> {
        let int = |a: &OscArg| match a {
            OscArg::Int(i) => Some(*i),
            OscArg::Float(f) => Some(f.round() as i32),
            OscArg::Bool(b) => Some(i32::from(*b)),
            OscArg::String(s) => s.trim().parse().ok(),
        };
        let first = self.args.first().and_then(int);
        Some(match self.address.trim_end_matches('/') {
            "/lantern/go" | "/lantern/next" => LanternAction::Go,
            "/lantern/back" | "/lantern/prev" => LanternAction::Back,
            "/lantern/slide" => LanternAction::Slide(first.unwrap_or(1)),
            "/lantern/first" => LanternAction::First,
            "/lantern/clear" => LanternAction::Clear,
            "/lantern/blackout" => match first {
                None => LanternAction::BlackoutToggle,
                Some(0) => LanternAction::BlackoutOff,
                Some(_) => LanternAction::BlackoutOn,
            },
            _ => return None,
        })
    }

    /// `host:port` (IPv6 literals in brackets), as handed to the sender.
    pub fn target(&self) -> String {
        let host = self.host.trim();
        if host.contains(':') && !host.starts_with('[') {
            format!("[{host}]:{}", self.port)
        } else {
            format!("{host}:{}", self.port)
        }
    }

    /// Problems that make the message unsendable.
    pub fn validate(&self) -> Result<(), String> {
        if self.host.trim().is_empty() {
            return Err("OSC: no receiver (host) set".into());
        }
        if self.port == 0 {
            return Err("OSC: no port set".into());
        }
        if !self.address.starts_with('/') {
            return Err(format!(
                "OSC address \"{}\" must start with /",
                self.address
            ));
        }
        if self.address.chars().any(|c| c.is_whitespace() || c == '#') {
            return Err(format!(
                "OSC address \"{}\" must not contain spaces or #",
                self.address
            ));
        }
        Ok(())
    }

    /// The UDP payload (OSC 1.0 message).
    pub fn encode(&self) -> Result<Vec<u8>, String> {
        self.validate()?;
        let mut out = Vec::with_capacity(32 + self.address.len());
        push_str(&mut out, &self.address);
        let mut tags = String::from(",");
        for a in &self.args {
            tags.push(match a {
                OscArg::Int(_) => 'i',
                OscArg::Float(_) => 'f',
                OscArg::Bool(true) => 'T',
                OscArg::Bool(false) => 'F',
                OscArg::String(_) => 's',
            });
        }
        push_str(&mut out, &tags);
        for a in &self.args {
            match a {
                OscArg::Int(i) => out.extend_from_slice(&i.to_be_bytes()),
                OscArg::Float(f) => out.extend_from_slice(&f.to_be_bytes()),
                OscArg::Bool(_) => {}
                OscArg::String(s) => push_str(&mut out, s),
            }
        }
        Ok(out)
    }

    /// Short description for lists: `/cue/1/start 1 "x" -> 10.0.0.5:53000`.
    pub fn summary(&self) -> String {
        if let Some(a) = self.lantern_action() {
            return format!("Lantern · {} -> {}", a.label(), self.target());
        }
        let args = format_args(&self.args);
        if let Some(a) = self.beamweave_action() {
            let text = match a {
                BeamweaveAction::Scene(s) => format!("Scene {s}"),
                BeamweaveAction::Master(v, t) if t > 0.0 => {
                    format!("Master {:.0} % in {t} s", v * 100.0)
                }
                BeamweaveAction::Master(v, _) => format!("Master {:.0} %", v * 100.0),
                a => a.choice().into(),
            };
            return format!("Beamweave · {text} -> {}", self.target());
        }
        if args.is_empty() {
            format!("{} -> {}", self.address, self.target())
        } else {
            format!("{} {args} -> {}", self.address, self.target())
        }
    }
}

/// OSC string: UTF-8, NUL-terminated, padded to a multiple of 4 bytes.
fn push_str(out: &mut Vec<u8>, s: &str) {
    out.extend(s.bytes().filter(|b| *b != 0));
    out.push(0);
    while out.len() % 4 != 0 {
        out.push(0);
    }
}

/// Arguments as typed in the editors: separated by spaces; `12` is an int,
/// `0.5` a float, `true`/`false` booleans, everything else a string. Use
/// double quotes for strings with spaces or that look like numbers
/// (`"12"`); `\"` and `\\` escape inside quotes.
pub fn parse_args(text: &str) -> Vec<OscArg> {
    let mut out = Vec::new();
    let mut chars = text.chars().peekable();
    loop {
        while chars.peek().is_some_and(|c| c.is_whitespace()) {
            chars.next();
        }
        let Some(&first) = chars.peek() else { break };
        if first == '"' {
            chars.next();
            let mut s = String::new();
            while let Some(c) = chars.next() {
                match c {
                    '"' => break,
                    '\\' => {
                        if let Some(n) = chars.next() {
                            s.push(n);
                        }
                    }
                    c => s.push(c),
                }
            }
            out.push(OscArg::String(s));
            continue;
        }
        let mut word = String::new();
        while let Some(&c) = chars.peek() {
            if c.is_whitespace() {
                break;
            }
            word.push(c);
            chars.next();
        }
        out.push(if word == "true" {
            OscArg::Bool(true)
        } else if word == "false" {
            OscArg::Bool(false)
        } else if let Ok(i) = word.parse::<i32>() {
            OscArg::Int(i)
        } else if let Some(f) = word
            .parse::<f32>()
            .ok()
            .filter(|f| f.is_finite() && word.chars().any(|c| c.is_ascii_digit()))
        {
            OscArg::Float(f)
        } else {
            OscArg::String(word)
        });
    }
    out
}

/// The inverse of [`parse_args`] (round-trips).
pub fn format_args(args: &[OscArg]) -> String {
    args.iter()
        .map(|a| match a {
            OscArg::Int(i) => i.to_string(),
            OscArg::Float(f) => {
                let s = f.to_string();
                if s.contains('.') || s.contains('e') {
                    s
                } else {
                    format!("{s}.0")
                }
            }
            OscArg::Bool(b) => b.to_string(),
            OscArg::String(s) => {
                let plain = !s.is_empty()
                    && !s
                        .chars()
                        .any(|c| c.is_whitespace() || c == '"' || c == '\\')
                    && parse_args(s) == [OscArg::String(s.clone())];
                if plain {
                    s.clone()
                } else {
                    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
                }
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {

    #[test]
    fn maestro_cues_send_what_maestro_reads() {
        // Maestro (mae-net/remote.rs) reads `/maestro/<command>` with an int.
        let m = OscMessage::maestro(MaestroAction::Start(3));
        assert_eq!(m.target(), "127.0.0.1:7481");
        let mut want = b"/maestro/start\0\0,i\0\0".to_vec();
        want.extend_from_slice(&3i32.to_be_bytes());
        assert_eq!(m.encode().unwrap(), want);
        for a in MaestroAction::ALL {
            let m = OscMessage::maestro(a);
            assert_eq!(m.maestro_action(), Some(a));
            assert_eq!(m.lantern_action(), None);
            m.encode().unwrap();
        }
        assert_eq!(
            OscMessage::lantern(LanternAction::Go).maestro_action(),
            None
        );
        assert_eq!(OscMessage::default().maestro_action(), None);
    }

    use super::*;

    #[test]
    fn encodes_osc_1_0() {
        let m = OscMessage {
            host: "10.0.0.5".into(),
            port: 53000,
            address: "/cue/1/start".into(),
            args: vec![
                OscArg::Int(1),
                OscArg::Float(0.5),
                OscArg::String("hi".into()),
                OscArg::Bool(true),
            ],
        };
        let b = m.encode().unwrap();
        let mut want = b"/cue/1/start\0\0\0\0,ifsT\0\0\0".to_vec();
        want.extend_from_slice(&1i32.to_be_bytes());
        want.extend_from_slice(&0.5f32.to_be_bytes());
        want.extend_from_slice(b"hi\0\0");
        assert_eq!(b, want);
        assert_eq!(b.len() % 4, 0);
        // No arguments: still a type tag string.
        let m = OscMessage {
            address: "/go".into(),
            ..Default::default()
        };
        assert_eq!(m.encode().unwrap(), b"/go\0,\0\0\0".to_vec());
    }

    #[test]
    fn invalid_messages() {
        let bad = |f: fn(&mut OscMessage)| {
            let mut m = OscMessage::default();
            f(&mut m);
            m.encode().is_err()
        };
        assert!(bad(|m| m.address = "go".into()));
        assert!(bad(|m| m.address = "/a b".into()));
        assert!(bad(|m| m.host = " ".into()));
        assert!(bad(|m| m.port = 0));
    }

    #[test]
    fn args_text_round_trip() {
        let a = parse_args(r#"1 -2 0.5 true false hello "two words" "12" "q\"x""#);
        assert_eq!(
            a,
            vec![
                OscArg::Int(1),
                OscArg::Int(-2),
                OscArg::Float(0.5),
                OscArg::Bool(true),
                OscArg::Bool(false),
                OscArg::String("hello".into()),
                OscArg::String("two words".into()),
                OscArg::String("12".into()),
                OscArg::String("q\"x".into()),
            ]
        );
        assert_eq!(parse_args(&format_args(&a)), a);
        assert_eq!(format_args(&[OscArg::Float(1.0)]), "1.0");
        assert_eq!(parse_args("1.0"), vec![OscArg::Float(1.0)]);
        assert_eq!(
            parse_args("inf nan"),
            vec![OscArg::String("inf".into()), OscArg::String("nan".into())]
        );
    }

    #[test]
    fn json_shape() {
        let m = OscMessage {
            args: vec![
                OscArg::Int(3),
                OscArg::Float(0.25),
                OscArg::Bool(false),
                OscArg::String("x".into()),
            ],
            ..Default::default()
        };
        let v = serde_json::to_value(&m).unwrap();
        assert_eq!(v["args"], serde_json::json!([3, 0.25, false, "x"]));
        let back: OscMessage = serde_json::from_value(v).unwrap();
        assert_eq!(back, m);
        assert_eq!(
            OscMessage {
                host: "::1".into(),
                port: 9,
                ..Default::default()
            }
            .target(),
            "[::1]:9"
        );
    }

    #[test]
    fn beamweave_messages_round_trip() {
        for a in BeamweaveAction::all().into_iter().chain([
            BeamweaveAction::Scene("Act 2 / Sky".into()),
            BeamweaveAction::Scene("12".into()),
            BeamweaveAction::Master(0.35, 2.5),
        ]) {
            let m = OscMessage::beamweave(&a);
            assert_eq!(m.beamweave_action(), Some(a.clone()), "{a:?}");
            assert!(m.encode().is_ok());
            assert_eq!(m.port, 9000);
        }
        assert_eq!(OscMessage::default().beamweave_action(), None);
        let m = OscMessage::beamweave(&BeamweaveAction::Scene("3".into()));
        assert_eq!(m.args, vec![OscArg::Int(3)], "a number goes as a number");
        assert_eq!(m.summary(), "Beamweave · Scene 3 -> 127.0.0.1:9000");
    }

    #[test]
    fn lantern_messages_round_trip() {
        for a in LanternAction::ALL
            .into_iter()
            .chain([LanternAction::Slide(12)])
        {
            let m = OscMessage::lantern(a);
            assert_eq!(m.lantern_action(), Some(a), "{a:?}");
            assert!(m.encode().is_ok());
        }
        assert_eq!(OscMessage::default().lantern_action(), None);
        assert!(OscMessage::lantern(LanternAction::Slide(3))
            .summary()
            .starts_with("Lantern · Slide 3"));
    }
}

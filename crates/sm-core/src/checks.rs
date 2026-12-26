//! The show check of Rehearsal mode: what the show needs, line by line, and
//! which devices on the network it talks to.

use crate::model::{CueKind, PanicMessage, Show};
use crate::osc::OscMessage;
use crate::preflight::{Area, Environment, Issue, Severity};
use serde::Serialize;

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Ok,
    Warn,
    Error,
    /// Still being looked at.
    Busy,
    /// The show does not use it.
    Off,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Line {
    pub name: String,
    pub status: Status,
    pub detail: String,
}

impl Line {
    pub fn new(name: impl Into<String>, status: Status, detail: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            status,
            detail: detail.into(),
        }
    }
}

/// Problems shown per line; the rest is counted.
const SHOWN: usize = 6;

/// The lines about this computer and the show file, from the pre-flight check's `issues`.
pub fn lines(show: &Show, env: &Environment<'_>, issues: &[Issue]) -> Vec<Line> {
    let (mut cues, mut files, mut midi) = (0, 0, !show.midi_ports.is_empty());
    show.for_each_cue(|_, c| {
        cues += 1;
        files += usize::from(matches!(c.kind, CueKind::Audio(_)));
        midi |= matches!(c.kind, CueKind::Midi(_));
    });
    let tc = &show.timecode;
    let tc_out = match (tc.ltc_enabled, tc.mtc_enabled) {
        (true, true) => "LTC and MTC",
        (true, false) => "LTC",
        (false, true) => "MTC",
        (false, false) => "",
    };
    let audio = match &env.audio_device {
        Some(d) => format!("{d}, {} channels", env.audio_channels),
        None => String::new(),
    };
    let count = |n: usize, what: &str| match n {
        1 => format!("1 {what}"),
        n => format!("{n} {what}s"),
    };
    [
        (Area::Audio, "Audio interface", true, audio),
        (
            Area::Files,
            "Audio files",
            files > 0,
            format!("{}, all there", count(files, "audio cue")),
        ),
        (
            Area::Midi,
            "MIDI",
            midi,
            "all ports of the show found".into(),
        ),
        (
            Area::Timecode,
            "Timecode",
            !tc_out.is_empty(),
            tc_out.into(),
        ),
        (Area::Cues, "Cues", cues > 0, count(cues, "cue")),
    ]
    .into_iter()
    .map(|(area, name, used, fine)| {
        let found: Vec<&Issue> = issues.iter().filter(|i| i.area == area).collect();
        let status = if found.iter().any(|i| i.severity == Severity::Error) {
            Status::Error
        } else if !found.is_empty() {
            Status::Warn
        } else if used {
            Status::Ok
        } else {
            Status::Off
        };
        let detail = match status {
            Status::Ok => fine,
            Status::Off => "not used".into(),
            _ => {
                let mut l: Vec<String> = found
                    .iter()
                    .take(SHOWN)
                    .map(|i| i.message.clone())
                    .collect();
                if found.len() > SHOWN {
                    l.push(format!("and {} more", found.len() - SHOWN));
                }
                l.join("\n")
            }
        };
        Line::new(name, status, detail)
    })
    .collect()
}

/// How a device is asked whether it is there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    /// Does the computer or console answer a ping (OSC has no answer of its own)?
    Ping,
    /// A program of the suite: ping, and is its OSC port open?
    Program,
    /// Does its web port take a connection?
    Tcp,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub name: String,
    pub host: String,
    pub port: u16,
    pub ask: Ask,
}

/// The program of the suite an OSC address belongs to.
fn program(address: &str) -> Option<&'static str> {
    [
        ("/lantern/", "Lantern"),
        ("/beamweave/", "Beamweave"),
        ("/maestro/", "Maestro"),
    ]
    .into_iter()
    .find_map(|(a, n)| address.starts_with(a).then_some(n))
}

/// Every device the show sends something to over the network, once each.
pub fn devices(show: &Show) -> Vec<Device> {
    let mut found: Vec<Device> = Vec::new();
    let mut add = |d: Device| {
        let host = d.host.trim();
        if host.is_empty() {
            return;
        }
        match found
            .iter_mut()
            .find(|f| f.host.eq_ignore_ascii_case(host) && f.port == d.port && f.ask == d.ask)
        {
            // "Lighting console" says more than "OSC device".
            Some(f) if f.name == OSC_DEVICE => f.name = d.name,
            Some(_) => {}
            None => found.push(Device {
                host: host.to_string(),
                ..d
            }),
        }
    };
    let osc = |m: &OscMessage, light: bool| {
        let program = program(&m.address);
        Device {
            name: match program {
                Some(p) => p,
                None if light => "Lighting console",
                None => OSC_DEVICE,
            }
            .into(),
            host: m.host.clone(),
            port: m.port,
            ask: if program.is_some() {
                Ask::Program
            } else {
                Ask::Ping
            },
        }
    };
    show.for_each_cue(|list, c| match &c.kind {
        CueKind::Osc(m) => add(osc(m, show.list(list).is_some_and(|l| l.light))),
        CueKind::Http(r) => {
            if let Ok(t) = crate::http_cue::parse_url(&r.url) {
                add(Device {
                    name: "HTTP device".into(),
                    host: t.host,
                    port: t.port,
                    ask: Ask::Tcp,
                });
            }
        }
        _ => {}
    });
    for m in &show.settings.panic_send {
        if let PanicMessage::Osc(m) = m {
            add(osc(m, false));
        }
    }
    found
}

const OSC_DEVICE: &str = "OSC device";

/// A program that can show a test picture.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct Screen {
    /// `Lantern` or `Beamweave`.
    pub app: String,
    /// `host:port` of its OSC input.
    pub target: String,
    /// The computer's name, if it was found on the network.
    pub name: String,
}

impl Screen {
    /// The message that switches its test picture.
    pub fn message(&self, on: bool) -> Option<OscMessage> {
        let (host, port) = self.target.rsplit_once(':')?;
        Some(OscMessage {
            host: host.trim_start_matches('[').trim_end_matches(']').into(),
            port: port.parse().ok()?,
            address: format!("/{}/testpicture", self.app.to_lowercase()),
            args: vec![crate::osc::OscArg::Int(i32::from(on))],
        })
    }
}

/// The Lanterns and Beamweaves the show talks to and those `found` on the network
/// (app, name, `ip:port`).
pub fn screens(show: &Show, found: &[(&str, String, String)]) -> Vec<Screen> {
    let mut out: Vec<Screen> = Vec::new();
    let known = devices(show);
    let of_show = known
        .iter()
        .filter(|d| d.name == "Lantern" || d.name == "Beamweave")
        .map(|d| Screen {
            app: d.name.clone(),
            target: OscMessage {
                host: d.host.clone(),
                port: d.port,
                ..OscMessage::default()
            }
            .target(),
            name: String::new(),
        });
    let of_net = found.iter().map(|(app, name, target)| Screen {
        app: (*app).into(),
        target: target.clone(),
        name: name.clone(),
    });
    for s in of_show.chain(of_net) {
        match out
            .iter_mut()
            .find(|o| o.app == s.app && o.target == s.target)
        {
            Some(o) if o.name.is_empty() => o.name = s.name,
            Some(_) => {}
            None => out.push(s),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{AudioCue, Cue, CueList};
    use crate::osc::LanternAction;

    fn show(kinds: Vec<CueKind>, light: Vec<CueKind>) -> Show {
        let mut show = Show::default();
        for (i, kinds) in [kinds, light].into_iter().enumerate() {
            if i == 1 {
                show.cue_lists.push(CueList {
                    id: 900,
                    test: true,
                    light: true,
                    ..CueList::default()
                });
            }
            for kind in kinds {
                let id = show.alloc_id();
                show.cue_lists[i].cues.push(Cue {
                    id,
                    kind,
                    ..Cue::default()
                });
            }
        }
        show
    }

    fn console() -> OscMessage {
        OscMessage {
            host: "10.0.0.5".into(),
            address: "/cmd".into(),
            ..OscMessage::default()
        }
    }

    #[test]
    fn one_line_each_with_what_is_wrong() {
        let env = Environment {
            audio_device: Some("Interface".into()),
            audio_channels: 2,
            ..Environment::default()
        };
        let check = |s: &Show| lines(s, &env, &crate::preflight::check(s, &env));
        let status = |l: &[Line]| l.iter().map(|l| l.status).collect::<Vec<_>>();
        use Status::{Error, Off, Ok, Warn};
        assert_eq!(
            status(&check(&show(vec![], vec![]))),
            [Ok, Off, Off, Off, Off]
        );
        let missing = AudioCue {
            file: "gone.wav".into(),
            ..AudioCue::default()
        };
        let mut s = show(vec![CueKind::Audio(missing); 9], vec![]);
        s.cue_lists[0].cues[0].armed = false;
        let l = check(&s);
        assert_eq!(status(&l), [Ok, Error, Off, Off, Warn]);
        assert!(l[1].detail.contains("gone.wav") && l[1].detail.ends_with("and 3 more"));
        assert_eq!(l[0].detail, "Interface, 2 channels");
    }

    #[test]
    fn every_device_once() {
        let s = show(
            vec![
                CueKind::Osc(console()),
                CueKind::Osc(OscMessage::lantern(LanternAction::Go)),
                CueKind::Osc(OscMessage::lantern(LanternAction::Back)),
                CueKind::Http(crate::http_cue::HttpRequest {
                    url: "http://10.0.0.9/on".into(),
                    ..Default::default()
                }),
            ],
            vec![CueKind::Osc(console())],
        );
        let d: Vec<(String, u16, Ask)> = devices(&s)
            .into_iter()
            .map(|d| (d.name, d.port, d.ask))
            .collect();
        assert_eq!(
            d,
            [
                ("Lighting console".into(), 8000, Ask::Ping),
                ("Lantern".into(), 53_100, Ask::Program),
                ("HTTP device".into(), 80, Ask::Tcp),
            ]
        );
    }

    #[test]
    fn screens_of_the_show_and_the_network() {
        let s = show(
            vec![CueKind::Osc(OscMessage::lantern(LanternAction::Go))],
            vec![],
        );
        let found = [
            ("Lantern", "Mac".to_string(), "127.0.0.1:53100".to_string()),
            ("Beamweave", "Booth".into(), "10.0.0.7:9000".into()),
        ];
        let got = screens(&s, &found);
        assert_eq!(got.len(), 2);
        assert_eq!(
            (got[0].name.as_str(), got[1].name.as_str()),
            ("Mac", "Booth")
        );
        let m = got[1].message(true);
        assert_eq!(
            m.map(|m| (m.target(), m.address, m.args)),
            Some((
                "10.0.0.7:9000".into(),
                "/beamweave/testpicture".into(),
                vec![crate::osc::OscArg::Int(1)]
            ))
        );
    }
}

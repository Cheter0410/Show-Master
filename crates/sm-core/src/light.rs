//! Light buttons of Rehearsal mode (work light, a test run ...): what is
//! programmed on the lighting console, called up from Show Master. They are
//! ordinary cues in a light list (`CueList::light`); this module writes
//! them for the usual consoles.

use crate::midi::{MidiMessage, MscCommand};
use crate::model::{CueKind, MidiCue, TcAction, TimecodeCue};
use crate::osc::{OscArg, OscMessage};
use sm_timecode::Timecode;

/// Lighting in MIDI Show Control.
const MSC_LIGHTING: u8 = 0x01;
/// MSC device "all".
const MSC_ALL: u8 = 127;

/// How the console is reached.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Console {
    #[default]
    GrandMa3,
    Eos,
    MagicQ,
    /// MIDI Show Control: grandMA2, Hog, Eos ...
    Msc,
    /// The console runs a cue list by the timecode (LTC / MTC) of Show Master.
    Timecode,
    /// Any OSC message.
    Osc,
}

impl Console {
    pub const ALL: [Console; 6] = [
        Console::GrandMa3,
        Console::Eos,
        Console::MagicQ,
        Console::Msc,
        Console::Timecode,
        Console::Osc,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Console::GrandMa3 => "grandMA3 (network, OSC)",
            Console::Eos => "ETC Eos (network, OSC)",
            Console::MagicQ => "ChamSys MagicQ (network, OSC)",
            Console::Msc => "MIDI Show Control (grandMA2, Hog …)",
            Console::Timecode => "Timecode (LTC / MTC)",
            Console::Osc => "Other console (OSC message)",
        }
    }

    /// What the text field asks for.
    pub fn field(self) -> &'static str {
        match self {
            Console::GrandMa3 => "Command",
            Console::Eos => "Cue (list/cue)",
            Console::MagicQ => "Playback",
            Console::Msc => "Cue (list/cue)",
            Console::Timecode => "Start at",
            Console::Osc => "OSC address",
        }
    }

    pub fn example(self) -> &'static str {
        match self {
            Console::GrandMa3 => "Go+ Sequence 101",
            Console::Eos | Console::Msc => "1/901",
            Console::MagicQ => "10",
            Console::Timecode => "20:00:00:00",
            Console::Osc => "/work-light 1",
        }
    }

    /// What has to be set on the console.
    pub fn hint(self) -> &'static str {
        match self {
            Console::GrandMa3 => {
                "On the console: Menu > In & Out > OSC, input on, \"Receive Command\" on, no prefix."
            }
            Console::Eos => "On the console: Setup > System > Show Control > OSC RX on, UDP port.",
            Console::MagicQ => {
                "On the console: Setup > View Settings > Network, OSC mode and receive port. \
                 Sends a GO to the playback."
            }
            Console::Msc => {
                "Sends MSC GO for lighting to all devices. Switch on MSC input on the console."
            }
            Console::Timecode => {
                "Starts Show Master's timecode there. Take an hour the show does not use: cues \
                 of the show with a timecode in it would start as well."
            }
            Console::Osc => "Address, then arguments separated by spaces.",
        }
    }

    pub fn uses_network(self) -> bool {
        !matches!(self, Console::Msc | Console::Timecode)
    }

    /// The cue for a button. `host` and `port` for network consoles, `midi_port` for MSC.
    pub fn cue(
        self,
        value: &str,
        host: &str,
        port: u16,
        midi_port: &str,
    ) -> Result<CueKind, String> {
        let value = value.trim();
        if value.is_empty() {
            return Err(format!("{} is missing", self.field()));
        }
        let osc = |address: String, args: Vec<OscArg>| {
            let host = host.trim();
            if host.is_empty() {
                return Err("the console's IP address is missing".to_string());
            }
            let m = OscMessage {
                host: host.into(),
                port,
                address,
                args,
            };
            m.encode()?;
            Ok(CueKind::Osc(m))
        };
        match self {
            Console::GrandMa3 => osc("/cmd".into(), vec![OscArg::String(value.into())]),
            Console::Eos => {
                let (list, cue) = list_and_cue(value)?;
                osc(format!("/eos/cue/{list}/{cue}/fire"), Vec::new())
            }
            Console::MagicQ => {
                let n: u16 = value.parse().map_err(|_| "Playback is not a number")?;
                osc(format!("/pb/{n}/go"), Vec::new())
            }
            Console::Osc => {
                let (address, args) = value.split_once(char::is_whitespace).unwrap_or((value, ""));
                osc(address.into(), crate::osc::parse_args(args))
            }
            Console::Msc => {
                let (q_list, q_number) = list_and_cue(value)?;
                if midi_port.is_empty() {
                    return Err("choose a MIDI output".into());
                }
                let message = MidiMessage::Msc {
                    device_id: MSC_ALL,
                    command_format: MSC_LIGHTING,
                    command: MscCommand::Go,
                    q_number,
                    q_list,
                    q_path: String::new(),
                };
                message.to_bytes()?;
                Ok(CueKind::Midi(MidiCue {
                    port: midi_port.into(),
                    message,
                }))
            }
            Console::Timecode => {
                let from: Timecode = value.parse().map_err(|e| format!("{e}"))?;
                Ok(CueKind::Timecode(TimecodeCue {
                    tc: TcAction::StartFrom { from },
                }))
            }
        }
    }
}

/// `1/901` or just `901` (list 1).
fn list_and_cue(value: &str) -> Result<(String, String), String> {
    let (list, cue) = value.split_once('/').unwrap_or(("1", value));
    let number = |s: &str| -> Result<String, String> {
        let s = s.trim();
        let ok = s.starts_with(|c: char| c.is_ascii_digit())
            && s.chars().all(|c| c.is_ascii_digit() || c == '.');
        ok.then(|| s.to_string())
            .ok_or_else(|| format!("\"{value}\" is not a cue: write list/cue, like 1/901"))
    };
    Ok((number(list)?, number(cue)?))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn cue(c: Console, value: &str) -> Result<CueKind, String> {
        c.cue(value, "10.0.0.5", 8000, "Desk")
    }

    fn osc(c: Console, value: &str) -> (String, Vec<OscArg>) {
        match cue(c, value).unwrap() {
            CueKind::Osc(m) => {
                assert_eq!((m.host.as_str(), m.port), ("10.0.0.5", 8000));
                (m.address, m.args)
            }
            k => panic!("{k:?}"),
        }
    }

    #[test]
    fn every_console_gets_its_message() {
        assert_eq!(
            osc(Console::GrandMa3, "Go+ Sequence 101"),
            (
                "/cmd".into(),
                vec![OscArg::String("Go+ Sequence 101".into())]
            )
        );
        assert_eq!(osc(Console::Eos, "1/901").0, "/eos/cue/1/901/fire");
        assert_eq!(osc(Console::Eos, "12.5").0, "/eos/cue/1/12.5/fire");
        assert_eq!(osc(Console::MagicQ, "10").0, "/pb/10/go");
        assert_eq!(
            osc(Console::Osc, "/work-light 1"),
            ("/work-light".into(), vec![OscArg::Int(1)])
        );
        match cue(Console::Msc, "2/901").unwrap() {
            // F0 7F <all> 02 <lighting> <go> "901" 00 "2" F7
            CueKind::Midi(m) => assert_eq!(
                m.message.to_bytes().unwrap(),
                [0xF0, 0x7F, 0x7F, 0x02, 0x01, 0x01, 0x39, 0x30, 0x31, 0x00, 0x32, 0xF7]
            ),
            k => panic!("{k:?}"),
        }
        match cue(Console::Timecode, "20:00:00:00").unwrap() {
            CueKind::Timecode(t) => assert_eq!(
                t.tc,
                TcAction::StartFrom {
                    from: Timecode::new(20, 0, 0, 0)
                }
            ),
            k => panic!("{k:?}"),
        }
    }

    #[test]
    fn examples_work_and_nonsense_does_not() {
        for c in Console::ALL {
            assert!(cue(c, c.example()).is_ok(), "{c:?}");
            assert!(cue(c, "  ").is_err(), "{c:?}");
        }
        assert!(cue(Console::Eos, "1/x/fire").is_err());
        assert!(cue(Console::MagicQ, "ten").is_err());
        assert!(cue(Console::Timecode, "soon").is_err());
        assert!(Console::Eos.cue("1", " ", 8000, "").is_err());
        assert!(Console::Msc.cue("1", "", 8000, "").is_err());
    }
}

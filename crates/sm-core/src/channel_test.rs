//! The channel test of Rehearsal mode: which output says what. Two outputs
//! are "Front Left" and "Front Right"; with more, each output says its name.
//! After all names comes the subwoofer test, on the main outputs together.

use crate::model::OutputDef;

/// Spoken before the noise of a subwoofer test.
pub const SUB_TEXT: &str = "This is a subwoofer test";

/// The test of one output.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    /// Zero-based device channel.
    pub channel: u16,
    /// Spoken, and shown while it plays.
    pub name: String,
    /// Main output: takes part in the subwoofer test at the end.
    pub main: bool,
}

/// What a voice says for the usual names of outputs, also short or German ones; other names are
/// said as they are. The user's own recordings are found by what comes out
/// here (sm-server, `speech.rs`).
fn spoken(label: &str) -> String {
    let l = label.trim();
    let low = l.to_lowercase();
    let words: Vec<&str> = low
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    if let Some(name) = monitor(&words) {
        return name;
    }
    match words.as_slice() {
        ["l" | "left" | "links" | "fl"] | ["front" | "main", "l" | "left" | "links"] => {
            "Front Left"
        }
        ["r" | "right" | "rechts" | "fr"] | ["front" | "main", "r" | "right" | "rechts"] => {
            "Front Right"
        }
        ["c" | "center" | "centre"] => "Center",
        ["m" | "mono"] => "Mono",
        ["lfe" | "sub" | "subs" | "subwoofer"] => "Subwoofer",
        ["atmo" | "atmos"] | ["atmo", "speaker" | "speakers" | "lautsprecher"] => "Atmo Speakers",
        ["click" | "klick"] | ["click", "track"] => "Click",
        ["ls"] | ["surround", "l" | "left" | "links"] | ["left", "surround"] => "Left Surround",
        ["rs"] | ["surround", "r" | "right" | "rechts"] | ["right", "surround"] => "Right Surround",
        ["lss"] | ["left", "side", "surround"] => "Left Side Surround",
        ["rss"] | ["right", "side", "surround"] => "Right Side Surround",
        ["lrs"] | ["left", "rear", "surround"] => "Left Rear Surround",
        ["rrs"] | ["right", "rear", "surround"] => "Right Rear Surround",
        ["output" | "out" | "ausgang", n] if n.parse::<u16>().is_ok() => {
            return format!("Output {n}");
        }
        _ => l,
    }
    .to_string()
}

/// A monitor and where it stands: "Mon L", "Monitor links", "Back Monitor".
fn monitor(words: &[&str]) -> Option<String> {
    let is = |w: &str| matches!(w, "mon" | "monitor" | "monitors" | "monitore");
    let place = match words {
        [w] if is(w) => return Some("Monitor".into()),
        [w, place] | [place, w] if is(w) => *place,
        [w] => w.strip_prefix("monitor").or(w.strip_prefix("mon"))?,
        _ => return None,
    };
    let place = match place {
        "l" | "left" | "links" => "Left",
        "r" | "right" | "rechts" => "Right",
        "f" | "front" | "vorn" | "vorne" => "Front",
        "b" | "back" | "rear" | "hinten" => "Back",
        "c" | "center" | "centre" | "mitte" => "Center",
        _ => return None,
    };
    Some(format!("Monitor {place}"))
}

fn is_main(name: &str) -> bool {
    let n = name.to_lowercase();
    n == "mono" || n.starts_with("front l") || n.starts_with("front r") || n.starts_with("main")
}

/// The test of every output of the patch, in its order. Outputs the audio device does not
/// have (`device_channels`) are left out.
pub fn parts(outputs: &[OutputDef], device_channels: usize) -> Vec<Part> {
    let mut parts: Vec<Part> = outputs
        .iter()
        .enumerate()
        .map(|(i, o)| {
            let name = match (outputs.len(), i) {
                (2, 0) => "Front Left".into(),
                (2, _) => "Front Right".into(),
                _ if o.name.trim().is_empty() => format!("Output {}", i + 1),
                _ => spoken(&o.name),
            };
            Part {
                channel: o.channel,
                main: is_main(&name),
                name,
            }
        })
        .collect();
    // Names that say nothing about the place: the first two are the mains.
    if !parts.iter().any(|p| p.main) {
        parts.iter_mut().take(2).for_each(|p| p.main = true);
    }
    parts.retain(|p| usize::from(p.channel) < device_channels);
    parts
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::OutputPatch;

    fn said(names: &[&str]) -> Vec<(String, bool)> {
        let outputs: Vec<OutputDef> = names
            .iter()
            .enumerate()
            .map(|(i, n)| OutputDef {
                name: (*n).into(),
                channel: i as u16,
            })
            .collect();
        parts(&outputs, 64)
            .into_iter()
            .map(|p| (p.name, p.main))
            .collect()
    }

    #[test]
    fn two_outputs_are_front_left_and_right() {
        for names in [["L", "R"], ["Out 1", "Out 2"]] {
            assert_eq!(
                said(&names),
                [("Front Left".into(), true), ("Front Right".into(), true)]
            );
        }
    }

    #[test]
    fn more_outputs_say_their_names() {
        assert_eq!(
            said(&["L", "R", "Drum fill", ""]),
            [
                ("Front Left".into(), true),
                ("Front Right".into(), true),
                ("Drum fill".into(), false),
                ("Output 4".into(), false)
            ]
        );
        assert_eq!(
            said(&["Hall", "Foyer", "Bar"]),
            [
                ("Hall".into(), true),
                ("Foyer".into(), true),
                ("Bar".into(), false)
            ]
        );
        let p = OutputPatch::from_layout("5.1").map(|p| parts(&p.outputs, 64));
        let p: Vec<(String, bool)> = p.into_iter().flatten().map(|p| (p.name, p.main)).collect();
        let mains: Vec<bool> = p.iter().map(|p| p.1).collect();
        assert_eq!(mains, [true, true, false, false, false, false]);
        assert_eq!(p[3].0, "Subwoofer");
        assert_eq!(p[4], ("Left Surround".into(), false));
    }

    #[test]
    fn usual_names_are_understood() {
        for (names, want) in [
            (&["Atmo", "ATMO Speakers", "atmos"][..], "Atmo Speakers"),
            (&["Click", "Click-Track", "klick"], "Click"),
            (&["Monitor", "Mon", "Monitors"], "Monitor"),
            (
                &[
                    "Mon L",
                    "Monitor Left",
                    "MonL",
                    "Monitor (links)",
                    "Left Monitor",
                ],
                "Monitor Left",
            ),
            (&["Monitor Back", "mon hinten", "Mon. rear"], "Monitor Back"),
            (&["Out 3", "Output 3", "Ausgang 3"], "Output 3"),
            (&["Main L", "front left"], "Front Left"),
            (&["Mono"], "Mono"),
            // Said as they are.
            (&["Monitor Drums"], "Monitor Drums"),
            (&["Monique"], "Monique"),
            (&["Out back"], "Out back"),
        ] {
            for n in names {
                assert_eq!(spoken(n), want, "{n}");
            }
        }
    }

    #[test]
    fn outputs_the_device_does_not_have_are_left_out() {
        let p = OutputPatch::from_layout("5.1").map(|p| parts(&p.outputs, 2).len());
        assert_eq!(p, Some(2));
    }
}

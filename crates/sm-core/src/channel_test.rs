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

/// What a voice says for the usual short speaker names; other names are said as they are.
fn spoken(label: &str) -> String {
    let l = label.trim();
    match l.to_lowercase().as_str() {
        "l" | "left" | "fl" => "Front Left",
        "r" | "right" | "fr" => "Front Right",
        "c" | "center" | "centre" => "Center",
        "m" | "mono" => "Mono",
        "lfe" | "sub" | "subs" | "subwoofer" => "Subwoofer",
        "ls" => "Left Surround",
        "rs" => "Right Surround",
        "lss" => "Left Side Surround",
        "rss" => "Right Side Surround",
        "lrs" => "Left Rear Surround",
        "rrs" => "Right Rear Surround",
        _ => l,
    }
    .to_string()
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
    fn outputs_the_device_does_not_have_are_left_out() {
        let p = OutputPatch::from_layout("5.1").map(|p| parts(&p.outputs, 2).len());
        assert_eq!(p, Some(2));
    }
}

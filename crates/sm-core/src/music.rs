//! Music cues: Apple Music or Spotify on this Mac, for walk-in and walk-out
//! music. Start a playlist, play, pause, stop, skip and fade the app's own
//! volume. The cue is turned into an AppleScript here; the I/O layer runs it
//! with `osascript`. macOS only: Windows and Linux have no comparable way to
//! steer these apps.
//!
//! The music does not go through Show Master's audio engine: the app plays on
//! the output macOS (or the app) uses.

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum MusicApp {
    #[default]
    AppleMusic,
    Spotify,
}

impl MusicApp {
    pub const ALL: [MusicApp; 2] = [MusicApp::AppleMusic, MusicApp::Spotify];

    pub fn label(self) -> &'static str {
        match self {
            MusicApp::AppleMusic => "Apple Music",
            MusicApp::Spotify => "Spotify",
        }
    }

    /// The application's name for AppleScript.
    pub fn app_name(self) -> &'static str {
        match self {
            MusicApp::AppleMusic => "Music",
            MusicApp::Spotify => "Spotify",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum MusicAction {
    /// Start a playlist (Spotify: also an album, artist or track) from the top.
    #[default]
    PlayPlaylist,
    /// Carry on with what the app has loaded.
    Play,
    Pause,
    /// Stop (Spotify: pause, it has no stop).
    Stop,
    Next,
    Previous,
    /// Fade the app's volume to `volume`.
    Volume,
}

impl MusicAction {
    pub const ALL: [MusicAction; 7] = [
        MusicAction::PlayPlaylist,
        MusicAction::Play,
        MusicAction::Pause,
        MusicAction::Stop,
        MusicAction::Next,
        MusicAction::Previous,
        MusicAction::Volume,
    ];

    pub fn label(self) -> &'static str {
        match self {
            MusicAction::PlayPlaylist => "Play playlist",
            MusicAction::Play => "Play",
            MusicAction::Pause => "Pause",
            MusicAction::Stop => "Stop",
            MusicAction::Next => "Next track",
            MusicAction::Previous => "Previous track",
            MusicAction::Volume => "Set volume",
        }
    }

    /// Starts music: brings the volume up to `volume` (fading in from silence).
    pub fn starts(self) -> bool {
        matches!(self, MusicAction::PlayPlaylist | MusicAction::Play)
    }

    /// Ends music: with a fade the volume goes down first and is put back after.
    pub fn ends(self) -> bool {
        matches!(self, MusicAction::Pause | MusicAction::Stop)
    }

    /// Uses `volume`.
    pub fn uses_volume(self) -> bool {
        self.starts() || self == MusicAction::Volume
    }

    /// Uses `fade`.
    pub fn uses_fade(self) -> bool {
        self.uses_volume() || self.ends()
    }
}

/// The longest fade a music cue may have.
pub const MAX_FADE: f64 = 600.0;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct MusicCue {
    pub app: MusicApp,
    pub action: MusicAction,
    /// Apple Music: the playlist's name. Spotify: a `spotify:` URI or an
    /// `open.spotify.com` link (playlist, album, artist or track).
    pub playlist: String,
    /// Shuffle on (true) or off (false) when a playlist starts.
    pub shuffle: bool,
    /// The app's volume in percent (0 to 100).
    pub volume: u8,
    /// Fade time in seconds (0 = at once).
    pub fade: f64,
}

impl Default for MusicCue {
    fn default() -> Self {
        Self {
            app: MusicApp::AppleMusic,
            action: MusicAction::PlayPlaylist,
            playlist: String::new(),
            shuffle: false,
            volume: 80,
            fade: 3.0,
        }
    }
}

/// A Spotify link or URI as the `spotify:kind:id` URI the app plays.
pub fn spotify_uri(text: &str) -> Result<String, String> {
    let t = text.trim();
    if t.is_empty() {
        return Err("Paste a Spotify link or URI (Share > Copy link)".into());
    }
    const KINDS: [&str; 5] = ["playlist", "album", "artist", "track", "show"];
    let ok_id = |id: &str| !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric());
    if let Some(rest) = t.strip_prefix("spotify:") {
        let mut parts = rest.split(':');
        let kind = parts.next().unwrap_or("");
        let id = parts.next_back().unwrap_or("");
        if (KINDS.contains(&kind) || kind == "user") && ok_id(id) {
            return Ok(t.to_string());
        }
        return Err(format!(
            "\"{t}\" is not a Spotify URI Show Master understands"
        ));
    }
    let path = t
        .split_once("open.spotify.com/")
        .map(|(_, p)| p)
        .ok_or_else(|| format!("\"{t}\" is not a Spotify link (open.spotify.com/...) or URI"))?;
    let path = path.split(['?', '#']).next().unwrap_or("");
    let segs: Vec<&str> = path
        .split('/')
        .filter(|s| !s.is_empty() && !s.starts_with("intl-"))
        .collect();
    match segs.as_slice() {
        [kind, id, ..] if KINDS.contains(kind) && ok_id(id) => Ok(format!("spotify:{kind}:{id}")),
        _ => Err(format!(
            "\"{t}\" does not point at a playlist, album, artist or track"
        )),
    }
}

/// An AppleScript string literal.
fn quoted(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' | '\r' => out.push(' '),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// AppleScript lines that move `sound volume` to `target` (an expression)
/// over `secs`, ten steps a second.
fn fade_lines(target: &str, secs: f64) -> Vec<String> {
    if secs <= 0.0 {
        return vec![format!("set sound volume to {target}")];
    }
    let steps = ((secs * 10.0).round() as u32).clamp(1, (MAX_FADE * 10.0) as u32);
    let delay = secs / f64::from(steps);
    vec![
        "set smFrom to sound volume".into(),
        format!("set smTo to {target}"),
        format!("repeat with i from 1 to {steps}"),
        format!("set sound volume to (smFrom + (smTo - smFrom) * i / {steps}) as integer"),
        format!("delay {delay:.3}"),
        "end repeat".into(),
    ]
}

impl MusicCue {
    /// The volume, clamped to 0..=100.
    pub fn volume(&self) -> u8 {
        self.volume.min(100)
    }

    /// The fade time, clamped to 0..=MAX_FADE (0 when it does not apply).
    pub fn fade(&self) -> f64 {
        if !self.action.uses_fade() || !self.fade.is_finite() {
            return 0.0;
        }
        self.fade.clamp(0.0, MAX_FADE)
    }

    /// What the app should play (Spotify: the URI).
    fn target(&self) -> Result<String, String> {
        match self.app {
            MusicApp::Spotify => spotify_uri(&self.playlist),
            MusicApp::AppleMusic => {
                let name = self.playlist.trim();
                if name.is_empty() {
                    Err("Type the name of an Apple Music playlist".into())
                } else {
                    Ok(name.to_string())
                }
            }
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.action == MusicAction::PlayPlaylist {
            self.target()?;
        }
        if self.fade.is_nan() || self.fade < 0.0 || self.fade > MAX_FADE {
            return Err(format!("Fade must be between 0 and {MAX_FADE:.0} seconds"));
        }
        Ok(())
    }

    /// The AppleScript that does it.
    pub fn script(&self) -> Result<String, String> {
        self.validate()?;
        let app = self.app.app_name();
        let vol = self.volume().to_string();
        let fade = self.fade();
        let mut body: Vec<String> = Vec::new();
        match self.action {
            MusicAction::PlayPlaylist | MusicAction::Play => {
                if self.action == MusicAction::PlayPlaylist {
                    let what = quoted(&self.target()?);
                    match self.app {
                        MusicApp::AppleMusic => {
                            body.push(format!("set shuffle enabled to {}", self.shuffle));
                            if fade > 0.0 {
                                body.push("set sound volume to 0".into());
                            }
                            body.push(format!("play playlist {what}"));
                        }
                        MusicApp::Spotify => {
                            body.push(format!("set shuffling to {}", self.shuffle));
                            if fade > 0.0 {
                                body.push("set sound volume to 0".into());
                            }
                            body.push(format!("play track {what}"));
                        }
                    }
                } else {
                    if fade > 0.0 {
                        body.push("set sound volume to 0".into());
                    }
                    body.push("play".into());
                }
                body.extend(fade_lines(&vol, fade));
            }
            MusicAction::Pause | MusicAction::Stop => {
                let verb = match (self.action, self.app) {
                    (MusicAction::Stop, MusicApp::AppleMusic) => "stop",
                    _ => "pause",
                };
                if fade > 0.0 {
                    body.push("set smBefore to sound volume".into());
                    body.extend(fade_lines("0", fade));
                    body.push(verb.into());
                    // Back to where it was, so the next Play is not silent.
                    body.push("set sound volume to smBefore".into());
                } else {
                    body.push(verb.into());
                }
            }
            MusicAction::Next => body.push("next track".into()),
            MusicAction::Previous => body.push("previous track".into()),
            MusicAction::Volume => body.extend(fade_lines(&vol, fade)),
        }
        let mut lines = Vec::new();
        // Only starting music may open the app; the rest leaves a closed app closed.
        let guard = !self.action.starts();
        if guard {
            lines.push(format!("if application {} is running then", quoted(app)));
        }
        lines.push(format!("tell application {}", quoted(app)));
        lines.extend(body);
        lines.push("end tell".into());
        if guard {
            lines.push("end if".into());
        }
        Ok(lines.join("\n"))
    }

    /// One line for lists and the log: `Spotify · Play playlist · 80 % in 3 s`.
    pub fn summary(&self) -> String {
        let mut s = format!("{} · {}", self.app.label(), self.action.label());
        if self.action == MusicAction::PlayPlaylist {
            let p = self.playlist.trim();
            if p.is_empty() {
                s.push_str(" (none chosen)");
            } else if self.app == MusicApp::Spotify {
                match spotify_uri(p) {
                    Ok(uri) => s.push_str(&format!(" {uri}")),
                    Err(_) => s.push_str(" (invalid link)"),
                }
            } else {
                s.push_str(&format!(" \u{201c}{p}\u{201d}"));
            }
            if self.shuffle {
                s.push_str(" · shuffle");
            }
        }
        let fade = self.fade();
        if self.action.uses_volume() {
            s.push_str(&format!(" · {} %", self.volume()));
            if fade > 0.0 {
                s.push_str(&format!(" in {}", secs(fade)));
            }
        } else if fade > 0.0 {
            s.push_str(&format!(" · fade {}", secs(fade)));
        }
        s
    }
}

fn secs(s: f64) -> String {
    if (s - s.round()).abs() < 0.05 {
        format!("{:.0} s", s)
    } else {
        format!("{s:.1} s")
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn cue(app: MusicApp, action: MusicAction, playlist: &str, fade: f64) -> MusicCue {
        MusicCue {
            app,
            action,
            playlist: playlist.into(),
            fade,
            ..MusicCue::default()
        }
    }

    #[test]
    fn spotify_links_become_uris() {
        assert_eq!(
            spotify_uri("https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M?si=abc").unwrap(),
            "spotify:playlist:37i9dQZF1DXcBWIGoYBM5M"
        );
        assert_eq!(
            spotify_uri("https://open.spotify.com/intl-de/album/4aawyAB9vmqN3uQ7FjRGTy").unwrap(),
            "spotify:album:4aawyAB9vmqN3uQ7FjRGTy"
        );
        assert_eq!(
            spotify_uri(" spotify:playlist:37i9dQZF1DXcBWIGoYBM5M ").unwrap(),
            "spotify:playlist:37i9dQZF1DXcBWIGoYBM5M"
        );
        assert!(spotify_uri("").is_err());
        assert!(spotify_uri("https://example.com/playlist/x").is_err());
        assert!(spotify_uri("https://open.spotify.com/").is_err());
        assert!(spotify_uri("spotify:playlist:bad id").is_err());
    }

    #[test]
    fn apple_music_playlist_with_fade_in() {
        let mut c = cue(
            MusicApp::AppleMusic,
            MusicAction::PlayPlaylist,
            "Pre \"Show\"",
            2.0,
        );
        c.shuffle = true;
        c.volume = 70;
        let s = c.script().unwrap();
        assert!(s.starts_with("tell application \"Music\"\n"));
        assert!(s.contains("set shuffle enabled to true"));
        assert!(s.contains("play playlist \"Pre \\\"Show\\\"\""));
        // Silent first, then up to 70 in 20 steps of 0.1 s.
        let zero = s.find("set sound volume to 0").unwrap();
        assert!(zero < s.find("play playlist").unwrap());
        assert!(s.contains("set smTo to 70"));
        assert!(s.contains("repeat with i from 1 to 20"));
        assert!(s.contains("delay 0.100"));
        assert!(!s.contains("is running"));
        assert_eq!(
            c.summary(),
            "Apple Music · Play playlist \u{201c}Pre \"Show\"\u{201d} · shuffle · 70 % in 2 s"
        );
    }

    #[test]
    fn spotify_plays_its_uri() {
        let c = cue(
            MusicApp::Spotify,
            MusicAction::PlayPlaylist,
            "https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M",
            0.0,
        );
        let s = c.script().unwrap();
        assert!(s.contains("tell application \"Spotify\""));
        assert!(s.contains("set shuffling to false"));
        assert!(s.contains("play track \"spotify:playlist:37i9dQZF1DXcBWIGoYBM5M\""));
        assert!(s.contains("set sound volume to 80"));
        assert!(!s.contains("repeat"));
    }

    #[test]
    fn stopping_fades_out_and_puts_the_volume_back() {
        let s = cue(MusicApp::AppleMusic, MusicAction::Stop, "", 8.0)
            .script()
            .unwrap();
        assert!(s.starts_with("if application \"Music\" is running then\n"));
        assert!(s.ends_with("end tell\nend if"));
        let before = s.find("set smBefore to sound volume").unwrap();
        let stop = s.find("\nstop\n").unwrap();
        let restore = s.find("set sound volume to smBefore").unwrap();
        assert!(before < stop && stop < restore);
        assert!(s.contains("repeat with i from 1 to 80"));
        // Spotify has no stop: it pauses.
        let s = cue(MusicApp::Spotify, MusicAction::Stop, "", 0.0)
            .script()
            .unwrap();
        assert!(s.contains("\npause\n"));
        assert!(!s.contains("smBefore"));
    }

    #[test]
    fn simple_actions_and_checks() {
        let s = cue(MusicApp::Spotify, MusicAction::Next, "", 5.0)
            .script()
            .unwrap();
        assert!(s.contains("next track"));
        assert!(!s.contains("sound volume"));
        let c = cue(MusicApp::AppleMusic, MusicAction::Volume, "", 1.5);
        assert!(c.script().unwrap().contains("repeat with i from 1 to 15"));
        assert_eq!(c.summary(), "Apple Music · Set volume · 80 % in 1.5 s");
        // A playlist cue needs a playlist; other actions do not.
        assert!(
            cue(MusicApp::AppleMusic, MusicAction::PlayPlaylist, " ", 0.0)
                .validate()
                .is_err()
        );
        assert!(
            cue(MusicApp::Spotify, MusicAction::PlayPlaylist, "nope", 0.0)
                .validate()
                .is_err()
        );
        assert!(cue(MusicApp::Spotify, MusicAction::Pause, "", 0.0)
            .validate()
            .is_ok());
        assert!(cue(MusicApp::AppleMusic, MusicAction::Play, "", -1.0)
            .validate()
            .is_err());
        assert!(cue(MusicApp::AppleMusic, MusicAction::Play, "", 9999.0)
            .validate()
            .is_err());
        assert_eq!(
            cue(MusicApp::Spotify, MusicAction::PlayPlaylist, "", 0.0).summary(),
            "Spotify · Play playlist (none chosen) · 80 %"
        );
    }

    /// Every Apple Music script compiles against the real Music dictionary
    /// (osacompile only compiles: nothing plays, nothing changes).
    #[test]
    #[cfg(target_os = "macos")]
    fn apple_music_scripts_compile() {
        let dir = std::env::temp_dir().join(format!("sm-music-compile-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for action in MusicAction::ALL {
            for fade in [0.0, 2.5] {
                let mut c = cue(MusicApp::AppleMusic, action, "Walk-in \"Mix\"", fade);
                c.shuffle = fade > 0.0;
                let script = c.script().unwrap();
                let out = dir.join("t.scpt");
                let r = std::process::Command::new("osacompile")
                    .arg("-o")
                    .arg(&out)
                    .arg("-e")
                    .arg(&script)
                    .output()
                    .unwrap();
                assert!(
                    r.status.success(),
                    "{action:?} fade {fade}: {}\n{script}",
                    String::from_utf8_lossy(&r.stderr)
                );
            }
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn reads_older_and_partial_json() {
        let c: MusicCue = serde_json::from_str(r#"{"app":"spotify","action":"stop"}"#).unwrap();
        assert_eq!(
            (c.app, c.action, c.volume),
            (MusicApp::Spotify, MusicAction::Stop, 80)
        );
    }
}

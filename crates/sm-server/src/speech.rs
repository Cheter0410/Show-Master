//! Spoken words for the channel test, by the computer's own voice (offline), a man's where there is
//! one, or from recordings the user has put into the folder `own`.
//! Each text is spoken once and kept as a WAV file for every show.

use sm_audio::{FileSource, FileSourceOpts, SampleSource};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;

/// `text` as mono samples: the user's own recording, or spoken now if it never was before.
pub fn clip(dir: &Path, text: &str, sample_rate: u32) -> Result<Vec<f32>, String> {
    if let Ok(audio) = read(&own_file(dir, text), sample_rate) {
        return Ok(audio);
    }
    let file = file_for(dir, text);
    if let Ok(audio) = read(&file, sample_rate) {
        return Ok(audio);
    }
    // Missing or damaged.
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    speak(&file, text)?;
    read(&file, sample_rate)
}

/// A recording of the user's own, for this computer: `own/front-left.wav` for "Front Left".
fn own_file(dir: &Path, text: &str) -> PathBuf {
    let low = text.to_lowercase();
    let words: Vec<&str> = low
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    dir.join("own").join(format!("{}.wav", words.join("-")))
}

/// The name shows the text; the number keeps texts apart that look the same as a file name.
fn file_for(dir: &Path, text: &str) -> PathBuf {
    let clean: String = text
        .chars()
        .take(40)
        .map(|c| if c.is_alphanumeric() { c } else { '_' })
        .collect();
    let hash = text.bytes().fold(0x811c_9dc5_u32, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
    });
    // Another voice, another name: files of the one before are not used.
    dir.join(format!("{clean}-{hash:08x}-m.wav"))
}

fn read(file: &Path, sample_rate: u32) -> Result<Vec<f32>, String> {
    let mut src =
        FileSource::open(file, FileSourceOpts::new(sample_rate)).map_err(|e| e.to_string())?;
    let ch = src.channels().max(1);
    let mut buf = vec![0.0; 4096 * ch];
    let mut out = Vec::new();
    // A name takes a second or two; never fill the memory with a file that is none.
    while out.len() < sample_rate as usize * 30 {
        let n = src.read(&mut buf);
        if n == 0 {
            break;
        }
        out.extend(buf[..n * ch].iter().step_by(ch));
    }
    match (src.take_error(), out.is_empty()) {
        (Some(e), _) => Err(e),
        (None, true) => Err("the speech file is empty".into()),
        (None, false) => Ok(out),
    }
}

/// Speak into `to`, which appears only once it is whole.
fn speak(to: &Path, text: &str) -> Result<(), String> {
    // The text goes through a file: it never becomes part of a command.
    let input = to.with_extension("txt");
    let part = to.with_extension("part.wav");
    std::fs::write(&input, text).map_err(|e| e.to_string())?;
    let made = run(&input, &part);
    let _ = std::fs::remove_file(&input);
    let made = made.and_then(|()| std::fs::rename(&part, to).map_err(|e| e.to_string()));
    if made.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    made
}

fn finish(c: &mut Command) -> Result<Vec<u8>, String> {
    let name = c.get_program().to_string_lossy().to_string();
    let o = c.output().map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => format!("{name} is not installed"),
        _ => format!("{name}: {e}"),
    })?;
    if o.status.success() {
        Ok(o.stdout)
    } else {
        let err = String::from_utf8_lossy(&o.stderr);
        Err(format!("{name}: {}", err.trim()))
    }
}

/// An English voice from the list of `say -v ?`.
#[cfg(any(target_os = "macos", test))]
fn pick_voice(list: &str) -> Option<String> {
    let english: Vec<(&str, &str)> = list
        .lines()
        .filter_map(|l| {
            let (name, locale) = l
                .split('#')
                .next()?
                .trim()
                .rsplit_once(char::is_whitespace)?;
            locale.starts_with("en").then_some((name.trim(), locale))
        })
        .collect();
    ["Daniel", "Samantha"]
        .iter()
        .find_map(|n| english.iter().find(|(f, _)| f == n))
        .or_else(|| english.iter().find(|(_, l)| *l == "en_US"))
        .or(english.first())
        .map(|(n, _)| n.to_string())
}

#[cfg(target_os = "macos")]
fn run(input: &Path, to: &Path) -> Result<(), String> {
    // The list takes `say` as long as a whole text: ask once.
    static VOICE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let voice = match VOICE.get() {
        Some(v) => v,
        None => {
            let list = finish(Command::new("say").args(["-v", "?"]))?;
            let v = pick_voice(&String::from_utf8_lossy(&list))
                .ok_or("this Mac has no English voice")?;
            VOICE.get_or_init(|| v)
        }
    };
    let args: [&OsStr; 8] = [
        "-v".as_ref(),
        voice.as_ref(),
        "-f".as_ref(),
        input.as_ref(),
        "-o".as_ref(),
        to.as_ref(),
        "--file-format=WAVE".as_ref(),
        "--data-format=LEI16@22050".as_ref(),
    ];
    finish(Command::new("say").args(args)).map(drop)
}

#[cfg(target_os = "windows")]
fn run(input: &Path, to: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const NO_WINDOW: u32 = 0x0800_0000;
    const SCRIPT: &str = "$ErrorActionPreference = 'Stop'; \
        Add-Type -AssemblyName System.Speech; \
        $s = New-Object System.Speech.Synthesis.SpeechSynthesizer; \
        $v = $s.GetInstalledVoices() | Where-Object { $_.Enabled } | \
            Sort-Object { $_.VoiceInfo.Culture.TwoLetterISOLanguageName -ne 'en' }, \
                { $_.VoiceInfo.Gender -ne 'Male' } | \
            Select-Object -First 1; \
        if (-not $v) { throw 'no voice is installed' }; \
        $s.SelectVoice($v.VoiceInfo.Name); \
        $s.SetOutputToWaveFile($env:SM_OUT); \
        $s.Speak([IO.File]::ReadAllText($env:SM_IN)); \
        $s.Dispose()";
    let args = [
        OsStr::new("-NoProfile"),
        "-Command".as_ref(),
        SCRIPT.as_ref(),
    ];
    finish(
        Command::new("powershell")
            .args(args)
            .env("SM_IN", input)
            .env("SM_OUT", to)
            .creation_flags(NO_WINDOW),
    )
    .map(drop)
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn run(input: &Path, to: &Path) -> Result<(), String> {
    let args: [&OsStr; 6] = [
        "-v".as_ref(),
        "en".as_ref(),
        "-w".as_ref(),
        to.as_ref(),
        "-f".as_ref(),
        input.as_ref(),
    ];
    finish(Command::new("espeak-ng").args(args)).map(drop)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_spoken_text_is_taken_from_its_file() {
        let d = tempfile::tempdir().unwrap();
        let file = file_for(d.path(), "Front Left");
        let mut w = hound::WavWriter::create(
            &file,
            hound::WavSpec {
                channels: 1,
                sample_rate: 48_000,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            },
        )
        .unwrap();
        (0..480).for_each(|_| w.write_sample(8_192i16).unwrap());
        w.finalize().unwrap();
        // No voice needed: the file is there.
        let audio = clip(d.path(), "Front Left", 48_000).unwrap();
        assert_eq!(audio.len(), 480);
        assert!((audio[10] - 0.25).abs() < 1e-3);
        // A recording of the user's own comes first.
        let own = own_file(d.path(), "Drum  fill!");
        assert_eq!(own, d.path().join("own").join("drum-fill.wav"));
        std::fs::create_dir_all(d.path().join("own")).unwrap();
        std::fs::copy(&file, &own).unwrap();
        let audio = clip(d.path(), "Drum fill", 48_000).unwrap();
        assert_eq!(audio.len(), 480);
    }

    #[test]
    fn texts_do_not_share_a_file() {
        let d = Path::new("x");
        assert_ne!(file_for(d, "A/B"), file_for(d, "A_B"));
        assert_eq!(file_for(d, "../../x").parent(), Some(d));
    }

    #[test]
    fn an_english_voice_is_picked() {
        let list = "Anna                de_DE    # Hallo\n\
                    Bad News            en_US    # Hi\n\
                    Samantha            en_US    # Hi\n";
        assert_eq!(pick_voice(list).as_deref(), Some("Samantha"));
        assert_eq!(pick_voice("Anna  de_DE  # Hallo"), None);
    }

    /// Speaks for real: run by hand (`cargo test -p sm-server speaks -- --ignored`).
    #[test]
    #[ignore]
    fn this_computer_speaks() {
        let d = tempfile::tempdir().unwrap();
        let a = clip(d.path(), "Front Left", 48_000).unwrap();
        assert!(a.len() > 10_000 && a.iter().any(|s| s.abs() > 0.05));
        assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 1);
    }
}

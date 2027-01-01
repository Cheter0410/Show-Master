//! Recordings of the usual names for the channel test, part of the program: clear, and the same
//! on every computer. Other names are spoken by the computer (`speech.rs`).

/// What is said, as 48 kHz mono WAV files of 16 bit.
const RECORDED: [(&str, &[u8]); 28] = [
    ("Atmo Speakers", include_bytes!("../assets/speech/atmo.wav")),
    ("Center", include_bytes!("../assets/speech/center.wav")),
    ("Click", include_bytes!("../assets/speech/click.wav")),
    (
        "Front Left",
        include_bytes!("../assets/speech/front-left.wav"),
    ),
    (
        "Front Right",
        include_bytes!("../assets/speech/front-right.wav"),
    ),
    (
        "Left Rear Surround",
        include_bytes!("../assets/speech/left-rear-surround.wav"),
    ),
    (
        "Left Side Surround",
        include_bytes!("../assets/speech/left-side-surround.wav"),
    ),
    (
        "Left Surround",
        include_bytes!("../assets/speech/left-surround.wav"),
    ),
    (
        "Monitor Back",
        include_bytes!("../assets/speech/monitor-back.wav"),
    ),
    (
        "Monitor Center",
        include_bytes!("../assets/speech/monitor-center.wav"),
    ),
    (
        "Monitor Front",
        include_bytes!("../assets/speech/monitor-front.wav"),
    ),
    (
        "Monitor Left",
        include_bytes!("../assets/speech/monitor-left.wav"),
    ),
    (
        "Monitor Right",
        include_bytes!("../assets/speech/monitor-right.wav"),
    ),
    ("Monitor", include_bytes!("../assets/speech/monitor.wav")),
    ("Mono", include_bytes!("../assets/speech/mono.wav")),
    ("Output 1", include_bytes!("../assets/speech/output-1.wav")),
    ("Output 2", include_bytes!("../assets/speech/output-2.wav")),
    ("Output 3", include_bytes!("../assets/speech/output-3.wav")),
    ("Output 4", include_bytes!("../assets/speech/output-4.wav")),
    ("Output 5", include_bytes!("../assets/speech/output-5.wav")),
    ("Output 6", include_bytes!("../assets/speech/output-6.wav")),
    ("Output 7", include_bytes!("../assets/speech/output-7.wav")),
    ("Output 8", include_bytes!("../assets/speech/output-8.wav")),
    (
        "Right Rear Surround",
        include_bytes!("../assets/speech/right-rear-surround.wav"),
    ),
    (
        "Right Side Surround",
        include_bytes!("../assets/speech/right-side-surround.wav"),
    ),
    (
        "Right Surround",
        include_bytes!("../assets/speech/right-surround.wav"),
    ),
    (
        "This is a subwoofer test",
        include_bytes!("../assets/speech/subwoofer-test.wav"),
    ),
    (
        "Subwoofer",
        include_bytes!("../assets/speech/subwoofer.wav"),
    ),
];
const RATE: u32 = 48_000;
/// The head of these files; the sound follows.
const HEAD: usize = 44;

/// The recording of `text` as mono samples, if there is one.
pub fn clip(text: &str, sample_rate: u32) -> Option<Vec<f32>> {
    let (_, file) = RECORDED
        .iter()
        .find(|(t, _)| t.eq_ignore_ascii_case(text))?;
    let audio: Vec<f32> = file
        .get(HEAD..)?
        .chunks_exact(2)
        .map(|b| f32::from(i16::from_le_bytes([b[0], b[1]])) / 32_768.0)
        .collect();
    Some(resample(audio, sample_rate))
}

fn resample(audio: Vec<f32>, to: u32) -> Vec<f32> {
    if to == RATE {
        return audio;
    }
    let step = f64::from(RATE) / f64::from(to.max(1));
    let n = (audio.len() as f64 / step) as usize;
    (0..n)
        .map(|i| {
            let x = i as f64 * step;
            let (k, f) = (x as usize, x.fract() as f32);
            let a = audio.get(k).copied().unwrap_or(0.0);
            a + (audio.get(k + 1).copied().unwrap_or(0.0) - a) * f
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use sm_core::channel_test::{parts, SUB_TEXT};
    use sm_core::model::OutputDef;

    #[test]
    fn every_recording_is_heard() {
        for (text, file) in RECORDED {
            // Mono, 48 kHz, 16 bit, and nothing between the head and the sound.
            assert_eq!(&file[20..24], [1, 0, 1, 0], "{text}");
            assert_eq!(&file[24..28], RATE.to_le_bytes(), "{text}");
            assert_eq!(&file[34..40], b"\x10\0data", "{text}");
            let a = clip(text, 48_000).unwrap();
            assert!((12_000..120_000).contains(&a.len()), "{text}: {}", a.len());
            assert!(a.iter().any(|s| s.abs() > 0.2), "{text}");
            assert_eq!(clip(text, 96_000).unwrap().len(), a.len() * 2);
        }
        assert!(clip("Drum fill", 48_000).is_none());
    }

    #[test]
    fn the_usual_names_have_a_recording() {
        let names = [
            "L",
            "R",
            "C",
            "LFE",
            "Ls",
            "Rs",
            "Lss",
            "Rss",
            "Lrs",
            "Rrs",
            "Mono",
            "Atmo",
            "Click",
            "Monitor",
            "Mon L",
            "Mon R",
            "Mon front",
            "Mon back",
            "Mon C",
            "",
            "Out 8",
        ];
        let outputs: Vec<OutputDef> = (names.iter().zip(0..))
            .map(|(n, channel)| OutputDef {
                name: (*n).into(),
                channel,
            })
            .collect();
        for p in parts(&outputs, 64) {
            // The one without a name is number 20: only the first eight are recorded.
            assert!(
                clip(&p.name, 48_000).is_some() || p.name == "Output 20",
                "{}",
                p.name
            );
        }
        assert!(clip(SUB_TEXT, 48_000).is_some());
    }
}

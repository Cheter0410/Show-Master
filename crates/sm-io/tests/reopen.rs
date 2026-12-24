//! The audio output is closed and opened again (interface unplugged and back, other settings),
//! and PANIC while something already fades out.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use sm_core::engine::{Command, Engine};
use sm_core::model::*;
use sm_io::audio::AudioSystem;
use sm_io::midi::NoMidi;
use sm_io::Io;
use std::time::{Duration, Instant};

fn write_wav(path: &std::path::Path, seconds: u32) {
    let n = seconds * 48_000 * 2;
    let mut out = Vec::from(*b"RIFF");
    out.extend_from_slice(&(36 + n).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    out.extend_from_slice(&48_000u32.to_le_bytes());
    out.extend_from_slice(&96_000u32.to_le_bytes());
    out.extend_from_slice(b"\x02\0\x10\0data");
    out.extend_from_slice(&n.to_le_bytes());
    for _ in 0..n / 2 {
        out.extend_from_slice(&12_000i16.to_le_bytes());
    }
    std::fs::write(path, out).unwrap();
}

fn show() -> Show {
    let mut s = Show::default();
    s.settings.audio.backend = Some("null".into());
    s.settings.go_debounce_ms = 0;
    for _ in 0..2 {
        let id = s.alloc_id();
        s.cue_lists[0].cues.push(Cue {
            id,
            kind: CueKind::Audio(AudioCue {
                file: "a.wav".into(),
                file_duration: Some(8.0),
                file_rate: Some(48_000),
                channels: 1,
                ..AudioCue::default()
            }),
            ..Cue::default()
        });
    }
    s
}

/// Run engine and output until `until` holds.
fn run(e: &mut Engine, io: &mut Io, what: &str, until: impl Fn(&Io) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !until(io) {
        assert!(Instant::now() < deadline, "timed out: {what}");
        e.advance(io.now() + 1024);
        assert!(io.apply(e.drain_actions()).is_empty());
        assert!(io.tick(e.now()).0.is_empty());
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn the_next_go_sounds_after_the_output_came_back() {
    let dir = tempfile::tempdir().unwrap();
    write_wav(&dir.path().join("a.wav"), 8);
    let mut show = show();
    let mut io = Io::with_midi_backend(&show, Some(dir.path().into()), Box::new(NoMidi));
    let mut e = Engine::new(show.clone(), io.sample_rate());
    e.command(Command::Go { list: None }).unwrap();
    run(&mut e, &mut io, "first cue", |io| io.status().voices == 1);
    for rate in [48_000, 44_100] {
        show.settings.audio.sample_rate = rate;
        e.command(Command::StopAll).unwrap();
        io.apply(e.drain_actions());
        let before = e.now();
        io.reopen_audio(&show);
        e.audio_reopened(io.sample_rate());
        assert!(io.now() + u64::from(rate) > e.now(), "engine time runs on");
        assert!(e.now() * 2 > before);
        let second = show.cue_lists[0].cues[1].id;
        e.command(Command::SetPlayhead {
            list: None,
            cue: Some(second),
        })
        .unwrap();
        e.command(Command::Go { list: None }).unwrap();
        run(&mut e, &mut io, "cue after reopening", |io| {
            io.status().voices == 1
        });
    }
}

#[test]
fn panic_cuts_what_is_already_fading_out() {
    let dir = tempfile::tempdir().unwrap();
    write_wav(&dir.path().join("a.wav"), 8);
    let mut show = show();
    show.settings.stop_fade_ms = 5000;
    show.settings.audio.channels = 1;
    show.patch.outputs = vec![OutputDef {
        name: "1".into(),
        channel: 0,
    }];
    let (audio, mut renderer) = AudioSystem::offline(&show.settings.audio);
    let mut io = Io::with_audio(&show, Some(dir.path().into()), Box::new(NoMidi), audio);
    let mut e = Engine::new(show, 48_000);
    let mut level = |e: &mut Engine, io: &mut Io| {
        let mut block = vec![0.0f32; 480];
        for _ in 0..20 {
            e.advance(io.now() + 480);
            assert!(io.apply(e.drain_actions()).is_empty());
            io.tick(e.now());
            let deadline = Instant::now() + Duration::from_secs(5);
            while !io.all_primed() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(1));
            }
            std::thread::sleep(Duration::from_millis(1));
            renderer.render(&mut block, 1);
        }
        block.iter().fold(0.0f32, |m, v| m.max(v.abs()))
    };
    e.command(Command::Go { list: None }).unwrap();
    assert!(level(&mut e, &mut io) > 0.1);
    for stop in [
        Command::StopAll,
        Command::StopCue {
            cue: e.show().cue_lists[0].cues[1].id,
        },
    ] {
        e.command(stop.clone()).unwrap();
        assert!(level(&mut e, &mut io) > 0.1, "{stop:?} fades slowly");
        e.command(Command::Panic).unwrap();
        assert_eq!(level(&mut e, &mut io), 0.0, "PANIC after {stop:?}");
        e.command(Command::StartCue {
            cue: e.show().cue_lists[0].cues[1].id,
        })
        .unwrap();
        assert!(level(&mut e, &mut io) > 0.1);
    }
}

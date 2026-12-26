//! Cue engine tests on simulated time: no audio, no threads, no sleeping.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use sm_core::engine::{Action, Command, Engine, EventKind, Phase, VoiceId};
use sm_core::midi::MidiMessage;
use sm_core::model::*;
use sm_core::timecode::{FrameRate, Timecode};

const SR: u32 = 48_000;

fn audio(dur: f64) -> CueKind {
    CueKind::Audio(AudioCue {
        file: "a.wav".into(),
        file_duration: Some(dur),
        ..AudioCue::default()
    })
}

fn midi(note: u8) -> CueKind {
    CueKind::Midi(MidiCue {
        port: "out".into(),
        message: MidiMessage::NoteOn {
            channel: 1,
            note,
            velocity: 100,
        },
    })
}

struct B(Show);

impl B {
    fn new() -> Self {
        let mut show = Show::default();
        show.settings.go_debounce_ms = 0;
        B(show)
    }
    fn cue(&mut self, kind: CueKind) -> CueId {
        self.with(kind, |_| {})
    }
    fn with(&mut self, kind: CueKind, f: impl FnOnce(&mut Cue)) -> CueId {
        let id = self.0.alloc_id();
        let mut cue = Cue {
            id,
            number: id.to_string(),
            kind,
            ..Cue::default()
        };
        f(&mut cue);
        self.0.cue_lists[0].cues.push(cue);
        id
    }
    fn child(&mut self, kind: CueKind) -> Cue {
        let id = self.0.alloc_id();
        Cue {
            id,
            number: id.to_string(),
            kind,
            ..Cue::default()
        }
    }
    fn engine(self) -> Engine {
        Engine::new(self.0, SR)
    }
}

fn starts(actions: &[Action]) -> Vec<(VoiceId, u64)> {
    actions
        .iter()
        .filter_map(|a| {
            if let Action::StartVoice { voice, at, .. } = a {
                Some((*voice, *at))
            } else {
                None
            }
        })
        .collect()
}

fn midis(actions: &[Action]) -> Vec<(u64, u8)> {
    actions
        .iter()
        .filter_map(|a| {
            if let Action::Midi { at, bytes, .. } = a {
                Some((*at, bytes[1]))
            } else {
                None
            }
        })
        .collect()
}

fn playhead(e: &Engine) -> Option<CueId> {
    e.snapshot().lists[0].playhead
}

#[test]
fn go_fires_playhead_and_advances() {
    let mut b = B::new();
    let c1 = b.cue(audio(10.0));
    let c2 = b.cue(audio(10.0));
    let mut e = b.engine();
    assert_eq!(playhead(&e), Some(c1));
    // The playhead cue is pre-opened (standby) before GO.
    let pre = e.drain_actions();
    let standby: Vec<VoiceId> = pre
        .iter()
        .filter_map(|a| {
            if let Action::PrepareVoice { voice, cue, .. } = a {
                (*cue == c1).then_some(*voice)
            } else {
                None
            }
        })
        .collect();
    assert_eq!(standby.len(), 1);

    e.advance(1000);
    e.command(Command::Go { list: None }).unwrap();
    let acts = e.drain_actions();
    assert_eq!(
        starts(&acts),
        vec![(standby[0], 1000)],
        "GO starts the standby voice at the GO frame"
    );
    assert_eq!(playhead(&e), Some(c2));
    let snap = e.snapshot();
    assert_eq!(snap.active.len(), 1);
    assert_eq!(snap.active[0].phase, Phase::Running);
    assert_eq!(snap.show_elapsed, Some(0.0));
    // cue ends by itself after exactly 10 s
    e.advance(1000 + 10 * SR as u64 - 1);
    assert_eq!(e.snapshot().active.len(), 1);
    e.advance(1000 + 10 * SR as u64);
    assert!(e.snapshot().active.is_empty());
    e.command(Command::Go { list: None }).unwrap();
    assert_eq!(playhead(&e), None);
    e.command(Command::Go { list: None }).unwrap();
    assert!(e
        .drain_events()
        .iter()
        .any(|ev| matches!(&ev.kind, EventKind::GoIgnored { reason } if reason == "end of list")));
}

#[test]
fn go_is_debounced() {
    let mut b = B::new();
    b.0.settings.go_debounce_ms = 250;
    b.cue(midi(1));
    b.cue(midi(2));
    b.cue(midi(3));
    let mut e = b.engine();
    e.advance(100);
    e.command(Command::Go { list: None }).unwrap();
    e.advance(100 + 11_999);
    e.command(Command::Go { list: None }).unwrap(); // double click: ignored
    e.advance(100 + 12_000);
    e.command(Command::Go { list: None }).unwrap();
    assert_eq!(midis(&e.drain_actions()), vec![(100, 1), (12_100, 2)]);
}

#[test]
fn parallel_group_starts_children_on_the_same_sample() {
    let mut b = B::new();
    let kids = vec![b.child(audio(5.0)), b.child(audio(3.0)), b.child(midi(9))];
    let g = b.cue(CueKind::Group(GroupCue {
        mode: GroupMode::Parallel,
        children: kids,
    }));
    let after = b.cue(midi(1));
    b.0.cue_mut(g).unwrap().continue_mode = ContinueMode::AutoFollow;
    let mut e = b.engine();
    e.advance(777);
    e.command(Command::Go { list: None }).unwrap();
    let acts = e.drain_actions();
    let s = starts(&acts);
    assert_eq!(s.len(), 2);
    assert!(
        s.iter().all(|(_, at)| *at == 777),
        "all children share one start frame: {s:?}"
    );
    assert_eq!(midis(&acts), vec![(777, 9)]);
    assert_eq!(playhead(&e), None, "playhead moves past the follow chain");
    // group ends when the longest child ends -> auto-follow fires exactly then
    e.advance(777 + 5 * SR as u64);
    assert_eq!(midis(&e.drain_actions()), vec![(777 + 5 * SR as u64, 1)]);
    let _ = after;
}

#[test]
fn waits_and_continues_are_sample_exact() {
    let mut b = B::new();
    b.with(midi(1), |c| {
        c.pre_wait = 1.0;
        c.post_wait = 2.0;
        c.continue_mode = ContinueMode::AutoContinue;
    });
    b.with(audio(2.5), |c| {
        c.pre_wait = 0.25;
        c.continue_mode = ContinueMode::AutoFollow;
    });
    b.cue(midi(3));
    let mut e = b.engine();
    let t0 = 12_345u64;
    e.advance(t0);
    e.command(Command::Go { list: None }).unwrap();
    assert!(
        midis(&e.drain_actions()).is_empty(),
        "nothing before pre-wait"
    );
    assert_eq!(e.snapshot().active[0].phase, Phase::PreWait);
    assert!((e.snapshot().next_auto.unwrap() - 3.0).abs() < 1e-9);
    // Advance in one huge step: timestamps must still be exact.
    e.advance(t0 + 20 * SR as u64);
    let acts = e.drain_actions();
    let s = SR as u64;
    assert_eq!(
        midis(&acts),
        vec![(t0 + s, 1), (t0 + 3 * s + s / 4 + 5 * s / 2, 3)]
    );
    assert_eq!(
        starts(&acts).iter().map(|x| x.1).collect::<Vec<_>>(),
        vec![t0 + 3 * s + s / 4]
    );
}

#[test]
fn stepping_in_small_or_large_blocks_gives_identical_results() {
    let build = || {
        let mut b = B::new();
        b.with(audio(1.0), |c| c.continue_mode = ContinueMode::AutoFollow);
        b.with(midi(2), |c| {
            c.post_wait = 0.3333;
            c.continue_mode = ContinueMode::AutoContinue;
        });
        b.with(audio(0.7), |c| c.pre_wait = 0.111);
        b.engine()
    };
    let run = |step: u64| {
        let mut e = build();
        e.advance(5);
        e.command(Command::Go { list: None }).unwrap();
        let mut t = 5;
        let mut acts = e.drain_actions();
        while t < 3 * SR as u64 {
            t += step;
            e.advance(t);
            acts.extend(e.drain_actions());
        }
        (starts(&acts), midis(&acts))
    };
    assert_eq!(run(1), run(64));
    assert_eq!(run(64), run(100_000));
}

#[test]
fn pause_shifts_everything() {
    let mut b = B::new();
    let c1 = b.with(audio(2.0), |c| c.continue_mode = ContinueMode::AutoFollow);
    b.cue(midi(7));
    let mut e = b.engine();
    e.command(Command::Go { list: None }).unwrap();
    e.advance(SR as u64);
    e.command(Command::PauseAll).unwrap();
    assert!(e.snapshot().paused_all && e.snapshot().active[0].paused);
    e.advance(11 * SR as u64); // 10 s pause
    assert!(midis(&e.drain_actions()).is_empty());
    assert!((e.snapshot().active[0].elapsed - 1.0).abs() < 1e-9);
    e.command(Command::TogglePause).unwrap();
    e.advance(13 * SR as u64);
    let acts = e.drain_actions();
    assert!(acts
        .iter()
        .any(|a| matches!(a, Action::ResumeVoice { at, .. } if *at == 11 * SR as u64)));
    assert_eq!(midis(&acts), vec![(12 * SR as u64, 7)]);
    // per-cue pause
    e.command(Command::StartCue { cue: c1 }).unwrap();
    e.command(Command::PauseCue { cue: c1 }).unwrap();
    assert!(e.snapshot().active[0].paused);
    e.command(Command::ResumeCue { cue: c1 }).unwrap();
    assert!(!e.snapshot().active[0].paused);
}

#[test]
fn go_lifts_the_pause() {
    let mut b = B::new();
    b.cue(audio(60.0));
    b.cue(midi(7));
    let mut e = b.engine();
    e.command(Command::Go { list: None }).unwrap();
    e.advance(SR as u64);
    e.command(Command::PauseAll).unwrap();
    e.advance(5 * SR as u64);
    e.drain_actions();
    e.command(Command::Go { list: None }).unwrap();
    e.advance(6 * SR as u64);
    let acts = e.drain_actions();
    assert!(acts
        .iter()
        .any(|a| matches!(a, Action::ResumeVoice { at, .. } if *at == 5 * SR as u64)));
    assert_eq!(midis(&acts), vec![(5 * SR as u64, 7)]);
    let s = e.snapshot();
    assert!(!s.paused_all && s.active.iter().all(|a| !a.paused));
}

#[test]
fn a_go_that_came_too_late_skips_the_cue() {
    let mut b = B::new();
    b.cue(midi(1));
    let second = b.cue(midi(2));
    let mut e = b.engine();
    e.go_too_late(None).unwrap();
    e.advance(SR as u64);
    assert!(midis(&e.drain_actions()).is_empty());
    assert_eq!(e.snapshot().lists[0].playhead, Some(second));
    e.command(Command::Go { list: None }).unwrap();
    e.advance(2 * SR as u64);
    assert_eq!(midis(&e.drain_actions()), vec![(SR as u64, 2)]);
}

#[test]
fn fade_cue_fades_and_stops_target() {
    let mut b = B::new();
    let a = b.cue(audio(60.0));
    b.cue(CueKind::Fade(FadeCue {
        target: Some(a),
        duration: 2.0,
        gain_db: Some(-120.0),
        stop_target: true,
        ..FadeCue::default()
    }));
    let mut e = b.engine();
    e.command(Command::Go { list: None }).unwrap();
    let voice = starts(&e.drain_actions())[0].0;
    e.advance(SR as u64);
    e.command(Command::Go { list: None }).unwrap();
    let acts = e.drain_actions();
    assert!(acts.iter().any(|x| matches!(x, Action::FadeVoice { voice: v, at, frames, master: Some(m), .. } if *v == voice && *at == SR as u64 && *frames == 2 * SR as u64 && *m == 0.0)));
    assert_eq!(e.snapshot().active.len(), 2);
    e.advance(3 * SR as u64);
    let acts = e.drain_actions();
    assert!(acts.iter().any(|x| matches!(x, Action::StopVoice { voice: v, at, .. } if *v == voice && *at == 3 * SR as u64)));
    assert!(e.snapshot().active.is_empty());
}

#[test]
fn audio_fade_out_is_scheduled_before_the_end() {
    let mut b = B::new();
    b.cue(CueKind::Audio(AudioCue {
        file: "a.wav".into(),
        file_duration: Some(10.0),
        start: 2.0,
        end: Some(6.0),
        fade_out: 1.0,
        loop_count: 2,
        ..AudioCue::default()
    }));
    let mut e = b.engine();
    e.command(Command::Go { list: None }).unwrap();
    e.advance(20 * SR as u64);
    let acts = e.drain_actions();
    // region 4 s x 2 loops = 8 s, fade starts at 7 s
    assert!(acts.iter().any(|x| matches!(x, Action::FadeVoice { at, frames, master: Some(m), .. } if *at == 7 * SR as u64 && *frames == SR as u64 && *m == 0.0)));
    assert!(e
        .drain_events()
        .iter()
        .any(|ev| ev.frame == 8 * SR as u64 && matches!(ev.kind, EventKind::CueEnded { .. })));
}

#[test]
fn disarmed_cues_do_nothing_but_keep_the_chain() {
    let mut b = B::new();
    b.with(midi(1), |c| {
        c.armed = false;
        c.continue_mode = ContinueMode::AutoContinue;
        c.post_wait = 1.0;
    });
    b.cue(midi(2));
    let mut e = b.engine();
    e.command(Command::Go { list: None }).unwrap();
    e.advance(2 * SR as u64);
    assert_eq!(midis(&e.drain_actions()), vec![(SR as u64, 2)]);
}

#[test]
fn control_cues() {
    let mut b = B::new();
    let a = b.cue(audio(60.0));
    let m = b.cue(midi(5));
    let start = b.cue(CueKind::Control(ControlCue {
        action: ControlAction::Start,
        target: Some(a),
        time: 0.0,
        ..ControlCue::default()
    }));
    let pause = b.cue(CueKind::Control(ControlCue {
        action: ControlAction::Pause,
        target: Some(a),
        time: 0.0,
        ..ControlCue::default()
    }));
    let resume = b.cue(CueKind::Control(ControlCue {
        action: ControlAction::Resume,
        target: Some(a),
        time: 0.0,
        ..ControlCue::default()
    }));
    let disarm = b.cue(CueKind::Control(ControlCue {
        action: ControlAction::Disarm,
        target: Some(m),
        time: 0.0,
        ..ControlCue::default()
    }));
    let goto = b.cue(CueKind::Control(ControlCue {
        action: ControlAction::GoTo,
        target: Some(m),
        time: 0.0,
        ..ControlCue::default()
    }));
    let stop = b.cue(CueKind::Control(ControlCue {
        action: ControlAction::Stop,
        target: Some(a),
        time: 1.5,
        ..ControlCue::default()
    }));
    let load = b.cue(CueKind::Control(ControlCue {
        action: ControlAction::LoadToTime,
        target: Some(a),
        time: 30.0,
        ..ControlCue::default()
    }));
    let broken = b.cue(CueKind::Control(ControlCue {
        action: ControlAction::Start,
        target: None,
        time: 0.0,
        ..ControlCue::default()
    }));
    let mut e = b.engine();
    let fire = |e: &mut Engine, c| e.command(Command::StartCue { cue: c }).unwrap();
    fire(&mut e, start);
    assert_eq!(
        e.snapshot()
            .active
            .iter()
            .map(|x| x.cue)
            .collect::<Vec<_>>(),
        vec![a]
    );
    fire(&mut e, pause);
    assert!(e.snapshot().active[0].paused);
    fire(&mut e, resume);
    assert!(!e.snapshot().active[0].paused);
    fire(&mut e, disarm);
    assert!(!e.show().cue(m).unwrap().armed);
    fire(&mut e, goto);
    assert_eq!(playhead(&e), Some(m));
    e.drain_actions();
    fire(&mut e, stop);
    assert!(e.drain_actions().iter().any(|x| matches!(
        x,
        Action::StopVoice {
            fade_frames: 72_000,
            ..
        }
    )));
    assert!(e.snapshot().active.is_empty());
    fire(&mut e, load);
    assert_eq!(e.snapshot().loaded.get(&a), Some(&30.0));
    e.drain_actions();
    fire(&mut e, start);
    let acts = e.drain_actions();
    assert!(acts.iter().any(
        |x| matches!(x, Action::PrepareVoice { spec, .. } if spec.offset_frames == 30 * SR as u64)
    ));
    assert!((e.snapshot().active[0].elapsed - 30.0).abs() < 1e-9);
    fire(&mut e, broken);
    assert!(e.snapshot().errors.contains_key(&broken));
}

#[test]
fn playlist_and_random_groups() {
    let mut b = B::new();
    let kids = vec![b.child(midi(1)), b.child(audio(1.0)), b.child(midi(3))];
    let pl = b.cue(CueKind::Group(GroupCue {
        mode: GroupMode::Playlist,
        children: kids,
    }));
    let kids = vec![
        b.child(midi(10)),
        b.child(midi(11)),
        b.child(midi(12)),
        b.child(midi(13)),
    ];
    let rnd = b.cue(CueKind::Group(GroupCue {
        mode: GroupMode::Random,
        children: kids,
    }));
    let mut e = b.engine();
    e.command(Command::StartCue { cue: pl }).unwrap();
    e.advance(2 * SR as u64);
    let acts = e.drain_actions();
    assert_eq!(midis(&acts), vec![(0, 1), (SR as u64, 3)]);
    assert_eq!(starts(&acts).len(), 1);
    assert!(e.snapshot().active.is_empty());
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..64 {
        e.command(Command::StartCue { cue: rnd }).unwrap();
        let m = midis(&e.drain_actions());
        assert_eq!(m.len(), 1, "random plays exactly one child");
        seen.insert(m[0].1);
    }
    assert_eq!(seen.len(), 4, "all children get picked eventually");
}

#[test]
fn stop_all_and_panic() {
    let mut b = B::new();
    b.0.settings.stop_fade_ms = 500;
    b.0.settings.panic_fade_ms = 0;
    let a = b.cue(audio(60.0));
    let mut e = b.engine();
    e.command(Command::Go { list: None }).unwrap();
    e.drain_actions();
    e.command(Command::StopAll).unwrap();
    assert!(e.drain_actions().contains(&Action::StopAllAudio {
        at: 0,
        fade_frames: 24_000,
        hard: false
    }));
    assert!(e.snapshot().active.is_empty());
    e.command(Command::StartCue { cue: a }).unwrap();
    e.command(Command::Panic).unwrap();
    let acts = e.drain_actions();
    assert!(acts.contains(&Action::StopAllAudio {
        at: 0,
        fade_frames: 0,
        hard: true
    }));
    assert!(acts.contains(&Action::MidiPanic));
    assert!(e.snapshot().active.is_empty());
    e.command(Command::Reset).unwrap();
    assert_eq!(playhead(&e), Some(a));
    assert_eq!(e.snapshot().show_elapsed, None);
}

#[test]
fn playhead_navigation() {
    let mut b = B::new();
    let c1 = b.cue(midi(1));
    let c2 = b.cue(midi(2));
    let c3 = b.with(midi(3), |c| c.number = "14.5".into());
    let mut e = b.engine();
    e.command(Command::Next { list: None }).unwrap();
    assert_eq!(playhead(&e), Some(c2));
    e.command(Command::Next { list: None }).unwrap();
    e.command(Command::Next { list: None }).unwrap();
    assert_eq!(playhead(&e), None);
    e.command(Command::Previous { list: None }).unwrap();
    assert_eq!(playhead(&e), Some(c3));
    e.command(Command::SetPlayhead {
        list: None,
        cue: Some(c1),
    })
    .unwrap();
    e.command(Command::Previous { list: None }).unwrap();
    assert_eq!(playhead(&e), Some(c1));
    e.command(Command::GotoNumber {
        number: "14.5".into(),
    })
    .unwrap();
    assert_eq!(playhead(&e), Some(c3));
    assert!(e
        .command(Command::GotoNumber {
            number: "99".into()
        })
        .is_err());
    assert!(e.command(Command::StartCue { cue: 4242 }).is_err());
    assert!(
        e.drain_actions()
            .iter()
            .all(|a| !matches!(a, Action::Midi { .. })),
        "moving the playhead never fires"
    );
}

fn tc_show(policy: TcJumpPolicy) -> (Engine, CueId, CueId, CueId) {
    let mut b = B::new();
    b.0.timecode.rate = FrameRate::F25;
    b.0.timecode.start = Timecode::new(1, 0, 0, 0);
    b.0.cue_lists[0].tc_jump = policy;
    let a = b.with(audio(10.0), |c| {
        c.tc_trigger = Some(Timecode::new(1, 0, 2, 0))
    });
    let m = b.with(midi(5), |c| c.tc_trigger = Some(Timecode::new(1, 0, 4, 12)));
    let late = b.with(audio(10.0), |c| {
        c.tc_trigger = Some(Timecode::new(1, 0, 30, 0))
    });
    (b.engine(), a, m, late)
}

#[test]
fn timecode_triggers_fire_on_the_exact_sample() {
    let (mut e, _, _, _) = tc_show(TcJumpPolicy::Skip);
    e.advance(1000);
    e.command(Command::TcStart { from: None }).unwrap();
    assert!(e
        .drain_actions()
        .iter()
        .any(|a| matches!(a, Action::Timecode(t) if t.running && t.anchor_sample == 1000)));
    e.advance(1000 + 6 * SR as u64);
    let acts = e.drain_actions();
    assert_eq!(
        starts(&acts).iter().map(|s| s.1).collect::<Vec<_>>(),
        vec![1000 + 2 * SR as u64]
    );
    // 4 s 12 frames at 25 fps = 4.48 s
    assert_eq!(midis(&acts), vec![(1000 + 4 * SR as u64 + 12 * 1920, 5)]);
    assert_eq!(e.snapshot().tc_position, "01:00:06:00");
    assert!(e.snapshot().active[0].from_tc);
    // pause / resume does not re-fire and keeps the position
    e.command(Command::TcPause).unwrap();
    e.advance(1000 + 60 * SR as u64);
    assert_eq!(e.snapshot().tc_position, "01:00:06:00");
    e.command(Command::TcResume).unwrap();
    e.advance(1000 + 61 * SR as u64);
    assert_eq!(e.snapshot().tc_position, "01:00:07:00");
    assert!(starts(&e.drain_actions()).is_empty());
}

#[test]
fn timecode_jump_skip_fire_chase() {
    // Skip: relocating past triggers fires nothing.
    let (mut e, _, _, _) = tc_show(TcJumpPolicy::Skip);
    e.command(Command::TcStart { from: None }).unwrap();
    e.advance(100);
    e.command(Command::TcRelocate {
        to: Timecode::new(1, 0, 5, 0),
    })
    .unwrap();
    e.advance(SR as u64);
    let acts = e.drain_actions();
    assert!(starts(&acts).is_empty() && midis(&acts).is_empty());

    // Fire: jumped-over cues fire at the jump.
    let (mut e, _, _, _) = tc_show(TcJumpPolicy::Fire);
    e.command(Command::TcStart { from: None }).unwrap();
    e.advance(100);
    e.command(Command::TcRelocate {
        to: Timecode::new(1, 0, 5, 0),
    })
    .unwrap();
    let acts = e.drain_actions();
    assert_eq!(
        starts(&acts).iter().map(|s| s.1).collect::<Vec<_>>(),
        vec![100]
    );
    assert_eq!(midis(&acts), vec![(100, 5)]);

    // Chase: the 10 s audio cue triggered at :02 is 3 s in at :05; the MIDI cue is in the past.
    let (mut e, a, _, late) = tc_show(TcJumpPolicy::Chase);
    e.command(Command::TcStart { from: None }).unwrap();
    e.advance(100);
    e.drain_actions();
    e.command(Command::TcRelocate {
        to: Timecode::new(1, 0, 5, 0),
    })
    .unwrap();
    let acts = e.drain_actions();
    assert!(acts.iter().any(|x| matches!(x, Action::PrepareVoice { cue, spec, .. } if *cue == a && spec.offset_frames == 3 * SR as u64)));
    assert_eq!(starts(&acts).len(), 1);
    assert!(midis(&acts).is_empty());
    assert!((e.snapshot().active[0].elapsed - 3.0).abs() < 1e-9);
    // Jump forward to :31 -> first cue is over (stays as is until its own end), late cue chases in at 1 s.
    e.command(Command::TcRelocate {
        to: Timecode::new(1, 0, 31, 0),
    })
    .unwrap();
    assert!(e
        .snapshot()
        .active
        .iter()
        .any(|x| x.cue == late && (x.elapsed - 1.0).abs() < 1e-9));
    // Jump back to :03 -> the late cue (triggered in the future) is stopped.
    e.command(Command::TcRelocate {
        to: Timecode::new(1, 0, 3, 0),
    })
    .unwrap();
    assert!(e.snapshot().active.iter().all(|x| x.cue != late));
}

#[test]
fn transport_coupled_timecode_follows_the_show() {
    let mut b = B::new();
    b.0.timecode.mode = TcMode::Transport;
    b.0.timecode.start = Timecode::new(0, 0, 10, 0);
    b.cue(audio(60.0));
    let mut e = b.engine();
    assert!(!e.snapshot().tc.running);
    e.advance(500);
    e.command(Command::Go { list: None }).unwrap();
    assert!(e.snapshot().tc.running);
    e.advance(500 + SR as u64);
    assert_eq!(e.snapshot().tc_position, "00:00:11:00");
    e.command(Command::PauseAll).unwrap();
    e.advance(500 + 5 * SR as u64);
    assert_eq!(e.snapshot().tc_position, "00:00:11:00");
    e.command(Command::ResumeAll).unwrap();
    e.advance(500 + 6 * SR as u64);
    assert_eq!(e.snapshot().tc_position, "00:00:12:00");
    e.command(Command::StopAll).unwrap();
    assert!(!e.snapshot().tc.running);
    assert_eq!(e.snapshot().tc_position, "00:00:10:00");
}

#[test]
fn free_run_timecode_pauses_with_the_pause_button_when_set() {
    for follow in [false, true] {
        let mut b = B::new();
        b.0.timecode.start = Timecode::new(0, 0, 10, 0);
        b.0.timecode.pause_with_transport = follow;
        let mut e = b.engine();
        e.command(Command::TcStart { from: None }).unwrap();
        e.advance(SR as u64);
        e.command(Command::PauseAll).unwrap();
        e.advance(3 * SR as u64);
        let expect = if follow { "00:00:11:00" } else { "00:00:13:00" };
        assert_eq!(e.snapshot().tc_position, expect);
        e.command(Command::ResumeAll).unwrap();
        e.advance(4 * SR as u64);
        let expect = if follow { "00:00:12:00" } else { "00:00:14:00" };
        assert_eq!(e.snapshot().tc_position, expect);
    }
}

#[test]
fn editing_the_show_while_running() {
    let mut b = B::new();
    let a = b.cue(audio(60.0));
    let m = b.cue(midi(1));
    let mut e = b.engine();
    e.command(Command::Go { list: None }).unwrap();
    e.drain_actions();
    let mut show = e.show().clone();
    show.cue_lists[0].cues.retain(|c| c.id != a);
    e.set_show(show);
    assert!(e.snapshot().active.is_empty(), "deleted cue is stopped");
    assert!(e
        .drain_actions()
        .iter()
        .any(|x| matches!(x, Action::StopVoice { .. })));
    assert_eq!(playhead(&e), Some(m));
    // voice errors mark the cue as broken
    let mut show = e.show().clone();
    let id = show.alloc_id();
    show.cue_lists[0].cues.insert(
        0,
        Cue {
            id,
            kind: audio(5.0),
            ..Cue::default()
        },
    );
    e.set_show(show);
    e.command(Command::StartCue { cue: id }).unwrap();
    let voice = starts(&e.drain_actions())[0].0;
    e.voice_error(voice, "file not found".into());
    assert_eq!(
        e.snapshot().errors.get(&id).map(String::as_str),
        Some("file not found")
    );
    assert!(e.snapshot().active.is_empty());
}

#[test]
fn commands_roundtrip_as_json() {
    let cmd: Command = serde_json::from_str(r#"{"cmd":"go"}"#).unwrap();
    assert_eq!(cmd, Command::Go { list: None });
    let cmd: Command = serde_json::from_str(r#"{"cmd":"tc_relocate","to":"01:00:00:00"}"#).unwrap();
    assert_eq!(
        cmd,
        Command::TcRelocate {
            to: Timecode::new(1, 0, 0, 0)
        }
    );
    let cmd: Command = serde_json::from_str(r#"{"cmd":"load_cue","cue":3,"time":1.5}"#).unwrap();
    assert_eq!(cmd, Command::LoadCue { cue: 3, time: 1.5 });
}

#[test]
fn panic_holds_a_free_running_timecode_and_no_trigger_fires_afterwards() {
    let (mut e, _, _, _) = tc_show(TcJumpPolicy::Skip);
    e.command(Command::TcStart { from: None }).unwrap();
    e.advance(SR as u64); // 01:00:01:00
    e.command(Command::Panic).unwrap();
    let snap = e.snapshot();
    assert!(!snap.tc.running, "generator paused by PANIC");
    assert_eq!(snap.tc_position, "01:00:01:00");
    e.drain_actions();
    // The triggers at :02 and :04 must not fire while the generator is held.
    e.advance(10 * SR as u64);
    let acts = e.drain_actions();
    assert!(starts(&acts).is_empty() && midis(&acts).is_empty());
    // Resume continues from the held position.
    e.command(Command::TcResume).unwrap();
    e.advance(11 * SR as u64);
    assert_eq!(e.snapshot().tc_position, "01:00:02:00");
}

#[test]
fn stop_all_leaves_a_free_running_timecode_alone() {
    let (mut e, _, _, _) = tc_show(TcJumpPolicy::Skip);
    e.command(Command::TcStart { from: None }).unwrap();
    e.advance(SR as u64);
    e.command(Command::StopAll).unwrap();
    assert!(e.snapshot().tc.running);
}

#[test]
fn osc_cue_sends_its_message_and_bad_ones_report() {
    use sm_core::osc::{OscArg, OscMessage};
    let mut b = B::new();
    let ok = b.cue(CueKind::Osc(OscMessage {
        host: "10.0.0.5".into(),
        port: 53000,
        address: "/cue/1/start".into(),
        args: vec![OscArg::Int(1)],
    }));
    let bad = b.cue(CueKind::Osc(OscMessage {
        address: "no-slash".into(),
        ..OscMessage::default()
    }));
    let mut e = b.engine();
    e.drain_actions();
    e.command(Command::Go { list: None }).unwrap();
    let a = e.drain_actions();
    let sent: Vec<_> = a
        .iter()
        .filter_map(|a| match a {
            Action::Osc { target, bytes, .. } => Some((target.clone(), bytes.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].0, "10.0.0.5:53000");
    assert!(sent[0].1.starts_with(b"/cue/1/start\0"));
    let _ = ok;
    e.command(Command::Go { list: None }).unwrap();
    assert!(e
        .drain_actions()
        .iter()
        .all(|a| !matches!(a, Action::Osc { .. })));
    let errors: Vec<_> = e
        .drain_events()
        .into_iter()
        .filter(|ev| matches!(&ev.kind, EventKind::CueError { cue, .. } if *cue == bad))
        .collect();
    assert_eq!(errors.len(), 1);
}

#[test]
fn panic_sends_the_extra_messages_after_all_notes_off() {
    use sm_core::osc::OscMessage;
    let mut b = B::new();
    b.cue(audio(10.0));
    b.0.settings.panic_send = vec![
        PanicMessage::Osc(OscMessage {
            host: "10.0.0.9".into(),
            port: 7000,
            address: "/blackout".into(),
            args: vec![],
        }),
        PanicMessage::Midi {
            port: "desk".into(),
            message: MidiMessage::ProgramChange {
                channel: 1,
                program: 99,
            },
        },
    ];
    let mut e = b.engine();
    e.drain_actions();
    e.command(Command::Panic).unwrap();
    let a = e.drain_actions();
    let pos = |f: &dyn Fn(&Action) -> bool| a.iter().position(f);
    let notes_off = pos(&|a| matches!(a, Action::MidiPanic)).unwrap();
    let osc =
        pos(&|a| matches!(a, Action::Osc { target, .. } if target == "10.0.0.9:7000")).unwrap();
    let midi = pos(&|a| matches!(a, Action::Midi { port, bytes, .. } if port == "desk" && bytes == &vec![0xC0, 99])).unwrap();
    assert!(notes_off < osc && osc < midi);
}

#[test]
fn http_cue_sends_its_request() {
    use sm_core::http_cue::HttpRequest;
    let mut b = B::new();
    b.cue(CueKind::Http(HttpRequest {
        method: "POST".into(),
        url: "http://10.0.0.7:8080/scene".into(),
        body: "3".into(),
        content_type: "text/plain".into(),
    }));
    let bad = b.cue(CueKind::Http(HttpRequest {
        url: "https://secure/".into(),
        ..HttpRequest::default()
    }));
    let mut e = b.engine();
    e.drain_actions();
    e.command(Command::Go { list: None }).unwrap();
    let sent: Vec<_> = e
        .drain_actions()
        .into_iter()
        .filter_map(|a| match a {
            Action::Http { addr, bytes, .. } => Some((addr, bytes)),
            _ => None,
        })
        .collect();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].0, "10.0.0.7:8080");
    assert!(sent[0].1.starts_with(b"POST /scene HTTP/1.1\r\n"));
    e.command(Command::Go { list: None }).unwrap();
    assert!(e
        .drain_events()
        .iter()
        .any(|ev| matches!(&ev.kind, EventKind::CueError { cue, .. } if *cue == bad)));
}

#[test]
fn music_cue_hands_its_script_to_the_io_layer() {
    use sm_core::music::{MusicAction, MusicApp, MusicCue};
    let mut b = B::new();
    b.cue(CueKind::Music(MusicCue {
        app: MusicApp::Spotify,
        action: MusicAction::Stop,
        fade: 4.0,
        ..MusicCue::default()
    }));
    let bad = b.cue(CueKind::Music(MusicCue {
        app: MusicApp::AppleMusic,
        action: MusicAction::PlayPlaylist,
        playlist: String::new(),
        ..MusicCue::default()
    }));
    let mut e = b.engine();
    e.drain_actions();
    e.command(Command::Go { list: None }).unwrap();
    let sent: Vec<_> = e
        .drain_actions()
        .into_iter()
        .filter_map(|a| match a {
            Action::Music {
                app,
                script,
                seconds,
                ..
            } => Some((app, script, seconds)),
            _ => None,
        })
        .collect();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].0, "Spotify");
    assert!(sent[0].1.contains("pause"));
    assert_eq!(sent[0].2, 4.0);
    // A playlist cue without a playlist is an error, not a silent no-op.
    e.command(Command::Go { list: None }).unwrap();
    assert!(e
        .drain_events()
        .iter()
        .any(|ev| matches!(&ev.kind, EventKind::CueError { cue, .. } if *cue == bad)));
}

#[test]
fn gain_and_routing_edits_reach_a_running_cue() {
    let mut b = B::new();
    let c = b.cue(audio(10.0));
    let mut e = b.engine();
    e.drain_actions();
    e.command(Command::Go { list: None }).unwrap();
    e.advance(48_000);
    e.drain_actions();
    // Gain knob while it plays.
    let mut show = e.show().clone();
    if let CueKind::Audio(a) = &mut show.cue_mut(c).unwrap().kind {
        a.gain_db = -6.0;
    }
    e.set_show(show.clone());
    let fades: Vec<_> = e
        .drain_actions()
        .into_iter()
        .filter_map(|a| match a {
            Action::FadeVoice {
                master,
                crosspoints,
                ..
            } => Some((master, crosspoints)),
            _ => None,
        })
        .collect();
    assert_eq!(fades.len(), 1);
    assert!((fades[0].0.unwrap() - 0.501).abs() < 0.01);
    // Routing: send the left channel to output 2 instead; the old crosspoint fades out.
    if let CueKind::Audio(a) = &mut show.cue_mut(c).unwrap().kind {
        a.routing = vec![Crosspoint {
            src: 0,
            out: 1,
            db: 0.0,
        }];
    }
    e.set_show(show.clone());
    let fade = e
        .drain_actions()
        .into_iter()
        .find_map(|a| match a {
            Action::FadeVoice { crosspoints, .. } => Some(crosspoints),
            _ => None,
        })
        .expect("routing change sent");
    assert!(fade.iter().any(|&(s, d, g)| s == 0 && d == 1 && g > 0.9));
    assert!(
        fade.iter().any(|&(_, d, g)| d == 0 && g == 0.0),
        "old crosspoint silenced: {fade:?}"
    );
    // Nothing changed: nothing sent.
    e.set_show(show);
    assert!(!e
        .drain_actions()
        .iter()
        .any(|a| matches!(a, Action::FadeVoice { .. })));
}

fn vamp_cue(rate: Option<u32>) -> CueKind {
    CueKind::Audio(AudioCue {
        file: "a.wav".into(),
        file_duration: Some(20.0),
        file_rate: rate,
        start: 1.0,
        loops: vec![Loop {
            start: 4.0,
            end: 6.0,
            ..Loop::default()
        }],
        ..AudioCue::default()
    })
}

#[test]
fn vamp_loops_until_released_then_switches_at_a_loop_end() {
    for rate in [None, Some(44_100)] {
        let mut b = B::new();
        let c = b.cue(vamp_cue(rate));
        let mut e = b.engine();
        e.command(Command::Go { list: None }).unwrap();
        let acts = e.drain_actions();
        let spec = acts
            .iter()
            .find_map(|a| match a {
                Action::PrepareVoice { spec, .. } => Some(spec.clone()),
                _ => None,
            })
            .unwrap();
        assert_eq!(
            (spec.loop_count, spec.end, spec.loop_from),
            (0, Some(6.0), Some(4.0))
        );
        let (first, t0) = starts(&acts)[0];
        // Open-ended while vamping: still running after a minute.
        e.advance(t0 + 60 * u64::from(SR));
        let snap = e.snapshot();
        assert!(snap.active[0].vamping && snap.active[0].duration.is_none());
        e.drain_actions();
        // Released 60.3 s in: loop ends at 5 s + n * 2 s; 61 s is far enough
        // ahead (0.5 s to open the rest of the file).
        e.advance(t0 + 60 * u64::from(SR) + 3 * u64::from(SR) / 10);
        e.command(Command::ReleaseLoop { cue: c, name: None })
            .unwrap();
        assert!(
            e.command(Command::ReleaseLoop { cue: c, name: None })
                .is_err(),
            "only once"
        );
        let acts = e.drain_actions();
        let spec = acts
            .iter()
            .find_map(|a| match a {
                Action::PrepareVoice { spec, .. } => Some(spec.clone()),
                _ => None,
            })
            .unwrap();
        let r = u64::from(rate.unwrap_or(SR));
        let h_src = 6 * r - spec.start_frame.unwrap();
        assert!(
            h_src * u64::from(SR) >= 128 * r,
            "at least 128 frames of overlap"
        );
        assert_eq!((spec.loop_count, spec.loop_from, spec.end), (1, None, None));
        // The switch happens at the loop end 61 s into the voice: the new
        // voice starts h_src source frames earlier, on an exact frame.
        e.advance(t0 + 62 * u64::from(SR));
        let acts = e.drain_actions();
        let (next, at) = starts(&acts)[0];
        assert_ne!(next, first);
        assert_eq!(
            (at - t0) * r,
            (61 * r - h_src) * u64::from(SR),
            "no sub-sample offset"
        );
        let xfade = acts
            .iter()
            .find_map(|a| match a {
                Action::StopVoice {
                    voice,
                    at: s,
                    fade_frames,
                    ..
                } if *voice == first && *s == at => Some(*fade_frames),
                _ => None,
            })
            .expect("old voice fades out at the switch");
        assert!((256..=640).contains(&xfade), "crossfade {xfade}");
        // Now it has an end: 61 s + the 14 s after the vamp.
        let snap = e.snapshot();
        assert!(!snap.active[0].vamping);
        let d = snap.active[0].duration.unwrap();
        assert!((d - 75.0).abs() < 0.01, "duration {d}");
        e.advance(t0 + 76 * u64::from(SR));
        assert!(e.snapshot().active.is_empty());
    }
}

#[test]
fn vamp_released_in_the_pre_wait_plays_straight_through() {
    let mut b = B::new();
    let c = b.with(vamp_cue(None), |c| c.pre_wait = 2.0);
    let mut e = b.engine();
    e.command(Command::Go { list: None }).unwrap();
    e.command(Command::ReleaseLoop { cue: c, name: None })
        .unwrap();
    e.drain_actions();
    e.advance(3 * u64::from(SR));
    let acts = e.drain_actions();
    let spec = acts
        .iter()
        .find_map(|a| match a {
            Action::PrepareVoice { spec, .. } => Some(spec.clone()),
            _ => None,
        })
        .unwrap();
    assert_eq!((spec.loop_count, spec.loop_from, spec.end), (1, None, None));
    let d = e.snapshot().active[0].duration.unwrap();
    assert!((d - 19.0).abs() < 0.01);
}

#[test]
fn release_loop_control_cue_and_stop_during_switch() {
    let mut b = B::new();
    let a = b.cue(vamp_cue(None));
    b.cue(CueKind::Control(ControlCue {
        action: ControlAction::ReleaseLoop,
        target: Some(a),
        time: 0.0,
        ..ControlCue::default()
    }));
    let mut e = b.engine();
    e.command(Command::Go { list: None }).unwrap();
    e.advance(10 * u64::from(SR));
    e.command(Command::Go { list: None }).unwrap();
    assert!(!e.snapshot().active.iter().any(|x| x.vamping));
    let acts = e.drain_actions();
    let pending = acts
        .iter()
        .find_map(|a| match a {
            Action::PrepareVoice { voice, spec, .. } if spec.start_frame.is_some() => Some(*voice),
            _ => None,
        })
        .unwrap();
    // Stopped before the switch: the prepared rest is discarded.
    e.command(Command::StopAll).unwrap();
    let acts = e.drain_actions();
    assert!(acts
        .iter()
        .any(|a| matches!(a, Action::DiscardVoice { voice } if *voice == pending)));
}

#[test]
fn timecode_loops_back_with_the_vamp() {
    let mut b = B::new();
    b.0.timecode.start = Timecode::new(0, 0, 10, 0);
    let c = b.cue(CueKind::Audio(AudioCue {
        file: "a.wav".into(),
        file_duration: Some(10.0),
        file_rate: Some(44_100),
        loops: vec![Loop {
            start: 1.0,
            end: 3.0,
            ..Loop::default()
        }],
        ..AudioCue::default()
    }));
    // A memo fired by timecode at the loop start (file position 1.0 s).
    let m = b.with(CueKind::Memo, |c| {
        c.tc_trigger = Some(Timecode::new(0, 0, 11, 0))
    });
    let mut e = b.engine();
    e.command(Command::SetPlayhead {
        list: None,
        cue: Some(c),
    })
    .unwrap();
    e.command(Command::TcStart { from: None }).unwrap();
    e.command(Command::Go { list: None }).unwrap();
    let t0 = e.now();
    let sr = u64::from(SR);
    let fired = std::cell::Cell::new(0);
    let check = |e: &mut Engine, secs_x10: u64, want: &str| {
        e.advance(t0 + secs_x10 * sr / 10);
        let n = e
            .drain_events()
            .iter()
            .filter(|ev| matches!(ev.kind, EventKind::CueTriggered { cue } if cue == m))
            .count();
        fired.set(fired.get() + n);
        assert_eq!(
            e.snapshot().tc_position,
            want,
            "at {} s",
            secs_x10 as f64 / 10.0
        );
    };
    // Intro 3 s, then passes of 2 s over file 1..3 s: the timecode always
    // shows 10 s + the file position.
    check(&mut e, 26, "00:00:12:15");
    check(&mut e, 56, "00:00:11:15");
    check(&mut e, 116, "00:00:11:15");
    // Once in the intro (1 s), then at every loop end (3, 5, 7, 9, 11 s).
    assert_eq!(
        fired.get(),
        6,
        "the trigger at the loop start fires every pass"
    );
    // Released at 11.6 s: it leaves the loop at the 13 s loop end, where the
    // timecode no longer jumps back - both run on.
    e.command(Command::ReleaseLoop { cue: c, name: None })
        .unwrap();
    check(&mut e, 126, "00:00:12:15");
    check(&mut e, 136, "00:00:13:15");
    check(&mut e, 156, "00:00:15:15");
}

#[test]
fn seek_moves_a_playing_cue_and_loads_a_stopped_one() {
    let mut b = B::new();
    let c = b.cue(audio(10.0));
    let mut e = b.engine();
    // Stopped: loaded there, GO starts there.
    e.command(Command::SeekCue { cue: c, time: 2.0 }).unwrap();
    assert_eq!(e.snapshot().loaded.get(&c).copied(), Some(2.0));
    e.command(Command::Go { list: None }).unwrap();
    let offset = |acts: &[Action]| {
        acts.iter()
            .rev()
            .find_map(|a| match a {
                Action::PrepareVoice { spec, .. } => Some(spec.offset_frames),
                _ => None,
            })
            .unwrap()
    };
    assert_eq!(offset(&e.drain_actions()), 2 * u64::from(SR));
    // Playing: it continues from the new point.
    e.advance(u64::from(SR));
    e.command(Command::SeekCue { cue: c, time: 5.0 }).unwrap();
    assert_eq!(offset(&e.drain_actions()), 5 * u64::from(SR));
    let a = &e.snapshot().active[0];
    assert!((a.elapsed - 5.0).abs() < 0.01 && a.cue == c);
}

#[test]
fn seeking_past_a_loop_stays_there() {
    let mut b = B::new();
    let c = b.cue(CueKind::Audio(AudioCue {
        file: "a.wav".into(),
        file_duration: Some(10.0),
        file_rate: Some(SR),
        loops: vec![
            Loop {
                name: "A".into(),
                start: 1.0,
                end: 3.0,
                ..Loop::default()
            },
            Loop {
                name: "B".into(),
                start: 5.0,
                end: 7.0,
                ..Loop::default()
            },
        ],
        ..AudioCue::default()
    }));
    let mut e = b.engine();
    e.command(Command::Go { list: None }).unwrap();
    let sr = u64::from(SR);
    let t0 = e.now();
    e.advance(t0 + sr);
    let pos = |e: &Engine| {
        let a = e
            .snapshot()
            .active
            .iter()
            .find(|a| a.cue == c)
            .cloned()
            .unwrap();
        (a.file_pos.unwrap(), a.looping.map(|l| l.name))
    };
    // Playing in loop A; the editor jumps to 4 s, between the loops.
    e.command(Command::SeekCue { cue: c, time: 4.0 }).unwrap();
    let t1 = e.now();
    e.advance(t1 + sr / 2);
    let (p, looping) = pos(&e);
    assert!((p - 4.5).abs() < 0.01, "at {p}");
    assert_eq!(looping.as_deref(), Some("B"), "loop A is behind it");
    // On into loop B, which repeats: 4 + 3.5 s = 7.5 s -> 5.5 s.
    e.advance(t1 + 7 * sr / 2);
    let (p, _) = pos(&e);
    assert!((p - 5.5).abs() < 0.01, "loop B repeats, at {p}");
    // Past the last loop: plays on to the end.
    e.command(Command::SeekCue { cue: c, time: 8.0 }).unwrap();
    let t2 = e.now();
    e.advance(t2 + sr);
    let (p, looping) = pos(&e);
    assert!((p - 9.0).abs() < 0.01, "at {p}");
    assert_eq!(looping, None);
    // A stopped cue loaded past loop A starts in section B too.
    e.command(Command::StopCue { cue: c }).ok();
    e.advance(e.now() + sr);
    e.command(Command::LoadCue { cue: c, time: 3.5 }).unwrap();
    e.command(Command::SetPlayhead {
        list: None,
        cue: Some(c),
    })
    .unwrap();
    e.command(Command::Go { list: None }).unwrap();
    let t3 = e.now();
    e.advance(t3 + sr);
    let (p, looping) = pos(&e);
    assert!((p - 4.5).abs() < 0.01, "at {p}");
    assert_eq!(looping.as_deref(), Some("B"));
}

#[test]
fn list_group_cues_each_take_their_own_go() {
    let mut b = B::new();
    let first = b.cue(midi(1));
    let k1 = b.child(midi(2));
    let k2 = b.child(midi(3));
    let (k1_id, k2_id) = (k1.id, k2.id);
    let g = b.cue(CueKind::Group(GroupCue {
        mode: GroupMode::List,
        children: vec![k1, k2],
    }));
    let last = b.cue(midi(4));
    let mut e = b.engine();
    let head = |e: &Engine| e.snapshot().lists[0].playhead;
    let fired = |e: &mut Engine| -> Vec<CueId> {
        e.drain_events()
            .iter()
            .filter_map(|ev| match ev.kind {
                EventKind::CueStarted { cue } => Some(cue),
                _ => None,
            })
            .collect()
    };
    assert_eq!(head(&e), Some(first));
    e.command(Command::Go { list: None }).unwrap();
    assert_eq!(fired(&mut e), vec![first]);
    // The playhead steps into the list group: one cue per GO.
    assert_eq!(head(&e), Some(k1_id));
    e.command(Command::Go { list: None }).unwrap();
    assert_eq!(fired(&mut e), vec![k1_id]);
    assert_eq!(head(&e), Some(k2_id));
    e.command(Command::Go { list: None }).unwrap();
    assert_eq!(fired(&mut e), vec![k2_id]);
    assert_eq!(head(&e), Some(last));
    // Previous / setting the playhead on the group lands on its first cue.
    e.command(Command::Previous { list: None }).unwrap();
    assert_eq!(head(&e), Some(k2_id));
    e.command(Command::SetPlayhead {
        list: None,
        cue: Some(g),
    })
    .unwrap();
    assert_eq!(head(&e), Some(k1_id));
    // Firing the group itself starts nothing inside it.
    e.command(Command::StartCue { cue: g }).unwrap();
    assert!(fired(&mut e).iter().all(|c| *c == g));
}

// ---------------------------------------------------------------------------
// Several loops per cue (0.6)
// ---------------------------------------------------------------------------

fn two_loops(f: impl Fn(&mut Loop, usize)) -> CueKind {
    let mut loops = vec![
        Loop {
            name: "Intro".into(),
            start: 2.0,
            end: 4.0,
            ..Loop::default()
        },
        Loop {
            name: "Chorus".into(),
            start: 8.0,
            end: 10.0,
            crossfade: 0.25,
            ..Loop::default()
        },
    ];
    for (i, l) in loops.iter_mut().enumerate() {
        f(l, i);
    }
    CueKind::Audio(AudioCue {
        file: "a.wav".into(),
        file_duration: Some(20.0),
        loops,
        ..AudioCue::default()
    })
}

fn prepared(acts: &[Action]) -> Vec<(VoiceId, sm_core::engine::VoiceSpec)> {
    acts.iter()
        .filter_map(|a| match a {
            Action::PrepareVoice { voice, spec, .. } => Some((*voice, spec.clone())),
            _ => None,
        })
        .collect()
}

#[test]
fn go_releases_one_loop_after_the_other_then_starts_the_next_cue() {
    let sr = u64::from(SR);
    let mut b = B::new();
    let c = b.cue(two_loops(|_, _| {}));
    let next = b.cue(audio(5.0));
    let mut e = b.engine();
    e.command(Command::Go { list: None }).unwrap();
    let acts = e.drain_actions();
    let spec = &prepared(&acts)[0].1;
    // The first stretch: from the start, looping the intro.
    assert_eq!(
        (spec.loop_count, spec.end, spec.loop_from),
        (0, Some(4.0), Some(2.0))
    );
    let t0 = starts(&acts)[0].1;
    e.advance(t0 + 10 * sr);
    let st = e.snapshot().active[0].looping.clone().unwrap();
    assert_eq!((st.name.as_str(), st.index, st.count), ("Intro", 0, 2));
    // The first pass ends at 4 s, then every 2 s: 10 s in, the 5th pass starts.
    assert_eq!(st.pass, 5);
    assert!((st.remaining - 2.0).abs() < 0.01, "{}", st.remaining);

    // GO: releases the intro, starts nothing else.
    e.command(Command::Go { list: None }).unwrap();
    let acts = e.drain_actions();
    assert!(starts(&acts).is_empty(), "GO started something: {acts:?}");
    let (_, spec) = prepared(&acts)[0].clone();
    // The next stretch: from the intro's end on, looping the chorus with its crossfade.
    assert_eq!(
        (spec.loop_count, spec.end, spec.loop_from),
        (0, Some(10.0), Some(8.0))
    );
    assert!((spec.loop_xfade - 0.25).abs() < 1e-9);
    assert!(e.snapshot().active.iter().all(|a| a.cue == c));
    assert!(e.snapshot().active[0].looping.as_ref().unwrap().releasing);
    // Switch at the loop end 12 s in: now in the chorus (8..10, 6 s after the intro's end).
    e.advance(t0 + 13 * sr);
    let st = e.snapshot().active[0].looping.clone().unwrap();
    assert_eq!(
        (st.name.as_str(), st.pass, st.releasing),
        ("Chorus", 1, false)
    );
    let pos = e.snapshot().active[0].file_pos.unwrap();
    assert!((pos - 5.0).abs() < 0.01, "file position {pos}");
    e.advance(t0 + 30 * sr);
    let pos = e.snapshot().active[0].file_pos.unwrap();
    // Chorus reached at 18 s (12 + 6), then passes of 2 s: 30 s = the loop start again.
    assert!((pos - 8.0).abs() < 0.01, "file position {pos}");

    // GO again: the chorus goes; the cue plays on to its end (20 s).
    e.drain_actions();
    e.command(Command::Go { list: None }).unwrap();
    let acts = e.drain_actions();
    assert!(starts(&acts).is_empty(), "{acts:?}");
    assert_eq!(prepared(&acts)[0].1.loop_count, 1);
    e.advance(t0 + 33 * sr);
    let a = &e.snapshot().active[0];
    assert!(a.looping.is_none());
    // Left the chorus at its end 32 s in; 10 s of file after it.
    let d = a.duration.unwrap();
    assert!((d - 42.0).abs() < 0.01, "duration {d}");
    // With no loop left, GO starts the next cue.
    e.command(Command::Go { list: None }).unwrap();
    assert!(e.snapshot().active.iter().any(|a| a.cue == next));
}

#[test]
fn go_does_not_release_a_loop_without_release_on_go() {
    let mut b = B::new();
    b.cue(two_loops(|l, _| l.release_on_go = false));
    let next = b.cue(audio(5.0));
    let mut e = b.engine();
    e.command(Command::Go { list: None }).unwrap();
    e.advance(5 * u64::from(SR));
    e.command(Command::Go { list: None }).unwrap();
    let snap = e.snapshot();
    assert!(snap.active.iter().any(|a| a.cue == next));
    assert!(!snap.active[0].looping.as_ref().unwrap().releasing);
}

#[test]
fn a_loop_with_passes_releases_itself() {
    let sr = u64::from(SR);
    let mut b = B::new();
    b.cue(two_loops(|l, i| {
        if i == 0 {
            l.passes = 3;
        }
    }));
    let mut e = b.engine();
    e.command(Command::Go { list: None }).unwrap();
    let t0 = starts(&e.drain_actions())[0].1;
    // Prepared at once for the end of pass 3: 4 s + 2 x 2 s = 8 s in.
    e.advance(t0 + sr);
    let st = e.snapshot().active[0].looping.clone().unwrap();
    assert_eq!((st.pass, st.passes, st.releasing), (1, 3, false));
    e.advance(t0 + 7 * sr);
    assert_eq!(
        e.snapshot().active[0].looping.as_ref().unwrap().name,
        "Intro"
    );
    e.advance(t0 + 8 * sr + sr / 10);
    assert_eq!(
        e.snapshot().active[0].looping.as_ref().unwrap().name,
        "Chorus"
    );
}

#[test]
fn a_manual_release_comes_before_the_passes() {
    let sr = u64::from(SR);
    let mut b = B::new();
    let c = b.cue(two_loops(|l, i| {
        if i == 0 {
            l.passes = 10;
        }
    }));
    let mut e = b.engine();
    e.command(Command::Go { list: None }).unwrap();
    let t0 = starts(&e.drain_actions())[0].1;
    e.advance(t0 + 5 * sr);
    e.command(Command::ReleaseLoop { cue: c, name: None })
        .unwrap();
    let acts = e.drain_actions();
    // The pass-10 switch is dropped for the earlier one.
    assert!(acts
        .iter()
        .any(|a| matches!(a, Action::DiscardVoice { .. })));
    e.advance(t0 + 8 * sr + sr / 10);
    assert_eq!(
        e.snapshot().active[0].looping.as_ref().unwrap().name,
        "Chorus"
    );
}

#[test]
fn an_immediate_loop_leaves_at_once_with_a_crossfade() {
    let sr = u64::from(SR);
    let mut b = B::new();
    let c = b.cue(two_loops(|l, i| {
        if i == 0 {
            l.immediate = true;
            l.crossfade = 0.5;
        }
    }));
    let mut e = b.engine();
    e.command(Command::Go { list: None }).unwrap();
    let acts = e.drain_actions();
    // The audio after the intro is opened ahead.
    let p = prepared(&acts);
    assert_eq!(p.len(), 2);
    let (spare, spec) = p[1].clone();
    assert_eq!(
        (spec.start, spec.end, spec.loop_from),
        (4.0, Some(10.0), Some(8.0))
    );
    let (first, t0) = starts(&acts)[0];
    e.advance(t0 + 5 * sr + sr / 4);
    let t = e.now();
    e.command(Command::ReleaseLoop { cue: c, name: None })
        .unwrap();
    let acts = e.drain_actions();
    assert_eq!(starts(&acts), vec![(spare, t)]);
    assert!(acts.iter().any(|a| matches!(a,
        Action::StopVoice { voice, at, fade_frames, .. }
            if *voice == first && *at == t && *fade_frames == u64::from(SR) / 2)));
    let a = &e.snapshot().active[0];
    assert_eq!(a.looping.as_ref().unwrap().name, "Chorus");
    // Right after the intro's end in the file.
    assert!((a.file_pos.unwrap() - 4.0).abs() < 0.01);
}

#[test]
fn in_live_songs_do_not_jump_but_loops_still_leave_with_a_fade() {
    let sr = u64::from(SR);
    let mut b = B::new();
    let c = b.cue(two_loops(|l, i| {
        if i == 0 {
            l.immediate = true;
            l.crossfade = 0.0;
        }
    }));
    let mut e = b.engine();
    e.set_live(true);
    e.command(Command::Go { list: None }).unwrap();
    let acts = e.drain_actions();
    let (first, t0) = starts(&acts)[0];
    e.advance(t0 + 5 * sr);
    for jump in [
        Command::SeekCue { cue: c, time: 1.0 },
        Command::JumpToMarker { cue: c, marker: 0 },
        Command::Nudge {
            cue: None,
            seconds: 5.0,
        },
        Command::Again { cue: None },
    ] {
        assert!(e.command(jump).unwrap_err().contains("Live"));
    }
    assert!(e.drain_actions().is_empty());
    // Leaving the loop at once still works, never as a hard cut.
    let t = e.now();
    e.command(Command::ReleaseLoop { cue: c, name: None })
        .unwrap();
    let acts = e.drain_actions();
    assert!(acts.iter().any(|a| matches!(a,
        Action::StopVoice { voice, at, fade_frames, .. }
            if *voice == first && *at == t && *fade_frames == sr / 20)));
    assert_eq!(
        e.snapshot().active[0].looping.as_ref().unwrap().name,
        "Chorus"
    );
}

#[test]
fn a_named_loop_released_ahead_is_skipped() {
    let sr = u64::from(SR);
    let mut b = B::new();
    let c = b.cue(two_loops(|_, _| {}));
    let mut e = b.engine();
    e.command(Command::Go { list: None }).unwrap();
    let t0 = starts(&e.drain_actions())[0].1;
    e.advance(t0 + sr);
    assert!(e
        .command(Command::ReleaseLoop {
            cue: c,
            name: Some("verse".into())
        })
        .is_err());
    // The chorus, before the cue gets there.
    e.command(Command::ReleaseLoop {
        cue: c,
        name: Some("chorus".into()),
    })
    .unwrap();
    assert_eq!(
        e.snapshot().active[0].looping.as_ref().unwrap().name,
        "Intro"
    );
    e.command(Command::ReleaseLoops { name: None }).unwrap();
    // Intro left at 4 s; the chorus plays once (its end 6 s later) and is left too.
    e.advance(t0 + 5 * sr);
    assert_eq!(
        e.snapshot().active[0].looping.as_ref().unwrap().name,
        "Chorus"
    );
    assert!(e.snapshot().active[0].looping.as_ref().unwrap().releasing);
    e.advance(t0 + 11 * sr);
    let a = &e.snapshot().active[0];
    assert!(a.looping.is_none());
    assert!((a.duration.unwrap() - 20.0).abs() < 0.01);
}

#[test]
fn release_loops_by_name_and_control_cue_with_a_loop_name() {
    let sr = u64::from(SR);
    let mut b = B::new();
    let c = b.cue(two_loops(|_, _| {}));
    b.cue(CueKind::Control(ControlCue {
        action: ControlAction::ReleaseLoop,
        target: Some(c),
        loop_name: "Chorus".into(),
        ..ControlCue::default()
    }));
    let mut e = b.engine();
    e.command(Command::Go { list: None }).unwrap();
    e.advance(sr);
    assert!(e
        .command(Command::ReleaseLoops {
            name: Some("Bridge".into())
        })
        .is_err());
    // GO releases the intro (the loop GO releases comes first) ...
    e.command(Command::Go { list: None }).unwrap();
    // ... the next GO fires the control cue: the chorus will be skipped.
    e.command(Command::Go { list: None }).unwrap();
    e.advance(15 * sr);
    let a = e
        .snapshot()
        .active
        .into_iter()
        .find(|a| a.cue == c)
        .unwrap();
    assert!(a.looping.is_none(), "{:?}", a.looping);
}

#[test]
fn loops_are_ordered_and_cannot_overlap() {
    let a = AudioCue {
        file_duration: Some(20.0),
        start: 1.0,
        loops: vec![
            Loop {
                start: 8.0,
                end: 12.0,
                ..Loop::default()
            },
            Loop {
                name: "A".into(),
                start: 0.0,
                end: 3.0,
                ..Loop::default()
            },
            Loop {
                start: 10.0,
                end: 14.0,
                ..Loop::default()
            },
            Loop {
                start: 19.995,
                end: 30.0,
                ..Loop::default()
            },
        ],
        ..AudioCue::default()
    };
    let l = a.active_loops();
    let got: Vec<(&str, f64, f64)> = l
        .iter()
        .map(|l| (l.name.as_str(), l.start, l.end))
        .collect();
    assert_eq!(
        got,
        vec![
            ("A", 1.0, 3.0),
            ("Loop 1", 8.0, 12.0),
            ("Loop 3", 12.0, 14.0)
        ]
    );
    assert_eq!(a.duration(), None);
    let fixed = AudioCue {
        loops: l.into_iter().map(|l| Loop { passes: 2, ..l }).collect(),
        ..a
    };
    // 19 s plus one more pass of each: 2 + 4 + 2.
    assert_eq!(fixed.duration(), Some(27.0));
}

// ---------------------------------------------------------------------------
// Rehearsal
// ---------------------------------------------------------------------------

/// Q1 starts the timecode at 01:00:00:00 and continues 2 s later into the song.
fn rehearsal_show() -> (Engine, CueId, CueId) {
    let mut b = B::new();
    b.0.timecode.rate = FrameRate::F25;
    let tc = b.with(
        CueKind::Timecode(TimecodeCue {
            tc: TcAction::StartFrom {
                from: Timecode::new(1, 0, 0, 0),
            },
        }),
        |c| {
            c.continue_mode = ContinueMode::AutoContinue;
            c.post_wait = 2.0;
        },
    );
    let song = b.with(
        CueKind::Audio(AudioCue {
            file: "song.wav".into(),
            file_duration: Some(300.0),
            start: 1.0,
            markers: vec![
                Marker {
                    name: "Verse".into(),
                    time: 31.0,
                },
                Marker {
                    name: "Bridge".into(),
                    time: 121.0,
                },
            ],
            ..AudioCue::default()
        }),
        |c| c.pre_wait = 0.5,
    );
    (b.engine(), tc, song)
}

fn tc_moves(actions: &[Action]) -> Vec<sm_core::timecode::TcTransport> {
    actions
        .iter()
        .filter_map(|a| match a {
            Action::Timecode(t) => Some(*t),
            _ => None,
        })
        .collect()
}

#[test]
fn the_timecode_of_a_cue_is_worked_out_from_the_show() {
    let (e, tc, song) = rehearsal_show();
    // 01:00:00:00 at the timecode cue's action, the song's action 2.5 s later.
    let hour = 3600 * SR as u64;
    assert_eq!(e.tc_origin(song), Some(hour + 5 * SR as u64 / 2));
    assert_eq!(e.tc_origin(tc), None);
    // A song triggered by timecode: its trigger plus its pre-wait.
    let (e, _, _, late) = tc_show(TcJumpPolicy::Skip);
    assert_eq!(e.tc_origin(late), Some(hour + 30 * SR as u64));
}

#[test]
fn in_rehearsal_the_timecode_follows_a_jump_in_the_song() {
    let (mut e, _, song) = rehearsal_show();
    e.set_rehearsal(true);
    e.advance(1000);
    e.command(Command::Go { list: None }).unwrap();
    e.advance(1000 + 10 * SR as u64);
    assert_eq!(e.snapshot().tc_position, "01:00:10:00");
    e.drain_actions();
    // Jump to the bridge (file 121 s = 120 s into the action): 01:02:02:12.
    e.command(Command::JumpToMarker {
        cue: song,
        marker: 1,
    })
    .unwrap();
    let t = 1000 + 10 * SR as u64;
    e.advance(t);
    let moves = tc_moves(&e.drain_actions());
    assert_eq!(moves.len(), 1, "{moves:?}");
    let want = 3600 * SR as u64 + 5 * SR as u64 / 2 + 120 * SR as u64;
    let m = moves[0];
    let frame_start = m.anchor_frame * 1920;
    assert_eq!(frame_start + (t - m.anchor_sample), want, "sample exact");
    e.advance(t + SR as u64);
    assert_eq!(e.snapshot().tc_position, "01:02:03:12");
    // A pre-roll of 4 s: the verse (30 s in) is jumped to at 26 s.
    let mut show = e.show().clone();
    show.settings.preroll = 4.0;
    e.set_show(show);
    e.drain_actions();
    e.command(Command::JumpToMarker {
        cue: song,
        marker: 0,
    })
    .unwrap();
    e.advance(t + 2 * SR as u64);
    assert_eq!(e.snapshot().tc_position, "01:00:29:12");
}

#[test]
fn without_rehearsal_the_timecode_stays() {
    let (mut e, _, song) = rehearsal_show();
    e.advance(1000);
    e.command(Command::Go { list: None }).unwrap();
    e.advance(1000 + 10 * SR as u64);
    e.drain_actions();
    e.command(Command::JumpToMarker {
        cue: song,
        marker: 1,
    })
    .unwrap();
    e.advance(1000 + 11 * SR as u64);
    assert!(tc_moves(&e.drain_actions()).is_empty());
    assert_eq!(e.snapshot().tc_position, "01:00:11:00");
}

#[test]
fn in_rehearsal_a_song_started_at_a_marker_brings_its_timecode() {
    let (mut e, _, song) = rehearsal_show();
    e.set_rehearsal(true);
    e.advance(1000);
    // Stopped: the marker loads the song and puts the playhead on it.
    e.command(Command::JumpToMarker {
        cue: song,
        marker: 1,
    })
    .unwrap();
    assert_eq!(playhead(&e), Some(song));
    e.command(Command::Go { list: None }).unwrap();
    e.advance(1000 + SR as u64);
    assert_eq!(e.snapshot().tc_position, "01:02:03:12");
    // The song is played on from the start through its timecode cue: the
    // timecode is already right there, so it is not touched.
    let (mut e, _, _) = rehearsal_show();
    e.set_rehearsal(true);
    e.command(Command::Go { list: None }).unwrap();
    e.advance(5 * SR as u64);
    let moves = tc_moves(&e.drain_actions());
    assert_eq!(moves.len(), 1, "only the timecode cue: {moves:?}");
}

#[test]
fn test_lists_are_out_of_reach_in_live() {
    let mut b = B::new();
    let main = b.cue(audio(10.0));
    let id = b.0.alloc_id();
    let tone = b.0.alloc_id();
    b.0.cue_lists.push(CueList {
        id,
        name: "Tests".into(),
        test: true,
        cues: vec![Cue {
            id: tone,
            number: "T1".into(),
            kind: audio(60.0),
            ..Cue::default()
        }],
        ..CueList::default()
    });
    let mut e = b.engine();
    e.command(Command::StartCue { cue: tone }).unwrap();
    e.advance(SR as u64);
    assert!(e.snapshot().active.iter().any(|a| a.cue == tone));
    // Live: the test tone stops, cannot start again, GO goes to the main list.
    e.set_live(true);
    e.advance(2 * SR as u64);
    assert!(!e.snapshot().active.iter().any(|a| a.cue == tone));
    assert!(e.command(Command::StartCue { cue: tone }).is_err());
    assert!(e.command(Command::Go { list: Some(id) }).is_err());
    e.command(Command::Go { list: None }).unwrap();
    e.advance(3 * SR as u64);
    let active: Vec<CueId> = e.snapshot().active.iter().map(|a| a.cue).collect();
    assert_eq!(active, vec![main]);
    // Back in Edit it plays again.
    e.set_live(false);
    e.command(Command::StartCue { cue: tone }).unwrap();
    e.advance(4 * SR as u64);
    assert!(e.snapshot().active.iter().any(|a| a.cue == tone));
}

#[test]
fn rehearsal_controls_nudge_again_and_pause_with_the_timecode() {
    let (mut e, _, song) = rehearsal_show();
    e.set_rehearsal(true);
    let s = SR as u64;
    e.advance(1000);
    e.command(Command::Go { list: None }).unwrap();
    // 10 s after GO the song (action 2.5 s after GO) is 7.5 s in.
    e.advance(1000 + 10 * s);
    assert_eq!(e.rehearsal_cue(), Some(song));
    assert!((e.audio_pos(song).unwrap() - 7.5).abs() < 1e-6);
    // +10 s: the song and the timecode jump together.
    e.command(Command::Nudge {
        cue: None,
        seconds: 10.0,
    })
    .unwrap();
    e.advance(1000 + 11 * s);
    assert!((e.audio_pos(song).unwrap() - 18.5).abs() < 1e-6);
    assert_eq!(e.snapshot().tc_position, "01:00:21:00");
    // -5 s.
    e.command(Command::Nudge {
        cue: None,
        seconds: -5.0,
    })
    .unwrap();
    e.advance(1000 + 12 * s);
    assert!((e.audio_pos(song).unwrap() - 14.5).abs() < 1e-6);
    // Again: back to where it was last jumped to (13.5 s in).
    e.command(Command::Again { cue: None }).unwrap();
    e.advance(1000 + 13 * s);
    assert!((e.audio_pos(song).unwrap() - 14.5).abs() < 1e-6);
    assert_eq!(e.snapshot().tc_position, "01:00:17:00");
    // Pause: the timecode pauses with it, and goes on with it.
    e.command(Command::PauseAll).unwrap();
    e.advance(1000 + 20 * s);
    assert_eq!(e.snapshot().tc_position, "01:00:17:00");
    e.command(Command::ResumeAll).unwrap();
    e.advance(1000 + 21 * s);
    assert_eq!(e.snapshot().tc_position, "01:00:18:00");
    assert!((e.audio_pos(song).unwrap() - 15.5).abs() < 1e-6);
    // Stopped: Again starts it at the last jump.
    e.command(Command::StopAll).unwrap();
    e.advance(1000 + 22 * s);
    e.command(Command::Again { cue: Some(song) }).unwrap();
    e.advance(1000 + 23 * s);
    assert!((e.audio_pos(song).unwrap() - 14.5).abs() < 1e-6);
    assert_eq!(e.snapshot().tc_position, "01:00:17:00");
}

/// Post-wait 6 s on a cue whose loop (file 4-6 s, from 1 s: loop ends at
/// 5, 7, 9, ... s) is released 10.3 s in: without the option the next cue
/// comes 6 s in, with it 1 s after the loop is left (file position 7 s).
#[test]
fn a_post_wait_can_go_back_with_the_loops() {
    for follow in [false, true] {
        let mut b = B::new();
        let c = b.with(vamp_cue(None), |c| {
            c.post_wait = 6.0;
            c.post_wait_loops = follow;
            c.continue_mode = ContinueMode::AutoContinue;
        });
        let d = b.cue(audio(10.0));
        let mut e = b.engine();
        e.command(Command::Go { list: None }).unwrap();
        let (_, t0) = starts(&e.drain_actions())[0];
        let s = u64::from(SR);
        let mut next = None;
        for step in 1..=2000 {
            let t = t0 + step * s / 100;
            e.advance(t);
            if step == 1030 {
                e.command(Command::ReleaseLoop { cue: c, name: None })
                    .unwrap();
            }
            if next.is_none() && e.snapshot().active.iter().any(|a| a.cue == d) {
                next = Some(t);
            }
        }
        let next = next.expect("the next cue started");
        let after = (next - t0) as f64 / f64::from(SR);
        let want = if follow { 12.0 } else { 6.0 };
        assert!((after - want).abs() < 0.02, "{follow}: {after}");
    }
}

fn group(mode: GroupMode, children: Vec<Cue>) -> CueKind {
    CueKind::Group(GroupCue { mode, children })
}

#[test]
fn deleting_a_playing_child_does_not_leave_its_group_waiting_forever() {
    let mut b = B::new();
    let kids = vec![b.child(audio(60.0)), b.child(audio(5.0))];
    let (long, short) = (kids[0].id, kids[1].id);
    let g = b.with(group(GroupMode::Parallel, kids), |c| {
        c.continue_mode = ContinueMode::AutoFollow
    });
    b.cue(midi(9));
    let mut e = b.engine();
    e.command(Command::Go { list: None }).unwrap();
    e.advance(SR as u64);
    e.drain_actions();
    let mut show = e.show().clone();
    if let CueKind::Group(g) = &mut show.cue_mut(g).unwrap().kind {
        g.children.retain(|c| c.id != long);
    }
    e.set_show(show);
    assert!(e.snapshot().active.iter().any(|a| a.cue == short));
    e.advance(6 * SR as u64);
    assert_eq!(midis(&e.drain_actions()), vec![(5 * SR as u64, 9)]);
    assert!(e.snapshot().active.is_empty());
}

#[test]
fn jumping_in_a_song_of_a_playlist_does_not_start_the_next_song() {
    let mut b = B::new();
    let kids = vec![b.child(audio(60.0)), b.child(audio(60.0))];
    let (one, two) = (kids[0].id, kids[1].id);
    let g = b.cue(group(GroupMode::Playlist, kids));
    let mut e = b.engine();
    e.command(Command::Go { list: None }).unwrap();
    e.advance(SR as u64);
    let playing = |e: &Engine| {
        let mut v: Vec<CueId> = e.snapshot().active.iter().map(|a| a.cue).collect();
        v.sort_unstable();
        v
    };
    let mut want = vec![g, one];
    want.sort_unstable();
    for c in [
        Command::SeekCue {
            cue: one,
            time: 30.0,
        },
        Command::Nudge {
            cue: None,
            seconds: 10.0,
        },
        Command::Again { cue: Some(one) },
    ] {
        e.command(c.clone()).unwrap();
        e.advance(e.now() + 100);
        assert_eq!(playing(&e), want, "after {c:?}");
    }
    // It ends 20 s on (Again: 40 s in), and only then the second one plays.
    e.advance(e.now() + 21 * SR as u64);
    assert!(playing(&e).contains(&two) && !playing(&e).contains(&one));
}

#[test]
fn jumping_in_a_paused_song_keeps_it_paused() {
    let (mut e, _, song) = rehearsal_show();
    e.set_rehearsal(true);
    let s = SR as u64;
    e.command(Command::Go { list: None }).unwrap();
    e.advance(10 * s);
    e.command(Command::PauseAll).unwrap();
    e.drain_actions();
    for _ in 0..2 {
        e.command(Command::Nudge {
            cue: None,
            seconds: 10.0,
        })
        .unwrap();
        e.advance(e.now() + 5 * s);
    }
    assert!((e.audio_pos(song).unwrap() - 27.5).abs() < 1e-3);
    let snap = e.snapshot();
    assert!(snap.paused_all && snap.active.iter().all(|a| a.paused));
    assert!(!snap.tc.running, "the timecode waits with it");
    assert_eq!(snap.tc_position, "01:00:30:00");
    e.command(Command::TogglePause).unwrap();
    e.advance(e.now() + s);
    assert!((e.audio_pos(song).unwrap() - 28.5).abs() < 1e-3);
    assert_eq!(e.snapshot().tc_position, "01:00:31:00");
    // "Again" plays, and the pause button knows.
    e.command(Command::PauseAll).unwrap();
    e.command(Command::Again { cue: None }).unwrap();
    assert!(!e.snapshot().paused_all && !e.snapshot().active[0].paused);
}

#[test]
fn a_playlist_entered_later_plays_the_song_that_would_be_on() {
    let mut b = B::new();
    let kids = vec![
        b.child(audio(60.0)),
        b.child(audio(60.0)),
        b.child(audio(60.0)),
    ];
    let two = kids[1].id;
    let g = b.cue(group(GroupMode::Playlist, kids));
    let mut e = b.engine();
    e.command(Command::LoadCue { cue: g, time: 90.0 }).unwrap();
    e.command(Command::Go { list: None }).unwrap();
    e.advance(SR as u64);
    let song = e
        .snapshot()
        .active
        .iter()
        .find(|a| a.cue != g)
        .cloned()
        .unwrap();
    assert_eq!(song.cue, two);
    assert!((song.elapsed - 31.0).abs() < 0.01, "{}", song.elapsed);
}

#[test]
fn a_changed_cue_loses_its_old_error() {
    let mut b = B::new();
    let c = b.cue(CueKind::Audio(AudioCue::default()));
    let other = b.cue(CueKind::Audio(AudioCue::default()));
    let mut e = b.engine();
    e.command(Command::StartCue { cue: c }).unwrap();
    e.command(Command::StartCue { cue: other }).unwrap();
    assert_eq!(e.snapshot().errors.len(), 2);
    let mut show = e.show().clone();
    show.cue_mut(c).unwrap().kind = audio(3.0);
    e.set_show(show);
    assert_eq!(
        e.snapshot().errors.keys().copied().collect::<Vec<_>>(),
        vec![other]
    );
}

#[test]
fn absurd_times_do_not_overflow() {
    let mut b = B::new();
    b.with(audio(1.0), |c| {
        c.pre_wait = 1e300;
        c.post_wait = 1e300;
        c.continue_mode = ContinueMode::AutoContinue;
    });
    b.cue(midi(1));
    let mut e = b.engine();
    e.command(Command::Go { list: None }).unwrap();
    e.advance(SR as u64);
    assert_eq!(e.snapshot().active.len(), 1);
}

#[test]
fn an_endless_chain_without_time_is_ended_and_the_song_plays_on() {
    let mut b = B::new();
    let song = b.cue(audio(100.0));
    let first = b.with(CueKind::Memo, |c| {
        c.continue_mode = ContinueMode::AutoContinue
    });
    b.cue(CueKind::Control(ControlCue {
        action: ControlAction::Start,
        target: Some(first),
        ..ControlCue::default()
    }));
    let mut e = b.engine();
    e.command(Command::Go { list: None }).unwrap();
    e.command(Command::Go { list: None }).unwrap();
    e.advance(100);
    e.drain_events();
    e.advance(SR as u64);
    assert!(e.drain_events().is_empty(), "the loop is over");
    let on: Vec<CueId> = e.snapshot().active.iter().map(|a| a.cue).collect();
    assert_eq!(on, vec![song]);
}

#[test]
fn a_reopened_audio_output_keeps_the_place_in_the_show() {
    let mut b = B::new();
    b.0.timecode.mode = TcMode::Freerun;
    b.cue(audio(10.0));
    let second = b.cue(audio(10.0));
    let mut e = b.engine();
    e.command(Command::SetMaster { db: -10.0 }).unwrap();
    e.command(Command::TcStart { from: None }).unwrap();
    e.command(Command::Go { list: None }).unwrap();
    e.advance(20 * SR as u64);
    let before = e.snapshot();
    e.command(Command::StopAll).unwrap();
    e.drain_actions();
    e.audio_reopened(44_100);
    let after = e.snapshot();
    assert_eq!(playhead(&e), Some(second));
    assert_eq!(after.master_db, -10.0);
    assert_eq!(after.tc_position, before.tc_position);
    assert!((after.show_elapsed.unwrap() - before.show_elapsed.unwrap()).abs() < 0.01);
    let acts = e.drain_actions();
    // The new mixer is told everything it does not know.
    assert!(acts
        .iter()
        .any(|a| matches!(a, Action::MasterGain { gain, .. } if (gain - 0.316).abs() < 0.01)));
    assert!(acts
        .iter()
        .any(|a| matches!(a, Action::Timecode(t) if t.running)));
    let ready = prepared(&acts);
    assert_eq!(ready.len(), 1, "the next cue is opened again");
    e.command(Command::Go { list: None }).unwrap();
    assert_eq!(starts(&e.drain_actions())[0].0, ready[0].0);
}

/// The level a voice plays after the last of its fades has run out, as the mixer sees it.
fn level_after(actions: &[Action], voice: VoiceId) -> Option<f32> {
    actions
        .iter()
        .filter_map(|a| match a {
            Action::FadeVoice {
                voice: v,
                master: Some(m),
                ..
            } if *v == voice => Some(*m),
            _ => None,
        })
        .next_back()
}

fn faded_song(duration: f64, stop: bool) -> (Engine, CueId) {
    let mut b = B::new();
    let a = b.cue(audio(60.0));
    b.cue(CueKind::Fade(FadeCue {
        target: Some(a),
        duration,
        gain_db: Some(-20.0),
        curve: Curve::Linear,
        stop_target: stop,
        ..FadeCue::default()
    }));
    let mut e = b.engine();
    e.set_rehearsal(true);
    e.command(Command::Go { list: None }).unwrap();
    e.advance(10 * u64::from(SR));
    e.command(Command::Go { list: None }).unwrap();
    (e, a)
}

#[test]
fn a_jump_keeps_the_level_a_fade_cue_set() {
    let sr = u64::from(SR);
    let (mut e, a) = faded_song(2.0, false);
    e.advance(20 * sr);
    e.drain_actions();
    for cmd in [
        Command::Nudge {
            cue: None,
            seconds: -10.0,
        },
        Command::Nudge {
            cue: None,
            seconds: 5.0,
        },
        Command::SeekCue { cue: a, time: 3.0 },
        Command::Again { cue: None },
    ] {
        e.command(cmd.clone()).unwrap();
        let acts = e.drain_actions();
        let (voice, _) = starts(&acts)[0];
        // Set before the voice starts, so nothing is heard at the old level.
        let fade = acts
            .iter()
            .position(|x| matches!(x, Action::FadeVoice { voice: v, frames: 0, .. } if *v == voice))
            .unwrap_or_else(|| panic!("{cmd:?}: no level for the new voice"));
        let start = acts
            .iter()
            .position(|x| matches!(x, Action::StartVoice { voice: v, .. } if *v == voice))
            .unwrap();
        assert!(fade < start);
        assert!((level_after(&acts, voice).unwrap() - 0.1).abs() < 1e-4);
    }
    // From the start the song plays as if it had been started anew.
    e.command(Command::SeekCue { cue: a, time: 0.0 }).unwrap();
    let acts = e.drain_actions();
    assert_eq!(level_after(&acts, starts(&acts)[0].0), None);
}

#[test]
fn a_jump_during_a_fade_lets_the_fade_go_on() {
    let sr = u64::from(SR);
    let (mut e, _) = faded_song(4.0, true);
    e.advance(11 * sr);
    e.drain_actions();
    e.command(Command::Nudge {
        cue: None,
        seconds: 5.0,
    })
    .unwrap();
    let acts = e.drain_actions();
    let (voice, _) = starts(&acts)[0];
    let fades: Vec<(u64, f32)> = acts
        .iter()
        .filter_map(|x| match x {
            Action::FadeVoice {
                voice: v,
                frames,
                master: Some(m),
                ..
            } if *v == voice => Some((*frames, *m)),
            _ => None,
        })
        .collect();
    // A quarter of the way from 1.0 to 0.1, then the other three seconds.
    assert_eq!(fades.len(), 2);
    assert!((fades[0].1 - 0.775).abs() < 1e-3, "{fades:?}");
    assert_eq!(fades[1].0, 3 * sr);
    assert!((fades[1].1 - 0.1).abs() < 1e-4);
    // And the fade cue still stops the song at its end.
    e.advance(14 * sr);
    assert!(e
        .drain_actions()
        .iter()
        .any(|x| matches!(x, Action::StopVoice { voice: v, .. } if *v == voice)));
}

#[test]
fn a_jump_keeps_faded_routing_and_a_pause() {
    let sr = u64::from(SR);
    let mut b = B::new();
    let a = b.cue(audio(60.0));
    b.cue(CueKind::Fade(FadeCue {
        target: Some(a),
        duration: 1.0,
        gain_db: None,
        crosspoints: vec![Crosspoint {
            src: 0,
            out: 1,
            db: -6.0,
        }],
        stop_target: false,
        ..FadeCue::default()
    }));
    let mut e = b.engine();
    e.command(Command::Go { list: None }).unwrap();
    e.advance(sr);
    e.command(Command::Go { list: None }).unwrap();
    e.advance(5 * sr);
    e.command(Command::PauseCue { cue: a }).unwrap();
    e.drain_actions();
    e.command(Command::SeekCue { cue: a, time: 30.0 }).unwrap();
    let acts = e.drain_actions();
    let (voice, _) = starts(&acts)[0];
    assert!(acts.iter().any(|x| matches!(x,
        Action::FadeVoice { voice: v, frames: 0, master: None, crosspoints, .. }
            if *v == voice && crosspoints.len() == 1
                && crosspoints[0].0 == 0 && crosspoints[0].1 == 1
                && (crosspoints[0].2 - 0.501).abs() < 0.01)));
    assert!(e.snapshot().active.iter().any(|c| c.cue == a && c.paused));
}

/// A fade during a loop holds when the loop is left: the audio after it is a new voice.
#[test]
fn a_fade_in_a_loop_holds_after_the_loop() {
    let sr = u64::from(SR);
    let mut b = B::new();
    let c = b.cue(two_loops(|l, i| {
        if i == 0 {
            l.immediate = true;
            // The GO is for the fade cue.
            l.release_on_go = false;
            l.crossfade = 0.5;
        }
    }));
    b.cue(CueKind::Fade(FadeCue {
        target: Some(c),
        duration: 0.5,
        gain_db: Some(-20.0),
        stop_target: false,
        ..FadeCue::default()
    }));
    let mut e = b.engine();
    e.command(Command::Go { list: None }).unwrap();
    e.advance(sr);
    e.command(Command::Go { list: None }).unwrap();
    e.advance(5 * sr + sr / 4);
    e.drain_actions();
    e.command(Command::ReleaseLoop { cue: c, name: None })
        .unwrap();
    let acts = e.drain_actions();
    let (voice, _) = starts(&acts)[0];
    assert!((level_after(&acts, voice).unwrap() - 0.1).abs() < 1e-4);
}

/// A light test run by timecode: its timecode does not run on into the show, the show's does.
#[test]
fn timecode_of_a_test_list_stops_with_live() {
    let run = |test: bool| {
        let mut b = B::new();
        let mut cue = b.child(CueKind::Timecode(TimecodeCue {
            tc: TcAction::StartFrom {
                from: Timecode::new(20, 0, 0, 0),
            },
        }));
        cue.name = "Test run".into();
        let id = cue.id;
        let list = b.0.alloc_id();
        b.0.cue_lists.push(CueList {
            id: list,
            test,
            light: test,
            cues: vec![cue],
            ..CueList::default()
        });
        let mut e = b.engine();
        e.command(Command::StartCue { cue: id }).unwrap();
        e.advance(u64::from(SR));
        assert!(e.snapshot().tc.running);
        e.set_live(true);
        (
            e.snapshot().tc.running,
            e.command(Command::StartCue { cue: id }).is_err(),
        )
    };
    assert_eq!(run(true), (false, true));
    assert!(run(false).0);
}

/// The timecode test sends timecode but fires nothing, and the timecode is back where it was.
#[test]
fn the_timecode_test_starts_no_cues() {
    let mut b = B::new();
    let mut memo = b.child(CueKind::Memo);
    memo.tc_trigger = Some(Timecode::new(23, 50, 1, 0));
    b.0.cue_lists[0].cues.push(memo);
    let mut e = b.engine();
    assert!(e.start_tc_test().is_err(), "only in Rehearsal");
    e.set_rehearsal(true);
    let before = e.snapshot().tc_position;
    e.drain_events();
    e.start_tc_test().unwrap();
    e.advance(3 * u64::from(SR));
    assert!(e.snapshot().tc.running);
    assert!(e.snapshot().tc_position.starts_with("23:50:03"));
    assert!(!e
        .drain_events()
        .iter()
        .any(|x| matches!(x.kind, EventKind::CueStarted { .. })));
    // Stop ends the test, not the show's timecode.
    e.command(Command::TcStop).unwrap();
    assert!(!e.tc_test() && !e.snapshot().tc.running);
    assert_eq!(e.snapshot().tc_position, before);
    // A real start in between wins; Live ends a test.
    e.start_tc_test().unwrap();
    e.command(Command::TcStart { from: None }).unwrap();
    assert!(!e.tc_test() && e.snapshot().tc.running);
    assert!(e.start_tc_test().is_err(), "never into running timecode");
    e.command(Command::TcStop).unwrap();
    e.start_tc_test().unwrap();
    e.set_live(true);
    assert!(!e.tc_test() && !e.snapshot().tc.running);
}

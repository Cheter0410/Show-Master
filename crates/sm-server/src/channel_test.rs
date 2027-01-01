//! Makes the channel test on a thread of its own: speech takes a moment the
//! first time, and the engine thread never waits for it.

use crate::{recorded, speech};
use sm_core::channel_test::{Part, SUB_TEXT};
use sm_io::channel_test::{beeps, ready_speech, ChannelTest};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::Arc;

/// The test and what to log about it.
type Made = (ChannelTest, Vec<String>);

pub struct Maker {
    /// Where the speech is kept, for every show; `None` = beeps instead.
    dir: Option<PathBuf>,
    job: Option<Receiver<Made>>,
}

impl Maker {
    pub fn new(dir: Option<PathBuf>) -> Self {
        Self { dir, job: None }
    }

    /// All of `parts`, or only the one with index `only`, over and over.
    pub fn start(&mut self, parts: Vec<Part>, only: Option<usize>, sample_rate: u32) {
        let (tx, rx) = mpsc::channel();
        let dir = self.dir.clone();
        let spawned = std::thread::Builder::new()
            .name("sm-channel-test".into())
            .spawn(move || {
                let _ = tx.send(make(dir.as_deref(), &parts, only, sample_rate));
            });
        match spawned {
            Ok(_) => self.job = Some(rx),
            Err(e) => tracing::error!("cannot start the channel test thread: {e}"),
        }
    }

    pub fn busy(&self) -> bool {
        self.job.is_some()
    }

    /// What is being made is not wanted any more.
    pub fn cancel(&mut self) {
        self.job = None;
    }

    pub fn poll(&mut self) -> Option<Made> {
        match self.job.as_ref()?.try_recv() {
            Ok(made) => {
                self.job = None;
                Some(made)
            }
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                self.job = None;
                None
            }
        }
    }
}

fn make(dir: Option<&Path>, parts: &[Part], only: Option<usize>, sample_rate: u32) -> Made {
    let mut problem = None;
    let mut say = |text: &str| -> Option<Arc<[f32]>> {
        if let Some(a) = recorded::clip(text, sample_rate).and_then(ready_speech) {
            return Some(a);
        }
        if problem.is_some() {
            return None; // One failed: the others would as well.
        }
        let r = dir
            .ok_or_else(|| "no folder for the speech".to_string())
            .and_then(|d| speech::clip(d, text, sample_rate))
            .and_then(|a| ready_speech(a).ok_or_else(|| "the speech is silent".into()));
        r.map_err(|e| problem = Some(e)).ok()
    };
    let names = parts
        .iter()
        .enumerate()
        .filter(|(i, _)| only.is_none_or(|o| o == *i))
        .map(|(i, p)| say(&p.name).unwrap_or_else(|| beeps(sample_rate, (i + 1).min(8))))
        .collect::<Vec<_>>();
    let test = match (only.and_then(|i| Some((i, parts.get(i)?))), names.first()) {
        (Some((i, part)), Some(name)) => ChannelTest::repeat(i, part, name, sample_rate),
        _ => {
            let sub = say(SUB_TEXT).unwrap_or_else(|| beeps(sample_rate, 1));
            ChannelTest::new(parts, &names, &sub, sample_rate)
        }
    };
    let notes = problem
        .map(|e| format!("Output test: beeps instead of the spoken names ({e})"))
        .into_iter()
        .collect();
    (test, notes)
}

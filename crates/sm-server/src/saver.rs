//! Writes show files on a thread of its own. Saving flushes the file to the disk, which can take
//! long (USB stick, network drive, busy disk); the engine thread must not wait for it while cues
//! are due. One worker, so the order of the jobs is kept.

use sm_core::model::Show;
use sm_core::showfile;
use std::path::PathBuf;
use std::sync::mpsc;
use std::sync::Arc;

pub struct Job {
    pub show: Arc<Show>,
    pub path: PathBuf,
    /// The autosave next to the show file, not the file itself.
    pub auto: bool,
}

pub type Done = (Job, Result<(), String>);

pub struct Saver {
    jobs: Option<mpsc::Sender<Job>>,
    done_tx: mpsc::Sender<Done>,
    done: mpsc::Receiver<Done>,
    /// Finished, not polled yet.
    ready: Vec<Done>,
    /// Submitted and not finished.
    open: usize,
}

fn write(job: Job) -> Done {
    let r = if job.auto {
        showfile::autosave(&job.show, &job.path)
    } else {
        showfile::save(&job.show, &job.path)
    };
    (job, r.map_err(|e| e.to_string()))
}

impl Saver {
    pub fn new() -> Self {
        let (jobs, rx) = mpsc::channel::<Job>();
        let (done_tx, done) = mpsc::channel();
        let tx = done_tx.clone();
        let thread = std::thread::Builder::new()
            .name("sm-save".into())
            .spawn(move || {
                for job in rx {
                    if tx.send(write(job)).is_err() {
                        return;
                    }
                }
            });
        if let Err(e) = &thread {
            tracing::error!("cannot start the save thread: {e}");
        }
        Self {
            jobs: thread.is_ok().then_some(jobs),
            done_tx,
            done,
            ready: Vec::new(),
            open: 0,
        }
    }

    pub fn submit(&mut self, job: Job) {
        self.open += 1;
        let job = match &self.jobs {
            Some(tx) => match tx.send(job) {
                Ok(()) => return,
                Err(e) => e.0,
            },
            None => job,
        };
        // No thread (should not happen): write it here.
        let _ = self.done_tx.send(write(job));
    }

    pub fn busy(&self) -> bool {
        self.open > 0
    }

    pub fn poll(&mut self) -> Vec<Done> {
        let mut out = std::mem::take(&mut self.ready);
        for d in self.done.try_iter() {
            self.open = self.open.saturating_sub(1);
            out.push(d);
        }
        out
    }

    /// Wait until everything submitted is written.
    pub fn wait(&mut self) {
        while self.open > 0 {
            match self.done.recv() {
                Ok(d) => {
                    self.open -= 1;
                    self.ready.push(d);
                }
                Err(_) => return,
            }
        }
    }
}

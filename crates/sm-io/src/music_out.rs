//! Runs music cues: each one is an AppleScript for Apple Music or Spotify,
//! started with `osascript` when it is due. A fade runs inside the script,
//! so a script may take seconds; a newer cue for the same app ends the one
//! still running (the last cue wins, two fades never fight). Nothing here
//! waits on the show: scripts run as their own processes, watched by short
//! threads. macOS only; elsewhere the cue is logged as not possible.

use std::collections::HashMap;
use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Longest a script may run beyond its fade (the app may hang or ask something).
const GRACE: Duration = Duration::from_secs(20);

struct Job {
    due: Instant,
    app: String,
    script: String,
    summary: String,
    limit: Duration,
}

struct Running {
    generation: u64,
    child: Child,
    started: Instant,
    limit: Duration,
    summary: String,
}

type Log = Arc<Mutex<Vec<String>>>;
type Procs = Arc<Mutex<HashMap<String, Running>>>;

pub struct MusicOut {
    tx: mpsc::Sender<Job>,
    log: Log,
    muted: bool,
}

impl Default for MusicOut {
    fn default() -> Self {
        Self::new()
    }
}

fn push_log(log: &Log, msg: String) {
    if let Ok(mut l) = log.lock() {
        if l.len() < 64 {
            l.push(msg);
        }
    }
}

impl MusicOut {
    pub fn new() -> Self {
        Self::with_program("osascript")
    }

    /// With another program in place of `osascript` (tests).
    fn with_program(program: &'static str) -> Self {
        let (tx, rx) = mpsc::channel::<Job>();
        let log: Log = Arc::new(Mutex::new(Vec::new()));
        let l = log.clone();
        let _ = std::thread::Builder::new()
            .name("sm-music".into())
            .spawn(move || run(rx, l, program));
        Self {
            tx,
            log,
            muted: false,
        }
    }

    /// Backup computer in standby: music cues are dropped.
    pub fn set_muted(&mut self, muted: bool) {
        self.muted = muted;
    }

    /// Run `script` for `app` at `due`. `fade` is how long the script is
    /// expected to take.
    pub fn send_at(
        &self,
        due: Instant,
        app: String,
        script: String,
        summary: String,
        fade: Duration,
    ) {
        if self.muted {
            return;
        }
        if !cfg!(target_os = "macos") && !cfg!(test) {
            push_log(
                &self.log,
                format!("Music cue {summary}: only possible on a Mac"),
            );
            return;
        }
        let _ = self.tx.send(Job {
            due,
            app,
            script,
            summary,
            limit: fade + GRACE,
        });
    }

    /// Failures since the last call (successes only go to the log file).
    pub fn take_errors(&self) -> Vec<String> {
        self.log
            .lock()
            .map(|mut l| std::mem::take(&mut *l))
            .unwrap_or_default()
    }
}

fn run(rx: mpsc::Receiver<Job>, log: Log, program: &'static str) {
    let procs: Procs = Arc::new(Mutex::new(HashMap::new()));
    let mut generation = 0u64;
    let mut queue: Vec<Job> = Vec::new();
    loop {
        let now = Instant::now();
        let (due, later): (Vec<Job>, Vec<Job>) = queue.drain(..).partition(|j| j.due <= now);
        queue = later;
        for job in due {
            generation += 1;
            start(&procs, &log, program, job, generation);
        }
        let wait = queue
            .iter()
            .map(|j| j.due.saturating_duration_since(Instant::now()))
            .min()
            .unwrap_or(Duration::from_millis(500));
        match rx.recv_timeout(wait) {
            Ok(job) => queue.push(job),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

fn start(procs: &Procs, log: &Log, program: &'static str, job: Job, generation: u64) {
    let Ok(mut map) = procs.lock() else { return };
    // The last cue for an app wins: end a fade that is still running.
    if let Some(mut old) = map.remove(&job.app) {
        let _ = old.child.kill();
        let _ = old.child.wait();
        tracing::info!("Music cue {} replaced by {}", old.summary, job.summary);
    }
    let child = Command::new(program)
        .arg("-e")
        .arg(&job.script)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn();
    let child = match child {
        Ok(c) => c,
        Err(e) => {
            push_log(
                log,
                format!("Music cue {} failed: {program}: {e}", job.summary),
            );
            return;
        }
    };
    map.insert(
        job.app.clone(),
        Running {
            generation,
            child,
            started: Instant::now(),
            limit: job.limit,
            summary: job.summary,
        },
    );
    drop(map);
    let (procs, log, app) = (procs.clone(), log.clone(), job.app);
    let _ = std::thread::Builder::new()
        .name("sm-music-watch".into())
        .spawn(move || watch(&procs, &log, &app, generation));
}

/// Wait for one script; report how it ended. Stops quietly when a newer cue replaced it.
fn watch(procs: &Procs, log: &Log, app: &str, generation: u64) {
    loop {
        std::thread::sleep(Duration::from_millis(50));
        let Ok(mut map) = procs.lock() else { return };
        let Some(r) = map.get_mut(app).filter(|r| r.generation == generation) else {
            return;
        };
        match r.child.try_wait() {
            Ok(None) if r.started.elapsed() < r.limit => continue,
            Ok(None) => {
                let _ = r.child.kill();
                let _ = r.child.wait();
                push_log(
                    log,
                    format!(
                        "Music cue {}: {app} did not answer, stopped waiting",
                        r.summary
                    ),
                );
            }
            Ok(Some(status)) if status.success() => {
                tracing::info!("Music cue {}: done", r.summary);
            }
            Ok(Some(_)) => {
                let mut err = String::new();
                if let Some(mut e) = r.child.stderr.take() {
                    let _ = e.read_to_string(&mut err);
                }
                push_log(
                    log,
                    format!("Music cue {} failed: {}", r.summary, explain(&err)),
                );
            }
            Err(e) => push_log(log, format!("Music cue {} failed: {e}", r.summary)),
        }
        map.remove(app);
        return;
    }
}

/// osascript's error in words for the operator.
fn explain(stderr: &str) -> String {
    let line = stderr
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("");
    if line.contains("-1743") || line.contains("Not authorized") || line.contains("not allowed") {
        return "macOS does not let Show Master control the app yet: System Settings > Privacy & Security > Automation, allow it for Show Master".into();
    }
    if line.contains("-1728")
        || line.contains("Can’t get playlist")
        || line.contains("Can't get playlist")
    {
        return "no playlist with that name in Apple Music".into();
    }
    if line.contains("-600") || line.contains("isn’t running") || line.contains("isn't running") {
        return "the app is not running".into();
    }
    if line.contains("-2700")
        || line.contains("Can’t get application")
        || line.contains("Can't get application")
    {
        return "the app is not installed".into();
    }
    if line.is_empty() {
        "no message".into()
    } else {
        line.to_string()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn wait_for(out: &MusicOut, n: usize) -> Vec<String> {
        let mut got = Vec::new();
        for _ in 0..100 {
            got.extend(out.take_errors());
            if got.len() >= n {
                break;
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        got
    }

    #[test]
    #[cfg(unix)]
    fn runs_on_time_reports_failures_and_replaces_a_running_script() {
        // `sh -e <script>`: -e makes the shell stop on errors, the "script" is a file path.
        let dir = std::env::temp_dir().join(format!("sm-music-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mark = dir.join("ran");
        let ok = dir.join("ok.sh");
        std::fs::write(&ok, format!("touch {}\n", mark.display())).unwrap();
        let bad = dir.join("bad.sh");
        std::fs::write(
            &bad,
            "echo 'execution error: Not authorized to send Apple events (-1743)' >&2\nexit 1\n",
        )
        .unwrap();
        let slow = dir.join("slow.sh");
        std::fs::write(&slow, format!("sleep 5\ntouch {}.slow\n", mark.display())).unwrap();

        let out = MusicOut::with_program("sh");
        let at = Instant::now() + Duration::from_millis(150);
        out.send_at(
            at,
            "Music".into(),
            ok.display().to_string(),
            "ok".into(),
            Duration::ZERO,
        );
        std::thread::sleep(Duration::from_millis(60));
        assert!(!mark.exists(), "ran before it was due");
        std::thread::sleep(Duration::from_millis(400));
        assert!(mark.exists());

        out.send_at(
            Instant::now(),
            "Spotify".into(),
            bad.display().to_string(),
            "bad".into(),
            Duration::ZERO,
        );
        let errs = wait_for(&out, 1);
        assert_eq!(errs.len(), 1);
        assert!(errs[0].contains("Automation"), "{errs:?}");

        // A slow script is ended by the next cue for the same app, without an error.
        out.send_at(
            Instant::now(),
            "Music".into(),
            slow.display().to_string(),
            "slow".into(),
            Duration::from_secs(5),
        );
        std::thread::sleep(Duration::from_millis(200));
        out.send_at(
            Instant::now(),
            "Music".into(),
            ok.display().to_string(),
            "ok2".into(),
            Duration::ZERO,
        );
        std::thread::sleep(Duration::from_millis(500));
        assert!(out.take_errors().is_empty());
        assert!(!dir.join("ran.slow").exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn muted_drops_cues() {
        let mut out = MusicOut::with_program("definitely-not-a-program");
        out.set_muted(true);
        out.send_at(
            Instant::now(),
            "Music".into(),
            String::new(),
            "x".into(),
            Duration::ZERO,
        );
        std::thread::sleep(Duration::from_millis(200));
        assert!(out.take_errors().is_empty());
        out.set_muted(false);
        out.send_at(
            Instant::now(),
            "Music".into(),
            String::new(),
            "x".into(),
            Duration::ZERO,
        );
        assert!(wait_for(&out, 1)[0].contains("failed"));
    }

    #[test]
    fn explains_common_errors() {
        assert!(explain(
            "0:5: execution error: Music got an error: Can’t get playlist \"X\". (-1728)"
        )
        .contains("no playlist"));
        assert!(
            explain("execution error: Not authorized to send Apple events to Music. (-1743)")
                .contains("Automation")
        );
        assert_eq!(explain("something else"), "something else");
    }
}

//! Pulse (the suite's network monitor) as a notice in Show Master: asks
//! Pulse's read-only status page (`GET /api/status`, TCP 7470) every two
//! seconds and puts its light and problems into the state document.
//!
//! * Per machine (`pulse.json` next to the other settings), off by default.
//! * Read only, on a thread of its own with short timeouts: the engine thread
//!   only copies the last result. Nothing Pulse says can start or stop a cue.
//! * A Pulse that stops answering is reported too, after [`LOST_AFTER`]
//!   failed tries in a row.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::path::PathBuf;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Port of Pulse's status page.
pub const PORT: u16 = 7470;
const EVERY: Duration = Duration::from_secs(2);
const TIMEOUT: Duration = Duration::from_millis(1500);
/// Failed tries in a row before Pulse counts as lost.
const LOST_AFTER: u32 = 3;
/// Largest answer read.
const MAX_ANSWER: u64 = 1024 * 1024;
/// Problems kept (the notice shows only a few).
const MAX_PROBLEMS: usize = 20;

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(default)]
pub struct PulseConfig {
    pub enabled: bool,
    /// `host` or `host:port`; empty = this computer.
    pub address: String,
}

/// One device Pulse is not happy with.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Problem {
    pub name: String,
    pub area: String,
    pub cause: String,
    /// "down" (red) or "warn" (yellow): what it does to Pulse's light.
    pub light: String,
    pub since: u64,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Status {
    connected: bool,
    /// It answered before and does not any more.
    lost: bool,
    light: String,
    profile: String,
    problems: Vec<Problem>,
    error: Option<String>,
}

pub struct PulseWatch {
    file: Option<PathBuf>,
    config: PulseConfig,
    status: Arc<Mutex<Status>>,
    /// Dropping it ends the thread.
    stop: Option<mpsc::Sender<()>>,
    /// Red problems the event log already has.
    logged: Vec<String>,
    logged_lost: bool,
}

impl PulseWatch {
    pub fn load(file: Option<PathBuf>) -> Self {
        let config = file
            .as_ref()
            .and_then(|f| std::fs::read_to_string(f).ok())
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        let mut w = Self {
            file,
            config: PulseConfig::default(),
            status: Arc::default(),
            stop: None,
            logged: Vec::new(),
            logged_lost: false,
        };
        w.apply(config);
        w
    }

    /// Change the configuration (saved) and start over.
    pub fn set(&mut self, config: PulseConfig) -> Result<(), String> {
        self.apply(config);
        if let Some(file) = &self.file {
            if let Some(dir) = file.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let text = serde_json::to_string_pretty(&self.config).map_err(|e| e.to_string())?;
            std::fs::write(file, text).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    fn apply(&mut self, config: PulseConfig) {
        self.stop = None;
        // A status of its own per thread: a late answer of the old one goes nowhere.
        self.status = Arc::default();
        self.logged.clear();
        self.logged_lost = false;
        if config.enabled {
            let (tx, rx) = mpsc::channel();
            let (address, status) = (config.address.clone(), self.status.clone());
            let _ = std::thread::Builder::new()
                .name("sm-pulse".into())
                .spawn(move || watch(&rx, &address, &status));
            self.stop = Some(tx);
        }
        self.config = config;
    }

    /// Lines for the event log: red problems that are new or over since the
    /// last call, and Pulse itself being lost or back.
    pub fn news(&mut self) -> Vec<(&'static str, String)> {
        let s = self.status.lock().map(|s| s.clone()).unwrap_or_default();
        let mut out = Vec::new();
        if s.lost != self.logged_lost {
            self.logged_lost = s.lost;
            out.push(if s.lost {
                ("warn", "Pulse does not answer any more".to_string())
            } else {
                ("info", "Pulse answers again".to_string())
            });
        }
        // While Pulse is silent nothing is known: keep what was said.
        if s.connected {
            let red: Vec<Problem> = s
                .problems
                .into_iter()
                .filter(|p| p.light == "down")
                .collect();
            for p in &red {
                if !self.logged.contains(&p.name) {
                    out.push(("error", format!("Pulse: {} - {}", p.name, p.cause)));
                }
            }
            for name in &self.logged {
                if !red.iter().any(|p| p.name == *name) {
                    out.push(("info", format!("Pulse: {name} - over")));
                }
            }
            self.logged = red.into_iter().map(|p| p.name).collect();
        }
        out
    }

    /// For the state document (`pulse`).
    pub fn json(&self) -> Value {
        let s = self.status.lock().map(|s| s.clone()).unwrap_or_default();
        json!({
            "enabled": self.config.enabled,
            "address": self.config.address,
            "connected": s.connected,
            "lost": s.lost,
            "light": s.light,
            "profile": s.profile,
            "problems": s.problems,
            "error": s.error,
        })
    }
}

fn watch(stop: &mpsc::Receiver<()>, address: &str, status: &Mutex<Status>) {
    let mut failed = 0u32;
    let mut seen = false;
    loop {
        match ask(address).and_then(|body| parse(&body)) {
            Ok(new) => {
                failed = 0;
                seen = true;
                if let Ok(mut s) = status.lock() {
                    *s = new;
                }
            }
            Err(e) => {
                failed = failed.saturating_add(1);
                if let Ok(mut s) = status.lock() {
                    // A single missed answer changes nothing on screen.
                    if failed >= LOST_AFTER || !seen {
                        *s = Status {
                            lost: seen,
                            error: Some(e),
                            ..Status::default()
                        };
                    }
                }
            }
        }
        match stop.recv_timeout(EVERY) {
            Err(RecvTimeoutError::Timeout) => {}
            _ => return,
        }
    }
}

/// `""`, `host`, `host:port` or `http://host:port/` -> socket address.
fn resolve(address: &str) -> Result<SocketAddr, String> {
    let a = address
        .trim()
        .trim_start_matches("http://")
        .trim_end_matches('/');
    let a = if a.is_empty() { "127.0.0.1" } else { a };
    let with_port = if a
        .rsplit_once(':')
        .is_some_and(|(_, p)| p.parse::<u16>().is_ok())
    {
        a.to_string()
    } else {
        format!("{a}:{PORT}")
    };
    with_port
        .to_socket_addrs()
        .map_err(|e| format!("{a}: {e}"))?
        // Pulse listens on IPv4.
        .find(SocketAddr::is_ipv4)
        .ok_or_else(|| format!("{a}: address not found"))
}

fn ask(address: &str) -> Result<String, String> {
    let to = resolve(address)?;
    let start = Instant::now();
    let mut s = TcpStream::connect_timeout(&to, TIMEOUT).map_err(|e| match e.kind() {
        std::io::ErrorKind::ConnectionRefused => {
            "Pulse's status page is off (switch it on in Pulse)".to_string()
        }
        _ => e.to_string(),
    })?;
    s.set_read_timeout(Some(TIMEOUT))
        .and_then(|()| s.set_write_timeout(Some(TIMEOUT)))
        .map_err(|e| e.to_string())?;
    s.write_all(
        format!("GET /api/status HTTP/1.1\r\nHost: {to}\r\nConnection: close\r\n\r\n").as_bytes(),
    )
    .map_err(|e| e.to_string())?;
    let mut buf = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        match s.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
            Err(e) => return Err(e.to_string()),
        }
        if buf.len() as u64 > MAX_ANSWER || start.elapsed() > TIMEOUT * 2 {
            return Err("the answer takes too long".into());
        }
    }
    let text = String::from_utf8_lossy(&buf);
    let (head, body) = text.split_once("\r\n\r\n").ok_or("not an HTTP answer")?;
    match head.split_whitespace().nth(1) {
        Some("200") => Ok(body.to_string()),
        Some(code) => Err(format!("answered {code}")),
        None => Err("not an HTTP answer".into()),
    }
}

fn parse(body: &str) -> Result<Status, String> {
    let v: Value = serde_json::from_str(body).map_err(|_| "this is not Pulse".to_string())?;
    if v.get("pulse").is_none() {
        return Err("this is not Pulse".into());
    }
    let text = |v: &Value, k: &str| v[k].as_str().unwrap_or_default().to_string();
    let problems = v["reasons"]
        .as_array()
        .map(|l| {
            l.iter()
                .take(MAX_PROBLEMS)
                .map(|r| Problem {
                    name: text(r, "name"),
                    area: text(r, "area"),
                    cause: text(r, "cause"),
                    // Before Pulse 1.3 there was only the device's own status.
                    light: match r["light"].as_str().or(r["status"].as_str()) {
                        Some("down") => "down".into(),
                        _ => "warn".into(),
                    },
                    since: r["since"].as_u64().unwrap_or(0),
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(Status {
        connected: true,
        lost: false,
        light: text(&v, "light"),
        profile: text(&v, "profile"),
        problems,
        error: None,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn addresses() {
        assert_eq!(resolve("").unwrap().to_string(), "127.0.0.1:7470");
        assert_eq!(
            resolve(" http://127.0.0.1:7500/ ").unwrap().to_string(),
            "127.0.0.1:7500"
        );
        assert!(resolve("no-such-host.invalid").is_err());
    }

    #[test]
    fn reads_the_status_page() {
        let s = parse(
            r#"{"pulse":"1.3.0","profile":"Hall","light":"down","reasons":[
                {"name":"Stagebox","area":"Stage","status":"down","light":"down","cause":"not reachable","since":5},
                {"name":"Tablet","area":"FOH","status":"down","light":"warn","cause":"not reachable","since":6}]}"#,
        )
        .unwrap();
        assert!(s.connected);
        assert_eq!(s.light, "down");
        assert_eq!(s.problems[0].light, "down");
        assert_eq!(s.problems[1].light, "warn");
        // No profile open: connected, nothing to say.
        let s = parse(r#"{"pulse":"1.3.0","profile":null}"#).unwrap();
        assert!(s.connected && s.problems.is_empty() && s.light.is_empty());
        assert!(parse(r#"{"other":1}"#).is_err());
        assert!(parse("<html>").is_err());
    }

    #[test]
    fn off_by_default_and_saved() {
        let dir = std::env::temp_dir().join(format!("sm-pulse-{}", std::process::id()));
        let file = dir.join("pulse.json");
        let mut w = PulseWatch::load(Some(file.clone()));
        assert_eq!(w.json()["enabled"], false);
        let c = PulseConfig {
            enabled: true,
            address: "127.0.0.1:1".into(),
        };
        w.set(c.clone()).unwrap();
        assert_eq!(PulseWatch::load(Some(file)).config, c);
        let _ = std::fs::remove_dir_all(dir);
    }
}

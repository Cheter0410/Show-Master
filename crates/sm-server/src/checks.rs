//! The show check as it runs: the lines about this computer are there at
//! once, the devices on the network answer one after the other. Each device
//! is asked on a thread of its own; the engine thread only collects.

use serde_json::{json, Value};
use sm_core::checks::{Ask, Device, Line, Status};
use std::io::ErrorKind;
use std::net::{IpAddr, SocketAddr, TcpStream, ToSocketAddrs, UdpSocket};
use std::process::Command;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::Duration;

/// More devices than this no show has; a thread each.
const MOST: usize = 48;
const PATIENCE: Duration = Duration::from_millis(1500);

#[derive(Default)]
pub struct Checks {
    at_ms: Option<u64>,
    show: Vec<Line>,
    network: Vec<Line>,
    answers: Option<Receiver<(usize, Status, String)>>,
}

impl Checks {
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn start(&mut self, show: Vec<Line>, mut devices: Vec<Device>) {
        devices.truncate(MOST);
        let (tx, rx) = mpsc::channel();
        self.at_ms = Some(crate::runtime::now_ms());
        self.show = show;
        self.network = devices
            .iter()
            .map(|d| Line::new(&d.name, Status::Busy, address(d)))
            .collect();
        for (i, d) in devices.into_iter().enumerate() {
            let tx = tx.clone();
            let spawned = std::thread::Builder::new()
                .name("sm-check".into())
                .spawn(move || {
                    let (status, text) = match ask(&d) {
                        Ok(t) => (Status::Ok, t),
                        Err(t) => (Status::Error, t),
                    };
                    let _ = tx.send((i, status, format!("{}: {text}", address(&d))));
                });
            if let Err(e) = spawned {
                tracing::error!("cannot start a check thread: {e}");
            }
        }
        self.answers = Some(rx);
    }

    /// Take in the answers so far; `true` = something is new.
    pub fn poll(&mut self) -> bool {
        let mut new = false;
        while let Some(rx) = &self.answers {
            match rx.try_recv() {
                Ok((i, status, detail)) => {
                    if let Some(l) = self.network.get_mut(i) {
                        (l.status, l.detail) = (status, detail);
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.answers = None;
                    for l in &mut self.network {
                        if l.status == Status::Busy {
                            l.status = Status::Error;
                        }
                    }
                }
            }
            new = true;
        }
        new
    }

    pub fn json(&self) -> Value {
        match self.at_ms {
            None => Value::Null,
            Some(at) => json!({
                "at_ms": at, "busy": self.answers.is_some(),
                "show": self.show, "network": self.network,
            }),
        }
    }
}

fn address(d: &Device) -> String {
    if d.host.contains(':') {
        format!("[{}]:{}", d.host.trim_matches(['[', ']']), d.port)
    } else {
        format!("{}:{}", d.host, d.port)
    }
}

fn ask(d: &Device) -> Result<String, String> {
    let addr = (d.host.trim_matches(['[', ']']), d.port)
        .to_socket_addrs()
        .ok()
        .and_then(|mut a| a.next())
        .ok_or("name not found")?;
    let ip = addr.ip();
    let group = match ip {
        IpAddr::V4(v) => v.is_broadcast() || v.is_multicast() || v.octets()[3] == 255,
        IpAddr::V6(v) => v.is_multicast(),
    };
    if group {
        return Ok("goes to every device, cannot be checked".into());
    }
    match d.ask {
        Ask::Tcp => TcpStream::connect_timeout(&addr, PATIENCE)
            .map(|_| "answers".into())
            .map_err(|e| match e.kind() {
                ErrorKind::ConnectionRefused => "is there, but its web port is closed".into(),
                _ => "no answer".into(),
            }),
        Ask::Ping => ping(ip).map(|()| "answers".into()),
        Ask::Program if port_closed(addr) => Err(format!("{} is not running there", d.name)),
        Ask::Program if ip.is_loopback() => Ok("running on this computer".into()),
        Ask::Program => ping(ip).map(|()| "answers".into()),
    }
}

/// Whether the computer says that nobody listens on this UDP port. An empty packet is no OSC
/// message: a program that listens drops it.
fn port_closed(addr: SocketAddr) -> bool {
    let any: SocketAddr = match addr {
        SocketAddr::V4(_) => ([0, 0, 0, 0], 0).into(),
        SocketAddr::V6(_) => (std::net::Ipv6Addr::UNSPECIFIED, 0).into(),
    };
    let asked = || -> std::io::Result<usize> {
        let s = UdpSocket::bind(any)?;
        s.connect(addr)?;
        s.set_read_timeout(Some(Duration::from_millis(400)))?;
        s.send(&[])?;
        s.recv(&mut [0; 64])
    };
    matches!(
        asked().map_err(|e| e.kind()),
        Err(ErrorKind::ConnectionRefused | ErrorKind::ConnectionReset)
    )
}

/// The system's own `ping`: raw sockets need rights the program does not have.
fn ping(ip: IpAddr) -> Result<(), String> {
    let v6 = ip.is_ipv6();
    let args: &[&str] = if cfg!(target_os = "windows") {
        &["-n", "2", "-w", "1500"]
    } else if cfg!(target_os = "macos") && v6 {
        &["-c", "2"]
    } else if cfg!(target_os = "macos") {
        &["-c", "2", "-t", "3"]
    } else {
        &["-c", "2", "-W", "2"]
    };
    let mut c = Command::new(if cfg!(target_os = "macos") && v6 {
        "/sbin/ping6"
    } else if cfg!(target_os = "macos") {
        "/sbin/ping"
    } else {
        "ping"
    });
    c.args(args).arg(ip.to_string());
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    let o = c.output().map_err(|e| format!("cannot ping: {e}"))?;
    // Windows also calls "destination unreachable" a success; only a reply has a TTL.
    let replied =
        !cfg!(target_os = "windows") || v6 || String::from_utf8_lossy(&o.stdout).contains("TTL=");
    if o.status.success() && replied {
        Ok(())
    } else {
        Err("no answer - off, in another network, or it does not answer pings".into())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// Only on this computer: nothing goes out into the network.
    #[test]
    fn programs_and_web_ports_on_this_computer() {
        let udp = UdpSocket::bind("127.0.0.1:0").unwrap();
        let tcp = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let dev = |port, ask| Device {
            name: "Lantern".into(),
            host: "127.0.0.1".into(),
            port,
            ask,
        };
        let (u, t) = (
            udp.local_addr().unwrap().port(),
            tcp.local_addr().unwrap().port(),
        );
        let mut c = Checks::default();
        assert!(c.json().is_null());
        let mut all = dev(9000, Ask::Ping);
        all.host = "10.0.0.255".into();
        c.start(vec![], vec![dev(u, Ask::Program), dev(t, Ask::Tcp), all]);
        assert_eq!(c.json()["network"][0]["status"], "busy");
        let end = std::time::Instant::now() + Duration::from_secs(10);
        while c.json()["busy"] == true {
            c.poll();
            assert!(std::time::Instant::now() < end);
            std::thread::sleep(Duration::from_millis(10));
        }
        for l in &c.network {
            assert_eq!(l.status, Status::Ok, "{l:?}");
        }
        drop((udp, tcp));
        #[cfg(unix)]
        assert!(ask(&dev(u, Ask::Program)).is_err());
        assert!(ask(&dev(t, Ask::Tcp)).is_err());
    }
}

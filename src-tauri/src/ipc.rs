//! Talks to mpv through its JSON IPC: a Unix socket on Linux, a named pipe on Windows.
//!
//! Every command uses its own short connection. On Windows a pending read would
//! block writes on the same pipe handle, so events get a separate connection.

use std::{
    io::{self, BufRead, BufReader, Write},
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use serde_json::{json, Value};

#[cfg(unix)]
type Stream = std::os::unix::net::UnixStream;
#[cfg(windows)]
type Stream = std::fs::File;

pub struct Connection(BufReader<Stream>);

/// A fresh address for one mpv process.
pub fn address(session: u64) -> PathBuf {
    let name = format!("hairohr-{}-{session}", std::process::id());
    #[cfg(windows)]
    return PathBuf::from(format!(r"\\.\pipe\{name}"));
    #[cfg(unix)]
    std::env::var_os("XDG_RUNTIME_DIR")
        .map_or_else(std::env::temp_dir, PathBuf::from)
        .join(name)
}

/// Removes the socket file mpv leaves behind. Pipes vanish on their own.
pub fn clean_up(address: &Path) {
    #[cfg(unix)]
    let _ = std::fs::remove_file(address);
    #[cfg(windows)]
    let _ = address;
}

fn open(address: &Path) -> io::Result<Stream> {
    #[cfg(unix)]
    return Stream::connect(address);
    #[cfg(windows)]
    std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(address)
}

impl Connection {
    /// Connects, retrying until `timeout` because mpv needs a moment to start.
    pub fn open(address: &Path, timeout: Duration) -> io::Result<Self> {
        let deadline = Instant::now() + timeout;
        loop {
            match open(address) {
                Ok(stream) => return Ok(Self(BufReader::new(stream))),
                Err(error) if Instant::now() >= deadline => return Err(error),
                Err(_) => thread::sleep(Duration::from_millis(20)),
            }
        }
    }

    pub fn send(&mut self, command: &Value) -> io::Result<()> {
        let mut line = json!({ "command": command, "request_id": 1 }).to_string();
        line.push('\n');
        self.0.get_mut().write_all(line.as_bytes())
    }

    /// The next message, or `None` once mpv has closed the connection.
    pub fn next(&mut self) -> Option<Value> {
        let mut line = Vec::new();
        loop {
            line.clear();
            if self.0.read_until(b'\n', &mut line).ok()? == 0 {
                return None;
            }
            if let Ok(message) = serde_json::from_slice(&line) {
                return Some(message);
            }
        }
    }
}

/// Sends one command and returns its result.
pub fn request(address: &Path, command: &Value) -> Result<Value, String> {
    let mut connection =
        Connection::open(address, Duration::from_millis(500)).map_err(|error| error.to_string())?;
    connection
        .send(command)
        .map_err(|error| error.to_string())?;
    while let Some(mut message) = connection.next() {
        // Events can arrive before the reply.
        if message.get("request_id").is_none() {
            continue;
        }
        return match message["error"].as_str() {
            Some("success") => Ok(message["data"].take()),
            error => Err(error.unwrap_or("unknown error").to_owned()),
        };
    }
    Err("mpv closed the connection".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Needs mpv, so it only runs with `cargo test -- --ignored`.
    #[test]
    #[ignore]
    fn talks_to_mpv() {
        let mpv = crate::tools::find("mpv").expect("mpv not found");
        let address = address(0);
        let mut child = crate::tools::command(&mpv)
            .args(["--no-config", "--idle=yes", "--vo=null", "--ao=null"])
            .arg(format!("--input-ipc-server={}", address.display()))
            .spawn()
            .unwrap();

        let mut events = Connection::open(&address, Duration::from_secs(20)).unwrap();
        events
            .send(&json!(["observe_property", 1, "volume"]))
            .unwrap();
        // The event connection is now waiting while others send commands.
        let reader = thread::spawn(move || {
            while let Some(message) = events.next() {
                if message["event"] == "property-change" && message["data"] == 42.0 {
                    return true;
                }
            }
            false
        });
        for _ in 0..20 {
            request(&address, &json!(["get_property", "mpv-version"])).unwrap();
        }
        request(&address, &json!(["set_property", "volume", 42])).unwrap();
        assert!(reader.join().unwrap());
        assert!(request(&address, &json!(["no-such-command"])).is_err());

        let _ = child.kill();
        let _ = child.wait();
        clean_up(&address);
    }
}

// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The live MCP: `rolidium mcp --live` is the MCP server that an AI client (Claude Code, Claude Desktop) starts, and instead of keeping a document of its own it hands every
//! tool call to the running window of Rolidium over a local channel (a Unix socket on Linux, a named pipe on Windows: no TCP port, no network), so that the person sees
//! the model grow. This file has the client side and the names both sides share; the window side is `rolidium-app/src/live`.
//!
//! The transport is kept apart on purpose (D91): `open_stream` is the only function that knows what carries the bytes (a Unix socket or a named pipe); everything else works on a reader and a writer.
//!
//! The messages are one JSON object per line.
//!   client to window: `{"hello":"rolidium-mcp","root":"/path or null","version":"0.4.0"}` first, then `{"id":7,"tool":"add_box","args":{...}}`
//!   window to client: `{"hello":"ok"}` or `{"hello":"refused","why":"..."}`, then `{"id":7,"text":"...","is_error":false,"image":"<base64 png>"}` (image only for snapshots)

use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::time::{Duration, Instant};

/// The address of the channel: the path of a Unix socket (in the runtime directory of the user, so that nobody else can reach it), or the name of the pipe.
pub fn channel_name() -> String {
    // the tests (and anyone who runs two windows on purpose) give the channel a name of their own
    if let Ok(v) = std::env::var("ROLIDIUM_LIVE_CHANNEL") {
        if !v.is_empty() {
            return v;
        }
    }
    #[cfg(windows)]
    {
        let user = std::env::var("USERNAME").unwrap_or_else(|_| "user".into());
        let user: String = user.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
        format!(r"\\.\pipe\rolidium-live-{user}")
    }
    #[cfg(not(windows))]
    {
        let dir = std::env::var_os("XDG_RUNTIME_DIR")
            .map(std::path::PathBuf::from)
            .filter(|p| p.is_dir())
            .unwrap_or_else(|| {
                // no runtime directory: a directory of our own in /tmp that only the user can enter
                let uid = std::env::var("UID")
                    .unwrap_or_else(|_| std::env::var("USER").unwrap_or_else(|_| "user".into()));
                std::path::PathBuf::from(format!("/tmp/rolidium-{uid}"))
            });
        let _ = std::fs::create_dir_all(&dir);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if dir.starts_with("/tmp/rolidium-") {
                let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
            }
        }
        dir.join("rolidium-live.sock").to_string_lossy().to_string()
    }
}

type Reader = BufReader<Box<dyn Read + Send>>;
type Writer = Box<dyn Write + Send>;

/// An open connection to the window.
pub struct LiveClient {
    reader: Reader,
    writer: std::sync::Arc<std::sync::Mutex<Writer>>,
    next_id: u64,
}

/// The way to ask the window to stop the call that it is carrying out, from another thread than the one that waits for its answer.
#[derive(Clone)]
pub struct Canceller(std::sync::Arc<std::sync::Mutex<Writer>>);

impl Canceller {
    /// Tells the window which calls wait behind the one that it is carrying out.
    pub fn note_queue(&self, tools: &[String]) {
        if let Ok(mut w) = self.0.lock() {
            let mut line = json!({"queue": tools}).to_string();
            line.push('\n');
            let _ = w.write_all(line.as_bytes()).and_then(|_| w.flush());
        }
    }

    pub fn cancel(&self) {
        if let Ok(mut w) = self.0.lock() {
            let _ = w.write_all(b"{\"cancel\":true}\n").and_then(|_| w.flush());
        }
    }
}

/// The message of a bridge and a window that are not the same build of the program.
pub fn version_mismatch(bridge: &str, window: &str) -> String {
    format!(
        "The MCP bridge and the Rolidium window are different builds of the program (the bridge {bridge}, the window {window}): they do not work together. End the session of the client (the agent) and start a new one, so that it starts the bridge of the program that is installed now; if the window is the older one, close it and start Rolidium again."
    )
}

/// What the window answered to a call.
pub struct LiveAnswer {
    pub text: String,
    pub is_error: bool,
    /// A PNG picture (a snapshot).
    pub image: Option<Vec<u8>>,
}

fn open_stream() -> std::io::Result<(Reader, Writer)> {
    #[cfg(unix)]
    {
        let s = std::os::unix::net::UnixStream::connect(channel_name())?;
        let r = s.try_clone()?;
        Ok((BufReader::new(Box::new(r)), Box::new(s)))
    }
    #[cfg(windows)]
    {
        let f = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(channel_name())?;
        let r = f.try_clone()?;
        Ok((BufReader::new(Box::new(r)), Box::new(f)))
    }
}

impl LiveClient {
    /// Connects to the window that is running; when there is none, starts one (`rolidium --live`) and waits for it up to `wait`. The window may ask the person
    /// whether the agent may connect (the answer is waited for too).
    pub fn connect_or_start(root: Option<&str>, wait: Duration) -> Result<LiveClient, String> {
        let t0 = Instant::now();
        let mut started = false;
        loop {
            match Self::try_connect(root) {
                Ok(c) => return Ok(c),
                Err(ConnectError::Refused(why)) => return Err(why),
                Err(ConnectError::NoWindow) => {
                    if !started {
                        started = true;
                        start_window().map_err(|e| {
                            format!("The Rolidium window is not running and could not be started: {e}")
                        })?;
                    }
                }
            }
            if t0.elapsed() > wait {
                return Err("The Rolidium window did not answer. Start Rolidium, press the Live MCP button, and try again.".into());
            }
            std::thread::sleep(Duration::from_millis(300));
        }
    }

    fn try_connect(root: Option<&str>) -> Result<LiveClient, ConnectError> {
        let (reader, writer) = open_stream().map_err(|_| ConnectError::NoWindow)?;
        let mut c = LiveClient {
            reader,
            writer: std::sync::Arc::new(std::sync::Mutex::new(writer)),
            next_id: 1,
        };
        let mine = crate::report::program_version();
        let hello = json!({"hello": "rolidium-mcp", "root": root, "version": env!("CARGO_PKG_VERSION"), "build": mine});
        c.send(&hello).map_err(|_| ConnectError::NoWindow)?;
        // the person may have to answer a question in the window: wait for it
        let answer = c.read_line().map_err(|_| ConnectError::NoWindow)?;
        match answer.get("hello").and_then(Value::as_str) {
            // the window says which build it is: a bridge of another build does not work with it (a window of a build before this check says nothing: that is another build too)
            Some("ok") if answer.get("build").and_then(Value::as_str) != Some(mine.as_str()) => {
                Err(ConnectError::Refused(version_mismatch(
                    &mine,
                    answer
                        .get("build")
                        .and_then(Value::as_str)
                        .unwrap_or("an older build"),
                )))
            }
            Some("ok") => Ok(c),
            Some(_) => Err(ConnectError::Refused(
                answer
                    .get("why")
                    .and_then(Value::as_str)
                    .unwrap_or("The person refused the connection in the Rolidium window.")
                    .to_string(),
            )),
            None => Err(ConnectError::NoWindow),
        }
    }

    fn send(&mut self, v: &Value) -> std::io::Result<()> {
        let mut line = v.to_string();
        line.push('\n');
        let mut w = self.writer.lock().unwrap_or_else(|e| e.into_inner());
        w.write_all(line.as_bytes())?;
        w.flush()
    }

    /// See [`Canceller`].
    pub fn canceller(&self) -> Canceller {
        Canceller(self.writer.clone())
    }

    /// Tells the window which calls wait behind the one it gets next (it shows them).
    pub fn note_queue(&mut self, tools: &[String]) {
        let _ = self.send(&json!({"queue": tools}));
    }

    fn read_line(&mut self) -> std::io::Result<Value> {
        let mut line = String::new();
        let n = self.reader.read_line(&mut line)?;
        if n == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "the window closed the channel",
            ));
        }
        serde_json::from_str(&line).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
    }

    /// One tool call. An error means the channel is gone (the window was closed or the person pressed Disconnect).
    pub fn call(&mut self, tool: &str, args: &Value) -> Result<LiveAnswer, String> {
        let id = self.next_id;
        self.next_id += 1;
        self.send(&json!({"id": id, "tool": tool, "args": args}))
            .map_err(|e| format!("The Rolidium window is not reachable ({e})"))?;
        loop {
            let v = self
                .read_line()
                .map_err(|e| format!("The Rolidium window closed the connection ({e})"))?;
            if v.get("id").and_then(Value::as_u64) != Some(id) {
                continue;
            }
            let image = v
                .get("image")
                .and_then(Value::as_str)
                .and_then(crate::mcp::base64_decode);
            return Ok(LiveAnswer {
                text: v.get("text").and_then(Value::as_str).unwrap_or("").to_string(),
                is_error: v.get("is_error").and_then(Value::as_bool).unwrap_or(false),
                image,
            });
        }
    }
}

enum ConnectError {
    NoWindow,
    Refused(String),
}

/// Starts the window of this very program with the live MCP switched on.
fn start_window() -> std::io::Result<()> {
    let exe = std::env::current_exe()?;
    let mut cmd = std::process::Command::new(exe);
    cmd.arg("--live")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // a window program of its own, no console of the client
        cmd.creation_flags(0x0000_0008 | 0x0800_0000);
    }
    spawn_reaped(&mut cmd).map(|_| ())
}

/// Starts `cmd` and collects its end on a thread of its own (R3-1). The bridge of the live MCP started the window and dropped it: when the person closed the window, its end
/// was never collected and it stayed in the table of the system as "[rolidium] <defunct>" for as long as the bridge ran (one for every window it had started). The program is
/// not ended when the bridge ends. Gives the number of the process.
pub fn spawn_reaped(cmd: &mut std::process::Command) -> std::io::Result<u32> {
    let mut child = cmd.spawn()?;
    let id = child.id();
    std::thread::Builder::new()
        .name("rolidium-reap".into())
        .spawn(move || {
            let _ = child.wait();
        })?;
    Ok(id)
}

/// The text the window and `rolidium mcp-config` show for connecting an AI client to the live window: the command for Claude Code and the JSON for Claude Desktop, with the
/// real path of this program and the folder the agent may read and write files in.
pub fn registration(root: &str) -> (String, String) {
    let exe = std::env::current_exe()
        .and_then(|p| p.canonicalize())
        .map(|p| p.display().to_string().trim_start_matches("\\\\?\\").to_string())
        .unwrap_or_else(|_| "rolidium".to_string());
    let q = |s: &str| {
        if s.contains(' ') || s.contains('"') {
            format!("\"{}\"", s.replace('"', "\\\""))
        } else {
            s.to_string()
        }
    };
    let code = format!(
        "claude mcp add rolidium-live -- {} mcp --live --root {}",
        q(&exe),
        q(root)
    );
    let json = serde_json::to_string_pretty(&json!({
        "mcpServers": { "rolidium-live": { "command": exe, "args": ["mcp", "--live", "--root", root] } }
    }))
    .unwrap_or_default();
    (code, json)
}

#[cfg(test)]
mod tests {
    /// The state of the process `pid` by the table of the system ('Z': it ended and nobody collected its end), None when it is gone.
    #[cfg(target_os = "linux")]
    fn state(pid: u32) -> Option<char> {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        // "pid (name) S ...": the state follows the name in brackets
        stat.rsplit_once(") ")?.1.chars().next()
    }

    /// R3-1: a program started by the bridge (the window) that ends is collected, it does not stay as "<defunct>" while the bridge runs.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_started_program_that_ends_does_not_stay_defunct() {
        let exe = std::env::current_exe().unwrap();
        let mut ids = Vec::new();
        for _ in 0..3 {
            // the test program itself, asked only for the list of its tests: it ends at once
            ids.push(
                super::spawn_reaped(
                    std::process::Command::new(&exe)
                        .arg("--list")
                        .stdout(std::process::Stdio::null()),
                )
                .unwrap(),
            );
        }
        let start = std::time::Instant::now();
        while ids.iter().any(|&id| state(id).is_some())
            && start.elapsed() < std::time::Duration::from_secs(20)
        {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        for id in ids {
            assert_eq!(
                state(id),
                None,
                "the process {id} is still in the table of the system"
            );
        }
    }
}

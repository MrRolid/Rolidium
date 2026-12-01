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
    writer: Writer,
    next_id: u64,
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
            writer,
            next_id: 1,
        };
        let hello = json!({"hello": "rolidium-mcp", "root": root, "version": env!("CARGO_PKG_VERSION")});
        c.send(&hello).map_err(|_| ConnectError::NoWindow)?;
        // the person may have to answer a question in the window: wait for it
        let answer = c.read_line().map_err(|_| ConnectError::NoWindow)?;
        match answer.get("hello").and_then(Value::as_str) {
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
        self.writer.write_all(line.as_bytes())?;
        self.writer.flush()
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
    cmd.spawn().map(|_| ())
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

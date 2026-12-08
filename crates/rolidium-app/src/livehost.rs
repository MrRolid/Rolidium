// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The window side of the channel of the live MCP (the client side is `rolidium_cli::live`): a Unix socket on Linux, a named pipe on Windows; no TCP port and no
//! network. One thread accepts connections, one thread per connection reads the lines and hands them to the window through a channel; the window answers through the
//! channel that comes with every message. The window decides what is done with a call; nothing here knows about the document.
//!
//! The transport is kept apart on purpose (D91): `listen` (below, one function per system) is the only place that knows what carries the bytes; `serve` works on any pair of a reader and a
//! writer. A network transport (see the rules in docs/ROADMAP.md) would be one more `listen` that hands its streams to `serve`; there is none, and no code here listens on a network.
#![allow(unsafe_code)]

use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;

/// `--live` was given: the Live MCP is on from the start.
pub static START_LIVE: AtomicBool = AtomicBool::new(false);
/// `--record`: the recording mode is on from the start.
pub static START_RECORD: AtomicBool = AtomicBool::new(false);

/// What the window gets from the channel.
pub enum HostEvent {
    /// A client wants to connect: the window answers `true` (allowed) or `false` (refused) through `reply`.
    Hello {
        conn: u64,
        client: String,
        root: Option<String>,
        reply: Sender<bool>,
        /// Set by the window to cut the connection (the button Disconnect).
        closed: Arc<AtomicBool>,
    },
    /// A tool call.
    Call {
        conn: u64,
        tool: String,
        args: Value,
        reply: Sender<Answer>,
    },
    /// The calls that wait in the bridge behind the one that the window was given (their tools, in order).
    Queue { conn: u64, tools: Vec<String> },
    /// The connection is gone (the client ended, or was cut).
    Gone { conn: u64 },
}

/// The answer to a call.
pub struct Answer {
    pub text: String,
    pub is_error: bool,
    pub image: Option<Vec<u8>>,
}

/// The listening side. Dropping it does not stop the threads (the process ends with the window); the socket file is removed by `Drop`.
pub struct Host {
    pub events: Receiver<HostEvent>,
    name: String,
}

impl Drop for Host {
    fn drop(&mut self) {
        #[cfg(unix)]
        {
            let _ = std::fs::remove_file(&self.name);
        }
        let _ = &self.name;
    }
}

/// The name of the channel: `ROLIDIUM_LIVE_CHANNEL` (the tests give each window its own), else the one of the user.
fn channel_name() -> String {
    rolidium_cli::live::channel_name()
}

type Wake = Arc<dyn Fn() + Send + Sync>;

impl Host {
    /// Starts listening. `Err` when another window already listens (a second window simply has no live MCP) or the channel cannot be made. `wake` asks the window for a frame.
    pub fn start(wake: Wake) -> Result<Host, String> {
        Self::start_at(channel_name(), wake)
    }

    /// The same on a channel of the given name (the tests use their own).
    pub fn start_at(name: String, wake: Wake) -> Result<Host, String> {
        let (tx, rx) = channel::<HostEvent>();
        listen(&name, tx, wake)?;
        Ok(Host { events: rx, name })
    }
}

static CONNECTIONS: AtomicU64 = AtomicU64::new(1);

/// Serves one connection until it ends.
fn serve(reader: Box<dyn Read + Send>, mut writer: Box<dyn Write + Send>, tx: Sender<HostEvent>, wake: Wake) {
    let conn = CONNECTIONS.fetch_add(1, Ordering::SeqCst);
    let closed = Arc::new(AtomicBool::new(false));
    let mut reader = BufReader::new(reader);
    let mut line = String::new();
    let send = |w: &mut Box<dyn Write + Send>, v: Value| -> bool {
        let mut s = v.to_string();
        s.push('\n');
        w.write_all(s.as_bytes()).and_then(|_| w.flush()).is_ok()
    };
    // the hello
    if reader.read_line(&mut line).unwrap_or(0) == 0 {
        return;
    }
    let hello: Value = serde_json::from_str(&line).unwrap_or(Value::Null);
    if hello.get("hello").and_then(Value::as_str).is_none() {
        return;
    }
    // the bridge and the window are one program: a bridge of another build (the client still runs the one of the version before an update, or the other way round) is refused with
    // what to do. A bridge of a build before this check says nothing about its build: that is another build too.
    let mine = rolidium_cli::report::program_version();
    let theirs = hello
        .get("build")
        .and_then(Value::as_str)
        .unwrap_or("an older build")
        .to_string();
    if theirs != mine && std::env::var_os("ROLIDIUM_LIVE_ANY_BUILD").is_none() {
        let _ = send(
            &mut writer,
            json!({"hello": "refused", "why": rolidium_cli::live::version_mismatch(&theirs, &mine)}),
        );
        crate::logging::log(&format!(
            "live: a bridge of another build was refused ({theirs}; this window is {mine})"
        ));
        return;
    }
    let (rtx, rrx) = channel::<bool>();
    let _ = tx.send(HostEvent::Hello {
        conn,
        client: hello
            .get("hello")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        root: hello.get("root").and_then(Value::as_str).map(String::from),
        reply: rtx,
        closed: closed.clone(),
    });
    wake();
    // the person may take a while to answer
    match rrx.recv_timeout(Duration::from_secs(180)) {
        Ok(true) => {
            if !send(&mut writer, json!({"hello": "ok", "build": mine})) {
                let _ = tx.send(HostEvent::Gone { conn });
                return;
            }
        }
        _ => {
            let _ = send(
                &mut writer,
                json!({"hello": "refused", "why": "The person refused the connection in the Rolidium window (or did not answer)."}),
            );
            let _ = tx.send(HostEvent::Gone { conn });
            return;
        }
    }
    // The lines of the bridge are read on a thread of their own, so that what comes while a call is carried out is seen at once: a cancel of that call (the client gave it up) and the
    // list of the calls that wait behind it.
    let (ltx, lrx) = channel::<Value>();
    std::thread::spawn(move || {
        let mut line = String::new();
        loop {
            line.clear();
            match reader.read_line(&mut line) {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }
            if let Ok(v) = serde_json::from_str::<Value>(&line) {
                if ltx.send(v).is_err() {
                    break;
                }
            }
        }
    });
    let mut later: std::collections::VecDeque<Value> = Default::default();
    // what a line that is no call means; true for a cancel
    let side_line = |v: &Value, tx: &Sender<HostEvent>| -> Option<bool> {
        if v.get("cancel").is_some() {
            return Some(true);
        }
        if let Some(q) = v.get("queue").and_then(Value::as_array) {
            let tools = q.iter().filter_map(|t| t.as_str().map(String::from)).collect();
            let _ = tx.send(HostEvent::Queue { conn, tools });
            return Some(false);
        }
        None
    };
    'calls: loop {
        let v = match later.pop_front() {
            Some(v) => v,
            None => match lrx.recv_timeout(Duration::from_millis(500)) {
                Ok(v) => v,
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                    if closed.load(Ordering::SeqCst) {
                        break;
                    }
                    continue;
                }
                Err(_) => break,
            },
        };
        if closed.load(Ordering::SeqCst) {
            break;
        }
        // a cancel that comes when nothing runs has nothing to stop
        if side_line(&v, &tx).is_some() {
            wake();
            continue;
        }
        let id = v.get("id").cloned().unwrap_or(Value::Null);
        let Some(tool) = v.get("tool").and_then(Value::as_str) else {
            continue;
        };
        let (atx, arx) = channel::<Answer>();
        if tx
            .send(HostEvent::Call {
                conn,
                tool: tool.to_string(),
                args: v.get("args").cloned().unwrap_or(Value::Null),
                reply: atx,
            })
            .is_err()
        {
            break;
        }
        wake();
        // a call is answered when the window has done it (a long operation takes minutes); a cut connection ends the wait
        let answer = loop {
            match arx.recv_timeout(Duration::from_millis(100)) {
                Ok(a) => break Some(a),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                    if closed.load(Ordering::SeqCst) {
                        break None;
                    }
                    // what the bridge says meanwhile
                    loop {
                        match lrx.try_recv() {
                            Ok(v) => match side_line(&v, &tx) {
                                // the client gave the call up: the operation is asked to stop (it ends with "cancelled", the model unchanged)
                                Some(true) => {
                                    rolidium_kernel::request_cancel();
                                    rolidium_cli::analyze::request_analysis_cancel();
                                    crate::logging::log("live: the client cancelled the call that runs");
                                }
                                Some(false) => wake(),
                                None => later.push_back(v),
                            },
                            Err(std::sync::mpsc::TryRecvError::Empty) => break,
                            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                                // the bridge is gone: its call is given up too
                                rolidium_kernel::request_cancel();
                                break 'calls;
                            }
                        }
                    }
                }
                Err(_) => break None,
            }
        };
        let Some(a) = answer else {
            let _ = send(
                &mut writer,
                json!({"id": id, "text": "The person disconnected the agent in the Rolidium window.", "is_error": true}),
            );
            break;
        };
        let mut msg = json!({"id": id, "text": a.text, "is_error": a.is_error});
        if let Some(png) = &a.image {
            msg["image"] = json!(rolidium_cli::mcp::base64(png));
        }
        if !send(&mut writer, msg) {
            break;
        }
    }
    let _ = tx.send(HostEvent::Gone { conn });
    wake();
}

#[cfg(unix)]
fn listen(name: &str, tx: Sender<HostEvent>, wake: Wake) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::net::{UnixListener, UnixStream};
    // a socket that nobody listens on is left from a window that was killed: it is taken away; one that answers belongs to another window
    if std::path::Path::new(name).exists() {
        if UnixStream::connect(name).is_ok() {
            return Err(format!(
                "another Rolidium window already listens for the live MCP ({name})"
            ));
        }
        let _ = std::fs::remove_file(name);
    }
    let listener = UnixListener::bind(name).map_err(|e| format!("the channel {name} cannot be made: {e}"))?;
    let _ = std::fs::set_permissions(name, std::fs::Permissions::from_mode(0o600));
    std::thread::Builder::new()
        .name("rolidium-live-accept".into())
        .spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { continue };
                let (tx, wake) = (tx.clone(), wake.clone());
                let Ok(r) = stream.try_clone() else { continue };
                let _ = std::thread::Builder::new()
                    .name("rolidium-live-conn".into())
                    .spawn(move || serve(Box::new(r), Box::new(stream), tx, wake));
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(windows)]
mod win {
    use std::ffi::c_void;

    pub type Handle = *mut c_void;
    pub const INVALID: isize = -1;
    pub const PIPE_ACCESS_DUPLEX: u32 = 3;
    pub const PIPE_TYPE_BYTE: u32 = 0;
    pub const PIPE_READMODE_BYTE: u32 = 0;
    pub const PIPE_WAIT: u32 = 0;
    pub const PIPE_REJECT_REMOTE_CLIENTS: u32 = 8;
    pub const FILE_FLAG_FIRST_PIPE_INSTANCE: u32 = 0x0008_0000;
    pub const ERROR_PIPE_CONNECTED: i32 = 535;

    extern "system" {
        pub fn CreateNamedPipeW(
            name: *const u16,
            open_mode: u32,
            pipe_mode: u32,
            max_instances: u32,
            out_buffer: u32,
            in_buffer: u32,
            default_timeout: u32,
            security: *mut c_void,
        ) -> Handle;
        pub fn ConnectNamedPipe(pipe: Handle, overlapped: *mut c_void) -> i32;
        pub fn GetLastError() -> u32;
    }
}

#[cfg(windows)]
fn listen(name: &str, tx: Sender<HostEvent>, wake: Wake) -> Result<(), String> {
    use std::os::windows::io::FromRawHandle;
    let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    let make = move |first: bool| -> Option<std::fs::File> {
        // the pipe is reachable by the user that made it (the default security of the process); not from the network
        let mut mode = win::PIPE_ACCESS_DUPLEX;
        if first {
            mode |= win::FILE_FLAG_FIRST_PIPE_INSTANCE;
        }
        // SAFETY: a plain call of the Win32 function with a zero-terminated name that lives during the call
        let h = unsafe {
            win::CreateNamedPipeW(
                wide.as_ptr(),
                mode,
                win::PIPE_TYPE_BYTE
                    | win::PIPE_READMODE_BYTE
                    | win::PIPE_WAIT
                    | win::PIPE_REJECT_REMOTE_CLIENTS,
                255,
                65536,
                65536,
                0,
                std::ptr::null_mut(),
            )
        };
        if h as isize == win::INVALID {
            return None;
        }
        // SAFETY: the handle was just made and is owned by nobody else
        Some(unsafe { std::fs::File::from_raw_handle(h as _) })
    };
    let first = make(true).ok_or_else(|| {
        format!(
            "another Rolidium window already listens for the live MCP, or the pipe cannot be made ({name})"
        )
    })?;
    std::thread::Builder::new()
        .name("rolidium-live-accept".into())
        .spawn(move || {
            let mut next = Some(first);
            loop {
                let Some(pipe) = next.take().or_else(|| make(false)) else {
                    std::thread::sleep(Duration::from_secs(1));
                    continue;
                };
                use std::os::windows::io::AsRawHandle;
                // SAFETY: the handle is valid as long as `pipe` lives
                let ok = unsafe { win::ConnectNamedPipe(pipe.as_raw_handle() as _, std::ptr::null_mut()) };
                // SAFETY: reads the error code of this thread
                let connected = ok != 0 || unsafe { win::GetLastError() } as i32 == win::ERROR_PIPE_CONNECTED;
                if !connected {
                    continue;
                }
                let Ok(r) = pipe.try_clone() else { continue };
                let (tx, wake) = (tx.clone(), wake.clone());
                let _ = std::thread::Builder::new()
                    .name("rolidium-live-conn".into())
                    .spawn(move || serve(Box::new(r), Box::new(pipe), tx, wake));
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn dir(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("rolidium-livehost-{tag}-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&d);
        d
    }

    #[test]
    fn a_socket_left_by_a_window_that_died_is_taken_over() {
        let d = dir("stale");
        let sock = d.join("a.sock").to_string_lossy().to_string();
        // a listener that is dropped leaves the file behind, as a killed window does
        drop(std::os::unix::net::UnixListener::bind(&sock).unwrap());
        assert!(std::path::Path::new(&sock).exists());
        let h = Host::start_at(sock.clone(), Arc::new(|| {}));
        assert!(h.is_ok(), "{:?}", h.err());
        // and it really listens
        assert!(std::os::unix::net::UnixStream::connect(&sock).is_ok());
        drop(h);
        assert!(
            !std::path::Path::new(&sock).exists(),
            "a normal end removes the file"
        );
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn a_second_window_is_told_where_the_first_one_listens() {
        let d = dir("two");
        let sock = d.join("b.sock").to_string_lossy().to_string();
        let first = Host::start_at(sock.clone(), Arc::new(|| {})).unwrap();
        let second = Host::start_at(sock.clone(), Arc::new(|| {}));
        let e = second.err().expect("the second window must not take the channel");
        assert!(e.contains("b.sock"), "{e}");
        drop(first);
        let _ = std::fs::remove_dir_all(d);
    }
}

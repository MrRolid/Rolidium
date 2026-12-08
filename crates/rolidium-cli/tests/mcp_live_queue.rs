// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The live MCP while the person has not yet allowed the connection: the agent is told to wait at once, no command is carried out, and a refusal or an expiry drops the whole series.
//! A test binary of its own: the name of the channel is an environment variable. A window is played by a thread that listens on a Unix socket.
#![cfg(unix)]

use rolidium_cli::mcp::Server;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

fn call(s: &mut Server, tool: &str, args: Value) -> (bool, String) {
    let req = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": tool, "arguments": args}});
    let ans: Value = serde_json::from_str(&s.handle(&req.to_string()).unwrap()).unwrap();
    let r = &ans["result"];
    (
        r["isError"].as_bool().unwrap_or(false),
        r["content"][0]["text"].as_str().unwrap_or("").to_string(),
    )
}

/// A window: it takes the hello, waits `answer_after`, answers with `hello` ("ok" or "refused"), and then answers every call with "done" (and counts them).
fn window(sock: &str, hello: &'static str, answer_after: Duration, calls: Arc<AtomicUsize>) {
    let listener = UnixListener::bind(sock).unwrap();
    std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut w = stream;
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        std::thread::sleep(answer_after);
        let _ = writeln!(
            w,
            "{}",
            json!({"hello": hello, "build": rolidium_cli::report::program_version(), "why": "The person refused the connection in the Rolidium window."})
        );
        if hello != "ok" {
            return;
        }
        loop {
            line.clear();
            if reader.read_line(&mut line).unwrap_or(0) == 0 {
                return;
            }
            let v: Value = serde_json::from_str(&line).unwrap();
            // (the bridge also says which calls wait behind the one it sends: that is no call)
            if v.get("tool").is_none() {
                continue;
            }
            calls.fetch_add(1, Ordering::SeqCst);
            let _ = writeln!(w, "{}", json!({"id": v["id"], "text": "done", "is_error": false}));
        }
    });
}

#[test]
fn the_agent_is_told_to_wait_and_nothing_is_done_before_the_permission() {
    let dir = std::env::temp_dir().join(format!("rolidium-live-queue-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let sock = dir.join("w.sock").to_string_lossy().to_string();
    std::env::set_var("ROLIDIUM_LIVE_CHANNEL", &sock);
    std::env::set_var("ROLIDIUM_LIVE_PATIENCE_MS", "200");
    let calls = Arc::new(AtomicUsize::new(0));
    window(&sock, "ok", Duration::from_millis(1500), calls.clone());
    let mut s = Server::new(None, Duration::from_secs(30)).unwrap();
    s.live_wanted = true;
    let t0 = std::time::Instant::now();
    // the series: new_document and two more steps, while the person has not answered
    for tool in ["new_document", "add_box", "add_box"] {
        let (err, text) = call(&mut s, tool, json!({}));
        assert!(err, "{tool}: {text}");
        assert!(text.contains("Waiting for the permission"), "{text}");
    }
    assert!(
        t0.elapsed() < Duration::from_millis(1400),
        "the answers must come at once: {:?}",
        t0.elapsed()
    );
    assert_eq!(
        calls.load(Ordering::SeqCst),
        0,
        "nothing may be carried out before the permission"
    );
    // the person allows it: the next call goes through
    std::thread::sleep(Duration::from_millis(1500));
    let (err, text) = call(&mut s, "new_document", json!({}));
    assert!(!err, "{text}");
    assert_eq!(text, "done");
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    // a refusal (an expiry is answered the same way by the window): the agent is told, nothing was done, and the next call starts the series again
    let sock2 = dir.join("w2.sock").to_string_lossy().to_string();
    std::env::set_var("ROLIDIUM_LIVE_CHANNEL", &sock2);
    let calls2 = Arc::new(AtomicUsize::new(0));
    window(&sock2, "refused", Duration::from_millis(600), calls2.clone());
    let mut s2 = Server::new(None, Duration::from_secs(30)).unwrap();
    s2.live_wanted = true;
    let (err, text) = call(&mut s2, "new_document", json!({}));
    assert!(err && text.contains("Waiting for the permission"), "{text}");
    std::thread::sleep(Duration::from_millis(900));
    let (err, text) = call(&mut s2, "add_box", json!({}));
    assert!(err, "{text}");
    assert!(
        text.contains("refused") && text.contains("No command was carried out") && text.contains("dropped"),
        "{text}"
    );
    assert_eq!(calls2.load(Ordering::SeqCst), 0);
    let _ = std::fs::remove_dir_all(dir);
}

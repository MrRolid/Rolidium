// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! No process of the mesh generator stays "<defunct>" under the server (R3-1). The server meshes in a process of its own (D179); five strength calculations are made one after
//! another (two run to the end, two are cancelled while their mesh is being made, one is refused for the memory before it starts) and after every one the server must have no
//! child whose end was not collected, and no child left running.

#![cfg(target_os = "linux")]

use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// The children of `parent` by the table of the system: (number, state). The helper process of the kernel (R4-2) is not one of them while it runs: it serves the server to its end. One that
/// has ended and was not collected has no command line any more and is counted.
fn children(parent: u32) -> Vec<(u32, char)> {
    let mut out = Vec::new();
    for e in std::fs::read_dir("/proc").unwrap().flatten() {
        let Ok(pid) = e.file_name().to_string_lossy().parse::<u32>() else {
            continue;
        };
        let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) else {
            continue;
        };
        // "pid (name) S ppid ...": the state and the parent follow the name in brackets
        let Some((_, rest)) = stat.rsplit_once(") ") else {
            continue;
        };
        let mut f = rest.split_whitespace();
        let state = f.next().and_then(|s| s.chars().next()).unwrap_or('?');
        if f.next().and_then(|p| p.parse::<u32>().ok()) == Some(parent) {
            let line = std::fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
            if line.split(|b| *b == 0).any(|a| a == b"--kernel-worker") {
                continue;
            }
            out.push((pid, state));
        }
    }
    out
}

#[test]
fn five_calculations_leave_no_defunct_mesh_process() {
    let root = std::env::temp_dir().join(format!("rolidium-mcp-defunct-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_rolidium-mcp"))
        .arg("--root")
        .arg(&root)
        .env_remove("ROLIDIUM_MESH_IN_PROCESS")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("the server starts");
    let server = child.id();
    let mut input = child.stdin.take().unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap());
    let mut send = |m: Value| {
        writeln!(input, "{m}").unwrap();
        input.flush().unwrap();
    };
    let mut answer = || -> Value {
        let mut line = String::new();
        assert!(output.read_line(&mut line).unwrap() > 0, "the server ended");
        serde_json::from_str(&line).unwrap()
    };
    send(
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}),
    );
    answer();
    send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
    send(
        json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"add_box","arguments":{"x": 80.0, "y": 14.0, "z": 9.0}}}),
    );
    assert!(answer()["result"]["isError"].as_bool() != Some(true));
    // (size, quick, cancel after): run, cancelled, refused, cancelled, run with the rounds of the check
    let plan: [(f64, bool, Option<u64>); 5] = [
        (2.0, true, None),
        (0.8, true, Some(1500)),
        (0.05, true, None),
        (0.8, true, Some(2500)),
        (3.0, false, None),
    ];
    let mut seen_worker = false;
    for (k, (size, quick, cancel)) in plan.iter().enumerate() {
        let id = 10 + k as u64;
        send(
            json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":"analyze","arguments":
            {"body": 1, "material": "steel S235", "fix": "-x", "force": "+x 0 0 -100", "size": size, "quick": quick, "image": false}}}),
        );
        if let Some(ms) = cancel {
            // the mesh process is looked for while the calculation runs, then the call is cancelled
            let t = Instant::now();
            while t.elapsed() < Duration::from_millis(*ms) {
                seen_worker |= !children(server).is_empty();
                std::thread::sleep(Duration::from_millis(20));
            }
            send(
                json!({"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId": id, "reason": "the test gave it up"}}),
            );
        }
        let a = loop {
            let a = answer();
            if a.get("id").is_some() {
                break a;
            }
        };
        assert_eq!(a["id"].as_u64(), Some(id), "{a}");
        let text = a["result"]["content"][0]["text"]
            .as_str()
            .unwrap_or("")
            .to_string();
        match (k, cancel) {
            (2, _) => assert!(
                text.contains("it was not started"),
                "calculation 3 is refused for the memory: {text}"
            ),
            (_, None) => assert!(
                text.starts_with("RESULT"),
                "calculation {} runs: {}",
                k + 1,
                &text[..text.len().min(300)]
            ),
            _ => {}
        }
        // a mesh process of a cancelled calculation is ended at once; give the system a moment, then nothing of it may stay
        let t = Instant::now();
        while !children(server).is_empty() && t.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(50));
        }
        let left = children(server);
        assert!(
            left.iter().all(|(_, s)| *s != 'Z'),
            "after calculation {}: a process of the mesh generator stays defunct: {left:?}",
            k + 1
        );
        assert!(
            left.is_empty(),
            "after calculation {}: processes left: {left:?}",
            k + 1
        );
    }
    assert!(seen_worker, "the meshes were made in a process of their own");
    drop(send);
    drop(input);
    let t = Instant::now();
    while child.try_wait().unwrap().is_none() {
        assert!(t.elapsed() < Duration::from_secs(60), "the server did not end");
        std::thread::sleep(Duration::from_millis(50));
    }
    let _ = std::fs::remove_dir_all(&root);
}

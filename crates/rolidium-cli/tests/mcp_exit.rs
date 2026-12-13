// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The end of the server after cancelled strength calculations (D179). A cancelled mesh runs on in a thread of the process (the mesher cannot be stopped); when the
//! process ended while it ran, the destructors of the global objects of the mesher freed the memory it still used (SIGSEGV now and then). The server here meshes in
//! its own process (`ROLIDIUM_MESH_IN_PROCESS`), twenty calculations are cancelled at different moments, the input ends while the last mesh runs, and the process
//! must end with its code, not with a signal.

use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[test]
fn twenty_cancelled_calculations_and_the_end_of_the_server_do_not_crash() {
    let root = std::env::temp_dir().join(format!("rolidium-mcp-exit-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_rolidium-mcp"))
        .arg("--root")
        .arg(&root)
        .env("ROLIDIUM_MESH_IN_PROCESS", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("the server starts");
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
    let t0 = Instant::now();
    for i in 0..20u64 {
        let id = 10 + i;
        send(
            json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":"analyze","arguments":
            {"body": 1, "material": "steel S235", "fix": "-x", "force": "+x 0 0 -100", "size": 0.8, "quick": true, "image": false}}}),
        );
        // the moments of the cancel go from the forecast to the middle of the meshing
        std::thread::sleep(Duration::from_millis(200 + 100 * i));
        send(
            json!({"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId": id, "reason": "the test gave it up"}}),
        );
        // the answer of the call (notifications of the progress, without a number, are passed over)
        let a = loop {
            let a = answer();
            if a.get("id").is_some() {
                break a;
            }
        };
        assert_eq!(a["id"].as_u64(), Some(id), "{a}");
    }
    // the input ends at once after the last cancel: the server ends while that mesh still runs
    drop(send);
    drop(input);
    let ended = Instant::now();
    let status = loop {
        if let Some(s) = child.try_wait().unwrap() {
            break s;
        }
        assert!(
            ended.elapsed() < Duration::from_secs(60),
            "the server did not end"
        );
        std::thread::sleep(Duration::from_millis(50));
    };
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        assert_eq!(status.signal(), None, "the server ended by a signal: {status:?}");
    }
    assert!(status.code().is_some(), "{status:?}");
    // the end does not wait for the meshes longer than a few seconds
    assert!(ended.elapsed() < Duration::from_secs(10), "{:?}", ended.elapsed());
    println!(
        "20 cancelled in {:.1} s, the end took {:.2} s, {status:?}",
        t0.elapsed().as_secs_f64(),
        ended.elapsed().as_secs_f64()
    );
    let _ = std::fs::remove_dir_all(&root);
}

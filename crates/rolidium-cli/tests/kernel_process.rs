// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The heavy calls of a script and of the MCP server run in a helper process, as those of the window do (R4-2): an operation that never returns ends with the time limit of the server
//! and leaves nothing running, a helper that crashes leaves the model as it was, the next operation works, and without a helper that works everything is calculated in the program itself.

#![cfg(target_os = "linux")]

use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

/// The children of `parent` that have not ended.
fn children(parent: u32) -> Vec<u32> {
    let mut out = Vec::new();
    for e in std::fs::read_dir("/proc").unwrap().flatten() {
        let Ok(pid) = e.file_name().to_string_lossy().parse::<u32>() else {
            continue;
        };
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
        let Some((_, rest)) = stat.rsplit_once(") ") else {
            continue;
        };
        let f: Vec<&str> = rest.split_whitespace().collect();
        if f[0] != "Z" && f[1].parse() == Ok(parent) {
            out.push(pid);
        }
    }
    out
}

struct Server {
    child: Child,
    input: Option<ChildStdin>,
    lines: Receiver<String>,
    id: u64,
}

impl Server {
    fn start(timeout: &str, env: &[(&str, &str)]) -> Server {
        let mut child = Command::new(env!("CARGO_BIN_EXE_rolidium-mcp"))
            .args(["--timeout", timeout])
            .env_remove("ROLIDIUM_KERNEL_PROCESS")
            .envs(env.iter().copied())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let input = child.stdin.take();
        let out = BufReader::new(child.stdout.take().unwrap());
        let (tx, lines) = channel();
        std::thread::spawn(move || out.lines().map_while(Result::ok).try_for_each(|l| tx.send(l)));
        let mut s = Server {
            child,
            input,
            lines,
            id: 1,
        };
        s.send(json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}));
        s.answer();
        s.send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
        s
    }
    fn send(&mut self, m: Value) {
        let to = self.input.as_mut().unwrap();
        writeln!(to, "{m}").unwrap();
        to.flush().unwrap();
    }
    /// The next line of the server; every line has to be a message of the protocol (nothing of the helper gets there).
    fn answer(&mut self) -> Value {
        let l = self
            .lines
            .recv_timeout(Duration::from_secs(120))
            .expect("an answer");
        serde_json::from_str(&l).unwrap_or_else(|e| panic!("not a message ({e}): {l}"))
    }
    fn ask(&mut self, tool: &str, args: Value) {
        self.id += 1;
        let id = self.id;
        self.send(
            json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":tool,"arguments":args}}),
        );
    }
    fn call(&mut self, tool: &str, args: Value) -> (String, bool) {
        self.ask(tool, args);
        let a = self.answer();
        let r = &a["result"];
        (
            r["content"][0]["text"].as_str().unwrap_or("").to_string(),
            r["isError"].as_bool().unwrap_or(false),
        )
    }
    fn round(&mut self) -> (String, bool) {
        self.call("round_edges", json!({"size": 2.0, "near": [0.0, 0.0, 5.0]}))
    }
    fn volume(&mut self) -> String {
        let (t, e) = self.call("describe_model", json!({}));
        assert!(!e, "{t}");
        let v: Value = serde_json::from_str(&t).unwrap_or(Value::Null);
        v["bodies"][0]["volume_mm3"].to_string()
    }
    /// The client goes away: the server and its helper end.
    fn end(mut self) {
        let pid = self.child.id();
        let helpers = children(pid);
        drop(self.input.take());
        let t = Instant::now();
        while self.child.try_wait().unwrap().is_none() {
            assert!(t.elapsed() < Duration::from_secs(10), "the server does not end");
            std::thread::sleep(Duration::from_millis(20));
        }
        let gone =
            |p: &u32| std::fs::read_to_string(format!("/proc/{p}/stat")).map_or(true, |s| s.contains(") Z "));
        while !helpers.iter().all(gone) {
            assert!(
                t.elapsed() < Duration::from_secs(12),
                "a helper stays: {helpers:?}"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

/// The helper greets a moment after the start, and until then the server computes by itself: waits for it.
fn wait_for_helper(s: &Server) {
    let t = Instant::now();
    while children(s.child.id()).is_empty() && t.elapsed() < Duration::from_secs(20) {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(!children(s.child.id()).is_empty(), "the server has a helper");
    std::thread::sleep(Duration::from_secs(1));
}

/// Rounds an edge until the operation that never returns was met (a round before the greeting of the helper is made by the server and works).
fn first_failure(s: &mut Server, mut meanwhile: impl FnMut(&mut Server)) -> String {
    for _ in 0..20 {
        s.ask("round_edges", json!({"size": 2.0, "near": [0.0, 0.0, 5.0]}));
        meanwhile(s);
        let a = s.answer();
        let text = a["result"]["content"][0]["text"]
            .as_str()
            .unwrap_or("")
            .to_string();
        if a["result"]["isError"] == json!(true) {
            return text;
        }
        s.call("undo", json!({}));
        std::thread::sleep(Duration::from_millis(500));
    }
    panic!("no operation was taken by the helper");
}

#[test]
fn an_operation_that_never_returns_ends_with_the_time_limit() {
    let mut s = Server::start("3", &[("ROLIDIUM_TEST_HANG", "helper")]);
    assert!(!s.call("add_box", json!({"x": 40, "y": 30, "z": 10})).1);
    wait_for_helper(&s);
    let before = s.volume();
    let t = Instant::now();
    let said = first_failure(&mut s, |_| {});
    println!("after {:.1?}: {said}", t.elapsed());
    assert!(said.contains("time"), "{said}");
    assert!(t.elapsed() < Duration::from_secs(30));
    assert_eq!(s.volume(), before, "the model is as it was");
    let (t, e) = s.round();
    assert!(!e, "the next operation works: {t}");
    assert_ne!(s.volume(), before);
    s.end();
}

#[test]
fn a_helper_that_crashes_leaves_the_model_as_it_was() {
    let mut s = Server::start("60", &[("ROLIDIUM_TEST_HANG", "helper")]);
    assert!(!s.call("add_box", json!({"x": 40, "y": 30, "z": 10})).1);
    wait_for_helper(&s);
    let before = s.volume();
    let said = first_failure(&mut s, |s| {
        // the operation runs in the helper by now, or it is done
        std::thread::sleep(Duration::from_millis(700));
        for p in children(s.child.id()) {
            let _ = Command::new("kill").args(["-9", &p.to_string()]).status();
        }
    });
    println!("{said}");
    assert!(said.contains("ended unexpectedly"), "{said}");
    assert_eq!(s.volume(), before, "the model is as it was");
    let (t, e) = s.round();
    assert!(!e, "the next operation works: {t}");
    s.end();
}

#[test]
fn without_a_helper_that_works_the_program_computes_by_itself() {
    let mut s = Server::start("60", &[("ROLIDIUM_TEST_HELPER", "/bin/false")]);
    assert!(!s.call("add_box", json!({"x": 40, "y": 30, "z": 10})).1);
    let before = s.volume();
    let (t, e) = s.round();
    assert!(!e, "{t}");
    assert_ne!(s.volume(), before);
    assert!(children(s.child.id()).is_empty(), "nothing was started again");
    s.end();
}

#[test]
fn a_script_gives_the_same_with_the_helper_and_without_it() {
    let run = |env: (&str, &str)| {
        let o = Command::new(env!("CARGO_BIN_EXE_rolidium-cli"))
            .args([
                "exec",
                "box 40 30 10",
                "round 2 near 0 0 5",
                "shell 1.5 open z+",
                "info",
            ])
            .env_remove("ROLIDIUM_KERNEL_PROCESS")
            .env(env.0, env.1)
            .output()
            .unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        String::from_utf8_lossy(&o.stdout).into_owned()
    };
    let here = run(("ROLIDIUM_KERNEL_PROCESS", "0"));
    assert!(here.contains("volume"), "{here}");
    assert_eq!(run(("ROLIDIUM_THREADS", "2")), here);
    assert_eq!(run(("ROLIDIUM_TEST_HELPER", "/bin/false")), here);
}

/// The first operation of a script is made by the helper already.
#[test]
fn a_script_survives_the_crash_of_its_first_operation() {
    let c = Command::new(env!("CARGO_BIN_EXE_rolidium-cli"))
        .args(["exec", "box 40 30 10", "round 2 near 0 0 5"])
        .env_remove("ROLIDIUM_KERNEL_PROCESS")
        .env("ROLIDIUM_TEST_HANG", "helper")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let id = c.id();
    std::thread::sleep(Duration::from_secs(4));
    let helpers = children(id);
    // (the operation hangs in the helper, so both processes are here)
    assert!(!helpers.is_empty(), "the operation runs in a helper");
    for p in helpers {
        let _ = Command::new("kill").args(["-9", &p.to_string()]).status();
    }
    let o = c.wait_with_output().unwrap();
    let said = String::from_utf8_lossy(&o.stderr).into_owned();
    assert_eq!(o.status.code(), Some(1), "{said}");
    assert!(said.contains("ended unexpectedly"), "{said}");
}

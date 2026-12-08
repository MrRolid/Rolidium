// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The queue of the calls of the server (`Server::serve`). The calls are carried out one at a time; while one runs the others wait, and the reading goes on:
//! a call that the client cancels while it waits is never carried out, a cancel of the call that runs stops it, `queue_status` is answered at once, and a call that runs
//! longer than the time limit of a call is answered with the number of a job and goes on (`job_status` gives its answer; the calls behind it wait). The tool `batch`
//! carries several calls out as one: all or nothing, one step of Undo. A test binary of its own: the cancel flag of the kernel and the limits belong to the process.

use rolidium_cli::mcp::Server;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::time::{Duration, Instant};

static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// A server that serves on a thread: what the test writes is its input, what it answers is read line by line.
struct Client {
    input: std::io::PipeWriter,
    output: BufReader<std::io::PipeReader>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Client {
    fn start(limit: Duration) -> Client {
        // a call may stop for 0.4 s after its limit before it is answered as a job
        std::env::set_var("ROLIDIUM_MCP_GRACE_MS", "400");
        let (server_in, input) = std::io::pipe().unwrap();
        let (output, server_out) = std::io::pipe().unwrap();
        let thread = std::thread::spawn(move || {
            let mut s = Server::new(None, limit).unwrap();
            s.serve(BufReader::new(server_in), server_out).unwrap();
        });
        Client {
            input,
            output: BufReader::new(output),
            thread: Some(thread),
        }
    }

    fn send(&mut self, id: u64, tool: &str, args: Value) {
        let m = json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": {"name": tool, "arguments": args}});
        writeln!(self.input, "{m}").unwrap();
        self.input.flush().unwrap();
    }

    fn cancel(&mut self, id: u64) {
        let m = json!({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {"requestId": id, "reason": "the test gave it up"}});
        writeln!(self.input, "{m}").unwrap();
        self.input.flush().unwrap();
    }

    /// The next answer: its id, its text and whether it is an error.
    fn answer(&mut self) -> (u64, String, bool) {
        let mut line = String::new();
        assert!(self.output.read_line(&mut line).unwrap() > 0, "the server ended");
        let v: Value = serde_json::from_str(&line).unwrap();
        (
            v["id"].as_u64().unwrap_or(0),
            v["result"]["content"][0]["text"]
                .as_str()
                .unwrap_or("")
                .to_string(),
            v["result"]["isError"].as_bool().unwrap_or(false) || v.get("error").is_some(),
        )
    }

    fn call(&mut self, id: u64, tool: &str, args: Value) -> (String, bool) {
        self.send(id, tool, args);
        let (got, text, err) = self.answer();
        assert_eq!(got, id, "{text}");
        (text, err)
    }

    fn end(mut self) {
        drop(self.input);
        if let Some(t) = self.thread.take() {
            t.join().unwrap();
        }
    }
}

/// An analysis that takes a few seconds (a beam with small elements).
fn slow() -> Value {
    json!({"body": 1, "material": "steel S235", "fix": "-x", "force": "+x 0 0 -100", "size": 1.0, "quick": true, "image": false})
}

#[test]
fn a_call_that_is_cancelled_while_it_waits_is_never_carried_out() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let mut c = Client::start(Duration::from_secs(120));
    let (t, e) = c.call(1, "add_box", json!({"x": 60.0, "y": 12.0, "z": 8.0}));
    assert!(!e, "{t}");
    // a slow call, two calls behind it, and the first of the two is given up while it waits
    c.send(2, "analyze", slow());
    std::thread::sleep(Duration::from_millis(300));
    c.send(
        3,
        "add_box",
        json!({"x": 5.0, "y": 5.0, "z": 5.0, "name": "Never"}),
    );
    c.send(
        4,
        "add_cylinder",
        json!({"radius": 3.0, "height": 9.0, "name": "Kept"}),
    );
    std::thread::sleep(Duration::from_millis(200));
    // the queue is told at once, while the analysis runs
    let t0 = Instant::now();
    let (q, _) = c.call(10, "queue_status", json!({}));
    assert!(
        t0.elapsed() < Duration::from_secs(1),
        "queue_status is answered at once"
    );
    assert!(
        q.contains("running: 'analyze'")
            && q.contains("waiting: 2 call(s)")
            && q.contains("1. 'add_box'")
            && q.contains("2. 'add_cylinder'"),
        "{q}"
    );
    c.cancel(3);
    std::thread::sleep(Duration::from_millis(200));
    let (q, _) = c.call(11, "queue_status", json!({}));
    assert!(
        q.contains("waiting: 1 call(s)") && q.contains("never carried out): 1"),
        "{q}"
    );
    // the answers come in the order of the calls; there is none for the call that was given up
    let (id, text, err) = c.answer();
    assert!(
        id == 2 && !err && text.starts_with("RESULT:"),
        "{id}: {}",
        &text[..text.len().min(200)]
    );
    let (id, text, err) = c.answer();
    assert!(id == 4 && !err, "{id}: {text}");
    let (d, _) = c.call(5, "describe_model", json!({}));
    assert!(
        d.contains("\"Kept\"") && !d.contains("\"Never\""),
        "the cancelled call made no body: {d}"
    );
    let (q, _) = c.call(6, "queue_status", json!({}));
    assert!(
        q.contains("running: nothing")
            || q.contains("running: 'queue_status'")
            || q.contains("waiting: nothing"),
        "{q}"
    );
    c.end();
}

#[test]
fn a_cancel_of_the_call_that_runs_stops_it() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let mut c = Client::start(Duration::from_secs(120));
    c.call(1, "add_box", json!({"x": 80.0, "y": 14.0, "z": 9.0}));
    let mut args = slow();
    args["size"] = json!(0.7);
    c.send(2, "analyze", args);
    std::thread::sleep(Duration::from_millis(700));
    let t0 = Instant::now();
    c.cancel(2);
    let (id, text, err) = c.answer();
    assert!(
        id == 2 && err,
        "the call that was given up ends with an error: {text}"
    );
    assert!(text.to_lowercase().contains("cancel"), "{text}");
    assert!(
        t0.elapsed() < Duration::from_secs(20),
        "it stops soon: {:?}",
        t0.elapsed()
    );
    // the server goes on
    let (t, e) = c.call(3, "add_box", json!({"x": 5.0, "y": 5.0, "z": 5.0}));
    assert!(!e, "{t}");
    c.end();
}

#[test]
fn a_call_over_the_time_limit_becomes_a_job_and_the_calls_behind_it_wait() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    // the limit of a call is one second; the call below takes four and cannot be stopped
    std::env::set_var("ROLIDIUM_TEST_SLOW_MASS_MS", "4000");
    let mut c = Client::start(Duration::from_secs(1));
    c.call(1, "add_box", json!({"x": 80.0, "y": 14.0, "z": 9.0}));
    let t0 = Instant::now();
    c.send(2, "mass", json!({}));
    let (id, text, err) = c.answer();
    std::env::remove_var("ROLIDIUM_TEST_SLOW_MASS_MS");
    assert!(id == 2 && !err && text.contains("goes on as job 1"), "{text}");
    let told = t0.elapsed();
    assert!(
        told >= Duration::from_millis(1300) && told < Duration::from_secs(4),
        "told after the limit and the time to stop: {told:?}"
    );
    // a call made meanwhile waits; job_status and queue_status are answered at once
    c.send(3, "add_cylinder", json!({"radius": 3.0, "height": 9.0}));
    std::thread::sleep(Duration::from_millis(150));
    let (s, _) = c.call(20, "job_status", json!({}));
    if s.starts_with("running") {
        assert!(
            s.contains("job 1 'mass'") && s.contains("1 call(s) wait behind it"),
            "{s}"
        );
        let (q, _) = c.call(21, "queue_status", json!({}));
        assert!(
            q.contains("running: 'mass'") && q.contains("(job 1)") && q.contains("1. 'add_cylinder'"),
            "{q}"
        );
    }
    // the call behind the job is answered when the job is done; then job_status gives the answer of the job, once
    let (id, text, err) = c.answer();
    assert!(id == 3 && !err, "{id}: {text}");
    let (s, e) = c.call(22, "job_status", json!({}));
    assert!(
        !e && s.starts_with("done: job 1 'mass' took") && s.contains(" g"),
        "{}",
        &s[..s.len().min(300)]
    );
    let (s, _) = c.call(23, "job_status", json!({}));
    assert_eq!(s, "no job");
    c.end();
}

#[test]
fn a_batch_is_all_or_nothing_and_one_step_of_undo() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let mut s = Server::new(None, Duration::from_secs(60)).unwrap();
    let run = |s: &mut Server, calls: Value| {
        let r = s.call_tool("batch", &json!({"calls": calls})).unwrap();
        (r.text, r.is_error)
    };
    let (t, e) = run(
        &mut s,
        json!([
            {"tool": "add_box", "args": {"x": 40.0, "y": 30.0, "z": 10.0, "name": "Plate"}},
            {"tool": "add_hole", "args": {"points": [10.0, 10.0, 10.0, 30.0, 20.0, 10.0], "diameter": 4.0, "through": true}},
            {"tool": "set_color", "args": {"body": 1, "color": "red"}},
            {"tool": "add_cylinder", "args": {"radius": 3.0, "height": 9.0, "at": [60.0, 0.0, 0.0]}}
        ]),
    );
    assert!(
        !e && t.starts_with("batch: 4 steps done") && t.contains("2. add_hole") && t.contains("Now 2 bodies"),
        "{t}"
    );
    let d = &s.runner.doc;
    assert_eq!(d.bodies().len(), 2);
    let hole = std::f64::consts::PI * 4.0 * 10.0;
    assert!((d.bodies()[0].solid.volume().unwrap() - (12000.0 - 2.0 * hole)).abs() < 1e-3);
    // a batch whose third step fails leaves nothing of itself
    let (t, e) = run(
        &mut s,
        json!([
            {"tool": "add_box", "args": {"x": 5.0, "y": 5.0, "z": 5.0}},
            {"tool": "move_body", "args": {"body": 1, "dx": 100.0, "dy": 0.0, "dz": 0.0}},
            {"tool": "pull_face", "args": {"body": 9, "face": "top", "distance": 3.0}},
            {"tool": "add_box", "args": {"x": 6.0, "y": 6.0, "z": 6.0}}
        ]),
    );
    assert!(
        e && t.starts_with("Step 3 of 4 ('pull_face') failed") && t.contains("Nothing of the batch was kept"),
        "{t}"
    );
    let d = &s.runner.doc;
    assert_eq!(d.bodies().len(), 2, "the box of the first step is gone");
    assert!(
        d.bodies()[0].solid.props().unwrap().min.x.abs() < 1e-9,
        "the move of the second step is taken back"
    );
    // what cannot be inside a batch
    let (t, e) = run(&mut s, json!([{"tool": "batch", "args": {"calls": []}}]));
    assert!(e && t.contains("cannot be used inside a batch"), "{t}");
    // one step of Undo takes the whole first batch back
    assert!(s.runner.doc.undo());
    assert_eq!(
        s.runner.doc.bodies().len(),
        0,
        "one Undo: the four steps of the batch"
    );
}

// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The time limit of an MCP call on a calculation that does not look at the cancel flag (D177): the pull of the top of a tube with a thread inside and a round
//! runs for minutes in the removal of the round. With a limit of 2 s the call ends soon after the limit with an error that says after how many seconds it was
//! cancelled, the model is unchanged and the next call is served at once. A test binary of its own: the cancel flag of the kernel is global.
use rolidium_cli::mcp::Server;
use serde_json::{json, Value};
use std::time::{Duration, Instant};

/// The bodies keep their numbers in the server (the thread is body 3 after the cut used up body 2).
const THREADED_TUBE: &str = "cylinder 20 30
cylinder 8 30 at 0 0 0
combine cut 1 2
helix radius 8 pitch 2.5 height 33 at 0 0 0
sketch xz 0
line 8.6 0.3 7.2 1.0
line 7.2 1.0 8.6 1.7
line 8.6 1.7 8.6 0.3
sweep 0 curve 1 new
combine merge 1 3
round 1 near 20 0 30";

fn call(s: &mut Server, tool: &str, args: Value) -> Value {
    let req = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": tool, "arguments": args}});
    let ans: Value = serde_json::from_str(&s.handle(&req.to_string()).unwrap()).unwrap();
    ans["result"].clone()
}

fn text(r: &Value) -> String {
    r["content"][0]["text"].as_str().unwrap_or("").to_string()
}

#[test]
fn a_pull_that_runs_for_minutes_ends_at_the_limit_with_its_time_and_the_model_unchanged() {
    let mut s = Server::new(None, Duration::from_secs(2)).unwrap();
    s.runner.quiet = true;
    s.runner
        .run_script(THREADED_TUBE)
        .unwrap_or_else(|e| panic!("{e}"));
    let before = text(&call(&mut s, "describe_model", json!({})));
    let t = Instant::now();
    let r = call(&mut s, "pull_face", json!({"face": "top", "distance": -12}));
    let took = t.elapsed();
    eprintln!("{:.2} s: {}", took.as_secs_f64(), text(&r));
    assert_eq!(r["isError"], true, "{}", text(&r));
    let e = text(&r);
    assert!(
        e.contains("cancelled after") && e.contains("time limit of 2 s"),
        "{e}"
    );
    assert!(e.contains("unchanged"), "{e}");
    assert!(took < Duration::from_secs(5), "the answer came after {took:?}");
    assert_eq!(text(&call(&mut s, "describe_model", json!({}))), before);
    // the next call is served at once
    let t = Instant::now();
    let r = call(&mut s, "add_box", json!({"x": 5, "y": 5, "z": 5}));
    assert!(r["isError"].is_null(), "{}", text(&r));
    assert!(t.elapsed() < Duration::from_secs(2), "{:?}", t.elapsed());
}

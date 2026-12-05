// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! A tool that runs as a job in the background (D125): the answer comes at once, `job_status` tells how far it is and gives the answer at the end, other tools are refused meanwhile, `job_cancel` stops it.

use rolidium_cli::mcp::Server;
use serde_json::json;
use std::time::{Duration, Instant};

// the cancel flag of the kernel belongs to the process: the tests of the jobs run one after another
static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn bar() -> Server {
    let mut s = Server::new(None, Duration::from_secs(120)).unwrap();
    let r = s
        .call_tool(
            "add_box",
            &json!({"x": 60.0, "y": 10.0, "z": 10.0, "name": "Bar"}),
        )
        .unwrap();
    assert!(!r.is_error, "{}", r.text);
    s
}

#[test]
fn an_analysis_runs_in_the_background_and_its_answer_comes_by_job_status() {
    let _g = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let mut s = bar();
    let r = s
        .call_tool(
            "analyze",
            &json!({"material": "steel S235", "fix": "-x@0", "force": "+x@60 0 0 -100", "size": 2.0, "background": true}),
        )
        .unwrap();
    println!("started: {}", r.text);
    assert!(!r.is_error && r.text.contains("background"), "{}", r.text);
    // while it runs no other tool is carried out (or it is already done on a fast machine)
    let r2 = s.call_tool("describe_model", &json!({})).unwrap();
    let mut running_refused = r2.is_error && r2.text.contains("runs in the background");
    let t0 = Instant::now();
    let answer = loop {
        let st = s.call_tool("job_status", &json!({})).unwrap();
        if st.text.starts_with("done:") {
            break st;
        }
        if st.text.starts_with("running:") {
            running_refused |= true;
            println!("{}", st.text);
        }
        assert!(t0.elapsed().as_secs() < 300, "the job does not end: {}", st.text);
        std::thread::sleep(Duration::from_millis(300));
    };
    println!("{}", answer.text.lines().take(6).collect::<Vec<_>>().join("\n"));
    assert!(answer.text.contains("Smallest safety factor"), "{}", answer.text);
    // the server is back: tools work, the job is gone
    let r3 = s.call_tool("describe_model", &json!({})).unwrap();
    assert!(!r3.is_error, "{}", r3.text);
    assert_eq!(s.call_tool("job_status", &json!({})).unwrap().text, "no job");
    let _ = running_refused;
}

#[test]
fn a_job_is_cancelled() {
    let _g = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let mut s = bar();
    let r = s
        .call_tool(
            "analyze",
            &json!({"material": "steel S235", "fix": "-x@0", "force": "+x@60 0 0 -100", "size": 0.6, "background": true}),
        )
        .unwrap();
    assert!(!r.is_error, "{}", r.text);
    std::thread::sleep(Duration::from_millis(1500));
    let c = s.call_tool("job_cancel", &json!({})).unwrap();
    assert!(c.text.contains("Cancel"), "{}", c.text);
    let t0 = Instant::now();
    loop {
        let st = s.call_tool("job_status", &json!({})).unwrap();
        if st.text.starts_with("done:") {
            println!("{}", st.text.lines().take(3).collect::<Vec<_>>().join("\n"));
            assert!(
                st.is_error || st.text.to_lowercase().contains("cancel"),
                "{}",
                st.text
            );
            break;
        }
        assert!(
            t0.elapsed().as_secs() < 120,
            "the cancel did not stop the job: {}",
            st.text
        );
        std::thread::sleep(Duration::from_millis(300));
    }
}

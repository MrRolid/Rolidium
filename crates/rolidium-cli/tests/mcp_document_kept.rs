// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The document after a step that does not work. A tool that is refused, cancelled or stopped by the time limit, in the foreground and as a job in the background, leaves the
//! document exactly as it was before it, the next call sees it, and a file can be opened and the work goes on. (With the live window of 0.5.0-rc.1 a merge that failed in the
//! background left an empty document: the server that stands in while a job runs had an empty document, the window took it, and the failed job gave back the empty one.)
//! A test binary of its own: the cancel flag of the kernel belongs to the process.

use rolidium_cli::mcp::Server;
use rolidium_doc::Document;
use serde_json::{json, Value};
use std::time::{Duration, Instant};

static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn tool(s: &mut Server, name: &str, args: Value) -> (String, bool) {
    let r = s.call_tool(name, &args).unwrap();
    (r.text, r.is_error)
}

fn ok(s: &mut Server, name: &str, args: Value) -> String {
    let (t, e) = tool(s, name, args);
    assert!(!e, "{name}: {t}");
    t
}

/// What identifies the state of a document: which document, how many changes, and its bodies with their volumes.
fn state(d: &Document) -> (u64, u64, Vec<(u64, String, i64)>) {
    (
        d.lineage(),
        d.revision(),
        d.bodies()
            .iter()
            .map(|b| {
                (
                    b.id,
                    b.name.clone(),
                    (b.solid.volume().unwrap() * 1000.0).round() as i64,
                )
            })
            .collect(),
    )
}

fn work_dir(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("rolidium-doc-kept-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A plate, a block that lies on it with a face, a block that touches the plate along one edge only, and a block far away.
fn four_bodies(s: &mut Server) {
    ok(s, "add_box", json!({"x": 100, "y": 60, "z": 5, "name": "Plate"}));
    ok(
        s,
        "add_box",
        json!({"x": 20, "y": 20, "z": 20, "name": "On the face"}),
    );
    ok(s, "move_body", json!({"dx": 10, "dy": 10, "dz": 5, "body": 2}));
    ok(
        s,
        "add_box",
        json!({"x": 20, "y": 20, "z": 20, "name": "At the edge"}),
    );
    ok(s, "move_body", json!({"dx": 100, "dy": 0, "dz": 5, "body": 3}));
    ok(
        s,
        "add_box",
        json!({"x": 20, "y": 20, "z": 20, "name": "Far away"}),
    );
    ok(s, "move_body", json!({"dx": 300, "dy": 0, "dz": 0, "body": 4}));
}

fn job_end(s: &mut Server) -> (String, bool) {
    let t0 = Instant::now();
    loop {
        let (t, e) = tool(s, "job_status", json!({}));
        if !t.starts_with("running") {
            return (t, e);
        }
        assert!(t0.elapsed().as_secs() < 300, "the job does not end: {t}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// A thread groove swept along a helix: slow enough to be cancelled.
fn prepare_sweep(s: &mut Server) {
    ok(s, "start_sketch", json!({"on": "xy"}));
    ok(s, "sketch_circle", json!({"cx": 0, "cy": 0, "diameter": 10}));
    ok(s, "pull_region", json!({"region": 0, "distance": 20}));
    ok(
        s,
        "add_helix",
        json!({"radius": 5, "pitch": 0.5, "height": 23, "at": [0, 0, -1.5]}),
    );
    ok(s, "start_sketch", json!({"on": "xz"}));
    for (a, b) in [
        ((4.8, -1.5), (5.3, -1.3)),
        ((5.3, -1.3), (5.3, -1.7)),
        ((5.3, -1.7), (4.8, -1.5)),
    ] {
        ok(
            s,
            "sketch_line",
            json!({"x1": a.0, "y1": a.1, "x2": b.0, "y2": b.1}),
        );
    }
}

#[test]
fn a_refused_step_in_the_foreground_and_in_the_background_leaves_the_document() {
    let _g = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let mut s = Server::new(None, Duration::from_secs(120)).unwrap();
    four_bodies(&mut s);
    let before = state(&s.runner.doc);
    let described = ok(&mut s, "describe_model", json!({}));

    // in the foreground: bodies that are apart; and a merge of several of which the last one is apart (the first steps of it are not kept)
    for tools in [json!([4]), json!([2, 4]), json!([2, 3, 4])] {
        let (t, e) = tool(
            &mut s,
            "combine_bodies",
            json!({"op": "merge", "target": 1, "tools": tools, "sequential": true}),
        );
        assert!(e, "a merge with a body that is apart is refused: {t}");
        assert_eq!(
            state(&s.runner.doc),
            before,
            "after the refused merge of {tools}: {t}"
        );
        assert_eq!(ok(&mut s, "describe_model", json!({})), described);
    }

    // in the background: the server that stands in holds the document while the job runs (the live window takes the document of its server after every call)
    for tools in [json!([4]), json!([2, 4])] {
        let (t, e) = tool(
            &mut s,
            "combine_bodies",
            json!({"op": "merge", "target": 1, "tools": tools, "sequential": true, "background": true}),
        );
        assert!(!e && t.contains("Started"), "{t}");
        assert_eq!(
            state(&s.runner.doc),
            before,
            "the document of the server while the job runs"
        );
        let (t, e) = job_end(&mut s);
        println!("{}", t.lines().take(2).collect::<Vec<_>>().join(" | "));
        assert!(e && t.starts_with("done:"), "the job ends with the refusal: {t}");
        assert_eq!(state(&s.runner.doc), before, "after the refused job");
        assert_eq!(ok(&mut s, "describe_model", json!({})), described);
        assert_eq!(tool(&mut s, "job_status", json!({})).0, "no job");
    }

    // bodies that lie on each other with a face, and bodies that touch along an edge only: whatever the kernel answers, the document is whole
    for tools in [json!([3]), json!([2])] {
        let was = state(&s.runner.doc);
        let (t, e) = tool(
            &mut s,
            "combine_bodies",
            json!({"op": "merge", "target": 1, "tools": tools, "background": true}),
        );
        assert!(!e, "{t}");
        assert_eq!(state(&s.runner.doc), was);
        let (t, e) = job_end(&mut s);
        println!(
            "merge of {tools}: {}",
            t.lines().take(2).collect::<Vec<_>>().join(" | ")
        );
        let now = state(&s.runner.doc);
        if e {
            assert_eq!(now, was, "a merge that is refused changes nothing: {t}");
        } else {
            assert_eq!(
                now.2.len(),
                was.2.len() - 1,
                "a merge that is made takes one body: {t}"
            );
        }
        let text = ok(&mut s, "describe_model", json!({}));
        assert_eq!(text.matches("\"number\":").count(), now.2.len(), "{text}");
    }
}

#[test]
fn a_cancelled_step_and_a_step_stopped_by_the_time_limit_leave_the_document() {
    let _g = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    // the time limit in the foreground
    let mut s = Server::new(None, Duration::from_millis(60)).unwrap();
    prepare_sweep(&mut s);
    let before = state(&s.runner.doc);
    let described = ok(&mut s, "describe_model", json!({}));
    let sweep = json!({"region": 0, "curve": 1, "mode": "cut"});
    let (t, e) = tool(&mut s, "sweep_along_path", sweep.clone());
    assert!(e && t.contains("time limit"), "{t}");
    assert_eq!(state(&s.runner.doc), before);
    assert_eq!(ok(&mut s, "describe_model", json!({})), described);

    // the time limit of a job in the background
    s.job_limit = Duration::from_millis(60);
    let mut bg = sweep.clone();
    bg["background"] = json!(true);
    let (t, e) = tool(&mut s, "sweep_along_path", bg.clone());
    assert!(!e, "{t}");
    assert_eq!(state(&s.runner.doc), before, "while the job runs");
    let (t, e) = job_end(&mut s);
    println!("{}", t.lines().take(2).collect::<Vec<_>>().join(" | "));
    assert!(e && t.contains("time limit"), "{t}");
    assert_eq!(state(&s.runner.doc), before, "after the job that ran out of time");
    assert_eq!(ok(&mut s, "describe_model", json!({})), described);

    // a job that is cancelled
    s.job_limit = Duration::from_secs(3600);
    let (t, e) = tool(&mut s, "sweep_along_path", bg);
    assert!(!e, "{t}");
    std::thread::sleep(Duration::from_millis(30));
    let (t, _) = tool(&mut s, "job_cancel", json!({}));
    println!("{t}");
    let (t, e) = job_end(&mut s);
    println!("{}", t.lines().take(2).collect::<Vec<_>>().join(" | "));
    if e {
        assert_eq!(state(&s.runner.doc), before, "after the cancelled job: {t}");
        assert_eq!(ok(&mut s, "describe_model", json!({})), described);
    } else {
        // the sweep was quicker than the cancel on this machine: then it is made, and whole
        assert_eq!(state(&s.runner.doc).2.len(), before.2.len());
    }
    // and the work goes on
    ok(&mut s, "add_box", json!({"x": 5, "y": 5, "z": 5}));
    assert_eq!(s.runner.doc.bodies().len(), before.2.len() + 1);
}

#[test]
fn the_window_keeps_its_document_through_a_job_and_a_file_is_opened_after_a_failure() {
    let _g = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let dir = work_dir("open");
    let mut s = Server::new(Some(&dir), Duration::from_secs(120)).unwrap();
    four_bodies(&mut s);
    ok(&mut s, "save_document", json!({"path": "four.rolidium"}));
    // the live window: it hands its document to the server before every call and takes the document of the server after a call that changed it
    let mut window: Document = s.runner.doc.clone();
    let live = |s: &mut Server, window: &mut Document, name: &str, args: Value| -> (String, bool) {
        let before = window.clone();
        s.runner.doc = window.clone();
        let (t, e) = tool(s, name, args);
        if e {
            s.runner.doc = before;
        } else if s.runner.doc.revision() != window.revision() || s.runner.doc.lineage() != window.lineage() {
            *window = s.runner.doc.clone();
        }
        (t, e)
    };
    let before = state(&window);

    let (t, e) = live(
        &mut s,
        &mut window,
        "combine_bodies",
        json!({"op": "merge", "target": 1, "tools": [4], "background": true}),
    );
    assert!(!e, "{t}");
    assert_eq!(state(&window), before, "the window while the job runs");
    let t0 = Instant::now();
    loop {
        let (t, e) = live(&mut s, &mut window, "job_status", json!({}));
        if !t.starts_with("running") {
            assert!(e, "{t}");
            break;
        }
        assert!(t0.elapsed().as_secs() < 120);
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(state(&window), before, "the window after the job that failed");
    let (t, e) = live(&mut s, &mut window, "describe_model", json!({}));
    assert!(!e && t.matches("\"number\":").count() == 4, "{t}");

    // the person changes the model while a job runs: the result of the job is not laid over the change
    let (t, e) = live(
        &mut s,
        &mut window,
        "combine_bodies",
        json!({"op": "merge", "target": 1, "tools": [2], "background": true}),
    );
    assert!(!e, "{t}");
    {
        // (the change of the person, made on the document of the window)
        let mut r = rolidium_cli::Runner::new();
        r.quiet = true;
        r.doc = window.clone();
        r.run_line("box 3 3 3").unwrap();
        window = r.doc.clone();
    }
    let changed = state(&window);
    assert_eq!(changed.2.len(), 5);
    let t0 = Instant::now();
    let answer = loop {
        let (t, e) = live(&mut s, &mut window, "job_status", json!({}));
        if !t.starts_with("running") {
            break (t, e);
        }
        assert!(t0.elapsed().as_secs() < 120);
        std::thread::sleep(Duration::from_millis(50));
    };
    println!("{}", answer.0);
    assert!(
        answer.1 && answer.0.contains("was changed while the job ran"),
        "{}",
        answer.0
    );
    assert_eq!(state(&window), changed, "the change of the person stays");

    // a new document, then the file: the window shows the file (both start their count of changes at zero)
    let (t, e) = live(&mut s, &mut window, "new_document", json!({}));
    assert!(!e, "{t}");
    assert_eq!(window.bodies().len(), 0);
    let (t, e) = live(
        &mut s,
        &mut window,
        "open_document",
        json!({"path": "four.rolidium"}),
    );
    assert!(!e && t.contains("4 body"), "{t}");
    assert_eq!(window.bodies().len(), 4, "the window shows the opened file");
    let (t, e) = live(&mut s, &mut window, "describe_model", json!({}));
    assert!(!e && t.matches("\"number\":").count() == 4, "{t}");
    let (t, e) = live(&mut s, &mut window, "add_box", json!({"x": 5, "y": 5, "z": 5}));
    assert!(!e, "{t}");
    assert_eq!(window.bodies().len(), 5);
}

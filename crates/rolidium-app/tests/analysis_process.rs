// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The mesh generator of the strength analysis runs in a process of its own (the program itself, started with an internal argument). On some valid closed surfaces the library ends its process (a body of
//! 1 728 flat faces from a triangle mesh: an abort inside its mesher of the surface, depending on the order of the triangles only); the program then goes on: the surface is given again in another order, and
//! when no order works the simpler mesh is used and the result says so. Before, the whole program ended with "Aborted", the exit code 134 and nothing in the log.
//! Also: twenty analyses one after another in one process with eight threads.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const EXE: &str = env!("CARGO_BIN_EXE_rolidium");

fn work(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("rolidium-analysis-process-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A beam 60 x 12 x 8 mm as a document, and a setup that holds one end and loads the other.
fn beam(dir: &Path) {
    let out = Command::new(EXE)
        .args(["cli", "exec", "box 60 12 8", "--file"])
        .arg(dir.join("beam.rolidium"))
        .arg("--save")
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    std::fs::write(
        dir.join("setup.txt"),
        "model beam.rolidium\nmaterial steel S235\nsize 3\nfix face near 0 6 4\nforce face near 60 6 4 0 0 -100\n",
    )
    .unwrap();
}

fn analyze(dir: &Path, faults: u32) -> (Option<i32>, String, String) {
    let counter = dir.join("faults.txt");
    std::fs::write(&counter, faults.to_string()).unwrap();
    let out = Command::new(EXE)
        .current_dir(dir)
        .args(["analyze", "setup.txt"])
        .env("ROLIDIUM_TEST_MESH_FAULT", &counter)
        .env("ROLIDIUM_FEA_DEBUG", "1")
        .output()
        .unwrap();
    (
        out.status.code(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn a_mesh_generator_that_ends_its_process_twice_is_run_again_and_the_analysis_gives_its_result() {
    let dir = work("twice");
    beam(&dir);
    let (code, out, err) = analyze(&dir, 0);
    assert_eq!(code, Some(0), "{out}\n{err}");
    let clean = out.clone();
    assert!(
        clean.contains("RESULT:") && !err.contains("in the order number"),
        "{out}\n{err}"
    );
    let (code, out, err) = analyze(&dir, 2);
    assert_eq!(
        code,
        Some(0),
        "the program does not end with the mesh generator: {out}\n{err}"
    );
    assert!(out.contains("RESULT:"), "{out}");
    assert!(
        err.contains("took the surface in the order number 2"),
        "the surface was given again in another order: {err}"
    );
    assert!(
        !out.contains("lattice"),
        "the mesh is the one of the mesh generator: {out}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_mesh_generator_that_always_ends_its_process_leaves_the_simpler_mesh_and_a_note() {
    let dir = work("always");
    beam(&dir);
    let (code, out, err) = analyze(&dir, 1000);
    assert_eq!(
        code,
        Some(0),
        "the program goes on with the simpler mesh: {out}\n{err}"
    );
    assert!(out.contains("RESULT:"), "{out}");
    assert!(
        out.contains("ended unexpectedly while meshing the surface") && out.contains("signal 6"),
        "the result says what happened to the mesh generator: {out}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn twenty_analyses_one_after_another_with_eight_threads() {
    let dir = work("twenty");
    beam(&dir);
    let mut child = Command::new(EXE)
        .args(["mcp", "--root"])
        .arg(&dir)
        .env("ROLIDIUM_FEA_THREADS", "8")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let mut ask = |id: u32, method: &str, params: serde_json::Value| -> serde_json::Value {
        writeln!(
            stdin,
            "{}",
            serde_json::json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})
        )
        .unwrap();
        stdin.flush().unwrap();
        loop {
            let mut line = String::new();
            assert!(
                out.read_line(&mut line).unwrap() > 0,
                "the server ended (analysis {id})"
            );
            let v: serde_json::Value = serde_json::from_str(&line).unwrap();
            if v["id"] == id {
                return v;
            }
        }
    };
    ask(
        1,
        "initialize",
        serde_json::json!({"protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": {"name": "t", "version": "1"}}),
    );
    let call = |name: &str, args: serde_json::Value| serde_json::json!({"name": name, "arguments": args});
    let r = ask(
        2,
        "tools/call",
        call("open_document", serde_json::json!({"path": "beam.rolidium"})),
    );
    assert!(r["result"]["isError"] != true, "{r}");
    let mut movements = Vec::new();
    for i in 0..20u32 {
        // a size of its own every time: every analysis makes its mesh, none is taken from the one before
        let size = 2.0 + 0.05 * f64::from(i);
        let r = ask(
            10 + i,
            "tools/call",
            call(
                "analyze",
                serde_json::json!({"body": 1, "material": "steel S235", "fix": "-x", "force": "+x 0 0 -100", "size": size, "quick": true, "image": false}),
            ),
        );
        let text = r["result"]["content"][0]["text"]
            .as_str()
            .unwrap_or_default()
            .to_string();
        assert!(
            r["result"]["isError"] != true && text.starts_with("RESULT:"),
            "analysis {i}: {text}"
        );
        let line = text
            .lines()
            .find(|l| l.starts_with("Largest movement:"))
            .unwrap_or_default();
        let mm: f64 = line
            .trim_start_matches("Largest movement:")
            .split_whitespace()
            .next()
            .and_then(|v| v.parse().ok())
            .unwrap_or(f64::NAN);
        movements.push(mm);
    }
    drop(stdin);
    let status = child.wait().unwrap();
    assert!(status.success(), "the server ended properly: {status:?}");
    // the same beam every time: the movement of the end is the same within the difference of the meshes (F L^3 / 3 E I = 0.0670 mm)
    let (lo, hi) = movements
        .iter()
        .fold((f64::MAX, f64::MIN), |a, m| (a.0.min(*m), a.1.max(*m)));
    println!("largest movement over the twenty analyses: {lo} to {hi} mm");
    assert!(lo > 0.060 && hi < 0.075 && hi / lo < 1.03, "{movements:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

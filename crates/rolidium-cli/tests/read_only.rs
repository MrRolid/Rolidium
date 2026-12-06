// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Reading a model must not write it: after the commands that only look (the command line with `--file`, the strength analysis from a setup file, and the tools of the MCP that open, describe, take a picture,
//! analyse and check collisions) the file has the same content and the same time of change. Only `save` (or `--save`) writes.

use rolidium_cli::mcp::Server;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::Duration;

fn fingerprint(p: &Path) -> (Vec<u8>, std::time::SystemTime) {
    (
        std::fs::read(p).unwrap(),
        std::fs::metadata(p).unwrap().modified().unwrap(),
    )
}

fn work_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("rolidium-read-only-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn copy_of_bracket(dir: &Path) -> PathBuf {
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/models/01-bracket.rolidium");
    let to = dir.join("bracket.rolidium");
    std::fs::copy(src, &to).unwrap();
    // the time of change of the copy is in the past, so that a write shows
    let old = std::time::SystemTime::now() - Duration::from_secs(3600);
    std::fs::File::options()
        .write(true)
        .open(&to)
        .unwrap()
        .set_modified(old)
        .unwrap();
    to
}

fn call(s: &mut Server, tool: &str, args: Value) -> String {
    let req = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": tool, "arguments": args}});
    let ans: Value = serde_json::from_str(&s.handle(&req.to_string()).unwrap()).unwrap();
    ans["result"]["content"][0]["text"]
        .as_str()
        .unwrap_or("")
        .to_string()
}

#[test]
fn the_command_line_does_not_write_a_file_that_it_only_reads() {
    let d = work_dir("cli");
    let f = copy_of_bracket(&d);
    let before = fingerprint(&f);
    let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    for script in ["describe", "info", "box 10 10 10"] {
        let code = rolidium_cli::entry::cli(a(&["exec", script, "--file", f.to_str().unwrap()]));
        assert_eq!(code, 0, "{script}");
    }
    assert!(
        fingerprint(&f) == before,
        "the file was written by a command line that only reads it"
    );
    // the setup of the strength analysis names a model: the analysis only reads it
    let setup = d.join("setup.txt");
    std::fs::write(
        &setup,
        format!(
            "model {}\nmaterial steel S235\nsize 4\nfix face 1\nforce face 8 100 0 0\nquick\n",
            f.display()
        ),
    )
    .unwrap();
    let _ = rolidium_cli::entry::cli(a(&["analyze", setup.to_str().unwrap()]));
    assert!(fingerprint(&f) == before, "the file was written by the analysis");
    // and with `--save` it is written
    let code = rolidium_cli::entry::cli(a(&[
        "exec",
        "box 10 10 10",
        "--file",
        f.to_str().unwrap(),
        "--save",
    ]));
    assert_eq!(code, 0);
    assert!(fingerprint(&f) != before, "`--save` did not write");
}

#[test]
fn the_tools_of_the_mcp_that_look_do_not_write_the_file() {
    let d = work_dir("mcp");
    let f = copy_of_bracket(&d);
    let before = fingerprint(&f);
    let mut s = Server::new(Some(&d), Duration::from_secs(300)).unwrap();
    let t = call(&mut s, "open_document", json!({"path": "bracket.rolidium"}));
    assert!(!t.is_empty(), "{t}");
    call(&mut s, "describe_model", json!({}));
    call(&mut s, "snapshot_view", json!({"view": "iso"}));
    call(&mut s, "check_collisions", json!({}));
    let t = call(
        &mut s,
        "analyze",
        json!({"material": "steel S235", "fix": "face:1", "force": "face:8 100 0 0", "size": 4, "quick": true}),
    );
    eprintln!("{}", t.lines().take(3).collect::<Vec<_>>().join("\n"));
    assert!(fingerprint(&f) == before, "a tool that only looks wrote the file");
    // only `save` writes
    call(&mut s, "add_box", json!({"x": 5, "y": 5, "z": 5}));
    assert!(fingerprint(&f) == before, "an edit wrote the file before `save`");
}

/// A copy of the model that was written by mistake by a command that only looked (a private file: `ROLIDIUM_TEST_TUNNEL`): it opens, is one valid closed solid with 328 faces and the volume of the original, and
/// reading it again does not change the file.
#[test]
fn the_model_of_the_tunnel_is_one_valid_closed_solid_and_reading_does_not_change_it() {
    let Ok(p) = std::env::var("ROLIDIUM_TEST_TUNNEL") else {
        eprintln!("ROLIDIUM_TEST_TUNNEL is not set: skipped");
        return;
    };
    let path = PathBuf::from(p);
    let before = fingerprint(&path);
    let mut s = Server::new(None, Duration::from_secs(300)).unwrap();
    s.runner.open_file(&path).unwrap();
    assert_eq!(s.runner.doc.bodies().len(), 1);
    let b = &s.runner.doc.bodies()[0];
    assert!(b.solid.is_valid(), "the body is a valid solid");
    assert_eq!(b.solid.face_count(), 328);
    let v = b.solid.volume().unwrap();
    assert!((v - 158_674.343).abs() < 0.01, "volume {v}");
    let t = call(&mut s, "check_topology", json!({}));
    eprintln!("{t}");
    assert!(t.to_lowercase().contains("closed"), "{t}");
    assert!(fingerprint(&path) == before, "reading changed the file");
}

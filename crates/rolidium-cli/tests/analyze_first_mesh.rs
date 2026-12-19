// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The output of `rolidium analyze` has the line of the first mesh, as the window and the MCP (R3-1): its elements, its nodes and the memory by its nodes, next to the forecast.

use std::process::Command;

#[test]
fn the_output_of_analyze_has_the_line_of_the_first_mesh() {
    let dir = std::env::temp_dir().join(format!("rolidium-analyze-first-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let exe = env!("CARGO_BIN_EXE_rolidium-cli");
    let made = Command::new(exe)
        .args(["exec", "box 100 10 10", "--file"])
        .arg(dir.join("beam.rolidium"))
        .arg("--save")
        .output()
        .unwrap();
    assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
    std::fs::write(
        dir.join("beam.txt"),
        "model beam.rolidium\nmaterial steel S235\nsize 2.5\nfix face near 0 5 5\nforce face near 100 5 5 0 0 -100\n",
    )
    .unwrap();
    let out = Command::new(exe)
        .arg("analyze")
        .arg(dir.join("beam.txt"))
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{text}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let line = text
        .lines()
        .find(|l| l.starts_with("The first mesh made: "))
        .unwrap_or_else(|| panic!("no line of the first mesh:\n{text}"));
    println!("{line}");
    assert!(
        line.contains(" elements, ")
            && line.contains(" nodes, about ")
            && line.contains("(the forecast said about "),
        "{line}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! `--file <path> --save` with a path that has spaces (R4-2): the path was cut at the first space, and the document was written to another file, over whatever was there.

use std::process::Command;

#[test]
fn a_document_is_saved_to_the_whole_path() {
    let dir = std::env::temp_dir().join(format!("rolidium file with spaces {}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("my"), "a file of somebody").unwrap();
    let file = dir.join("my part # 2.rolidium");
    for script in ["box 10 20 30", "box 5 5 5"] {
        let o = Command::new(env!("CARGO_BIN_EXE_rolidium-cli"))
            .args(["exec", script, "--file"])
            .arg(&file)
            .arg("--save")
            .output()
            .unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    }
    let doc = rolidium_doc::file::load_file(&file).expect("the file is a document");
    assert_eq!(doc.state.bodies.len(), 2, "both runs worked on the same file");
    assert_eq!(
        std::fs::read_to_string(dir.join("my")).unwrap(),
        "a file of somebody"
    );
    let names: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .map(|e| e.file_name())
        .collect();
    assert!(
        names.iter().all(|n| n.to_string_lossy().starts_with("my")),
        "{names:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

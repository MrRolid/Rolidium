// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The sketches of every example document open as they were drawn: the shapes, the pieces of smooth curves and the regions with their areas do not change when a
//! document is opened, saved and opened again. With `ROLIDIUM_SKETCH_PRINT=<file>` the print of all the sketches is written to that file (to compare two versions).

use rolidium_doc::file::{load_file, load_from_bytes};
use std::path::{Path, PathBuf};

fn documents(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(list) = std::fs::read_dir(dir) else { return };
    let mut list: Vec<_> = list.flatten().map(|e| e.path()).collect();
    list.sort();
    for p in list {
        if p.is_dir() {
            documents(&p, out);
        } else if p.extension().is_some_and(|e| e == "rolidium") {
            out.push(p);
        }
    }
}

/// The geometry of the sketches of a state as text: every shape with its numbers rounded to 1e-9, the smooth pieces, the regions and their areas.
fn print(state: &rolidium_doc::State) -> String {
    let r = |v: f64| format!("{:.9}", v);
    let mut s = String::new();
    for sk in &state.sketches {
        s += &format!("sketch {} '{}'\n", sk.id, sk.name);
        for (_, e) in sk.sketch.entities() {
            let t = match *e {
                rolidium_doc::rolidium_sketch::Entity::Line { a, b } => {
                    format!("line {} {} {} {}", r(a.x), r(a.y), r(b.x), r(b.y))
                }
                rolidium_doc::rolidium_sketch::Entity::Rect { a, b } => {
                    format!("rect {} {} {} {}", r(a.x), r(a.y), r(b.x), r(b.y))
                }
                rolidium_doc::rolidium_sketch::Entity::Axis { a, b } => {
                    format!("axis {} {} {} {}", r(a.x), r(a.y), r(b.x), r(b.y))
                }
                rolidium_doc::rolidium_sketch::Entity::Circle { center, radius } => {
                    format!("circle {} {} {}", r(center.x), r(center.y), r(radius))
                }
                rolidium_doc::rolidium_sketch::Entity::Arc {
                    center,
                    radius,
                    start,
                    sweep,
                } => format!(
                    "arc {} {} {} {} {}",
                    r(center.x),
                    r(center.y),
                    r(radius),
                    r(start),
                    r(sweep)
                ),
            };
            s += &format!("  {t}\n");
        }
        s += &format!("  smooth {:?}\n", sk.sketch.smooth_places());
        for g in sk.sketch.regions() {
            s += &format!("  region area {:.6} holes {}\n", g.area(), g.holes.len());
        }
    }
    s
}

#[test]
fn the_sketches_of_the_examples_open_as_they_were_drawn() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut list = Vec::new();
    documents(&root, &mut list);
    assert!(
        list.len() >= 10,
        "the example documents are found: {}",
        list.len()
    );
    let mut all = String::new();
    for p in &list {
        let loaded = load_file(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
        let first = print(&loaded.state);
        // saved and opened again: the same sketches
        let doc = rolidium_doc::Document::from_loaded(loaded);
        let bytes = rolidium_doc::file::save_to_bytes(&doc, None, "test")
            .unwrap_or_else(|e| panic!("{}: {e}", p.display()));
        let again = load_from_bytes(&bytes).unwrap();
        assert_eq!(
            first,
            print(&again.state),
            "{}: the sketches change when saved and opened again",
            p.display()
        );
        all += &format!("== {}\n{first}", p.strip_prefix(&root).unwrap().display());
    }
    if let Ok(out) = std::env::var("ROLIDIUM_SKETCH_PRINT") {
        std::fs::write(out, all).unwrap();
    }
}

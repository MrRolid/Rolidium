// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! New bodies are named in the language of the program (R3-1): the window gives the words (`set_name_words`), here a few German ones. A name that a body has (given, or
//! read from a file) stays as it is.

use glam::DVec3;
use rolidium_doc::{file, Command, Document};
use rolidium_kernel::{BooleanOp, Solid};

fn german(word: &str) -> String {
    match word {
        "Box" => "Quader",
        "Cylinder" => "Zylinder",
        "Tube" => "Rohr",
        "Body" => "Koerper",
        "Sketch" => "Skizze",
        other => other,
    }
    .to_string()
}

#[test]
fn new_bodies_are_named_in_the_language_of_the_program_and_names_in_a_file_stay() {
    rolidium_doc::set_name_words(german);
    let mut d = Document::new();
    d.apply(Command::AddBox {
        name: "Cylinder".into(),
        min: DVec3::new(100.0, 0.0, 0.0),
        max: DVec3::new(110.0, 10.0, 10.0),
    })
    .unwrap();
    let cyl = |x: f64| Solid::cylinder(5.0, 20.0, DVec3::new(x, 0.0, 0.0), DVec3::Z).unwrap();
    let tube = Solid::cylinder(8.0, 30.0, DVec3::new(0.0, 40.0, 0.0), DVec3::Z)
        .unwrap()
        .boolean(
            &Solid::cylinder(6.0, 32.0, DVec3::new(0.0, 40.0, -1.0), DVec3::Z).unwrap(),
            BooleanOp::Cut,
        )
        .unwrap()
        .solid;
    d.apply(Command::AddSolids {
        solids: vec![cyl(0.0), tube, cyl(30.0)],
    })
    .unwrap();
    d.apply(Command::AddBox {
        name: String::new(),
        min: DVec3::new(0.0, -50.0, 0.0),
        max: DVec3::new(30.0, -20.0, 20.0),
    })
    .unwrap();
    let names: Vec<String> = d.bodies().iter().map(|b| b.name.clone()).collect();
    assert_eq!(names, ["Cylinder", "Zylinder", "Rohr", "Zylinder 2", "Quader"]);
    // a document saved and opened again keeps every name, the English one too
    let bytes = file::save_to_bytes(&d, None, "t").unwrap();
    let again = Document::from_loaded(file::load_from_bytes(&bytes).unwrap());
    let kept: Vec<String> = again.bodies().iter().map(|b| b.name.clone()).collect();
    assert_eq!(kept, names);
}

/// R3-5: a new sketch is named in the language of the program too ("Sketch 1" stayed English in a Czech window); a name in a file stays.
#[test]
fn new_sketches_are_named_in_the_language_of_the_program() {
    use rolidium_doc::rolidium_sketch::{DVec2, Entity, PlaneDef};
    use rolidium_doc::SketchTarget;
    rolidium_doc::set_name_words(german);
    let mut d = Document::new();
    for z in [0.0, 10.0] {
        d.apply(Command::AddEntity {
            target: SketchTarget::New {
                plane: PlaneDef::from_face(DVec3::new(0.0, 0.0, z), DVec3::Z),
                body: None,
            },
            entity: Entity::Circle {
                center: DVec2::ZERO,
                radius: 5.0,
            },
        })
        .unwrap();
    }
    let names: Vec<String> = d.sketches().iter().map(|s| s.name.clone()).collect();
    assert_eq!(names, ["Skizze 1", "Skizze 2"]);
    let bytes = file::save_to_bytes(&d, None, "t").unwrap();
    let again = Document::from_loaded(file::load_from_bytes(&bytes).unwrap());
    let kept: Vec<String> = again.sketches().iter().map(|s| s.name.clone()).collect();
    assert_eq!(kept, names);
}

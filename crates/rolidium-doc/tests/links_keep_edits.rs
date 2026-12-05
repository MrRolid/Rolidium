// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! D89: a body that links work on takes material (posts into a shell, a collar on a lid) and can be moved or turned, and the links go on working. The two cases of the
//! electronics box of the first real use of the live MCP: posts in a hollow box, and a lid with a row of holes that is lifted.
use rolidium_doc::file::{load_from_bytes, save_to_bytes};
use rolidium_doc::{
    Axis, BodyId, CombineOp, Command, DocError, Document, FaceAnchor, LinearParams, LinkKind, PatternMode,
    ShellParams,
};
use rolidium_kernel::{DVec3, FaceKind, Solid};
use std::f64::consts::PI;

fn add(d: &mut Document, name: &str, s: Solid) -> BodyId {
    d.apply(Command::AddNamedSolids {
        solids: vec![(s, name.into())],
    })
    .unwrap();
    d.bodies().last().unwrap().id
}

fn vol(d: &Document, b: BodyId) -> f64 {
    d.body(b).unwrap().solid.volume().unwrap()
}

fn top(s: &Solid) -> FaceAnchor {
    let f = s
        .faces()
        .find(|f| {
            let i = s.face_info(*f).unwrap();
            i.kind == FaceKind::Plane && i.normal.z > 0.999
        })
        .unwrap();
    FaceAnchor::of(s, f).unwrap()
}

fn shell_box(d: &mut Document) -> (BodyId, ShellParams) {
    let b = add(
        d,
        "box",
        Solid::cuboid(DVec3::ZERO, DVec3::new(40.0, 30.0, 20.0)).unwrap(),
    );
    let mut p = ShellParams::new(b, 2.0);
    p.open = vec![top(&d.body(b).unwrap().solid)];
    d.apply(Command::AddLink {
        kind: LinkKind::Shell(p.clone()),
        sources: vec![],
        name: String::new(),
    })
    .unwrap();
    (b, p)
}

fn post(d: &mut Document, x: f64, y: f64) -> BodyId {
    add(
        d,
        "post",
        Solid::cylinder(3.0, 11.0, DVec3::new(x, y, 1.0), DVec3::Z).unwrap(),
    )
}

#[test]
fn posts_can_be_added_to_a_shell_and_stay_when_the_wall_changes() {
    let mut d = Document::new();
    let (b, mut p) = shell_box(&mut d);
    let shell = vol(&d, b);
    let pole = post(&mut d, 10.0, 10.0);
    d.apply(Command::Combine {
        tolerance: 0.0,
        target: b,
        tools: vec![pole],
        op: CombineOp::Merge,
        keep_tools: false,
        source_colors: true,
    })
    .expect("a body that the shell link works on takes material");
    assert_eq!(d.state().links.len(), 1, "the link stays");
    // the post stands from the floor (z 2) to z 12; the part below the floor was inside it already
    let with_post = vol(&d, b);
    assert!(
        (with_post - (shell + PI * 9.0 * 10.0)).abs() < 1.0,
        "{with_post} {shell}"
    );
    // the wall gets thicker: the shell is made again and the post is put back
    p.thickness = 3.0;
    let link = d.state().links[0].id;
    d.apply(Command::EditLink {
        link,
        kind: Some(LinkKind::Shell(p)),
        name: None,
    })
    .unwrap();
    let thick = vol(&d, b);
    let expect = 24000.0 - 34.0 * 24.0 * 17.0 + PI * 9.0 * 9.0; // floor is now 3 thick
    assert!((thick - expect).abs() < 1.5, "{thick} vs {expect}");
}

#[test]
fn the_edits_by_hand_are_in_the_file() {
    let mut d = Document::new();
    let (b, mut p) = shell_box(&mut d);
    let pole = post(&mut d, 10.0, 10.0);
    d.apply(Command::Combine {
        tolerance: 0.0,
        target: b,
        tools: vec![pole],
        op: CombineOp::Merge,
        keep_tools: false,
        source_colors: true,
    })
    .unwrap();
    let bytes = save_to_bytes(&d, None, "test").unwrap();
    let mut d2 = Document::from_loaded(load_from_bytes(&bytes).unwrap());
    assert_eq!(d2.state().links.len(), 1);
    assert_eq!(d2.state().links[0].after.len(), 1);
    p.thickness = 3.0;
    let link = d2.state().links[0].id;
    d2.apply(Command::EditLink {
        link,
        kind: Some(LinkKind::Shell(p)),
        name: None,
    })
    .unwrap();
    let thick = vol(&d2, b);
    assert!(
        (thick - (24000.0 - 34.0 * 24.0 * 17.0 + PI * 9.0 * 9.0)).abs() < 1.5,
        "{thick}"
    );
}

/// A plate (the lid) with a row of three holes made by a pattern of one cylinder.
fn lid_with_holes(d: &mut Document) -> (BodyId, BodyId) {
    let lid = add(
        d,
        "lid",
        Solid::cuboid(DVec3::ZERO, DVec3::new(60.0, 40.0, 3.0)).unwrap(),
    );
    let cutter = add(
        d,
        "cutter",
        Solid::cylinder(2.0, 5.0, DVec3::new(10.0, 20.0, -1.0), DVec3::Z).unwrap(),
    );
    d.apply(Command::AddLink {
        kind: LinkKind::Linear(
            LinearParams {
                axis: Axis {
                    origin: DVec3::ZERO,
                    dir: DVec3::X,
                },
                count: 3,
                spacing: 15.0,
                by_total: false,
                second: None,
            },
            PatternMode::Cut(lid),
        ),
        sources: vec![cutter],
        name: String::new(),
    })
    .unwrap();
    (lid, cutter)
}

#[test]
fn a_lid_with_holes_made_by_a_pattern_can_be_lifted_and_turned() {
    let mut d = Document::new();
    let (lid, cutter) = lid_with_holes(&mut d);
    let holes = 3.0 * PI * 4.0 * 3.0;
    assert!((vol(&d, lid) - (7200.0 - holes)).abs() < 0.5);
    d.apply(Command::Move {
        bodies: vec![lid],
        translation: DVec3::new(0.0, 0.0, 50.0),
        pivot: DVec3::ZERO,
        axis: DVec3::Z,
        angle: 0.0,
        copy: false,
    })
    .expect("a body that a link works on can be moved");
    let p = d.body(lid).unwrap().solid.props().unwrap();
    assert!((p.min.z - 50.0).abs() < 1e-6, "{}", p.min.z);
    assert_eq!(d.state().links.len(), 1, "the link stays");
    // the cutter went along (it is the tool of the link), and the link works at the new place: 4 holes now
    let c = d.body(cutter).unwrap().solid.props().unwrap();
    assert!((c.min.z - 49.0).abs() < 1e-6, "{}", c.min.z);
    let link = d.state().links[0].id;
    let mut kind = d.state().links[0].kind.clone();
    if let LinkKind::Linear(lp, _) = &mut kind {
        lp.count = 4;
    }
    d.apply(Command::EditLink {
        link,
        kind: Some(kind),
        name: None,
    })
    .unwrap();
    let p = d.body(lid).unwrap().solid.props().unwrap();
    assert!(
        (p.min.z - 50.0).abs() < 1e-6,
        "the lid stays where it was moved to: {}",
        p.min.z
    );
    assert!(
        (vol(&d, lid) - (7200.0 - 4.0 * PI * 4.0 * 3.0)).abs() < 0.5,
        "{}",
        vol(&d, lid)
    );
    // turned about its centre by 90 degrees: the row of holes turns with it
    d.apply(Command::Move {
        bodies: vec![lid],
        translation: DVec3::ZERO,
        pivot: DVec3::new(30.0, 20.0, 51.5),
        axis: DVec3::Z,
        angle: PI / 2.0,
        copy: false,
    })
    .unwrap();
    let mut kind = d.state().links[0].kind.clone();
    if let LinkKind::Linear(lp, _) = &mut kind {
        lp.count = 2;
    }
    d.apply(Command::EditLink {
        link,
        kind: Some(kind),
        name: None,
    })
    .unwrap();
    let p = d.body(lid).unwrap().solid.props().unwrap();
    assert!((p.max.x - p.min.x - 40.0).abs() < 1e-6 && (p.max.y - p.min.y - 60.0).abs() < 1e-6);
    assert!(
        (vol(&d, lid) - (7200.0 - 2.0 * PI * 4.0 * 3.0)).abs() < 0.5,
        "{}",
        vol(&d, lid)
    );
}

#[test]
fn the_other_edits_of_a_body_with_a_link_are_still_refused_with_the_way_out() {
    let mut d = Document::new();
    let (b, _) = shell_box(&mut d);
    let face = d.body(b).unwrap().solid.faces().next().unwrap();
    let r = d.apply(Command::PullFace {
        body: b,
        face,
        distance: 1.0,
        mode: rolidium_doc::PullMode::Auto,
    });
    match r {
        Err(e @ DocError::Derived { .. }) => assert!(e.to_string().contains("unlink"), "{e}"),
        Err(e) => panic!("another error: {e}"),
        Ok(_) => panic!("the pull of a wall of a shell must not be done by hand"),
    }
}

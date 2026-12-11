// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
use crate::*;
use std::f64::consts::PI;

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}
fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Entity {
    Entity::Rect {
        a: v(x0, y0),
        b: v(x1, y1),
    }
}
fn circle(x: f64, y: f64, r: f64) -> Entity {
    Entity::Circle {
        center: v(x, y),
        radius: r,
    }
}
fn line(x0: f64, y0: f64, x1: f64, y1: f64) -> Entity {
    Entity::Line {
        a: v(x0, y0),
        b: v(x1, y1),
    }
}
fn sketch(es: &[Entity]) -> Sketch {
    let mut s = Sketch::new();
    for e in es {
        s.add(*e).unwrap();
    }
    s
}
fn areas(s: &Sketch) -> Vec<f64> {
    let mut a: Vec<f64> = s.regions().iter().map(|r| r.area()).collect();
    a.sort_by(|x, y| x.partial_cmp(y).unwrap());
    a
}
fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-6, "{a} != {b}");
}

#[test]
fn single_rectangle() {
    let s = sketch(&[rect(0.0, 0.0, 40.0, 30.0)]);
    let r = s.regions();
    assert_eq!(r.len(), 1);
    close(r[0].area(), 1200.0);
    assert!(r[0].holes.is_empty());
    assert_eq!(r[0].exclusive_entities, vec![1]);
}

#[test]
fn circle_in_rectangle_gives_annulus_and_disc() {
    let s = sketch(&[rect(0.0, 0.0, 40.0, 30.0), circle(20.0, 15.0, 5.0)]);
    let r = s.regions();
    assert_eq!(r.len(), 2);
    let a = areas(&s);
    close(a[0], PI * 25.0);
    close(a[1], 1200.0 - PI * 25.0);
    let ring = r.iter().find(|x| !x.holes.is_empty()).unwrap();
    assert_eq!(ring.holes.len(), 1);
    // the circle borders both regions, so it is not exclusive to either
    assert_eq!(ring.exclusive_entities, vec![1]);
    let disc = r.iter().find(|x| x.holes.is_empty() && x.area() < 100.0).unwrap();
    assert!(disc.exclusive_entities.is_empty());
    assert!(ring.contains(v(1.0, 1.0)) && !ring.contains(v(20.0, 15.0)) && disc.contains(v(20.0, 15.0)));
}

#[test]
fn rect_circle_rect_nesting() {
    let s = sketch(&[
        rect(0.0, 0.0, 100.0, 100.0),
        circle(50.0, 50.0, 40.0),
        rect(40.0, 40.0, 60.0, 60.0),
    ]);
    let a = areas(&s);
    assert_eq!(a.len(), 3);
    close(a[0], 400.0);
    close(a[1], PI * 1600.0 - 400.0);
    close(a[2], 10000.0 - PI * 1600.0);
}

#[test]
fn overlapping_rectangles_give_three_regions() {
    let s = sketch(&[rect(0.0, 0.0, 20.0, 20.0), rect(10.0, 10.0, 30.0, 30.0)]);
    let a = areas(&s);
    assert_eq!(a.len(), 3);
    close(a[0], 100.0);
    close(a[1], 300.0);
    close(a[2], 300.0);
}

#[test]
fn circle_crossing_rectangle() {
    let s = sketch(&[rect(0.0, 0.0, 20.0, 20.0), circle(20.0, 10.0, 5.0)]);
    let a = areas(&s);
    assert_eq!(a.len(), 3);
    close(a.iter().sum::<f64>(), 400.0 + PI * 25.0 / 2.0);
}

#[test]
fn two_overlapping_circles() {
    let s = sketch(&[circle(0.0, 0.0, 10.0), circle(10.0, 0.0, 10.0)]);
    let a = areas(&s);
    assert_eq!(a.len(), 3);
    close(a.iter().sum::<f64>(), 2.0 * PI * 100.0 - (a[0]));
}

#[test]
fn touching_rectangles_share_an_edge() {
    let s = sketch(&[rect(0.0, 0.0, 10.0, 10.0), rect(10.0, 0.0, 20.0, 10.0)]);
    let a = areas(&s);
    assert_eq!(a.len(), 2);
    close(a[0], 100.0);
    close(a[1], 100.0);
}

#[test]
fn touching_circles_are_separate_regions() {
    let s = sketch(&[circle(0.0, 0.0, 5.0), circle(10.0, 0.0, 5.0)]);
    assert_eq!(s.regions().len(), 2);
}

#[test]
fn circle_tangent_inside_circle() {
    let s = sketch(&[circle(0.0, 0.0, 10.0), circle(5.0, 0.0, 5.0)]);
    let a = areas(&s);
    assert_eq!(a.len(), 2);
    close(a[0], PI * 25.0);
    close(a[1], PI * 75.0);
}

#[test]
fn line_through_rectangle_splits_it() {
    let s = sketch(&[rect(0.0, 0.0, 20.0, 10.0), line(10.0, -5.0, 10.0, 15.0)]);
    let a = areas(&s);
    assert_eq!(a.len(), 2);
    close(a[0], 100.0);
}

#[test]
fn closed_triangle_from_lines() {
    let s = sketch(&[
        line(0.0, 0.0, 10.0, 0.0),
        line(10.0, 0.0, 0.0, 10.0),
        line(0.0, 10.0, 0.0, 0.0),
    ]);
    let a = areas(&s);
    assert_eq!(a.len(), 1);
    close(a[0], 50.0);
    // crossing lines (an X inside a square frame of lines) make four triangles
    let s = sketch(&[
        rect(0.0, 0.0, 10.0, 10.0),
        line(0.0, 0.0, 10.0, 10.0),
        line(0.0, 10.0, 10.0, 0.0),
    ]);
    assert_eq!(s.regions().len(), 4);
}

#[test]
fn open_chains_are_ignored() {
    let s = sketch(&[
        line(0.0, 0.0, 10.0, 0.0),
        line(10.0, 0.0, 10.0, 10.0),
        line(10.0, 10.0, 0.0, 10.0),
    ]);
    assert!(s.regions().is_empty());
    assert!(Sketch::new().regions().is_empty());
}

#[test]
fn dangling_and_bridging_lines_do_not_change_regions() {
    let base = sketch(&[rect(0.0, 0.0, 10.0, 10.0), circle(30.0, 5.0, 4.0)]);
    let with = sketch(&[
        rect(0.0, 0.0, 10.0, 10.0),
        circle(30.0, 5.0, 4.0),
        line(10.0, 5.0, 26.0, 5.0), // bridge between the two shapes
        line(5.0, 5.0, 5.0, 8.0),   // dangling inside the rectangle
        line(-5.0, 0.0, 0.0, 0.0),  // dangling outside
    ]);
    assert_eq!(areas(&base).len(), 2);
    let (a, b) = (areas(&base), areas(&with));
    assert_eq!(b.len(), 2);
    close(a[0], b[0]);
    close(a[1], b[1]);
}

#[test]
fn identical_shapes_do_not_duplicate_regions() {
    let s = sketch(&[
        rect(0.0, 0.0, 10.0, 10.0),
        rect(0.0, 0.0, 10.0, 10.0),
        circle(5.0, 5.0, 2.0),
        circle(5.0, 5.0, 2.0),
    ]);
    assert_eq!(s.regions().len(), 2);
}

#[test]
fn removing_exclusive_entities_keeps_the_rest() {
    let mut s = sketch(&[rect(0.0, 0.0, 40.0, 30.0), circle(20.0, 15.0, 5.0)]);
    let ring = s.regions().into_iter().find(|r| !r.holes.is_empty()).unwrap();
    s.remove(&ring.exclusive_entities);
    let left = s.regions();
    assert_eq!(left.len(), 1);
    close(left[0].area(), PI * 25.0);
}

#[test]
fn invalid_entities_are_rejected() {
    let mut s = Sketch::new();
    assert_eq!(s.add(line(1.0, 1.0, 1.0, 1.0)), Err(SketchError::Degenerate));
    assert_eq!(s.add(rect(0.0, 0.0, 0.0, 5.0)), Err(SketchError::Degenerate));
    assert_eq!(s.add(circle(0.0, 0.0, 0.0)), Err(SketchError::Degenerate));
    assert_eq!(s.add(circle(f64::NAN, 0.0, 1.0)), Err(SketchError::NotFinite));
    assert!(s.is_empty());
}

#[test]
fn triangulation_covers_the_area() {
    let s = sketch(&[rect(0.0, 0.0, 40.0, 30.0), circle(20.0, 15.0, 5.0)]);
    let ring = s.regions().into_iter().find(|r| !r.holes.is_empty()).unwrap();
    let tri: f64 = ring
        .triangulate(0.05)
        .iter()
        .map(|t| 0.5 * ((t[1] - t[0]).perp_dot(t[2] - t[0])).abs())
        .sum();
    assert!((tri - ring.area()).abs() < 1.0, "{tri} vs {}", ring.area());
}

#[test]
fn plane_axes_are_those_the_view_shows() {
    use glam::DVec3;
    let top = PlaneDef::from_face(DVec3::new(3.0, 4.0, 20.0), DVec3::Z);
    assert_eq!(top.origin, DVec3::new(0.0, 0.0, 20.0));
    assert_eq!(top.x_dir, DVec3::X);
    assert_eq!(top.y_dir(), DVec3::Y);
    let front = PlaneDef::from_face(DVec3::new(3.0, 0.0, 5.0), -DVec3::Y);
    assert_eq!(front.x_dir, DVec3::X);
    assert_eq!(front.y_dir(), DVec3::Z);
    let right = PlaneDef::from_face(DVec3::new(40.0, 1.0, 5.0), DVec3::X);
    assert_eq!(right.x_dir, DVec3::Y);
    assert_eq!(right.y_dir(), DVec3::Z);
    // the back and the left face, seen from outside with Z up: x to the right, y up (it was the world X or Y, and the sketch stood on its head there)
    let back = PlaneDef::from_face(DVec3::new(3.0, 30.0, 5.0), DVec3::Y);
    assert_eq!(back.x_dir, -DVec3::X);
    assert_eq!(back.y_dir(), DVec3::Z);
    let left = PlaneDef::from_face(DVec3::new(-10.0, 3.0, 5.0), -DVec3::X);
    assert_eq!(left.x_dir, -DVec3::Y);
    assert_eq!(left.y_dir(), DVec3::Z);
    // a slope looking up and toward +Y: x to the right seen from there (-X), y up the slope
    let slope = PlaneDef::from_face(DVec3::ZERO, DVec3::new(0.0, 1.0, 1.0));
    assert!(
        (slope.x_dir + DVec3::X).length() < 1e-12 && slope.y_dir().z > 0.7,
        "{slope:?}"
    );
    // the bottom: as the view from below shows it (X to the right, -Y up)
    let bottom = PlaneDef::from_face(DVec3::ZERO, -DVec3::Z);
    assert_eq!(bottom.x_dir, DVec3::X);
    assert_eq!(bottom.y_dir(), -DVec3::Y);
    let p = top.to_3d(v(7.0, 8.0));
    assert!((top.to_2d(p) - v(7.0, 8.0)).length() < 1e-12);
}

/// The rule of every sketch plane (D175): the origin is the world origin projected onto the plane; on planes parallel to the base planes the axes are the main axes; on a
/// plane slanted both ways the first axis is the projection of the X or Y axis nearer to the plane, turned so that the second one points up; a plane without a side of its
/// own (square to an edge, through an axis) gets the same axes whichever way its normal was given.
#[test]
fn every_sketch_plane_has_its_origin_where_the_world_origin_falls_and_the_main_axes() {
    use glam::DVec3;
    for (p, n) in [
        (DVec3::new(3.37, 7.21, 100.0), DVec3::Z),
        (DVec3::new(3.37, -12.0, 40.0), -DVec3::Y),
        (DVec3::new(-8.0, 7.21, 4.0), DVec3::X),
    ] {
        let pl = PlaneDef::from_face(p, n);
        assert!((pl.origin - n * n.dot(p)).length() < 1e-12, "{pl:?}");
        for a in [pl.x_dir, pl.y_dir()] {
            let m = a.abs().max_element();
            assert!((m - 1.0).abs() < 1e-12, "a main axis: {a:?}");
        }
    }
    // slanted both ways: the first axis is the projection of X (nearer to the plane than Y here), the second one points up
    let n = DVec3::new(0.3, 0.5, 0.8).normalize();
    let pl = PlaneDef::from_face(DVec3::new(10.0, 20.0, 30.0), n);
    let px = (DVec3::X - n * n.x).normalize();
    assert!(
        (pl.x_dir - px).length() < 1e-12 || (pl.x_dir + px).length() < 1e-12,
        "{pl:?}"
    );
    assert!(pl.y_dir().z > 0.0, "{pl:?}");
    assert!((pl.origin - n * n.dot(DVec3::new(10.0, 20.0, 30.0))).length() < 1e-12);
    // a plane square to an edge: the same plane whichever way the edge runs
    let a = PlaneDef::through(DVec3::new(5.0, 1.0, 2.0), DVec3::new(1.0, 2.0, 0.5));
    let b = PlaneDef::through(DVec3::new(5.0, 1.0, 2.0), -DVec3::new(1.0, 2.0, 0.5));
    assert_eq!(a, b);
    // the base planes keep the axes of xy, xz (seen from the front) and yz (seen from the right)
    assert_eq!(
        PlaneDef::through(DVec3::new(1.0, 2.0, 3.0), -DVec3::Z).normal,
        DVec3::Z
    );
    let xz = PlaneDef::through(DVec3::new(1.0, 2.0, 3.0), DVec3::Y);
    assert_eq!((xz.normal, xz.x_dir, xz.y_dir()), (-DVec3::Y, DVec3::X, DVec3::Z));
    let yz = PlaneDef::through(DVec3::new(1.0, 2.0, 3.0), -DVec3::X);
    assert_eq!((yz.normal, yz.x_dir, yz.y_dir()), (DVec3::X, DVec3::Y, DVec3::Z));
    assert_eq!(yz.origin, DVec3::new(1.0, 0.0, 0.0));
}

#[test]
fn arcs_close_regions_with_lines() {
    use std::f64::consts::PI;
    // an oval: two lines of length 20 and two half circles of radius 5
    let mut s = Sketch::new();
    s.add(Entity::Line {
        a: DVec2::new(0.0, 0.0),
        b: DVec2::new(20.0, 0.0),
    })
    .unwrap();
    s.add(Entity::Line {
        a: DVec2::new(0.0, 10.0),
        b: DVec2::new(20.0, 10.0),
    })
    .unwrap();
    s.add(
        Entity::arc_through(
            DVec2::new(20.0, 0.0),
            DVec2::new(25.0, 5.0),
            DVec2::new(20.0, 10.0),
        )
        .unwrap(),
    )
    .unwrap();
    s.add(Entity::arc_through(DVec2::new(0.0, 10.0), DVec2::new(-5.0, 5.0), DVec2::new(0.0, 0.0)).unwrap())
        .unwrap();
    let r = s.regions();
    assert_eq!(r.len(), 1);
    assert!(
        (r[0].area() - (200.0 + PI * 25.0)).abs() < 1e-6,
        "{}",
        r[0].area()
    );
    // a line across an arc splits the disc-like region into two
    let mut s = Sketch::new();
    s.add(
        Entity::arc_through(
            DVec2::new(10.0, 0.0),
            DVec2::new(0.0, 10.0),
            DVec2::new(-10.0, 0.0),
        )
        .unwrap(),
    )
    .unwrap();
    s.add(Entity::Line {
        a: DVec2::new(-10.0, 0.0),
        b: DVec2::new(10.0, 0.0),
    })
    .unwrap();
    assert_eq!(s.regions().len(), 1);
    s.add(Entity::Line {
        a: DVec2::new(0.0, -1.0),
        b: DVec2::new(0.0, 12.0),
    })
    .unwrap();
    assert_eq!(s.regions().len(), 2);
    // an open arc alone bounds nothing
    let mut s = Sketch::new();
    s.add(
        Entity::arc_through(
            DVec2::new(10.0, 0.0),
            DVec2::new(0.0, 10.0),
            DVec2::new(-10.0, 0.0),
        )
        .unwrap(),
    )
    .unwrap();
    assert!(s.regions().is_empty());
    // the arc builders
    let e = Entity::arc_chord_radius(
        DVec2::new(0.0, 0.0),
        DVec2::new(10.0, 0.0),
        5.0,
        DVec2::new(5.0, 6.0),
    )
    .unwrap();
    match e {
        Entity::Arc {
            radius,
            sweep,
            center,
            ..
        } => {
            assert!((radius - 5.0).abs() < 1e-9 && (sweep.abs() - PI).abs() < 1e-6);
            assert!(center.distance(DVec2::new(5.0, 0.0)) < 1e-6);
        }
        _ => panic!(),
    }
    assert!(
        Entity::arc_chord_radius(DVec2::ZERO, DVec2::new(10.0, 0.0), 4.0, DVec2::new(5.0, 1.0)).is_none()
    );
    assert!(Entity::arc_through(DVec2::ZERO, DVec2::new(1.0, 0.0), DVec2::new(2.0, 0.0)).is_none());
}

#[test]
fn an_auxiliary_axis_makes_no_region_and_does_not_close_a_profile() {
    // a rectangle with an axis through it and another axis that closes nothing: still one region, the axis is no shape of the outline
    let ax = Entity::Axis {
        a: v(5.0, -5.0),
        b: v(5.0, 15.0),
    };
    let s = sketch(&[rect(0.0, 0.0, 10.0, 10.0), ax]);
    let r = s.regions();
    assert_eq!(r.len(), 1);
    assert!(
        (r[0].area() - 100.0).abs() < 1e-9,
        "the axis does not split the rectangle"
    );
    // an axis alone, and three lines that would close with an axis as the third side
    assert!(sketch(&[ax]).regions().is_empty());
    let open = sketch(&[
        line(0.0, 0.0, 10.0, 0.0),
        line(10.0, 0.0, 10.0, 10.0),
        Entity::Axis {
            a: v(10.0, 10.0),
            b: v(0.0, 0.0),
        },
    ]);
    assert!(open.regions().is_empty());
    // a line and an axis are the same line drawn two ways
    let l = line(0.0, 0.0, 3.0, 4.0);
    assert_eq!(l.as_axis().as_line(), l);
    assert!(l.as_axis().is_axis() && !l.is_axis());
    let (p, d) = ax.axis_line().unwrap();
    assert_eq!(p, v(5.0, -5.0));
    assert!((d - v(0.0, 1.0)).length() < 1e-12);
    assert!(circle(0.0, 0.0, 1.0).axis_line().is_none());
}

mod trim_tests {
    use super::*;
    use crate::trim::{pick, trim_at};

    fn line(ax: f64, ay: f64, bx: f64, by: f64) -> Entity {
        Entity::Line {
            a: DVec2::new(ax, ay),
            b: DVec2::new(bx, by),
        }
    }

    #[test]
    fn a_click_on_a_line_removes_the_piece_between_the_nearest_crossings() {
        let mut sk = Sketch::new();
        let main = sk.add(line(0.0, 0.0, 100.0, 0.0)).unwrap();
        sk.add(line(30.0, -10.0, 30.0, 10.0)).unwrap();
        sk.add(line(60.0, -10.0, 60.0, 10.0)).unwrap();
        // between the crossings at 30 and 60
        let t = trim_at(&sk, main, DVec2::new(45.0, 0.0)).unwrap();
        assert_eq!(t.remove, main);
        assert_eq!(t.add.len(), 2);
        assert!(
            t.add.contains(&line(0.0, 0.0, 30.0, 0.0)) && t.add.contains(&line(60.0, 0.0, 100.0, 0.0)),
            "{:?}",
            t.add
        );
        // before the first crossing: only the end goes
        let t = trim_at(&sk, main, DVec2::new(10.0, 0.0)).unwrap();
        assert_eq!(t.add, vec![line(30.0, 0.0, 100.0, 0.0)]);
        // a line with no crossing goes whole
        let alone = sk.add(line(0.0, 50.0, 40.0, 50.0)).unwrap();
        let t = trim_at(&sk, alone, DVec2::new(20.0, 50.0)).unwrap();
        assert!(t.add.is_empty());
    }

    #[test]
    fn a_circle_is_cut_by_two_crossings_and_the_rest_stays_an_arc() {
        let mut sk = Sketch::new();
        let c = sk
            .add(Entity::Circle {
                center: DVec2::ZERO,
                radius: 10.0,
            })
            .unwrap();
        sk.add(line(-20.0, 5.0, 20.0, 5.0)).unwrap();
        // the line crosses the circle twice: a click on the upper part removes the cap above the line
        let t = trim_at(&sk, c, DVec2::new(0.0, 10.0)).unwrap();
        assert_eq!(t.add.len(), 1);
        match t.add[0] {
            Entity::Arc { radius, sweep, .. } => {
                assert!((radius - 10.0).abs() < 1e-9);
                // the cap is 2 * asin... : the angle between the crossings is 2 * 60 degrees, the rest 240
                assert!((sweep - 4.0 * std::f64::consts::PI / 3.0).abs() < 1e-6, "{sweep}");
            }
            e => panic!("{e:?}"),
        }
        // a circle with one crossing only (a line touching it from inside) goes whole
        let mut sk2 = Sketch::new();
        let c2 = sk2
            .add(Entity::Circle {
                center: DVec2::ZERO,
                radius: 10.0,
            })
            .unwrap();
        let t = trim_at(&sk2, c2, DVec2::new(10.0, 0.0)).unwrap();
        assert!(t.add.is_empty());
    }

    #[test]
    fn a_rectangle_falls_apart_into_its_sides_and_the_clicked_one_is_trimmed() {
        let mut sk = Sketch::new();
        let r = sk
            .add(Entity::Rect {
                a: DVec2::ZERO,
                b: DVec2::new(40.0, 20.0),
            })
            .unwrap();
        // a line crossing the bottom side at x = 15
        sk.add(line(15.0, -10.0, 15.0, 10.0)).unwrap();
        let t = trim_at(&sk, r, DVec2::new(30.0, 0.0)).unwrap();
        // three whole sides and the piece of the bottom side from 0 to 15
        assert_eq!(t.add.len(), 4, "{:?}", t.add);
        assert!(t.add.contains(&line(0.0, 0.0, 15.0, 0.0)));
    }

    /// The user's steps: a rectangle whose top right corner is the centre of a circle, and a line across the rectangle. The part of the top side inside the circle goes (the
    /// rectangle falls apart, the top side now ends on the circle), then the inner arc of the circle is clicked: it is the piece between the end of the top side and the
    /// crossing of the right side, not the whole circle.
    #[test]
    fn a_circle_is_divided_at_the_end_of_a_line_that_lies_on_it_and_at_a_crossing() {
        let mut sk = Sketch::new();
        let c = sk
            .add(Entity::Circle {
                center: DVec2::ZERO,
                radius: 10.0,
            })
            .unwrap();
        let r = sk
            .add(Entity::Rect {
                a: DVec2::new(-30.0, -20.0),
                b: DVec2::ZERO,
            })
            .unwrap();
        sk.add(line(-35.0, -15.0, 5.0, -15.0)).unwrap();
        // the first trim: the top side inside the circle
        let t = trim_at(&sk, r, DVec2::new(-5.0, 0.0)).unwrap();
        assert!(
            t.add.contains(&line(-10.0, 0.0, -30.0, 0.0)) || t.add.contains(&line(-30.0, 0.0, -10.0, 0.0)),
            "{:?}",
            t.add
        );
        sk.remove(&[r]);
        for e in t.add {
            sk.add(e).unwrap();
        }
        // the second: the inner arc of the circle, between (-10, 0) (where the top side ends) and (0, -10) (where the right side crosses)
        let click = DVec2::new(-7.07, -7.07);
        let t = trim_at(&sk, c, click).unwrap();
        assert_eq!(t.add.len(), 1, "{:?}", t.add);
        match t.add[0] {
            Entity::Arc { sweep, .. } => {
                assert!((sweep - 1.5 * std::f64::consts::PI).abs() < 1e-6, "{sweep}")
            }
            e => panic!("{e:?}"),
        }
        assert!(
            t.removed.len() >= 2 && t.removed.iter().all(|p| p.x <= 1e-6 && p.y <= 1e-6),
            "{:?}",
            t.removed
        );
    }

    /// A cut at the angle 0 of a circle (its start) is a cut like any other: a line through the centre divides the circle into two halves.
    #[test]
    fn a_circle_is_cut_at_its_start_angle_too() {
        for (y, deg) in [(0.0, 90.0f64), (0.0, 270.0), (0.0, 20.0), (0.0, 200.0)] {
            let mut sk = Sketch::new();
            let c = sk
                .add(Entity::Circle {
                    center: DVec2::ZERO,
                    radius: 10.0,
                })
                .unwrap();
            sk.add(line(-20.0, y, 20.0, y)).unwrap();
            let a = deg.to_radians();
            let t = trim_at(&sk, c, DVec2::new(10.0 * a.cos(), 10.0 * a.sin())).unwrap();
            assert_eq!(t.add.len(), 1, "click at {deg}: {:?}", t.add);
            match t.add[0] {
                Entity::Arc { sweep, .. } => assert!(
                    (sweep - std::f64::consts::PI).abs() < 1e-6,
                    "click at {deg}: {sweep}"
                ),
                e => panic!("{e:?}"),
            }
        }
    }

    /// The ends of other shapes that lie on a curve (to the rounding of the numbers, from outside too) and tangents cut it like crossings do.
    #[test]
    fn the_end_of_a_shape_on_a_circle_and_a_tangent_divide_it_like_a_crossing() {
        let circle = || {
            let mut sk = Sketch::new();
            let c = sk
                .add(Entity::Circle {
                    center: DVec2::new(5.0, 5.0),
                    radius: 10.0,
                })
                .unwrap();
            (sk, c)
        };
        let swept = |sk: &Sketch, c, click: DVec2| -> f64 {
            let t = trim_at(sk, c, click).unwrap();
            match t.add.as_slice() {
                [Entity::Arc { sweep, .. }] => *sweep,
                other => panic!("{other:?}"),
            }
        };
        // two lines that end on the circle, one of them a hair outside it and one a hair inside: the circle falls into two arcs
        let (mut sk, c) = circle();
        sk.add(line(-30.0, 5.0, -5.0 - 1e-7, 5.0)).unwrap();
        sk.add(line(5.0, -30.0, 5.0, -5.0 + 1e-7)).unwrap();
        let s = swept(
            &sk,
            c,
            DVec2::new(
                5.0 - 10.0 * std::f64::consts::FRAC_1_SQRT_2,
                5.0 - 10.0 * std::f64::consts::FRAC_1_SQRT_2,
            ),
        );
        assert!((s - 1.5 * std::f64::consts::PI).abs() < 1e-3, "{s}");
        // the end of an arc on the circle, and a line that only touches it
        let (mut sk, c) = circle();
        let a = Entity::arc_through(
            DVec2::new(15.0, 5.0),
            DVec2::new(25.0, 15.0),
            DVec2::new(35.0, 5.0),
        )
        .unwrap();
        sk.add(a).unwrap();
        sk.add(line(-10.0, 15.0, 20.0, 15.0)).unwrap();
        let s = swept(&sk, c, DVec2::new(10.0, 15.0));
        // the cuts are at 0 degrees (the end of the arc) and at 90 degrees (the tangent): the quarter that was clicked goes
        assert!((s - 1.5 * std::f64::consts::PI).abs() < 1e-6, "{s}");
    }

    #[test]
    fn an_arc_is_trimmed_and_the_pick_takes_the_nearest_shape() {
        let mut sk = Sketch::new();
        let a = sk
            .add(Entity::Arc {
                center: DVec2::ZERO,
                radius: 10.0,
                start: 0.0,
                sweep: std::f64::consts::PI,
            })
            .unwrap();
        sk.add(line(0.0, 0.0, 0.0, 20.0)).unwrap();
        // the line crosses the arc at the top (angle 90 degrees): a click at the right side removes the right half
        let t = trim_at(&sk, a, DVec2::new(9.0, 4.0)).unwrap();
        assert_eq!(t.add.len(), 1);
        match t.add[0] {
            Entity::Arc { start, sweep, .. } => {
                assert!(
                    (start - std::f64::consts::FRAC_PI_2).abs() < 1e-6
                        && (sweep - std::f64::consts::FRAC_PI_2).abs() < 1e-6,
                    "{start} {sweep}"
                );
            }
            e => panic!("{e:?}"),
        }
        assert_eq!(pick(&sk, DVec2::new(10.2, 0.0), 0.5), Some(a));
        assert_eq!(pick(&sk, DVec2::new(50.0, 50.0), 0.5), None);
    }
}

/// The points of a piece in space, sampled.
fn points_3d(e: &Entity, p: &PlaneDef) -> Vec<glam::DVec3> {
    e.polylines().into_iter().flatten().map(|q| p.to_3d(q)).collect()
}

#[test]
fn shapes_carried_between_planes_keep_their_points_in_space() {
    let from = PlaneDef {
        origin: glam::DVec3::new(0.0, 0.0, 46.0),
        normal: glam::DVec3::Z,
        x_dir: glam::DVec3::X,
    };
    // the same plane seen from the other side, turned and moved within it
    let (s, c) = 0.7f64.sin_cos();
    let to = PlaneDef {
        origin: glam::DVec3::new(5.0, -3.0, 46.0),
        normal: -glam::DVec3::Z,
        x_dir: glam::DVec3::new(c, s, 0.0),
    };
    let shapes = [
        Entity::Line {
            a: v(1.0, 2.0),
            b: v(7.0, -3.0),
        },
        circle(4.0, 5.0, 3.0),
        Entity::Arc {
            center: v(-2.0, 1.0),
            radius: 4.0,
            start: 0.3,
            sweep: 2.0,
        },
        Entity::Arc {
            center: v(3.0, 3.0),
            radius: 2.0,
            start: 1.0,
            sweep: -1.5,
        },
        rect(0.0, 0.0, 10.0, 6.0),
    ];
    for e in &shapes {
        let moved = e.between_planes(&from, &to);
        let want = points_3d(e, &from);
        let got: Vec<glam::DVec3> = moved.iter().flat_map(|m| points_3d(m, &to)).collect();
        // every point of the original lies on the carried pieces and the other way round
        for (a, b) in [(&want, &got), (&got, &want)] {
            for p in a.iter() {
                let d = b.iter().map(|q| q.distance(*p)).fold(f64::MAX, f64::min);
                assert!(d < 0.05, "{e:?} -> {moved:?}: a point is {d} away");
            }
        }
        // the ends of a line and of an arc are carried exactly
        let ends: Vec<glam::DVec3> = e.end_points().iter().map(|q| from.to_3d(*q)).collect();
        let ends2: Vec<glam::DVec3> = moved
            .iter()
            .flat_map(|m| m.end_points())
            .map(|q| to.to_3d(q))
            .collect();
        for p in &ends {
            assert!(ends2.iter().any(|q| q.distance(*p) < 1e-9), "{e:?}: an end moved");
        }
    }
    // a rectangle turned by an angle that is not square becomes its four sides
    assert_eq!(rect(0.0, 0.0, 10.0, 6.0).between_planes(&from, &to).len(), 4);
    // seen from the other side without a turn it stays a rectangle
    let back = PlaneDef {
        origin: from.origin,
        normal: -glam::DVec3::Z,
        x_dir: glam::DVec3::X,
    };
    assert!(matches!(
        rect(0.0, 0.0, 10.0, 6.0).between_planes(&from, &back)[..],
        [Entity::Rect { .. }]
    ));
}

#[test]
fn a_trimmed_shape_falls_apart_into_the_runs_that_hold_together() {
    // a square of four lines as one shape; the bottom side is trimmed in its middle (a line crosses it): the rest is one run
    let mut sk = Sketch::new();
    let pts = [v(0.0, 0.0), v(10.0, 0.0), v(10.0, 10.0), v(0.0, 10.0)];
    let ids: Vec<EntityId> = (0..4)
        .map(|i| {
            sk.add(Entity::Line {
                a: pts[i],
                b: pts[(i + 1) % 4],
            })
            .unwrap()
        })
        .collect();
    sk.group(&ids);
    sk.add(Entity::Line {
        a: v(5.0, -5.0),
        b: v(5.0, 5.0),
    })
    .unwrap();
    let t = trim::trim_at(&sk, ids[0], v(2.0, 0.0)).unwrap();
    sk.replace_trimmed(t.remove, t.add).unwrap();
    // the right half of the bottom side and the three other sides hang together: one shape
    assert_eq!(sk.shape_of(ids[1]).len(), 4, "{:?}", sk.entities());
    // a second trim on the top side cuts the shape into two runs that do not meet
    sk.add(Entity::Line {
        a: v(5.0, 5.0),
        b: v(5.0, 15.0),
    })
    .unwrap();
    let t = trim::trim_at(&sk, ids[2], v(8.0, 10.0)).unwrap();
    sk.replace_trimmed(t.remove, t.add).unwrap();
    let a = sk.shape_of(ids[1]);
    let b = sk.shape_of(ids[3]);
    // left of the cuts: the right side with the right half of the bottom, and the left side with the left half of the top
    assert!(
        !a.contains(&ids[3]) && a.len() == 2 && b.len() == 2,
        "{a:?} {b:?} {:?}",
        sk.entities()
    );
}

#[test]
fn the_outline_of_a_body_cuts_closes_regions_and_is_not_a_region() {
    // a tip of a star (two lines) crossing a circle that stands for the outline of a body
    let mut sk = Sketch::new();
    let l1 = sk
        .add(Entity::Line {
            a: v(-3.0, 5.0),
            b: v(0.0, 15.0),
        })
        .unwrap();
    let l2 = sk
        .add(Entity::Line {
            a: v(0.0, 15.0),
            b: v(3.0, 5.0),
        })
        .unwrap();
    let outline = circle(0.0, 0.0, 10.0);
    // the part of the first line inside the circle goes; the circle made the cut
    let (t, used) = trim::trim_at_with(&sk, l1, v(-2.5, 6.6), &[outline]).unwrap();
    assert_eq!(used, vec![0]);
    sk.replace_trimmed(t.remove, t.add).unwrap();
    let (t, used) = trim::trim_at_with(&sk, l2, v(2.5, 6.6), &[outline]).unwrap();
    assert_eq!(used, vec![0]);
    sk.replace_trimmed(t.remove, t.add).unwrap();
    assert!(sk.regions().is_empty(), "an open tip makes no region");
    let b = sk.add_boundary(outline).unwrap();
    assert_eq!(
        sk.add_boundary(outline).unwrap(),
        b,
        "the same outline is kept once"
    );
    // the tip and the arc of the outline close one region; the disc of the outline alone is not one
    let regions = sk.regions();
    assert_eq!(regions.len(), 1, "{regions:?}");
    assert!(!regions[0].exclusive_entities.contains(&b));
    // a trim never takes the outline
    assert!(trim::pick(&sk, v(10.0, 0.0), 0.5).is_none());
    assert!(trim::trim_at(&sk, b, v(10.0, 0.0)).is_none());
}

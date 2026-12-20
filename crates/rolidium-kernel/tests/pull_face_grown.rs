// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The pull of a flat face with its prism 0.001 mm larger or smaller all round (R3-5, the retry of a pull whose tool lies on a face of a thread): only the sides
//! of the prism move, its depth is the depth asked for, both ways and both steps.

use glam::DVec3;
use rolidium_kernel::{FaceKind, Solid};

fn top_of(s: &Solid) -> rolidium_kernel::FaceId {
    s.faces()
        .find(|f| {
            s.face_info(*f)
                .is_ok_and(|i| i.kind == FaceKind::Plane && i.normal.z > 0.9)
        })
        .unwrap()
}

#[test]
fn the_prism_of_a_face_grown_or_shrunk_keeps_the_depth() {
    let block = Solid::cuboid(DVec3::ZERO, DVec3::new(50.0, 50.0, 20.0)).unwrap();
    let v0 = block.volume().unwrap();
    let top = top_of(&block);
    // cut 5: larger takes the whole top 5 mm (the prism reaches past the sides), smaller leaves a rim 0.001 mm wide; the floor is at 15 both times
    for (grow, removed) in [(0.001, 50.0 * 50.0 * 5.0), (-0.001, 49.998f64.powi(2) * 5.0)] {
        let (r, tool) = block.pull_face_grown(top, -5.0, grow).unwrap();
        let v = r.solid.volume().unwrap();
        assert!(r.solid.is_valid());
        assert!(
            (v0 - v - removed).abs() < 1e-6,
            "{grow}: removed {} instead of {removed}",
            v0 - v
        );
        assert!(tool >= removed - 1e-6, "{grow}: the tool {tool}");
        let (lo, hi) = r.solid.bounding_box().unwrap();
        // larger: nothing above the floor at 15; smaller: the rim stays up to 20 (the volume says the floor is at 15)
        let top_z = if grow < 0.0 { 20.0 } else { 15.0 };
        assert!(
            lo.z.abs() < 1e-7 && (hi.z - top_z).abs() < 1e-7,
            "{grow}: {lo} {hi}"
        );
    }
    // add 5: the new top is at 25 both times, the boss 0.001 mm wider or narrower all round
    for (grow, added) in [
        (0.001, 50.002f64.powi(2) * 5.0),
        (-0.001, 49.998f64.powi(2) * 5.0),
    ] {
        let (r, _) = block.pull_face_grown(top, 5.0, grow).unwrap();
        let v = r.solid.volume().unwrap();
        assert!(
            (v - v0 - added).abs() < 1e-6,
            "{grow}: added {} instead of {added}",
            v - v0
        );
        let (_, hi) = r.solid.bounding_box().unwrap();
        assert!((hi.z - 25.0).abs() < 1e-7, "{grow}: {hi}");
    }
}

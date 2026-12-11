// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! A join across a gap (D175): a gap below a millionth of a millimetre is no gap, the join is exact and says no tolerance; a real gap of 0.0004 mm joins with a tolerance
//! just above it, which is said.

use rolidium_kernel::{DVec3, Joined, Solid};

fn join_with_gap(gap: f64) -> Joined {
    let a = Solid::cuboid(DVec3::ZERO, DVec3::new(10.0, 10.0, 10.0)).unwrap();
    let b = Solid::cuboid(DVec3::new(10.0 + gap, 0.0, 0.0), DVec3::new(20.0, 10.0, 10.0)).unwrap();
    a.join(&b).unwrap()
}

#[test]
fn a_gap_below_a_millionth_of_a_millimetre_is_an_exact_join() {
    for gap in [0.0, 5e-7] {
        match join_with_gap(gap) {
            Joined::One { result, tolerance } => {
                assert!(
                    tolerance.is_none(),
                    "gap {gap}: no tolerance is said, got {tolerance:?}"
                );
                assert!((result.solid.volume().unwrap() - 2000.0).abs() < 0.2, "gap {gap}");
            }
            Joined::Separate(c) => panic!("gap {gap}: the boxes did not join ({c:?})"),
        }
    }
}

#[test]
fn a_real_gap_joins_with_the_tolerance_said() {
    match join_with_gap(4e-4) {
        Joined::One { tolerance, .. } => {
            let t = tolerance.expect("a tolerance is said");
            assert!((4e-4..1e-3).contains(&t), "{t}");
        }
        Joined::Separate(c) => panic!("the boxes did not join ({c:?})"),
    }
}

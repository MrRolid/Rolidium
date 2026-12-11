// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Elbows between two flat profiles whose axes meet (D173). The axis of a profile is the line through the centre of its area square to its plane; when the axes of two
//! profiles meet in a point P, `d` are the distances of the centres from P and `theta` the angle by which the way turns (0 = on one axis, 90 degrees = square axes).
//!
//! An arc elbow is a straight run, a circular arc and a straight run: the profile pulled along its axis, turned about the axis of the bend and pulled again, so the faces are
//! exact (a round profile gives cylinders and a part of a torus). The arc of radius R is tangent to both axes `t = R tan(theta/2)` from P, so the straight runs are `d - t`
//! long; the largest radius is `min(d) / tan(theta/2)` (no straight run at the nearer profile) and R must be larger than the reach of the profile towards the centre of the
//! bend, or the wall cuts through itself. A mitre elbow pulls each profile along its axis up to the plane through P that halves the angle between the axes.

use crate::ops::LoftInput;
use crate::{nat as native, BooleanOp, DVec3, KernelError, Result, Solid};
use glam::DMat3;

/// The two profiles of an elbow as the way runs: from the first one out along `da` to P, and from P along `eb` into the second one.
pub struct ElbowGeometry {
    pub(crate) fa: cxx::SharedPtr<native::Shape>,
    pub(crate) fb: cxx::SharedPtr<native::Shape>,
    /// The centres of the two profiles.
    pub ca: DVec3,
    pub cb: DVec3,
    /// The way out of the first profile and the way into the second one (unit).
    pub da: DVec3,
    pub eb: DVec3,
    /// The area of the first profile (mm2).
    pub area: f64,
    /// Whether the axes meet ahead of both profiles (P is on the way out of the first and before the way into the second one), with the angle of the turn between 0 and 180
    /// degrees, not on one axis and not turned back.
    pub meet: Option<Meeting>,
    /// Whether the two profiles face each other on one axis.
    pub coaxial: bool,
    /// Whether the profiles have the same area and reach (a first test of "the same profile").
    pub same_size: bool,
}

/// Where the axes of two profiles meet and what an elbow there needs.
#[derive(Debug, Clone, Copy)]
pub struct Meeting {
    /// The point P.
    pub point: DVec3,
    /// The distances of the centres of the profiles from P (mm).
    pub d: [f64; 2],
    /// The angle of the turn (radians, between 0 and pi).
    pub theta: f64,
    /// The axis of the bend (unit, square to both axes) and the direction from the first axis towards the centre of the bend (in the plane of the axes, square to `da`).
    pub axis: DVec3,
    pub inward: DVec3,
    /// How far the profiles reach from their centres towards the centre of the bend and away from it (mm, the larger of the two profiles).
    pub reach_in: f64,
    pub reach_out: f64,
    /// Whether the second profile is the first one carried along the bend (turned by `theta` about the axis of the bend): the condition of the arc elbow.
    pub arc_same: bool,
    /// Whether the second profile is the mirror image of the first one in the plane of the mitre: the condition of the mitre elbow.
    pub mitre_same: bool,
}

impl Meeting {
    /// The largest radius of an arc elbow: no straight run at the nearer profile.
    pub fn largest_radius(&self) -> f64 {
        self.d[0].min(self.d[1]) / (self.theta / 2.0).tan()
    }

    /// How many mm the nearer profile lacks for an arc elbow (the smallest radius that does not cut the wall is the reach towards the centre of the bend): 0 when it fits.
    pub fn arc_missing(&self) -> f64 {
        (self.reach_in * (self.theta / 2.0).tan() - self.d[0].min(self.d[1])).max(0.0)
    }

    /// The same for a mitre elbow: the plane of the mitre must not pass through the profiles.
    pub fn mitre_missing(&self) -> f64 {
        self.arc_missing()
    }

    /// The normal of the plane of the mitre (through P; the first profile lies on its negative side).
    pub fn mitre_normal(&self, da: DVec3, eb: DVec3) -> DVec3 {
        (da + eb).normalize()
    }
}

/// What kind of join suits two profiles (the choice offered first; the user may change it).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum JoinKind {
    Direct,
    Arc,
    Mitre,
    Smooth,
}

/// The kind of join offered for two profiles and what the elbows need.
#[derive(Debug, Clone, Copy)]
pub struct JoinAdvice {
    pub kind: JoinKind,
    /// Where the axes meet, when they do.
    pub meet: Option<Meeting>,
    /// Whether the profiles are the same for an arc and for a mitre elbow.
    pub arc_possible: bool,
    pub mitre_possible: bool,
}

/// A rigid motion (or a mirror image) as the 12 numbers of the bridge: the rows of a 3x4 matrix.
fn matrix(m: DMat3, t: DVec3) -> [f64; 12] {
    let r = m.transpose();
    [
        r.x_axis.x, r.x_axis.y, r.x_axis.z, t.x, r.y_axis.x, r.y_axis.y, r.y_axis.z, t.y, r.z_axis.x,
        r.z_axis.y, r.z_axis.z, t.z,
    ]
}

fn translation(v: DVec3) -> [f64; 12] {
    matrix(DMat3::IDENTITY, v)
}

/// The turn by `angle` about the axis through `centre` along `axis`.
fn rotation(centre: DVec3, axis: DVec3, angle: f64) -> [f64; 12] {
    let m = DMat3::from_axis_angle(axis, angle);
    matrix(m, centre - m * centre)
}

/// The mirror image in the plane through `p` square to the unit `k`.
fn mirror(p: DVec3, k: DVec3) -> [f64; 12] {
    let m = DMat3::IDENTITY - 2.0 * DMat3::from_cols(k * k.x, k * k.y, k * k.z);
    matrix(m, p - m * p)
}

/// The message of an arc elbow that does not fit.
pub const ARC_DOES_NOT_FIT: &str = "The arc elbow does not fit: its radius must be larger than the {} mm the profile reaches towards the centre of the bend, and then the bend needs {} mm from where the axes meet, but the nearer profile is {} mm from there: {} mm are missing. The mitre elbow needs as much room: move the profiles further apart or choose the smooth join";
/// The message of a mitre elbow that does not fit.
pub const MITRE_DOES_NOT_FIT: &str = "The mitre elbow does not fit: the plane of the mitre would pass through the profiles, which are {} mm from where the axes meet and need {} mm: {} mm are missing. Move the profiles further apart or choose the smooth join";
/// The profiles of an elbow whose axes do not meet.
pub const AXES_DO_NOT_MEET: &str = "An elbow needs two profiles whose axes meet in front of both of them: choose the smooth join for these profiles";

impl Solid {
    /// The geometry of an elbow between two flat profiles: their centres, the ways out of and into them (a face of a body is left along its outward normal, and so is a region of
    /// a sketch on a face of a body (`out`); any other profile on the side of the other profile) and where their axes meet.
    pub fn elbow_geometry(a: &LoftInput, b: &LoftInput, out: [Option<DVec3>; 2]) -> Result<ElbowGeometry> {
        let (fa, fb) = (Solid::profile_face(a)?, Solid::profile_face(b)?);
        let frame = |f: &cxx::SharedPtr<native::Shape>| -> Result<(DVec3, DVec3, f64, f64, usize)> {
            let v = native::face_frame(f)?;
            Ok((
                DVec3::new(v[0], v[1], v[2]),
                DVec3::new(v[3], v[4], v[5]).normalize(),
                v[6],
                v[7],
                v[8] as usize,
            ))
        };
        let (ca, na, area_a, reach_a, holes_a) = frame(&fa)?;
        let (cb, nb, area_b, reach_b, holes_b) = frame(&fb)?;
        let chord = cb - ca;
        if chord.length() < 1e-6 {
            return Err(KernelError::Invalid(
                "The two profiles lie on each other: there is nothing to join".into(),
            ));
        }
        let of_body = |i: &LoftInput| matches!(i, LoftInput::Face { .. });
        let out_of = |n: DVec3, given: Option<DVec3>, body: bool, toward: DVec3| -> DVec3 {
            if let Some(g) = given.filter(|g| g.length() > 0.5 && g.normalize().cross(n).length() < 1e-6) {
                n * n.dot(g).signum()
            } else if body || n.dot(toward).abs() < 1e-9 * toward.length() {
                n
            } else {
                n * n.dot(toward).signum()
            }
        };
        let da = out_of(na, out[0], of_body(a), chord);
        let eb = -out_of(nb, out[1], of_body(b), -chord);
        let scale = chord.length().max(reach_a).max(reach_b);
        let same_size = holes_a == holes_b
            && (area_a - area_b).abs() < 1e-6 * area_a.max(area_b)
            && (reach_a - reach_b).abs() < 1e-6 * scale;
        let theta = da.dot(eb).clamp(-1.0, 1.0).acos();
        let coaxial = theta < 1e-9 && chord.cross(da).length() < 1e-7 * scale && chord.dot(da) > 0.0;
        let mut meet = None;
        if theta > 1e-3 && theta < std::f64::consts::PI - 1e-3 {
            // the closest points of the two axes: ca + da s and cb - eb u
            let w = da.cross(eb);
            let (s, u) = {
                let c = da.dot(eb);
                let (p, q) = (chord.dot(da), chord.dot(eb));
                let den = 1.0 - c * c;
                ((p - c * q) / den, (q - c * p) / den)
            };
            let pa = ca + da * s;
            let pb = cb - eb * u;
            if (pa - pb).length() < 1e-6 * scale.max(1.0) && s > 1e-9 * scale && u > 1e-9 * scale {
                let point = (pa + pb) * 0.5;
                let axis = w.normalize();
                let inward = axis.cross(da);
                let turn = DMat3::from_axis_angle(axis, theta);
                let k = (da + eb).normalize();
                let inward_b = turn * inward;
                let reach = |f: &cxx::SharedPtr<native::Shape>, c: DVec3, d: DVec3| -> Result<f64> {
                    Ok(native::face_extent(f, d.to_array())? - c.dot(d))
                };
                let reach_in = reach(&fa, ca, inward)?.max(reach(&fb, cb, inward_b)?);
                let reach_out = reach(&fa, ca, -inward)?.max(reach(&fb, cb, -inward_b)?);
                // the second profile as the first one carried along the bend: the turn by theta about the axis of the bend that takes the centre of the first to the second one
                let carried = matrix(turn, cb - turn * ca);
                let arc_same = same_size && native::face_matches_moved(&fa, &fb, carried);
                // the mirror image in the plane of the mitre lies on the axis of the second profile as far from P as the first one: moved along that axis to the second profile
                let mut mirrored = mirror(point, k);
                let shift = eb * (u - s);
                mirrored[3] += shift.x;
                mirrored[7] += shift.y;
                mirrored[11] += shift.z;
                let mitre_same = same_size && native::face_matches_moved(&fa, &fb, mirrored);
                meet = Some(Meeting {
                    point,
                    d: [s, u],
                    theta,
                    axis,
                    inward,
                    reach_in,
                    reach_out,
                    arc_same,
                    mitre_same,
                });
            }
        }
        Ok(ElbowGeometry {
            fa,
            fb,
            ca,
            cb,
            da,
            eb,
            area: area_a,
            meet,
            coaxial,
            same_size,
        })
    }

    /// The kind of join to offer for two profiles: on one axis the direct one; the same profiles whose axes meet an arc elbow, or a mitre elbow when the arc does not fit and
    /// the mitre does; anything else the smooth join.
    pub fn loft_join_advice(a: &LoftInput, b: &LoftInput, out: [Option<DVec3>; 2]) -> Result<JoinAdvice> {
        let g = Solid::elbow_geometry(a, b, out)?;
        let arc_possible = g.meet.is_some_and(|m| m.arc_same);
        let mitre_possible = g.meet.is_some_and(|m| m.mitre_same);
        let kind = if g.coaxial {
            JoinKind::Direct
        } else if let Some(m) = g.meet.filter(|_| arc_possible || mitre_possible) {
            if arc_possible && m.arc_missing() <= 0.0 {
                JoinKind::Arc
            } else if mitre_possible && m.mitre_missing() <= 0.0 {
                JoinKind::Mitre
            } else if arc_possible {
                JoinKind::Arc
            } else {
                JoinKind::Mitre
            }
        } else {
            JoinKind::Smooth
        };
        Ok(JoinAdvice {
            kind,
            meet: g.meet,
            arc_possible,
            mitre_possible,
        })
    }

    /// An arc elbow between two profiles (see the module): `radius` None is the largest radius. Returns the elbow and the radius it was made with.
    pub fn loft_arc_elbow(
        a: &LoftInput,
        b: &LoftInput,
        radius: Option<f64>,
        out: [Option<DVec3>; 2],
    ) -> Result<(Solid, f64)> {
        let g = Solid::elbow_geometry(a, b, out)?;
        let m = g
            .meet
            .ok_or_else(|| KernelError::Invalid(AXES_DO_NOT_MEET.into()))?;
        if !m.arc_same {
            return Err(KernelError::Invalid(
                "An arc elbow needs the same profile at both ends (the second one the first carried along the bend): choose the smooth join for these profiles".into(),
            ));
        }
        let largest = m.largest_radius();
        let half = (m.theta / 2.0).tan();
        if m.arc_missing() > 0.0 {
            let need = m.reach_in * half;
            let near = m.d[0].min(m.d[1]);
            return Err(KernelError::Invalid(crate::fill_pattern(
                ARC_DOES_NOT_FIT,
                &[
                    crate::short_mm(m.reach_in),
                    crate::short_mm(need),
                    crate::short_mm(near),
                    crate::short_mm(need - near),
                ],
            )));
        }
        let r = radius.unwrap_or(largest);
        if !(r.is_finite() && r > 0.0) {
            return Err(KernelError::Invalid(
                "The bend radius must be a positive number".into(),
            ));
        }
        if r > largest * (1.0 + 1e-9) {
            return Err(KernelError::Invalid(crate::fill_pattern(
                "The bend radius {} mm is larger than the room allows: the nearer profile is {} mm from where the axes meet, so the radius is at most {} mm",
                &[
                    crate::short_mm(r),
                    crate::short_mm(m.d[0].min(m.d[1])),
                    crate::short_mm(largest),
                ],
            )));
        }
        if r <= m.reach_in * (1.0 + 1e-9) {
            return Err(KernelError::Invalid(crate::fill_pattern(
                "The bend radius {} mm is not larger than the {} mm the profile reaches towards the centre of the bend: the wall would cut through itself",
                &[crate::short_mm(r), crate::short_mm(m.reach_in)],
            )));
        }
        let r = r.min(largest);
        let t = r * half;
        let tiny = 1e-7 * (m.d[0] + m.d[1]).max(1.0);
        let runs = [(m.d[0] - t).max(0.0), (m.d[1] - t).max(0.0)];
        // the first straight run, the profile moved to the start of the arc, the arc, the profile at its end and the second straight run
        let mut pieces: Vec<cxx::SharedPtr<native::Shape>> = Vec::new();
        if runs[0] > tiny {
            pieces.push(native::prism(&g.fa, (g.da * runs[0]).to_array())?);
        }
        let f1 = if runs[0] > tiny {
            native::moved_copy(&g.fa, translation(g.da * runs[0]))?
        } else {
            g.fa.clone()
        };
        let centre = m.point - g.da * t + m.inward * r;
        pieces.push(native::revolve(
            &f1,
            centre.to_array(),
            m.axis.to_array(),
            m.theta,
        )?);
        if runs[1] > tiny {
            let f2 = native::moved_copy(&f1, rotation(centre, m.axis, m.theta))?;
            pieces.push(native::prism(&f2, (g.eb * runs[1]).to_array())?);
        }
        let solid = fuse_pieces(pieces)?;
        let want = g.area * (r * m.theta + runs[0] + runs[1]);
        check_volume(&solid, want, "arc elbow")?;
        Ok((solid, r))
    }

    /// A mitre elbow between two profiles (see the module).
    pub fn loft_mitre_elbow(a: &LoftInput, b: &LoftInput, out: [Option<DVec3>; 2]) -> Result<Solid> {
        let g = Solid::elbow_geometry(a, b, out)?;
        let m = g
            .meet
            .ok_or_else(|| KernelError::Invalid(AXES_DO_NOT_MEET.into()))?;
        if !m.mitre_same {
            return Err(KernelError::Invalid(
                "A mitre elbow needs the same profile at both ends (the second one the mirror image of the first in the plane of the mitre): choose the smooth join for these profiles".into(),
            ));
        }
        if m.mitre_missing() > 0.0 {
            let need = m.reach_in * (m.theta / 2.0).tan();
            let near = m.d[0].min(m.d[1]);
            return Err(KernelError::Invalid(crate::fill_pattern(
                MITRE_DOES_NOT_FIT,
                &[
                    crate::short_mm(near),
                    crate::short_mm(need),
                    crate::short_mm(need - near),
                ],
            )));
        }
        let k = m.mitre_normal(g.da, g.eb);
        let past = m.reach_out * (m.theta / 2.0).tan() + 1.0 + 0.1 * m.reach_out;
        let leg =
            |f: &cxx::SharedPtr<native::Shape>, dir: DVec3, len: f64, keep_front: bool| -> Result<Solid> {
                let prism = Solid::from_shape(native::prism(f, (dir * len).to_array())?);
                let (front, back) = prism.split_by_plane(m.point, k)?;
                let mut part = if keep_front { front } else { back };
                if part.len() != 1 {
                    return Err(KernelError::Invalid(
                        "The plane of the mitre did not cut a leg of the elbow into one piece".into(),
                    ));
                }
                Ok(part.remove(0))
            };
        let first = leg(&g.fa, g.da, m.d[0] + past, false)?;
        let second = leg(&g.fb, -g.eb, m.d[1] + past, true)?;
        let solid = first.boolean(&second, BooleanOp::Fuse)?.solid.validated_body()?;
        let want = g.area * (m.d[0] + m.d[1]);
        check_volume(&solid, want, "mitre elbow")?;
        Ok(solid)
    }
}

/// The pieces of an elbow fused into one solid.
fn fuse_pieces(pieces: Vec<cxx::SharedPtr<native::Shape>>) -> Result<Solid> {
    let mut it = pieces.into_iter();
    let mut acc = Solid::from_shape(
        it.next()
            .ok_or_else(|| KernelError::Invalid("An elbow needs at least one piece".into()))?,
    );
    for p in it {
        acc = acc.boolean(&Solid::from_shape(p), BooleanOp::Fuse)?.solid;
    }
    acc.validated_body()
}

/// The volume of an elbow must be what its geometry says (to 1e-6): a piece lost or doubled in a merge is caught here.
fn check_volume(solid: &Solid, want: f64, what: &str) -> Result<()> {
    let got = solid.volume()?;
    if (got - want).abs() > 1e-6 * want.max(1.0) {
        let _ = what;
        return Err(KernelError::Native(format!(
            "The elbow came out with a volume of {got:.3} mm3 instead of {want:.3} mm3"
        )));
    }
    Ok(())
}

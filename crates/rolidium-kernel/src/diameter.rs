// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The diameter of a cylindrical face: a hole, a pin, the outside or the bore of a tube, a round between two faces. The wall of the cylinder moves to the new radius by a ring that is added to the body or
//! cut from it (the ring between the old and the new radius, as long as the face); nothing else of the body changes. A round or a chamfer on an end of the face is taken away first and made again on the
//! new edge. A change that cannot be made says why, with the limit.

use crate::ops::{CylinderInfo, Profile, ProfileSegment};
use crate::{BooleanOp, EdgeId, EdgeKind, FaceId, FaceKind, History, KernelError, OpResult, Result, Solid};
use glam::DVec3;

/// A round or a chamfer on an end of the cylinder, to be made again after the diameter changed.
struct EndBlend {
    chamfer: bool,
    size: f64,
    angle_deg: f64,
    /// At the upper end of the face (along its axis), else at the lower one.
    upper: bool,
    /// The face on the other side of the blend (a flat end, the plate that a pin stands on): the new edge lies where it meets the cylinder.
    faces: Vec<FaceId>,
}

fn mm(v: f64) -> String {
    let t = format!("{v:.3}");
    t.trim_end_matches('0').trim_end_matches('.').to_string()
}

impl Solid {
    /// The full cylindrical faces that share the axis of `c` and overlap its length, with what they are (`face` itself is left out).
    fn coaxial(&self, face: FaceId, c: &CylinderInfo) -> Vec<CylinderInfo> {
        let mut out = Vec::new();
        for f in self.faces().filter(|f| *f != face) {
            let Ok(Some(o)) = self.cylinder_info(f) else {
                continue;
            };
            let parallel = o.axis.cross(c.axis).length() < 1e-6;
            let off = (o.base - c.base) - c.axis * (o.base - c.base).dot(c.axis);
            if !parallel || off.length() > 1e-6 * c.radius.max(1.0) {
                continue;
            }
            // the two ends of the other face along the axis of this one
            let a = (o.base - c.base).dot(c.axis);
            let b = (o.base + o.axis * o.height - c.base).dot(c.axis);
            let (lo, hi) = (a.min(b), a.max(b));
            if hi > 1e-6 && lo < c.height - 1e-6 {
                out.push(o);
            }
        }
        out
    }

    /// The full cylindrical face on the axis of `c` with the radius `radius` that overlaps the length of `c` most.
    fn cylinder_on_axis(&self, c: &CylinderInfo, radius: f64) -> Option<(FaceId, CylinderInfo)> {
        let mut best: Option<(f64, FaceId, CylinderInfo)> = None;
        for f in self.faces() {
            let Ok(Some(o)) = self.cylinder_info(f) else {
                continue;
            };
            let off = (o.base - c.base) - c.axis * (o.base - c.base).dot(c.axis);
            if o.axis.cross(c.axis).length() > 1e-6
                || off.length() > 1e-6 * c.radius.max(1.0)
                || (o.radius - radius).abs() > 1e-6 * radius.max(1.0)
            {
                continue;
            }
            let a = (o.base - c.base).dot(c.axis);
            let b = (o.base + o.axis * o.height - c.base).dot(c.axis);
            let overlap = a.max(b).min(c.height) - a.min(b).max(0.0);
            if best.as_ref().is_none_or(|x| overlap > x.0) {
                best = Some((overlap, f, o));
            }
        }
        best.filter(|b| b.0 > -1e-6).map(|b| (b.1, b.2))
    }

    /// The ring between two radii round the axis of `c`, as long as `c`.
    fn ring(c: &CylinderInfo, r1: f64, r2: f64) -> Result<Solid> {
        let x = if c.axis.cross(DVec3::Z).length() > 1e-6 {
            c.axis.cross(DVec3::Z)
        } else {
            DVec3::X
        };
        let circle = |r: f64| ProfileSegment::Circle {
            center: [0.0, 0.0],
            radius: r,
        };
        let profile = Profile {
            loops: vec![vec![circle(r1.max(r2))], vec![circle(r1.min(r2))]],
        };
        Solid::extrude_profile(&profile, c.base, c.axis, x, c.height)
    }

    /// The rounds and chamfers that lie on an end of the full cylindrical face `face`.
    fn end_blends(&self, face: FaceId, c: &CylinderInfo) -> (Vec<FaceId>, Vec<EndBlend>) {
        let map = self.blend_map();
        let (mut remove, mut ends) = (Vec::new(), Vec::new());
        for comp in &map.components {
            for r in &comp.roundings {
                let mut other = Vec::new();
                let mut upper = 0.0;
                for (i, pair) in r.pairs.iter().enumerate() {
                    let o = if pair.0 == face {
                        pair.1
                    } else if pair.1 == face {
                        pair.0
                    } else {
                        continue;
                    };
                    other.push(o);
                    // where the face of the blend lies along the axis
                    if let Some(bf) = r.faces.get(i) {
                        if let Ok(pts) = self.face_outline(*bf, 0.1) {
                            let (mut sum, mut n) = (0.0, 0.0);
                            for p in pts.iter().flatten() {
                                sum += (p.as_dvec3() - c.base).dot(c.axis);
                                n += 1.0;
                            }
                            if n > 0.0 {
                                upper = sum / n;
                            }
                        }
                    }
                }
                if other.is_empty() {
                    continue;
                }
                remove.extend(r.faces.iter().copied());
                remove.extend(r.corners.iter().copied());
                ends.push(EndBlend {
                    chamfer: r.chamfer,
                    size: r.size,
                    angle_deg: r.angle_deg,
                    upper: upper > c.height * 0.5,
                    faces: other,
                });
            }
        }
        // a chamfer of a circular edge is a narrow cone on the same axis between the cylinder and a flat end (the map of the blends knows the flat strips only)
        if let Ok(edges) = self.face_edges(face) {
            for f in self.faces().filter(|f| *f != face) {
                if remove.contains(&f) {
                    continue;
                }
                let Ok(i) = self.face_info(f) else { continue };
                if i.kind != FaceKind::Cone || i.normal.cross(c.axis).length() > 1e-6 {
                    continue;
                }
                let off = (i.origin - c.base) - c.axis * (i.origin - c.base).dot(c.axis);
                let Ok(own) = self.face_edges(f) else { continue };
                if off.length() > 1e-6 * c.radius.max(1.0) || !own.iter().any(|e| edges.contains(e)) {
                    continue;
                }
                // its two circles: the one on the cylinder and the one on the flat end
                let circles: Vec<(f64, f64)> = own
                    .iter()
                    .filter_map(|e| self.edge_info(*e).ok())
                    .filter(|e| e.kind == EdgeKind::Circle)
                    .map(|e| (e.radius, (e.start - c.base).dot(c.axis)))
                    .collect();
                let Some(on) = circles
                    .iter()
                    .find(|x| (x.0 - c.radius).abs() < 1e-6 * c.radius.max(1.0))
                else {
                    continue;
                };
                let Some(far) = circles.iter().find(|x| (x.0 - c.radius).abs() > 1e-6) else {
                    continue;
                };
                let (radial, axial) = ((far.0 - c.radius).abs(), (far.1 - on.1).abs());
                // a chamfer with two equal sides, narrow against the cylinder (a deep countersink is a shape of its own and stays)
                if (radial - axial).abs() > 1e-3 * radial.max(axial) || radial > 0.5 * c.radius {
                    continue;
                }
                remove.push(f);
                ends.push(EndBlend {
                    chamfer: true,
                    size: 0.5 * (radial + axial),
                    angle_deg: 45.0,
                    upper: 0.5 * (on.1 + far.1) > c.height * 0.5,
                    faces: Vec::new(),
                });
            }
        }
        remove.sort();
        remove.dedup();
        (remove, ends)
    }

    /// The circular edge of the full cylindrical face `face` (of the radius `radius`) at its upper or lower end; upper and lower are meant along the axis of `c` (the axis of a face may point either way).
    fn end_circle(&self, face: FaceId, c: &CylinderInfo, radius: f64, upper: bool) -> Option<EdgeId> {
        let mut best: Option<(f64, EdgeId)> = None;
        for e in self.face_edges(face).ok()? {
            let Ok(i) = self.edge_info(e) else { continue };
            if i.kind != EdgeKind::Circle || (i.radius - radius).abs() > 1e-6 * radius.max(1.0) {
                continue;
            }
            let t = (i.start - c.base).dot(c.axis);
            let score = if upper { t } else { -t };
            if best.as_ref().is_none_or(|b| score > b.0) {
                best = Some((score, e));
            }
        }
        best.map(|b| b.1)
    }

    /// The largest (`grow`) radius between `from` and `to` at which the ring of the change still fits: the ring that is added must lie in empty space, the ring that is cut in the material.
    fn fitting_radius(&self, c: &CylinderInfo, to: f64) -> Result<f64> {
        let (mut ok, mut bad) = (c.radius, to);
        for _ in 0..22 {
            let mid = 0.5 * (ok + bad);
            if self.ring_fits(c, mid)? {
                ok = mid;
            } else {
                bad = mid;
            }
        }
        Ok(ok)
    }

    /// Whether the ring between the radius of `c` and `radius` lies where the change needs it: in empty space when it is added (a pin that grows), in the material when it is cut (a hole that grows).
    fn ring_fits(&self, c: &CylinderInfo, radius: f64) -> Result<bool> {
        if (radius - c.radius).abs() < 1e-7 {
            return Ok(true);
        }
        let ring = Self::ring(c, c.radius, radius)?;
        let all = ring.volume()?;
        let shared = match self.boolean(&ring, BooleanOp::Common) {
            Ok(r) => r.solid.volume().unwrap_or(0.0).max(0.0),
            // nothing in common is an error of the operation for some shapes
            Err(_) => 0.0,
        };
        let tol = 1e-7 * all.max(1e-9);
        Ok(if c.is_hole {
            shared >= all - tol
        } else {
            shared <= tol
        })
    }

    /// Gives a cylindrical face a new diameter. A whole hole, pin or tube wall moves to the new radius (a round or a chamfer on its end is made again on the new edge); a round between two faces gets
    /// the new radius. Fails, leaving the solid as it is, with the reason and the limit when the change cannot be made.
    pub fn set_cylinder_diameter(&self, face: FaceId, diameter: f64) -> Result<OpResult> {
        crate::journal::note("diameter", || {
            let (n, count) = (face.0, self.face_count());
            format!("face {n} to {diameter} on {count} faces")
        });
        if !(diameter.is_finite() && diameter > 1e-6) {
            return Err(KernelError::Invalid(
                "the diameter must be a positive number".into(),
            ));
        }
        let info = self.face_info(face)?;
        if info.kind != FaceKind::Cylinder {
            return Err(KernelError::Invalid(
                "Only a cylindrical face has a diameter that can be changed".into(),
            ));
        }
        let new_r = diameter / 2.0;
        let Some(c) = self.cylinder_info(face)? else {
            // a part of a cylinder: a round between two faces gets the new radius
            if let Some((ci, ri)) = self.blend_map().rounding_of(face) {
                let r = &self.blend_map().components[ci].roundings[ri];
                if !r.chamfer {
                    if (r.size - new_r).abs() < 1e-9 {
                        return Err(KernelError::ZeroDistance);
                    }
                    let faces = r.faces.clone();
                    return self.edit_blend(&faces, new_r, false).map_err(|e| match e {
                        KernelError::Invalid(m) | KernelError::Native(m) => KernelError::Invalid(format!(
                            "The round cannot have the radius {} mm here: {}",
                            mm(new_r),
                            m.rsplit(": ").next().unwrap_or(&m)
                        )),
                        e => e,
                    });
                }
            }
            return Err(KernelError::Invalid(format!(
                "This face is only a part of a cylinder of {} mm (it is cut by other faces, or it is an arc that the faces next to it fix): its diameter cannot be changed alone. Move the faces next to it, or change the outline that it was made from",
                mm(2.0 * info.radius)
            )));
        };
        if (new_r - c.radius).abs() < 1e-9 {
            return Err(KernelError::ZeroDistance);
        }
        let grow = new_r > c.radius;
        // the limits that the body gives on the same axis: a wall cannot go inside its bore, a hole cannot go outside the wall round it
        let coaxial = self.coaxial(face, &c);
        if !c.is_hole && !grow {
            let bore = coaxial
                .iter()
                .filter(|o| o.is_hole && o.radius < c.radius)
                .map(|o| o.radius)
                .fold(0.0, f64::max);
            if bore > 0.0 && new_r <= bore + 1e-6 {
                return Err(KernelError::Invalid(format!(
                    "The diameter must be larger than the hole of {} mm inside it",
                    mm(2.0 * bore)
                )));
            }
        }
        if c.is_hole && grow {
            let wall = coaxial
                .iter()
                .filter(|o| !o.is_hole && o.radius > c.radius)
                .map(|o| o.radius)
                .fold(f64::MAX, f64::min);
            if wall < f64::MAX && new_r >= wall - 1e-6 {
                return Err(KernelError::Invalid(format!(
                    "The diameter must be smaller than the outer diameter of {} mm round the hole",
                    mm(2.0 * wall)
                )));
            }
        }
        // a round or a chamfer on an end of the face: taken away (the edge is sharp again), made again at the end
        let (remove, ends) = self.end_blends(face, &c);
        let mut history = History::default();
        let mut first = true;
        let mut chain = |h: &History, history: &mut History| {
            *history = if first { h.clone() } else { history.compose(h) };
            first = false;
        };
        let (work, c) = if remove.is_empty() {
            (self.clone(), c)
        } else {
            let r = self.remove_faces(&remove).map_err(|_| {
                KernelError::Invalid(
                    "The round or chamfer on the end of this face could not be taken away to change the diameter: remove it first, change the diameter, then round the edge again".into(),
                )
            })?;
            chain(&r.history, &mut history);
            let (_, c2) = r.solid.cylinder_on_axis(&c, c.radius).ok_or_else(|| {
                KernelError::Invalid(
                    "The face was not found again after its round or chamfer was taken away: remove the round first, change the diameter, then round the edge again".into(),
                )
            })?;
            // the same direction of the axis as before (upper and lower ends were named along it)
            let c2 = if c2.axis.dot(c.axis) < 0.0 {
                CylinderInfo {
                    base: c2.base + c2.axis * c2.height,
                    axis: -c2.axis,
                    ..c2
                }
            } else {
                c2
            };
            (r.solid, c2)
        };
        // a face that grows must not run into what stands next to it
        if grow && !work.ring_fits(&c, new_r)? {
            let limit = work.fitting_radius(&c, new_r)?;
            return Err(KernelError::Invalid(if c.is_hole {
                format!(
                    "The hole would break through the material round it: the largest diameter that fits here is {} mm",
                    mm((2.0 * limit * 100.0).floor() / 100.0)
                )
            } else {
                format!(
                    "The face would run into what stands next to it: the largest diameter that fits here is {} mm",
                    mm((2.0 * limit * 100.0).floor() / 100.0)
                )
            }));
        }
        let before = work.volume()?;
        let ring = Self::ring(&c, c.radius, new_r)?;
        let adds = c.is_hole != grow;
        let res = work.boolean(&ring, if adds { BooleanOp::Fuse } else { BooleanOp::Cut })?;
        let after = res.solid.volume()?;
        if !res.solid.is_valid() || (adds && after <= before) || (!adds && (after >= before || after <= 1e-9))
        {
            return Err(KernelError::Invalid(if !adds && after <= 1e-9 {
                "Nothing of the body would be left at this diameter".into()
            } else {
                format!(
                    "The body cannot be made with the diameter {} mm here (the ring between the old and the new wall does not join the body cleanly)",
                    mm(diameter)
                )
            }));
        }
        chain(&res.history, &mut history);
        let mut solid = res.solid;
        // the rounds and chamfers of the ends, on the new edges
        for end in &ends {
            let made = (|| -> Option<OpResult> {
                let (nf, _) = solid.cylinder_on_axis(&c, new_r)?;
                let edge = solid.end_circle(nf, &c, new_r, end.upper)?;
                let r = if end.chamfer {
                    if (end.angle_deg - 45.0).abs() < 1e-6 {
                        solid.chamfer(&[edge], end.size)
                    } else {
                        solid.chamfer_angled(&[edge], end.size, end.angle_deg, false)
                    }
                } else {
                    solid.fillet(&[edge], end.size)
                };
                r.ok()
            })();
            let Some(r) = made else {
                return Err(KernelError::Invalid(if end.chamfer {
                    format!(
                        "The chamfer of {} mm on the end of the face cannot be made again at the diameter {} mm: remove it first, change the diameter, then make it again",
                        mm(end.size),
                        mm(diameter)
                    )
                } else {
                    format!(
                        "The round of {} mm on the end of the face cannot be made again at the diameter {} mm: remove it first, change the diameter, then make it again",
                        mm(end.size),
                        mm(diameter)
                    )
                }));
            };
            let _ = &end.faces;
            chain(&r.history, &mut history);
            solid = r.solid;
        }
        Ok(OpResult { solid, history })
    }
}

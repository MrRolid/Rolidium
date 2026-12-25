// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Modelling operations on solids. Every operation validates its result.

use crate::share::Verdict;
use crate::{
    finish, nat as native, BooleanOp, DVec3, EdgeId, EdgeKind, FaceId, FaceKind, History, KernelError,
    NearFace, OpResult, Repaired, Result, Solid,
};

/// What `Solid::from_surfaces` needs: shared points, the analytic surfaces, the edges (lines, circles, ellipses between points) and the faces (a surface and
/// loops of edges, each `(edge << 1) | reversed`). The parameters are described at `solid_from_surfaces` in `bridge.cpp`.
#[derive(Debug, Clone, Default)]
pub struct SurfaceSpec {
    pub points: Vec<DVec3>,
    pub point_tol: Vec<f64>,
    /// (kind: 0 plane, 1 cylinder, 2 cone, 3 sphere, 4 torus; parameters)
    pub surfaces: Vec<(u32, [f64; 12])>,
    pub edges: Vec<EdgeSpec>,
    pub faces: Vec<FaceSpec>,
}

#[derive(Debug, Clone, Copy)]
pub struct EdgeSpec {
    /// 0 line, 1 circle, 2 ellipse.
    pub kind: u32,
    pub v: [u32; 2],
    pub params: [f64; 12],
    pub tol: f64,
}

#[derive(Debug, Clone, Default)]
pub struct FaceSpec {
    pub surface: u32,
    pub loops: Vec<Vec<u32>>,
    /// The area the face should have (the area of its triangles), to tell a face that was made the wrong way round a periodic surface; 0 when not known.
    pub area: f64,
}

/// One piece of a 2D profile, in plane coordinates.
#[derive(Debug, Clone, PartialEq)]
pub enum ProfileSegment {
    Line {
        a: [f64; 2],
        b: [f64; 2],
    },
    /// Arc through three points.
    Arc {
        a: [f64; 2],
        mid: [f64; 2],
        b: [f64; 2],
    },
    /// Full circle (a closed loop on its own).
    Circle {
        center: [f64; 2],
        radius: f64,
    },
    /// A quadratic Bezier curve (the curves of a TrueType font): one exact curve, not many short lines.
    Quad {
        a: [f64; 2],
        c: [f64; 2],
        b: [f64; 2],
    },
    /// A quadratic B-spline that is smooth (C1) all along: `poles` (the first and the last are the ends) and the distinct `knots` (the first and the last with the
    /// multiplicity 3, the others 1). A run of the curves of a font that continue each other is one such curve, so a side of a letter is one face.
    Spline2 {
        poles: Vec<[f64; 2]>,
        knots: Vec<f64>,
    },
    /// One smooth curve through `points` (a cubic spline with a continuous curvature). `closed`: the curve comes back to its first point smoothly (the point is not given again);
    /// otherwise it leaves along `start` and arrives along `end` (directions).
    Through {
        points: Vec<[f64; 2]>,
        closed: bool,
        start: [f64; 2],
        end: [f64; 2],
    },
    /// A cubic Bezier curve.
    Cubic {
        a: [f64; 2],
        c1: [f64; 2],
        c2: [f64; 2],
        b: [f64; 2],
    },
}

/// Closed loops of segments. The first loop is the outer boundary, the rest are holes.
#[derive(Debug, Clone, Default)]
pub struct Profile {
    pub loops: Vec<Vec<ProfileSegment>>,
}

impl Profile {
    fn encode(&self) -> Vec<f64> {
        let mut v = Vec::new();
        for l in &self.loops {
            v.push(0.0);
            v.push(l.len() as f64);
            for s in l {
                match s {
                    ProfileSegment::Line { a, b } => v.extend([1.0, a[0], a[1], b[0], b[1]]),
                    ProfileSegment::Arc { a, mid, b } => {
                        v.extend([2.0, a[0], a[1], mid[0], mid[1], b[0], b[1]])
                    }
                    ProfileSegment::Circle { center, radius } => {
                        v.extend([3.0, center[0], center[1], *radius])
                    }
                    ProfileSegment::Quad { a, c, b } => v.extend([4.0, a[0], a[1], c[0], c[1], b[0], b[1]]),
                    ProfileSegment::Spline2 { poles, knots } => {
                        v.extend([6.0, poles.len() as f64]);
                        for p in poles.iter() {
                            v.extend([p[0], p[1]]);
                        }
                        v.extend(knots.iter().copied());
                    }
                    ProfileSegment::Cubic { a, c1, c2, b } => {
                        v.extend([5.0, a[0], a[1], c1[0], c1[1], c2[0], c2[1], b[0], b[1]])
                    }
                    ProfileSegment::Through {
                        points,
                        closed,
                        start,
                        end,
                    } => {
                        v.extend([
                            7.0,
                            points.len() as f64,
                            if *closed { 1.0 } else { 0.0 },
                            start[0],
                            start[1],
                            end[0],
                            end[1],
                        ]);
                        for p in points.iter() {
                            v.extend([p[0], p[1]]);
                        }
                    }
                }
            }
        }
        v
    }

    /// Rectangle helper.
    pub fn rectangle(w: f64, h: f64) -> Profile {
        let p = [[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]];
        Profile {
            loops: vec![(0..4)
                .map(|i| ProfileSegment::Line {
                    a: p[i],
                    b: p[(i + 1) % 4],
                })
                .collect()],
        }
    }
}

/// The most a single round or chamfer may take in the helper process (R3-6b); a person who does not want to wait cancels it long before.
const ROUND_LIMIT: std::time::Duration = std::time::Duration::from_secs(300);

/// What is said when a round or a chamfer did not end within [`ROUND_LIMIT`].
pub const ROUND_NEVER_ENDS: &str = "The round or chamfer did not end within 5 minutes, so it was stopped; the model is unchanged. Try another size, or round these edges before the cuts that interrupt them";

/// What is said when a shell did not end in the time it may take: a minute and half a second for every face (R4-2; `BRepOffset` can compare the edges of a face with each other without end).
pub const SHELL_NEVER_ENDS: &str = "The shell did not end in the time it may take, so it was stopped; the model is unchanged. Try another wall thickness, or make the shell before the small details";

/// One round or chamfer with [`ROUND_LIMIT`]; a limit that was set outside (a try of a search, a preview) is shorter and its error stays as it is.
fn limited<T>(f: impl FnOnce() -> Result<T>) -> Result<T> {
    let start = std::time::Instant::now();
    crate::remote::with_limit(ROUND_LIMIT, f).map_err(|e| match e {
        KernelError::Native(_) if start.elapsed() >= ROUND_LIMIT => {
            KernelError::Invalid(ROUND_NEVER_ENDS.into())
        }
        e => e,
    })
}

/// The time that the other ways of a boolean operation may take: a helper thread sets a flag when it is used up, and the native calls of the thread that tries them end as cancelled. The
/// flag of the cancel itself is not touched, so nothing else that the program calculates meanwhile sees it (R4-2). One at a time on a thread.
struct Alternatives {
    done: std::sync::Arc<std::sync::atomic::AtomicBool>,
    fired: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// The cancels asked for before (`crate::cancels`).
    before: u64,
    /// A cancel was there already when they started.
    already: bool,
}

/// How the time of the other ways ended.
#[derive(Clone, Copy, PartialEq)]
enum Ended {
    InTime,
    /// The time was up: what they did not finish says nothing about the result.
    TooLate,
    /// The person cancelled the operation (also when the time was up at that moment).
    Cancelled,
}

impl Alternatives {
    fn start(limit: std::time::Duration) -> Alternatives {
        use std::sync::atomic::{AtomicBool, Ordering};
        let done = std::sync::Arc::new(AtomicBool::new(false));
        let fired = std::sync::Arc::new(AtomicBool::new(false));
        let (d, f) = (done.clone(), fired.clone());
        let before = crate::cancels();
        let already = crate::cancel_requested();
        native::set_time_up(std::sync::Arc::as_ptr(&fired) as usize);
        std::thread::spawn(move || {
            let t0 = std::time::Instant::now();
            while t0.elapsed() < limit {
                if d.load(Ordering::SeqCst) {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            if !d.load(Ordering::SeqCst) && !already {
                f.store(true, Ordering::SeqCst);
            }
        });
        Alternatives {
            done,
            fired,
            before,
            already,
        }
    }

    fn cancelled(&self) -> bool {
        self.already || crate::cancels() != self.before
    }

    /// The time is up or the operation was cancelled (the alternatives that are left are not tried).
    fn expired(&self) -> bool {
        self.fired.load(std::sync::atomic::Ordering::SeqCst) || self.cancelled()
    }

    /// Stops the timer; the calls of the thread after this do not see its flag any more.
    fn finish(&self) -> Ended {
        use std::sync::atomic::Ordering;
        self.done.store(true, Ordering::SeqCst);
        native::set_time_up(0);
        if self.cancelled() {
            return Ended::Cancelled;
        }
        if self.fired.load(Ordering::SeqCst) {
            return Ended::TooLate;
        }
        Ended::InTime
    }
}

impl Drop for Alternatives {
    fn drop(&mut self) {
        self.done.store(true, std::sync::atomic::Ordering::SeqCst);
        // the flag it points at goes with this
        native::set_time_up(0);
    }
}

/// The answer of a calculation that may fail without ending the operation; a cancel ends it.
fn unless_cancelled<T>(r: Result<T>) -> Result<Option<T>> {
    match r {
        Ok(v) => Ok(Some(v)),
        Err(KernelError::Cancelled) => Err(KernelError::Cancelled),
        Err(_) => Ok(None),
    }
}

impl Solid {
    /// Extrudes a planar profile lying on the plane `(origin, normal, x_dir)` by `distance` along the normal.
    pub fn extrude_profile(
        profile: &Profile,
        origin: DVec3,
        normal: DVec3,
        x_dir: DVec3,
        distance: f64,
    ) -> Result<Solid> {
        if normal.length() < 1e-9 || x_dir.length() < 1e-9 {
            return Err(KernelError::Invalid("plane directions must not be zero".into()));
        }
        let n = normal.normalize();
        let plane = [
            origin.x, origin.y, origin.z, n.x, n.y, n.z, x_dir.x, x_dir.y, x_dir.z,
        ];
        // the circles and arcs against the sweep, so the sides are right-handed cylinders (R3-6)
        // the seams of the circles turned while a failed pull is made again (R3-6)
        let face =
            native::make_planar_face_for(plane, &profile.encode(), distance.signum(), crate::seam_turn())?;
        let body = native::prism(&face, (n * distance).to_array())?;
        Solid::from_shape(body).validated()
    }

    /// Revolves a planar profile (in the plane `origin`, `normal`, `x_dir`) about an axis through
    /// `axis_point` with direction `axis_dir` by `angle` radians.
    pub fn revolve_profile(
        profile: &Profile,
        origin: DVec3,
        normal: DVec3,
        x_dir: DVec3,
        axis_point: DVec3,
        axis_dir: DVec3,
        angle: f64,
    ) -> Result<Solid> {
        if !(angle.is_finite() && angle.abs() > 1e-9) {
            return Err(KernelError::Invalid("the angle must not be zero".into()));
        }
        if axis_dir.length() < 1e-9 || normal.length() < 1e-9 || x_dir.length() < 1e-9 {
            return Err(KernelError::Invalid(
                "plane and axis directions must not be zero".into(),
            ));
        }
        let n = normal.normalize();
        let plane = [
            origin.x, origin.y, origin.z, n.x, n.y, n.z, x_dir.x, x_dir.y, x_dir.z,
        ];
        let face = native::make_planar_face(plane, &profile.encode())?;
        let body = native::revolve(
            &face,
            axis_point.to_array(),
            axis_dir.normalize().to_array(),
            angle,
        )?;
        Solid::from_shape(body).validated_body()
    }

    /// Revolves a planar face of this solid about an axis; the result is the swept solid only (not yet
    /// combined with this body).
    pub fn revolve_face(
        &self,
        face: FaceId,
        axis_point: DVec3,
        axis_dir: DVec3,
        angle: f64,
    ) -> Result<Solid> {
        if !(angle.is_finite() && angle.abs() > 1e-9) {
            return Err(KernelError::Invalid("the angle must not be zero".into()));
        }
        if axis_dir.length() < 1e-9 {
            return Err(KernelError::Invalid("the axis has no direction".into()));
        }
        let f = native::face_shape(self.raw(), face.0)?;
        let body = native::revolve(&f, axis_point.to_array(), axis_dir.normalize().to_array(), angle)?;
        Solid::from_shape(body).validated_body()
    }

    /// Rotates about the axis through `pivot` with direction `axis` by `angle`, then translates. The
    /// history says where every face went.
    pub fn moved(&self, translation: DVec3, pivot: DVec3, axis: DVec3, angle: f64) -> Result<OpResult> {
        if !translation.is_finite() || !pivot.is_finite() || !axis.is_finite() || !angle.is_finite() {
            return Err(KernelError::Invalid(
                "the movement must be made of finite numbers".into(),
            ));
        }
        // a solid moved as a whole is as valid as it was: it is not checked again (the check of a body of 150 freeform faces takes seconds), and what is known about it is carried over
        let mut r = crate::finish_loose(native::transform_shape(
            self.raw(),
            pivot.to_array(),
            axis.to_array(),
            angle,
            translation.to_array(),
        )?)?;
        let from = crate::MovedFrom {
            source: self.shape_id(),
            translation,
            pivot,
            axis,
            angle,
        };
        r.solid.carry_from(self, &from, &r.history);
        Ok(r)
    }

    /// A solid made of flat faces: `faces[f]` are the loops of face `f` (the first is its outline, the others its holes) as indices into `points`. The faces are
    /// sewn within `tol` (points are the same points, so this is tiny); every point has the tolerance it needs to lie on its faces; the result is checked like every other (valid, closed, positive volume).
    pub fn from_polygons(
        points: &[DVec3],
        faces: &[Vec<Vec<u32>>],
        point_tol: &[f64],
        fallback: &[Vec<[u32; 3]>],
        tol: f64,
    ) -> Result<Solid> {
        let pts: Vec<f64> = points.iter().flat_map(|p| p.to_array()).collect();
        let (mut verts, mut loops, mut face_offsets) = (Vec::new(), vec![0u32], vec![0u32]);
        let mut loop_count = 0u32;
        for f in faces {
            for l in f {
                verts.extend_from_slice(l);
                loops.push(verts.len() as u32);
                loop_count += 1;
            }
            face_offsets.push(loop_count);
        }
        let (mut fb_vertices, mut fb_offsets) = (Vec::new(), vec![0u32]);
        for f in 0..faces.len() {
            if let Some(tris) = fallback.get(f) {
                for t in tris {
                    fb_vertices.extend_from_slice(t);
                }
            }
            fb_offsets.push((fb_vertices.len() / 3) as u32);
        }
        let shape = native::solid_from_polygons(
            &pts,
            &verts,
            &loops,
            &face_offsets,
            point_tol,
            &fb_vertices,
            &fb_offsets,
            tol,
        )?;
        Solid::from_shape(shape).validated_body()
    }

    /// The faces (by their number in the `SurfaceSpec`) of the last `from_surfaces` on this thread that did not come out as the mesh says: the area more than a tenth off, or the face could
    /// not be made. A conversion that failed takes them out of its round faces and tries again.
    pub fn surface_problems() -> Vec<u32> {
        native::surface_problems().unwrap_or_default()
    }

    /// A solid made of faces on analytic surfaces (planes, cylinders, cones, spheres, tori) with shared edges that are lines, circles or ellipses: a mesh of a
    /// technical part, recognised. The result is checked like every other (valid, closed, positive volume).
    pub fn from_surfaces(spec: &SurfaceSpec, tol: f64) -> Result<Solid> {
        let pts: Vec<f64> = spec.points.iter().flat_map(|p| p.to_array()).collect();
        let surf_kind: Vec<u32> = spec.surfaces.iter().map(|s| s.0).collect();
        let surf_params: Vec<f64> = spec.surfaces.iter().flat_map(|s| s.1).collect();
        let edge_kind: Vec<u32> = spec.edges.iter().map(|e| e.kind).collect();
        let edge_v: Vec<u32> = spec.edges.iter().flat_map(|e| e.v).collect();
        let edge_params: Vec<f64> = spec.edges.iter().flat_map(|e| e.params).collect();
        let edge_tol: Vec<f64> = spec.edges.iter().map(|e| e.tol).collect();
        let (mut loop_edges, mut loop_offsets, mut face_offsets) = (Vec::new(), vec![0u32], vec![0u32]);
        let mut loop_count = 0u32;
        let mut face_surf = Vec::new();
        let mut face_area = Vec::new();
        for f in &spec.faces {
            for l in &f.loops {
                loop_edges.extend_from_slice(l);
                loop_offsets.push(loop_edges.len() as u32);
                loop_count += 1;
            }
            face_offsets.push(loop_count);
            face_surf.push(f.surface);
            face_area.push(f.area);
        }
        let shape = native::solid_from_surfaces(
            &pts,
            &spec.point_tol,
            &surf_kind,
            &surf_params,
            &edge_kind,
            &edge_v,
            &edge_params,
            &edge_tol,
            &loop_edges,
            &loop_offsets,
            &face_offsets,
            &face_surf,
            &face_area,
            tol,
        )?;
        Solid::from_shape(shape).validated_body()
    }

    /// The solid scaled about `centre` by `factors` (positive numbers). Equal factors keep cylinders and spheres exact; different ones turn them into
    /// ellipses (general surfaces), which later edits may not be able to change.
    pub fn scaled(&self, centre: DVec3, factors: DVec3) -> Result<OpResult> {
        if !centre.is_finite() || !factors.is_finite() || factors.min_element() <= 1e-6 {
            return Err(KernelError::Invalid(
                "the scale factors must be positive numbers".into(),
            ));
        }
        finish(native::scale_shape(
            self.raw(),
            centre.to_array(),
            factors.to_array(),
        )?)
    }

    /// The mirror image about the plane through `point` with the normal `normal`. The result is checked like every other result (a valid closed solid
    /// with a positive volume), so a mirroring that turned the solid inside out is refused.
    pub fn mirrored(&self, point: DVec3, normal: DVec3) -> Result<OpResult> {
        if !point.is_finite() || !normal.is_finite() || normal.length() < 1e-9 {
            return Err(KernelError::Invalid(
                "the mirror plane must be made of finite numbers and have a normal".into(),
            ));
        }
        finish(native::mirror_shape(
            self.raw(),
            point.to_array(),
            normal.normalize().to_array(),
        )?)
    }

    /// Several solids as one tool for a boolean (a compound). The solids must not overlap each other: the result of a boolean with a tool that overlaps
    /// itself is not reliable (the caller checks that, and uses one tool after the other when they do).
    pub fn compound(parts: &[&Solid]) -> Result<Solid> {
        let mut it = parts.iter();
        let Some(first) = it.next() else {
            return Err(KernelError::Invalid("there is nothing to put together".into()));
        };
        let mut acc = native::compound_append(first.raw(), first.raw(), true)?;
        for p in it {
            acc = native::compound_append(&acc, p.raw(), false)?;
        }
        Ok(Solid::from_shape(acc))
    }

    pub fn boolean(&self, other: &Solid, op: BooleanOp) -> Result<OpResult> {
        let code = match op {
            BooleanOp::Fuse => 0,
            BooleanOp::Cut => 1,
            BooleanOp::Common => 2,
        };
        // Merge coplanar neighbours so a wall of a box does not stay split after the operation.
        let r = match crate::remote::boolean_op(self.raw(), other.raw(), code, true) {
            Ok(s) => finish(s),
            Err(e) => Err(e),
        };
        match r {
            Ok(r) => Ok(r),
            Err(e) => {
                // R3-6: an operation whose result is turned inside out or invalid, on a body with faces of a left-handed frame (the side of a prism of a
                // sketch made before R3-6), is made again with those faces put on surfaces of a right-handed frame, and a merge also with the operands the
                // other way round (the same solid). Such a side lying on the cylinder of another body merged in the one order and came out turned inside out in
                // the other, and in both when the other body was turned.
                // Only a merge: no cut needed it (the cuts of the matrix of R3-6 pass without it, and a cut that fails goes on to the ways of its caller).
                if op == BooleanOp::Fuse
                    && matches!(e, KernelError::InvalidResult | KernelError::InvalidBecause(_))
                    && !matches!(&e, KernelError::InvalidBecause(m) if *m == crate::NOTHING_LEFT)
                {
                    match self.boolean_direct(other, op, code) {
                        Ok(Some(r)) => return Ok(r),
                        Err(KernelError::Cancelled) => return Err(KernelError::Cancelled),
                        _ => {}
                    }
                }
                Err(self.boolean_failure(other, op, e))
            }
        }
    }

    /// Whether a face of the solid lies on a surface of a left-handed frame (R3-6: the side of a prism of a sketch made before R3-6, a mirrored body).
    pub fn has_left_handed_faces(&self) -> bool {
        native::direct_faces(self.raw()).is_ok_and(|p| !p.is_null())
    }

    /// The axis (a point on it and its direction) round which every face of the solid lies: planes square to it and cylinders, cones and tori on it, spheres
    /// centred on it (a ring, a disc, a collar, a tube, a turned part); `None` for any other solid. Such a solid turned about the axis is the same solid.
    pub fn axis_of_revolution(&self) -> Option<(DVec3, DVec3)> {
        let infos: Vec<crate::FaceInfo> = self.faces().filter_map(|f| self.face_info(f).ok()).collect();
        if infos.len() != self.face_count() {
            return None;
        }
        let round = infos
            .iter()
            .find(|i| matches!(i.kind, FaceKind::Cylinder | FaceKind::Cone | FaceKind::Torus))?;
        let (p, d) = (round.origin, round.normal.normalize());
        let on_axis = |q: DVec3| (q - p).cross(d).length() < 1e-6;
        infos
            .iter()
            .all(|i| match i.kind {
                FaceKind::Plane => i.normal.cross(d).length() < 1e-7,
                FaceKind::Cylinder | FaceKind::Cone | FaceKind::Torus => {
                    i.normal.cross(d).length() < 1e-7 && on_axis(i.origin)
                }
                FaceKind::Sphere => on_axis(i.origin),
                FaceKind::Other => false,
            })
            .then_some((p, d))
    }

    /// The retry of [`Self::boolean`] of R3-6: `None` when it does not apply or does not pass.
    fn boolean_direct(&self, other: &Solid, op: BooleanOp, code: u32) -> Result<Option<OpResult>> {
        let direct = |s: &Solid| -> Result<Option<Solid>> {
            let p = native::direct_faces(s.raw())?;
            Ok((!p.is_null()).then(|| Solid::from_shape(p)))
        };
        let (da, db) = (direct(self)?, direct(other)?);
        let swap = op == BooleanOp::Fuse;
        let a = da.unwrap_or_else(|| self.clone());
        let b = db.unwrap_or_else(|| other.clone());
        let run =
            |x: &Solid, y: &Solid| crate::remote::boolean_op(x.raw(), y.raw(), code, true).and_then(finish);
        let mut tries: Vec<(bool, &Solid, &Solid)> = Vec::new();
        if !a.is_same_solid(self) || !b.is_same_solid(other) {
            tries.push((false, &a, &b));
        }
        if swap {
            tries.push((true, &b, &a));
        }
        for (swapped, x, y) in tries {
            match run(x, y) {
                Ok(r) => {
                    crate::journal::note("boolean-direct", || {
                        format!("right-handed faces, swapped {swapped:?}")
                    });
                    return Ok(Some(if swapped {
                        OpResult {
                            solid: r.solid,
                            history: r.history.swapped_operands(),
                        }
                    } else {
                        r
                    }));
                }
                Err(KernelError::Cancelled) => return Err(KernelError::Cancelled),
                Err(_) => {}
            }
        }
        // whether a merge or a cut of a tool lying on the round wall of a body passes depends on where the seam of the tool lies against the seam of the wall (a
        // window under 90 degrees fails, its place depends on how the body is turned): a tool whose faces are all round one axis (a ring, a disc, a collar, a tube)
        // is the same body turned by half a turn about that axis, with its seams on the other side; the numbers of its faces stay
        let Some((pivot, axis)) = b.axis_of_revolution() else {
            return Ok(None);
        };
        let turned = b.moved(DVec3::ZERO, pivot, axis, std::f64::consts::PI)?.solid;
        let mut tries: Vec<(bool, &Solid, &Solid)> = vec![(false, &a, &turned)];
        if swap {
            tries.push((true, &turned, &a));
        }
        for (swapped, x, y) in tries {
            match run(x, y) {
                Ok(r) => {
                    crate::journal::note("boolean-turned-tool", || {
                        format!("the tool turned by half a turn about its axis, swapped {swapped:?}")
                    });
                    return Ok(Some(if swapped {
                        OpResult {
                            solid: r.solid,
                            history: r.history.swapped_operands(),
                        }
                    } else {
                        r
                    }));
                }
                Err(KernelError::Cancelled) => return Err(KernelError::Cancelled),
                Err(_) => {}
            }
        }
        Ok(None)
    }

    /// What a failed boolean says (D176). A result with no body is "nothing is left" only when it is: the common part of nothing is empty, and a cut leaves nothing only
    /// when the other body covers this one whole; a merge never leaves nothing. Any other empty result is a failure of the calculation and says so. A failure with a body
    /// that has faces made along a helix is noted for the advice of the caller (`take_helix_failure`); the kind of the error stays, so the other ways of doing the same
    /// that the callers try on an error are still tried.
    fn boolean_failure(&self, other: &Solid, op: BooleanOp, e: KernelError) -> KernelError {
        if matches!(e, KernelError::Cancelled | KernelError::SplitResult) {
            return e;
        }
        let e = match e {
            KernelError::InvalidBecause(m) if m == crate::NOTHING_LEFT => match op {
                BooleanOp::Common => return e,
                BooleanOp::Cut if self.covered_whole_by(other) => return e,
                _ => KernelError::InvalidBecause(crate::KERNEL_GAVE_NOTHING),
            },
            e => e,
        };
        if self.has_helix_faces() || other.has_helix_faces() {
            crate::note_helix_failure();
        }
        e
    }

    /// True when `other` covers this solid whole (their common part is all of it, to 0.01 %).
    fn covered_whole_by(&self, other: &Solid) -> bool {
        let (Ok((alo, ahi)), Ok((blo, bhi))) = (self.bounding_box(), other.bounding_box()) else {
            return false;
        };
        let tol = 1e-6 * (ahi - alo).length().max(1.0);
        if (alo - blo).min_element() < -tol || (bhi - ahi).min_element() < -tol {
            return false;
        }
        let Ok(va) = self.volume() else { return false };
        match self.boolean_pieces(other, BooleanOp::Common) {
            Ok(parts) => {
                let vc: f64 = parts.iter().filter_map(|p| p.volume().ok()).sum();
                (vc - va).abs() <= 1e-4 * va.max(1e-9)
            }
            Err(_) => false,
        }
    }

    /// A measured gap below this (mm) is no gap at all: a join across it is exact and says nothing (D175).
    pub const EXACT_GAP: f64 = 1e-6;

    /// What this solid and `other` share where they touch, measured (D172): a face lying on a face (with the gap between them: within one face the largest distance of its points
    /// that lie on the other solid, over all faces that lie on it the smallest of these), only an edge, only a point, or nothing (with their distance). A touch at a point or along a
    /// line is no face contact (no face has two of its sampled points that close), so no merge with a tolerance is tried for it.
    pub fn contact_with(&self, other: &Solid) -> Result<Contact> {
        let v = crate::remote::contact_of(self.raw(), other.raw(), JOIN_GAP)?;
        let (dist, face_gap, edge_gap) = (v[0], v[1], v[2]);
        Ok(if face_gap >= 0.0 {
            Contact::Face { gap: face_gap }
        } else if dist > 1e-6 {
            Contact::Apart { gap: dist }
        } else if (0.0..=1e-5).contains(&edge_gap) {
            Contact::Edge
        } else {
            Contact::Point
        })
    }

    /// Adds `tool` to this solid into one solid: the one way all the tools with the mode Add join a new volume to a body (D172).
    ///
    /// The exact merge first; its volume must be that of the two less what they share (to 0.01 %: a merge that lost a part is refused). When it gives no single solid, what the two
    /// share is measured: only when a face of the one lies on a face of the other with a gap below [`JOIN_GAP`] (0.001 mm) is the merge tried again with a tolerance just above
    /// that gap, and its result is taken only when its volume is the sum of the two to 0.01 % (nothing grows to fill the gap). Otherwise `Joined::Separate` says what they
    /// share, for the caller to keep the tool as a body of its own and to say so truthfully.
    pub fn join(&self, tool: &Solid) -> Result<Joined> {
        crate::note_fuzzy_used(0.0);
        let (va, vb) = (self.volume()?, tool.volume()?);
        let rel = 1e-4 * (va + vb).max(1e-9);
        let first = self.boolean(tool, BooleanOp::Fuse);
        let mut wrong = None;
        match first {
            Err(KernelError::Cancelled) => return Err(KernelError::Cancelled),
            Ok(r) => {
                let vr = r.solid.volume()?;
                let mut ok = vr <= va + vb + rel && vr >= va.max(vb) - rel;
                if ok && vr < va + vb - rel {
                    // they overlap: the merge must be the two less what they share, V(A) + V(B) - V(common), to 0.01 %. The common volume is found on its own, by
                    // the common part and again by the cut (V(A) - V(A - B)): on faces made along a helix one of these is sometimes wrong. The merge is taken when it
                    // agrees with either; when the two disagree with each other as well, what they share cannot be found, and the merge is taken as it is (one valid
                    // solid between the larger body and the sum of the two). When the two agree and the merge does not, the merge lost a part and is refused.
                    let common = match self.boolean(tool, BooleanOp::Common) {
                        Err(KernelError::Cancelled) => return Err(KernelError::Cancelled),
                        Ok(c) => c.solid.volume().ok(),
                        Err(_) => None,
                    };
                    let agrees = |vc: f64| (vr - (va + vb - vc)).abs() <= rel;
                    if !common.is_some_and(agrees) {
                        // in pieces: the cut may divide the body
                        let by_cut = match self.boolean_pieces(tool, BooleanOp::Cut) {
                            Err(KernelError::Cancelled) => return Err(KernelError::Cancelled),
                            Ok(parts) => parts
                                .iter()
                                .map(|p| p.volume().ok())
                                .sum::<Option<f64>>()
                                .map(|vd| va - vd),
                            Err(_) => None,
                        };
                        ok = match (common, by_cut) {
                            (_, Some(vc)) if agrees(vc) => true,
                            (Some(c1), Some(c2)) => (c1 - c2).abs() > rel,
                            _ => true,
                        };
                        if std::env::var_os("ROLIDIUM_COMBINE_LOG").is_some() {
                            eprintln!("join: the merge {vr:.6} mm3 implies a common volume of {:.6}; the common part gives {common:?}, the cut {by_cut:?}: {}", va + vb - vr, if ok { "taken" } else { "refused" });
                        }
                    }
                }
                if ok {
                    return Ok(Joined::One {
                        result: r,
                        tolerance: None,
                    });
                }
                wrong = Some(vr);
            }
            Err(KernelError::SplitResult) => {}
            Err(e) => return Err(e),
        }
        let contact = self.contact_with(tool)?;
        // why the exact merge was not taken (D175: a case of five ribs said "0.00000 mm" and was not seen again in a test); with ROLIDIUM_COMBINE_LOG set
        if std::env::var_os("ROLIDIUM_COMBINE_LOG").is_some() {
            eprintln!(
            "join: the exact merge was not taken ({}), volumes {va:.6} and {vb:.6} mm3, contact {contact:?}",
            match wrong {
                Some(vr) => format!("its volume {vr:.6} mm3"),
                None => "it gave no single solid".to_string(),
            }
            );
        }
        if let Contact::Face { gap } = contact {
            if gap < JOIN_GAP {
                let mut tries = vec![(gap * 1.5).max(1e-6), (gap * 4.0).max(1e-5)];
                tries.retain(|f| *f < JOIN_GAP);
                tries.dedup_by(|a, b| (*a - *b).abs() < 1e-12);
                for f in tries {
                    crate::set_fuzzy_value(f);
                    let r = self.boolean(tool, BooleanOp::Fuse);
                    crate::set_fuzzy_value(0.0);
                    match r {
                        Err(KernelError::Cancelled) => return Err(KernelError::Cancelled),
                        Ok(r) if r.solid.volume().is_ok_and(|vr| (vr - (va + vb)).abs() <= rel) => {
                            crate::note_fuzzy_used(f);
                            // a gap below a millionth of a millimetre is no gap: the faces lie on each other and the join is exact (D175)
                            return Ok(Joined::One {
                                result: r,
                                tolerance: (gap >= Self::EXACT_GAP).then_some(f),
                            });
                        }
                        _ => {}
                    }
                }
            }
        }
        if let Some(vr) = wrong {
            return Err(KernelError::Invalid(format!(
                "The merge gave a solid of {vr:.3} mm3, which is not the two bodies together ({va:.3} and {vb:.3} mm3), so it was not applied"
            )));
        }
        Ok(Joined::Separate(contact))
    }

    /// A boolean whose result is checked against an independent calculation of the same thing. OCCT sometimes gives a wrong
    /// answer without any error for bodies that meet in awkward ways (a swept spring wound on a cylinder: the merge lost the
    /// spring while the cut and the common part were right). The volume of the common part follows from the three
    /// operations (merge = A + B - common, cut = A - common, common = common), so two independent ways must agree; when
    /// they do not, the other ways of getting the result are tried, and when no two agree the operation is refused.
    /// `history` of a result got by an other way is empty (the rounds and chamfers of the target are then not kept).
    pub fn boolean_checked(&self, other: &Solid, op: BooleanOp) -> Result<OpResult> {
        crate::note_fuzzy_used(0.0);
        let t0 = std::time::Instant::now();
        let log = std::env::var_os("ROLIDIUM_COMBINE_LOG").is_some();
        let lap = |what: &str| {
            if log {
                eprintln!("boolean_checked: {what} at {:.1} s", t0.elapsed().as_secs_f64());
            }
        };
        let slow_from = std::env::var("ROLIDIUM_SLOW_BOOLEAN_MS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(1500);
        let (va, vb) = (self.volume()?, other.volume()?);
        lap("volumes");
        // the estimate of a slow operation is made beside it, from the moment when it is slow
        let mut ahead = crate::share::Ahead::start(self, other, std::time::Duration::from_millis(slow_from))?;
        let first = self.boolean(other, op);
        lap(if first.is_ok() {
            "first boolean done (ok)"
        } else {
            "first boolean done (failed)"
        });
        if matches!(first, Err(KernelError::Cancelled)) {
            return first;
        }
        let tol = 1e-5 * (va + vb).max(1e-3) + 1e-6;
        let max_common = va.min(vb) + tol;
        // the volume of the common part that a result implies
        let implied = |v: f64| match op {
            BooleanOp::Fuse => va + vb - v,
            BooleanOp::Cut => va - v,
            BooleanOp::Common => v,
        };
        let plausible = |x: f64| x.is_finite() && x >= -tol && x <= max_common;
        let vol = |r: &Result<OpResult>| r.as_ref().ok().and_then(|r| r.solid.volume().ok());
        let v1 = vol(&first);
        if first.is_err()
            && !matches!(
                first,
                Err(KernelError::SplitResult
                    | KernelError::InvalidResult
                    | KernelError::InvalidBecause(_)
                    | KernelError::Native(_))
            )
        {
            return first;
        }
        if first.is_err() {
            // a cut that falls into pieces is the caller's business; bodies that are really apart have nothing to check
            let apart = !self.may_be_within(other, 1e-6) || self.is_apart(other);
            lap(&format!("apart={apart}"));
            if apart || (op == BooleanOp::Cut && matches!(first, Err(KernelError::SplitResult))) {
                return first;
            }
        }
        // a merge with the volume of the larger body alone while the smaller one does not lie in it has lost the smaller one: its volume is a possible one, so it gets the second
        // opinion however slow the operation was (R3-7: a machine under load took a merge that lost a spring for good, because it had needed more than the time below)
        let swallows = || {
            if va >= vb {
                self.fully_contains(other)
            } else {
                other.fully_contains(self)
            }
        };
        let lost = op == BooleanOp::Fuse && v1.is_some_and(|v| v <= va.max(vb) + tol) && !swallows();
        // a slow operation is not repeated when the estimate of the common part (points against the meshes of the two bodies) agrees with its result. That is all the time decides: in every
        // other case (a first calculation that failed, an impossible volume, an estimate that disagrees or does not know) the second opinion is the same as that of a quick operation, so
        // the result does not depend on how busy the machine is (R4-1)
        // what the estimate said, when it was asked
        let mut estimate: Option<Verdict> = None;
        if !lost && t0.elapsed() >= std::time::Duration::from_millis(slow_from) {
            if let Some(v) = v1 {
                if plausible(implied(v)) && op_volume_ok(op, va, vb, v, tol) {
                    let says = crate::share::check(&mut ahead, implied(v), tol, log);
                    lap(&format!("the estimate of the common part says {says:?}"));
                    match unless_cancelled(says)? {
                        Some(Verdict::Agrees) => return first,
                        says => estimate = says.or(Some(Verdict::Unknown)),
                    }
                }
            }
        }
        lap("before the independent value");
        // an independent value of the common part
        let x_other: Option<f64> = match op {
            BooleanOp::Common => unless_cancelled(self.boolean_pieces(other, BooleanOp::Cut))?
                .map(|p| va - p.iter().filter_map(|s| s.volume().ok()).sum::<f64>()),
            _ => {
                unless_cancelled(self.boolean(other, BooleanOp::Common))?.and_then(|r| r.solid.volume().ok())
            }
        }
        .filter(|x| plausible(*x));
        lap("independent value done");
        // (a cancel during a question that answers without an error, such as the volume)
        if crate::cancel_requested() {
            return Err(KernelError::Cancelled);
        }
        let x1 = v1
            .map(implied)
            .filter(|x| plausible(*x) && op_volume_ok(op, va, vb, v1.unwrap_or(0.0), tol));
        let agree = |a: f64, b: f64| (a - b).abs() <= tol;
        if let (Some(a), Some(b)) = (x1, x_other) {
            if agree(a, b) {
                return first;
            }
        }
        if first.is_err() && x_other.is_none() && op != BooleanOp::Fuse {
            // nothing to compare with and the first way failed: the bodies probably do not meet; the caller explains
            return first;
        }
        // (a cut that took nothing goes to the caller also when the estimate says that there was something to take: the document knows it by the volume and moves the tool off the face of a
        // thread, as it does after a quick one, or says that there is nothing to remove)
        let took_nothing = op == BooleanOp::Cut && x1.is_some_and(|x| x <= tol);
        if x1.is_some() && x_other.is_none() && (estimate != Some(Verdict::Differs) || took_nothing) {
            // no second opinion (the independent operation failed, e.g. the bodies do not overlap): the plausible result stands
            if !matches!(op, BooleanOp::Fuse)
                || v1.is_some_and(|v| v > va.max(vb) + tol || self.fully_contains(other))
            {
                return first;
            }
        }
        lap("other ways");
        // other ways to the same result. Bodies whose faces lie on each other can keep the kernel busy for minutes in these, so the other ways have a time of their own: when it is up
        // they are cancelled (the cancel of the whole call is not touched) and the operation is refused with the explanation
        let budget = Alternatives::start(std::time::Duration::from_secs(
            std::env::var("ROLIDIUM_ALTERNATIVES_SECS")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(20),
        ));
        let mut alts: Vec<(Option<f64>, Result<OpResult>)> = Vec::new();
        // a fuzzy or glued result may have a little more volume than the sum of the two (the gap of a few hundredths of a millimetre between faces that nearly lie on each other is filled): up to two thousandths
        let fuzzy_tol = (10.0 * tol).max(2e-3 * (va + vb));
        let fuzzy_ok = |v: f64| {
            let x = implied(v);
            x.is_finite()
                && x >= -fuzzy_tol
                && x <= va.min(vb) + fuzzy_tol
                && op_volume_ok(op, va, vb, v, fuzzy_tol)
        };
        // faces that lie on each other (two bodies that touch with a face, a part cut to the shape of its neighbour) make the exact operation fail or give a wrong volume: the same operation with
        // a fuzzy value, so that faces that are within a ten thousandth or a thousandth of a millimetre of each other are taken as one
        // (D125: the fuzzy value grows step by step, then the faces that lie on each other are glued, with the fuzzy value and without it; the person never has to move a body)
        let tries: [(f64, i32); 12] = [
            (1e-4, 0),
            (1e-3, 0),
            (1e-2, 0),
            (5e-2, 0),
            (0.1, 0),
            (0.25, 0),
            (0.5, 0),
            (1.0, 0),
            (0.0, 1),
            (1e-3, 1),
            (0.0, 2),
            (1e-2, 1),
        ];
        let mut exact_failed_all = true;
        for (fuzzy, glue) in tries {
            if budget.expired() {
                break;
            }
            // a tolerance above what may be used without asking is not tried (the caller says how big a gap there is and asks)
            if fuzzy > crate::max_fuzzy() + 1e-12 {
                continue;
            }
            // once a plausible result is there from the smallest value that gave one, a larger one is not tried
            if alts
                .iter()
                .any(|(_, r)| r.as_ref().is_ok_and(|r| r.solid.volume().is_ok_and(fuzzy_ok)))
            {
                break;
            }
            crate::set_fuzzy_value(fuzzy);
            crate::set_glue_mode(glue);
            let r = self.boolean(other, op);
            crate::set_fuzzy_value(0.0);
            crate::set_glue_mode(0);
            if log {
                eprintln!(
                    "boolean_checked: fuzzy {fuzzy} glue {glue}: {} at {:.1} s, volume {:?} (volumes {va:.1} and {vb:.1})",
                    match &r {
                        Ok(_) => "ok".to_string(),
                        Err(e) => format!("failed ({e})"),
                    },
                    t0.elapsed().as_secs_f64(),
                    r.as_ref().ok().and_then(|x| x.solid.volume().ok())
                );
            }
            if r.is_ok() {
                exact_failed_all = false;
            }
            alts.push((Some(fuzzy.max(if glue > 0 { 1e-9 } else { 0.0 })), r));
        }
        let _ = exact_failed_all;
        let cut_pieces = self.boolean(other, BooleanOp::Cut);
        match op {
            BooleanOp::Fuse => {
                if let Ok(c) = &cut_pieces {
                    alts.push((None, c.solid.boolean(other, BooleanOp::Fuse)));
                }
            }
            BooleanOp::Cut => {
                if let Ok(c) = self.boolean(other, BooleanOp::Common) {
                    alts.push((None, self.boolean(&c.solid, BooleanOp::Cut)));
                }
            }
            BooleanOp::Common => {
                if let Ok(c) = &cut_pieces {
                    alts.push((None, self.boolean(&c.solid, BooleanOp::Cut)));
                }
            }
        }
        lap("the other ways are done");
        let given_up = alts.iter().any(|(_, r)| matches!(r, Err(KernelError::Cancelled)));
        // how many ways could be tried depends on how busy the machine is: what they gave until then counts, and what they did not finish says nothing
        let too_late = match budget.finish() {
            Ended::Cancelled => return Err(KernelError::Cancelled),
            Ended::TooLate => true,
            // the job was given up by the window meanwhile
            Ended::InTime if given_up => return Err(KernelError::Cancelled),
            Ended::InTime => false,
        };
        let mut candidates: Vec<(f64, Option<OpResult>, f64)> = Vec::new();
        // a merge that lost the smaller body is no candidate: the same merge with a tolerance can lose it in the same way, and the two would confirm each other (R3-8)
        let mut inside: Option<bool> = lost.then_some(false);
        let mut lost_one =
            |v: f64| op == BooleanOp::Fuse && v <= va.max(vb) + tol && !*inside.get_or_insert_with(swallows);
        if let (Some(x), Ok(r)) = (x1, first) {
            if !lost {
                candidates.push((x, Some(r), 0.0));
            }
        }
        if let Some(x) = x_other {
            candidates.push((x, None, 0.0));
        }
        for (fuzzy, a) in alts {
            if let Ok(mut r) = a {
                if let Ok(v) = r.solid.volume() {
                    // a fuzzy result may have a little more volume than the exact one would (the faces that were taken as one leave a sliver, the gap is filled)
                    let tol_here = if fuzzy.is_some() { fuzzy_tol } else { tol };
                    let x = implied(v);
                    let ok_here = x.is_finite() && x >= -tol_here && x <= va.min(vb) + tol_here;
                    if ok_here && op_volume_ok(op, va, vb, v, tol_here) && !lost_one(v) {
                        r.history = History::default();
                        candidates.push((x.max(0.0), Some(r), fuzzy.unwrap_or(0.0)));
                    }
                }
            }
        }
        // the exact way failed and the independent one gave nothing (the bodies only touch, their common part is empty): a fuzzy or glued merge whose volume is the sum of the two is the answer
        if op == BooleanOp::Fuse && x1.is_none() && x_other.is_none() {
            if let Some(i) = candidates
                .iter()
                .position(|(x, r, _)| r.is_some() && x.abs() <= 10.0 * tol)
            {
                let (_, r, used) = candidates.swap_remove(i);
                if let Some(r) = r {
                    crate::note_fuzzy_used(used);
                    return Ok(r);
                }
            }
        }
        // the first pair that agrees wins; its solid is returned (the first one that has a solid)
        for i in 0..candidates.len() {
            for j in i + 1..candidates.len() {
                if agree(candidates[i].0, candidates[j].0) {
                    let pick = if candidates[i].1.is_some() { i } else { j };
                    if candidates[pick].1.is_some() {
                        let (_, r, used) = candidates.swap_remove(pick);
                        crate::note_fuzzy_used(used);
                        return Ok(r.unwrap());
                    }
                }
            }
        }
        if too_late {
            lap("the other ways ran out of time");
            // the estimate decides about the first result, as it does about a slow operation (the first one is at the head of the candidates)
            if let (Some(x), false, None) = (x1, lost, estimate) {
                let says = crate::share::check(&mut ahead, x, tol, log);
                if unless_cancelled(says)? == Some(Verdict::Agrees) {
                    if let Some(r) = candidates.swap_remove(0).1 {
                        return Ok(r);
                    }
                }
            }
            return Err(KernelError::InvalidBecause(crate::NOT_CHECKED_IN_TIME));
        }
        Err(KernelError::InvalidResult)
    }

    /// An estimate of the volume the two bodies share, and how far off it may be, from at least `points` evenly spread points and triangles of both that are made as fine as it needs
    /// (`share.rs`). It does not go through the booleans, so it cannot repeat their mistake (R3-8). `None` when there is no mesh to ask or it was cancelled.
    pub fn common_estimate(&self, other: &Solid, points: usize) -> Option<(f64, f64)> {
        crate::share::estimate(self, other, points).ok()
    }

    /// True if every sampled vertex of `other` lies inside or on this solid (used to tell a merge that adds nothing from
    /// one that lost the tool).
    fn fully_contains(&self, other: &Solid) -> bool {
        let Ok(m) = other.display_mesh() else { return false };
        let step = (m.positions.len() / 40).max(1);
        m.positions.iter().step_by(step).all(|p| {
            matches!(
                native::point_outside(&self.shape, p.as_dvec3().to_array()),
                Ok(false)
            )
        })
    }

    /// Like [`Self::boolean`], but a result in several pieces is returned as several solids.
    pub fn boolean_pieces(&self, other: &Solid, op: BooleanOp) -> Result<Vec<Solid>> {
        let code = match op {
            BooleanOp::Fuse => 0,
            BooleanOp::Cut => 1,
            BooleanOp::Common => 2,
        };
        let r = crate::remote::boolean_op(self.raw(), other.raw(), code, true)?;
        let n = native::solid_count(&r.shape)?;
        if n <= 1 {
            return Ok(vec![Solid::from_shape(r.shape).validated()?]);
        }
        let mut out = Vec::new();
        for i in 0..n {
            out.push(Solid::from_shape(native::solid_at(&r.shape, i)?).validated()?);
        }
        Ok(out)
    }

    #[doc(hidden)]
    pub fn boolean_unify_opt(&self, other: &Solid, op: BooleanOp, unify: bool) -> Result<OpResult> {
        crate::journal::note("boolean", || {
            format!(
                "{op:?} unify {unify} target {} faces, tool {} faces",
                self.face_count(),
                other.face_count()
            )
        });
        let code = match op {
            BooleanOp::Fuse => 0,
            BooleanOp::Cut => 1,
            BooleanOp::Common => 2,
        };
        finish(crate::remote::boolean_op(self.raw(), other.raw(), code, unify)?)
    }

    pub fn fillet(&self, edges: &[EdgeId], radius: f64) -> Result<OpResult> {
        crate::journal::note("round", || {
            format!(
                "radius {radius} edges {} on {} faces",
                edges.len(),
                self.face_count()
            )
        });
        let chain = self.smooth_chain(edges, crate::blend::CHAIN_ANGLE_DEG);
        let ids: Vec<u32> = chain.iter().map(|e| e.0).collect();
        let r = limited(|| crate::remote::fillet_edges(self.raw(), &ids, radius))
            .and_then(finish)
            .and_then(|r| {
                self.check_blend(&r.solid, radius, self.edges_length(&chain), "round")?;
                Ok(r)
            });
        self.or_by_the_wedge(r, &chain, edges, crate::blend_tool::Corner::Round(radius))
    }

    /// The round or the chamfer that the kernel made, or the one made by the wedge of the corner (`blend_tool`) when the kernel failed or gave a wrong result at an edge that a cut
    /// interrupts. The error of the kernel stays the answer when that does not work either.
    fn or_by_the_wedge(
        &self,
        r: Result<OpResult>,
        chain: &[EdgeId],
        edges: &[EdgeId],
        corner: crate::blend_tool::Corner,
    ) -> Result<OpResult> {
        let not_clean = || {
            KernelError::Invalid(
                match corner {
                    crate::blend_tool::Corner::Round(_) => {
                        "The round could not be made cleanly, so the model was not changed. Try a smaller size or select the whole edge loop."
                    }
                    crate::blend_tool::Corner::Chamfer(_) => {
                        "The chamfer could not be made cleanly, so the model was not changed. Try a smaller size or select the whole edge loop."
                    }
                }
                .into(),
            )
        };
        let failure = match r {
            Ok(r) if self.blend_went_wrong(chain, &r.solid)? => not_clean(),
            Ok(r) => {
                // along straight edges between flat faces the volume is known; where it is another one a cut lies in the way, and the kernel was seen to round only a piece or to leave
                // out a part of the corner (R4-2)
                if !self.differs_from_the_corner(chain, corner, &r.solid)? {
                    return Ok(r);
                }
                return match self.blend_interrupted(edges, corner) {
                    Ok(Some(w))
                        if !crate::blend_tool::same_volume(
                            self.volume()?,
                            r.solid.volume()?,
                            w.solid.volume()?,
                        ) =>
                    {
                        Ok(w)
                    }
                    Err(KernelError::Cancelled) => Err(KernelError::Cancelled),
                    _ if self.opens_a_hollow(&r.solid)? => Err(not_clean()),
                    _ => Ok(r),
                };
            }
            Err(KernelError::Cancelled) => return Err(KernelError::Cancelled),
            // the process of the kernel ended: that is the answer, nothing else is tried after it
            Err(KernelError::Native(m)) if m == crate::remote::HELPER_LOST => {
                return Err(KernelError::Native(m))
            }
            Err(e) => e,
        };
        match self.blend_interrupted(edges, corner) {
            Ok(Some(r)) => Ok(r),
            Err(KernelError::Cancelled) => Err(KernelError::Cancelled),
            _ => Err(failure),
        }
    }

    /// All edges a round or chamfer of `edges` would really treat: OCCT always follows the chain of
    /// edges that continue each other tangentially, and offers no switch to stop that.
    pub fn blend_chain(&self, edges: &[EdgeId], chamfer: bool) -> Result<Vec<EdgeId>> {
        // our own chain first (it also follows the pieces of a loft outline), then what the kernel adds
        let own = self.smooth_chain(edges, crate::blend::CHAIN_ANGLE_DEG);
        let ids: Vec<u32> = own.iter().map(|e| e.0).collect();
        Ok(native::blend_chain(self.raw(), &ids, chamfer)?
            .into_iter()
            .map(EdgeId)
            .collect())
    }

    /// Rounds several edges in one operation, each with its own radius.
    pub fn fillet_radii(&self, edges: &[(EdgeId, f64)]) -> Result<OpResult> {
        crate::journal::note("round-radii", || {
            format!(
                "edges {} radii {:?} on {} faces",
                edges.len(),
                edges
                    .iter()
                    .map(|e| e.1)
                    .fold((f64::MAX, 0.0f64), |a, r| (a.0.min(r), a.1.max(r))),
                self.face_count()
            )
        });
        let all = self.chain_map(edges);
        let ids: Vec<u32> = all.iter().map(|e| e.0 .0).collect();
        let radii: Vec<f64> = all.iter().map(|e| e.1).collect();
        let size = radii.iter().copied().fold(0.0, f64::max);
        let list: Vec<EdgeId> = all.iter().map(|e| e.0).collect();
        let r = limited(|| crate::remote::fillet_edges_radii(self.raw(), &ids, &radii))
            .and_then(finish)
            .and_then(|r| {
                self.check_blend(&r.solid, size, self.edges_length(&list), "round")?;
                Ok(r)
            });
        if radii.iter().any(|r| (r - size).abs() > 1e-9) {
            return r;
        }
        let chosen: Vec<EdgeId> = edges.iter().map(|e| e.0).collect();
        self.or_by_the_wedge(r, &list, &chosen, crate::blend_tool::Corner::Round(size))
    }

    /// Chamfer with two distances: `distance` is measured on the reference face of each edge, `distance * tan(angle)`
    /// on the other one. The reference face is the one of the two that comes first in a fixed geometric order
    /// (or second with `flip`), so it can be found again after other operations.
    pub fn chamfer_angled(
        &self,
        edges: &[EdgeId],
        distance: f64,
        angle_deg: f64,
        flip: bool,
    ) -> Result<OpResult> {
        if !(angle_deg.is_finite() && angle_deg > 0.5 && angle_deg < 89.5) {
            return Err(KernelError::Invalid(
                "the chamfer angle must be between 1 and 89 degrees".into(),
            ));
        }
        let d2 = distance * angle_deg.to_radians().tan();
        let mut ids = Vec::new();
        let mut faces = Vec::new();
        // the selected edges decide the reference face; the rest of the chain follows the face it shares with them
        let chain = self.smooth_chain(edges, crate::blend::CHAIN_ANGLE_DEG);
        let mut ordered: Vec<EdgeId> = edges.to_vec();
        ordered.extend(chain.iter().filter(|c| !edges.contains(c)));
        let mut refs: Vec<FaceId> = Vec::new();
        for e in &ordered {
            let mut owners: Vec<FaceId> = self
                .faces()
                .filter(|f| self.face_edges(*f).map(|v| v.contains(e)).unwrap_or(false))
                .collect();
            if owners.len() != 2 {
                return Err(KernelError::Invalid("an edge does not have two faces".into()));
            }
            let key = |f: &FaceId| {
                let i = self
                    .face_info(*f)
                    .map(|i| (i.normal, i.origin))
                    .unwrap_or((DVec3::ZERO, DVec3::ZERO));
                [i.0.x, i.0.y, i.0.z, i.1.x, i.1.y, i.1.z].map(|v| (v * 1e6).round() as i64)
            };
            owners.sort_by_key(key);
            let reference = if edges.contains(e) {
                owners[usize::from(flip)]
            } else {
                owners
                    .iter()
                    .copied()
                    .find(|f| refs.contains(f))
                    .unwrap_or(owners[usize::from(flip)])
            };
            if !refs.contains(&reference) {
                refs.push(reference);
            }
            ids.push(e.0);
            faces.push(reference.0);
        }
        let r = finish(limited(|| {
            crate::remote::chamfer_edges_asym(
                self.raw(),
                &ids,
                &faces,
                &vec![distance; faces.len()],
                &vec![d2; faces.len()],
            )
        })?)?;
        self.check_blend(&r.solid, distance.max(d2), self.edges_length(&ordered), "chamfer")?;
        Ok(r)
    }

    pub fn chamfer(&self, edges: &[EdgeId], distance: f64) -> Result<OpResult> {
        crate::journal::note("chamfer", || {
            format!(
                "distance {distance} edges {} on {} faces",
                edges.len(),
                self.face_count()
            )
        });
        let chain = self.smooth_chain(edges, crate::blend::CHAIN_ANGLE_DEG);
        let ids: Vec<u32> = chain.iter().map(|e| e.0).collect();
        let r = limited(|| crate::remote::chamfer_edges(self.raw(), &ids, distance))
            .and_then(finish)
            .and_then(|r| {
                self.check_blend(&r.solid, distance, self.edges_length(&chain), "chamfer")?;
                Ok(r)
            });
        self.or_by_the_wedge(r, &chain, edges, crate::blend_tool::Corner::Chamfer(distance))
    }

    /// Removes faces (such as the faces of a round or chamfer) and extends their neighbours so the
    /// gap closes. Used to restore a sharp edge.
    pub fn remove_faces(&self, faces: &[FaceId]) -> Result<OpResult> {
        let ids: Vec<u32> = faces.iter().map(|f| f.0).collect();
        finish(crate::remote::defeature_faces(self.raw(), &ids)?)
    }

    /// A hollow body: the `open` faces are taken away and the walls are `thickness` thick (`inwards`: the outside stays as it is; otherwise the walls grow outwards
    /// from the outside). With no open face the body is closed and hollow. `round_corners` rounds the corners that stick out instead of mitring them.
    pub fn shell(
        &self,
        open: &[FaceId],
        thickness: f64,
        inwards: bool,
        round_corners: bool,
    ) -> Result<OpResult> {
        crate::journal::note("shell", || {
            format!(
                "thickness {thickness} {} open faces {} round corners {round_corners} on {} faces ({})",
                if inwards { "inwards" } else { "outwards" },
                open.len(),
                self.face_count(),
                self.face_kinds_text()
            )
        });
        if !(thickness.is_finite() && thickness > 1e-6) {
            return Err(KernelError::Invalid(
                "the wall thickness must be a positive number".into(),
            ));
        }
        let ids: Vec<u32> = open.iter().map(|f| f.0).collect();
        let signed = if inwards { -thickness } else { thickness };
        let limit = std::time::Duration::from_secs(60 + self.face_count() as u64 / 2);
        let start = std::time::Instant::now();
        crate::remote::with_limit(limit, || {
            finish(crate::remote::shell_solid(
                self.raw(),
                &ids,
                signed,
                round_corners,
            )?)
        })
        .map_err(|e| match e {
            KernelError::Native(_) if start.elapsed() >= limit => {
                KernelError::Invalid(SHELL_NEVER_ENDS.into())
            }
            e => e,
        })
    }

    /// A hollow body whose walls lie half inside and half outside the surface of the body (`thickness` in all).
    /// The kinds of the faces as one short text ("planes 12, cylinders 4"), for the journal.
    pub(crate) fn face_kinds_text(&self) -> String {
        let mut n = [0usize; 6];
        for f in self.faces() {
            if let Ok(i) = self.face_info(f) {
                n[(i.kind as usize).min(5)] += 1;
            }
        }
        format!(
            "planes {}, cylinders {}, cones {}, spheres {}, tori {}, other {}",
            n[0], n[1], n[2], n[3], n[4], n[5]
        )
    }

    pub fn shell_centre(&self, open: &[FaceId], thickness: f64, round_corners: bool) -> Result<OpResult> {
        let inner = self.shell(open, thickness / 2.0, true, round_corners)?;
        let outer = self.shell(open, thickness / 2.0, false, round_corners)?;
        let r = inner.solid.boolean_checked(&outer.solid, BooleanOp::Fuse)?;
        let u = r.solid.unify()?;
        Ok(OpResult {
            solid: u.solid,
            history: History::default(),
        })
    }

    /// Changes the size of an existing round or chamfer made of `faces`: the faces are removed
    /// (restoring the sharp edges) and, unless `size` is zero, the sharp edges are rounded or
    /// chamfered again with the new size. On failure the solid is untouched.
    pub fn edit_blend(&self, faces: &[FaceId], size: f64, chamfer: bool) -> Result<OpResult> {
        crate::journal::note("edit-blend", || {
            format!(
                "size {size} chamfer {chamfer} faces {} on {} faces",
                faces.len(),
                self.face_count()
            )
        });
        self.edit_blend_angled(faces, size, chamfer, 45.0, false)
    }

    /// Like [`Self::edit_blend`]; a chamfer with an angle other than 45 degrees is made with two distances.
    pub fn edit_blend_angled(
        &self,
        faces: &[FaceId],
        size: f64,
        chamfer: bool,
        angle_deg: f64,
        flip: bool,
    ) -> Result<OpResult> {
        if faces.is_empty() {
            return Err(KernelError::Invalid(
                "there is no round or chamfer to change".into(),
            ));
        }
        if !size.is_finite() || size < 0.0 {
            return Err(KernelError::Invalid(
                "the size must be zero or a positive number".into(),
            ));
        }
        // Which faces touch the blend, and which of those pairs are separated by it.
        let edges_of: Vec<Vec<EdgeId>> = self.faces().map(|f| self.face_edges(f)).collect::<Result<_>>()?;
        let shares = |a: FaceId, b: FaceId| {
            edges_of[a.0 as usize]
                .iter()
                .any(|e| edges_of[b.0 as usize].contains(e))
        };
        let mut neighbours: Vec<FaceId> = Vec::new();
        for g in self.faces().filter(|g| !faces.contains(g)) {
            if faces.iter().any(|f| shares(*f, g)) {
                neighbours.push(g);
            }
        }
        let separated: Vec<(FaceId, FaceId)> = neighbours
            .iter()
            .enumerate()
            .flat_map(|(i, a)| neighbours[i + 1..].iter().map(move |b| (*a, *b)))
            .filter(|(a, b)| !shares(*a, *b))
            .collect();
        let before = self.volume()?;
        let open = self.remove_faces(faces).map_err(|e| match e {
            KernelError::Native(m) => KernelError::Invalid(format!(
                "The round or chamfer cannot be changed here: {}",
                m.rsplit(": ").next().unwrap_or(&m)
            )),
            e => e,
        })?;
        // Removing a round adds material, removing a concave one takes it away; either way it must change.
        if (open.solid.volume()? - before).abs() < 1e-9 {
            return Err(KernelError::Invalid(
                "The round or chamfer could not be removed cleanly, so it was not changed".into(),
            ));
        }
        if size < 1e-9 {
            return Ok(open);
        }
        // Edges that appeared where two separated neighbours now meet.
        let sharp = &open.solid;
        let sharp_edges_of: Vec<Vec<EdgeId>> = sharp
            .faces()
            .map(|f| sharp.face_edges(f))
            .collect::<Result<_>>()?;
        let mut edges: Vec<EdgeId> = Vec::new();
        for (a, b) in &separated {
            for fa in open.history.successors(0, *a) {
                for fb in open.history.successors(0, *b) {
                    if fa == fb {
                        continue;
                    }
                    for e in &sharp_edges_of[fa.0 as usize] {
                        if sharp_edges_of[fb.0 as usize].contains(e) && !edges.contains(e) {
                            edges.push(*e);
                        }
                    }
                }
            }
        }
        if edges.is_empty() {
            return Err(KernelError::Invalid(
                "The sharp edge could not be found again, so the round or chamfer was not changed".into(),
            ));
        }
        let blended = if chamfer && (angle_deg - 45.0).abs() > 1e-9 {
            sharp.chamfer_angled(&edges, size, angle_deg, flip)
        } else if chamfer {
            sharp.chamfer(&edges, size)
        } else {
            sharp.fillet(&edges, size)
        }
        .map_err(|e| match e {
            KernelError::Native(_) if chamfer => KernelError::Invalid(format!(
                "The chamfer of {size} mm does not fit here (it is too large for the neighbouring faces)"
            )),
            KernelError::Native(_) => KernelError::Invalid(format!(
                "The radius of {size} mm does not fit here (it is too large for the neighbouring faces)"
            )),
            e => e,
        })?;
        Ok(OpResult {
            history: open.history.compose(&blended.history),
            solid: blended.solid,
        })
    }

    /// Pairs of faces that are not neighbours but were separated by the blend `faces`.
    fn separated_pairs(&self, faces: &[FaceId]) -> Result<Vec<(FaceId, FaceId)>> {
        let edges_of: Vec<Vec<EdgeId>> = self.faces().map(|f| self.face_edges(f)).collect::<Result<_>>()?;
        let shares = |a: FaceId, b: FaceId| {
            edges_of[a.0 as usize]
                .iter()
                .any(|e| edges_of[b.0 as usize].contains(e))
        };
        let neighbours: Vec<FaceId> = self
            .faces()
            .filter(|g| !faces.contains(g) && faces.iter().any(|f| shares(*f, *g)))
            .collect();
        Ok(neighbours
            .iter()
            .enumerate()
            .flat_map(|(i, a)| neighbours[i + 1..].iter().map(move |b| (*a, *b)))
            .filter(|(a, b)| !shares(*a, *b))
            .collect())
    }

    /// Edges shared by two faces of this solid.
    fn shared_edges(&self, a: FaceId, b: FaceId) -> Result<Vec<EdgeId>> {
        let eb = self.face_edges(b)?;
        Ok(self
            .face_edges(a)?
            .into_iter()
            .filter(|e| eb.contains(e))
            .collect())
    }

    /// True if [`Self::blend_with_neighbours`] would redo existing blends (the tangent chain of `edges`
    /// runs through them). Cheap: no solid is built.
    pub fn chain_touches_blends(
        &self,
        existing: &[BlendInput],
        edges: &[EdgeId],
        chamfer: bool,
    ) -> Result<bool> {
        let chain = self.blend_chain(edges, chamfer)?;
        for f in existing.iter().filter(|f| f.chamfer == chamfer) {
            for face in &f.faces {
                if self.face_edges(*face)?.iter().any(|e| chain.contains(e)) {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    /// Rounds or chamfers `new_edges` together with the existing blends that their tangent chain runs
    /// through: those are removed first and all edges are blended again in one operation, each
    /// group with its own size, so the chain does not drag unselected edges along.
    ///
    /// `Ok(None)`: the chain touches no existing blend (nothing to do differently). `Err`: the
    /// combination did not work; the caller falls back to the plain operation.
    pub fn blend_with_neighbours(
        &self,
        existing: &[BlendInput],
        new_edges: &[EdgeId],
        size: f64,
        chamfer: bool,
    ) -> Result<Option<BlendCombo>> {
        let chain = self.blend_chain(new_edges, chamfer)?;
        let mut absorbed: Vec<usize> = Vec::new();
        for (i, f) in existing.iter().enumerate() {
            let mut touches = false;
            for face in &f.faces {
                if self.face_edges(*face)?.iter().any(|e| chain.contains(e)) {
                    touches = true;
                }
            }
            if touches {
                absorbed.push(i);
            }
        }
        if absorbed.is_empty() {
            return Ok(None);
        }
        if absorbed.iter().any(|i| existing[*i].chamfer != chamfer) {
            return Ok(None);
        }
        let fail = |m: &str| KernelError::Invalid(m.to_string());
        // faces next to each new edge, as pairs
        let mut new_pairs: Vec<(FaceId, FaceId)> = Vec::new();
        for e in new_edges {
            let owners: Vec<FaceId> = self
                .faces()
                .filter(|f| self.face_edges(*f).map(|v| v.contains(e)).unwrap_or(false))
                .collect();
            if owners.len() != 2 {
                return Err(fail("an edge does not have two faces"));
            }
            new_pairs.push((owners[0], owners[1]));
        }
        let map_pairs = |pairs: &[(FaceId, FaceId)], h: &History| -> Vec<(FaceId, FaceId)> {
            let mut out = Vec::new();
            for (a, b) in pairs {
                for fa in h.successors(0, *a) {
                    for fb in h.successors(0, *b) {
                        out.push((fa, fb));
                    }
                }
            }
            out
        };
        let map_faces = |faces: &[FaceId], h: &History| -> Vec<FaceId> {
            let mut v: Vec<FaceId> = faces.iter().flat_map(|f| h.successors(0, *f)).collect();
            v.sort();
            v.dedup();
            v
        };
        let mut cur = self.clone();
        let mut hist = History {
            links: self.faces().map(|f| (0, f, f)).collect(),
        };
        let mut feat_faces: Vec<Vec<FaceId>> = absorbed.iter().map(|i| existing[*i].faces.clone()).collect();
        let mut feat_pairs: Vec<Vec<(FaceId, FaceId)>> = vec![Vec::new(); absorbed.len()];
        for k in 0..absorbed.len() {
            let before = cur.volume()?;
            let sep = cur.separated_pairs(&feat_faces[k])?;
            let open = cur.remove_faces(&feat_faces[k])?;
            if (open.solid.volume()? - before).abs() < 1e-9 {
                return Err(fail("a neighbouring round could not be removed cleanly"));
            }
            let mut pairs_k = Vec::new();
            for (fa, fb) in map_pairs(&sep, &open.history) {
                if fa != fb && !open.solid.shared_edges(fa, fb)?.is_empty() {
                    pairs_k.push((fa, fb));
                }
            }
            for j in 0..absorbed.len() {
                if j != k {
                    feat_pairs[j] = map_pairs(&feat_pairs[j], &open.history);
                }
                if j > k {
                    feat_faces[j] = map_faces(&feat_faces[j], &open.history);
                }
            }
            new_pairs = map_pairs(&new_pairs, &open.history);
            feat_pairs[k] = pairs_k;
            hist = hist.compose(&open.history);
            cur = open.solid;
        }
        let edges_of = |pairs: &[(FaceId, FaceId)]| -> Result<Vec<EdgeId>> {
            let mut out: Vec<EdgeId> = Vec::new();
            for (a, b) in pairs {
                if a == b {
                    continue;
                }
                for e in cur.shared_edges(*a, *b)? {
                    if !out.contains(&e) {
                        out.push(e);
                    }
                }
            }
            Ok(out)
        };
        let new_e = edges_of(&new_pairs)?;
        if new_e.len() < new_edges.len() {
            return Err(fail(
                "the selected edge could not be found after removing the neighbouring rounds",
            ));
        }
        let mut groups_edges: Vec<(Option<usize>, Vec<EdgeId>, f64)> = Vec::new();
        for (k, i) in absorbed.iter().enumerate() {
            let e = edges_of(&feat_pairs[k])?;
            if e.is_empty() {
                return Err(fail("a neighbouring round could not be found again"));
            }
            groups_edges.push((Some(*i), e, existing[*i].size));
        }
        groups_edges.push((None, new_e, size));
        let all: Vec<(EdgeId, f64)> = groups_edges
            .iter()
            .flat_map(|(_, es, sz)| es.iter().map(move |e| (*e, *sz)))
            .collect();
        let res = if chamfer {
            if all.iter().any(|(_, s)| (s - size).abs() > 1e-9) {
                return Err(fail("chamfers with different distances cannot be combined"));
            }
            let ids: Vec<EdgeId> = all.iter().map(|(e, _)| *e).collect();
            cur.chamfer(&ids, size)?
        } else {
            cur.fillet_radii(&all)?
        };
        let mut groups = Vec::new();
        for (existing_idx, es, _) in &groups_edges {
            let mut faces: Vec<FaceId> = es
                .iter()
                .flat_map(|e| res.history.successors(2, FaceId(e.0)))
                .collect();
            faces.sort();
            faces.dedup();
            if faces.is_empty() {
                return Err(fail("the new round could not be recognised"));
            }
            groups.push(BlendGroup {
                existing: *existing_idx,
                faces,
            });
        }
        Ok(Some(BlendCombo {
            result: OpResult {
                history: hist.compose(&res.history),
                solid: res.solid,
            },
            groups,
        }))
    }

    /// Stretches the solid across a plane: the part on the side the normal points to moves by `distance` along the normal and the gap is filled with the
    /// cross-section, swept the same way. A box grows through its straight walls, and the holes, rounds and pockets on each side keep their size.
    /// A negative distance takes out a layer of the solid (the cross-section must be the same along it).
    pub fn stretched(&self, point: DVec3, normal: DVec3, distance: f64) -> Result<Solid> {
        if !(point.is_finite() && normal.is_finite() && normal.length() > 1e-9 && distance.is_finite())
            || distance.abs() < 1e-6
        {
            return Err(KernelError::Invalid(
                "the plane and the distance must be finite numbers, the distance not zero".into(),
            ));
        }
        let n = normal.normalize();
        let (lo, hi) = self.bounding_box()?;
        let size = ((hi - lo).length() * 3.0).max(1.0) + distance.abs();
        let x = if n.cross(DVec3::Z).length() > 1e-6 {
            n.cross(DVec3::Z).normalize()
        } else {
            DVec3::X
        };
        let q = size;
        let c = [[-q, -q], [q, -q], [q, q], [-q, q]];
        let half = Profile {
            loops: vec![(0..4)
                .map(|i| ProfileSegment::Line {
                    a: c[i],
                    b: c[(i + 1) % 4],
                })
                .collect()],
        };
        let upper = Solid::extrude_profile(&half, point, n, x, size)?;
        let dbg = std::env::var_os("ROLIDIUM_DEBUG_STRETCH").is_some();
        let lower = self
            .boolean(&upper, BooleanOp::Cut)
            .map_err(|e| {
                if dbg {
                    eprintln!("stretch: lower {e}");
                }
                e
            })?
            .solid;
        let part = self
            .boolean(&upper, BooleanOp::Common)
            .map_err(|e| {
                if dbg {
                    eprintln!("stretch: upper {e}");
                }
                e
            })?
            .solid;
        // the face of the lower part that lies in the plane is pulled by the distance
        let mut cur = lower;
        let offset = point.dot(n);
        loop {
            let found = cur.faces().find(|f| {
                cur.face_info(*f)
                    .map(|i| {
                        i.kind == FaceKind::Plane
                            && i.normal.dot(n) > 0.9999
                            && (i.origin.dot(n) - offset).abs() < 1e-6 * (1.0 + offset.abs())
                    })
                    .unwrap_or(false)
            });
            let Some(f) = found else { break };
            cur = cur
                .pull_face_plain(f, distance)
                .map_err(|e| {
                    if dbg {
                        eprintln!("stretch: pull {e}");
                    }
                    e
                })?
                .solid;
            // a pulled face is now at the new place; the next plane face found is another piece of the cross-section
            let moved = offset + distance;
            if !cur.faces().any(|g| {
                cur.face_info(g)
                    .map(|i| {
                        i.kind == FaceKind::Plane
                            && i.normal.dot(n) > 0.9999
                            && (i.origin.dot(n) - offset).abs() < 1e-6 * (1.0 + offset.abs())
                    })
                    .unwrap_or(false)
            }) {
                let _ = moved;
                break;
            }
        }
        let shifted = part
            .moved(n * distance, DVec3::ZERO, DVec3::Z, 0.0)
            .map_err(|e| {
                if dbg {
                    eprintln!("stretch: move {e}");
                }
                e
            })?
            .solid;
        let joined = cur.boolean(&shifted, BooleanOp::Fuse).map_err(|e| {
            if dbg {
                eprintln!("stretch: fuse {e}");
            }
            e
        })?;
        let r = joined.solid.unify()?.solid;
        let before = self.volume()?;
        let after = r.volume()?;
        let (lo_v, hi_v) = (before.min(after), before.max(after));
        let _ = (lo_v, hi_v);
        Ok(r)
    }

    /// Merges neighbouring faces that lie on the same surface.
    pub fn unify(&self) -> Result<OpResult> {
        finish(crate::remote::unify_same_domain(self.raw())?)
    }

    /// The faces of this solid that nearly coincide with other faces of it (R3-2): faces of the same kind (plane, cylinder, cone, sphere) whose surfaces are
    /// more than 1e-7 and at most `tol` mm apart over the whole face (a wall made of pieces of two cylinders whose axes are 0.01 mm apart). Only the faces that
    /// [`Solid::repair_near_faces`] would move are listed, with how far they move.
    pub fn near_faces(&self, tol: f64) -> Result<Vec<NearFace>> {
        let v = crate::remote::near_faces(self.raw(), tol)?;
        Ok(v.as_chunks::<3>()
            .0
            .iter()
            .filter(|c| c[2] > 1e-7)
            .map(|c| NearFace {
                face: FaceId(c[0] as u32),
                group: c[1] as u32,
                moved: c[2],
            })
            .collect())
    }

    /// The thin parts of this solid along faces that nearly coincide (R3-3): two faces of the same kind (plane, cylinder, cone, sphere) whose surfaces are more
    /// than 1e-7 and at most `tol` mm apart, lying over each other with the material between them: the sliver a cut leaves between its wall and a wall of the
    /// body 0.01 mm off. The two sides of a narrow gap and pieces of one wall are not thin parts; freeform faces are not looked at. A pass over pairs of faces
    /// with a few points each (6 ms on a plate of 220 faces, 3 % of a cut of it).
    pub fn thin_parts(&self, tol: f64) -> Result<Vec<crate::ThinPart>> {
        let v = crate::remote::thin_parts(self.raw(), tol)?;
        Ok(v.as_chunks::<3>()
            .0
            .iter()
            .map(|c| crate::ThinPart {
                faces: (FaceId(c[0] as u32), FaceId(c[1] as u32)),
                thickness: c[2],
            })
            .collect())
    }

    /// Puts every group of faces that nearly coincide (see [`Solid::near_faces`]) on one surface (R3-2): that whose axis or centre the most face area of the
    /// body shares, so a wall 0.01 mm off goes onto the axis of the others. The faces keep their edges; the result is checked (valid, closed) and its volume may
    /// differ from this one only by 1.5 times the area of the moved faces times how far they moved. `None` when there is nothing to repair.
    pub fn repair_near_faces(&self, tol: f64) -> Result<Option<Repaired>> {
        if !(tol.is_finite() && tol > 0.0) {
            return Err(KernelError::Invalid(
                "the tolerance must be a positive number".into(),
            ));
        }
        let near = self.near_faces(tol)?;
        if near.is_empty() {
            return Ok(None);
        }
        let r = finish(crate::remote::unify_near_faces(self.raw(), tol)?)?;
        let before = self.volume()?;
        let after = r.solid.volume()?;
        let allowed: f64 = near
            .iter()
            .map(|n| self.face_info(n.face).map(|i| i.area * n.moved).unwrap_or(0.0))
            .sum::<f64>()
            * 1.5
            + 1e-9 * before.abs().max(1.0);
        if after.is_nan() || after <= 0.0 || (after - before).abs() > allowed {
            return Err(KernelError::Invalid(format!(
                "the repair of the faces changed the volume by {:.4} mm3, more than the moved faces allow ({:.4} mm3), so it was not applied",
                after - before,
                allowed
            )));
        }
        Ok(Some(Repaired {
            faces: near.len(),
            moved: near.iter().map(|n| n.moved).fold(0.0, f64::max),
            volume_change: after - before,
            result: r,
        }))
    }

    /// Moves a planar face along its outward normal by `distance` (negative removes material).
    ///
    /// First version: the outline of the face is extruded and fused or cut. Known limitation:
    /// neighbouring faces that are not perpendicular to the pulled face are not extended or
    /// trimmed; a true face offset is planned.
    pub fn pull_face(&self, face: FaceId, distance: f64) -> Result<OpResult> {
        crate::journal::note("pull", || {
            format!(
                "face {} distance {distance} on {} faces",
                face.0,
                self.face_count()
            )
        });
        let info = self.face_info(face)?;
        if info.kind == FaceKind::Plane && distance.is_finite() && distance.abs() >= 1e-6 {
            // an end of a plain cone or cylinder: the cone is extended or shortened with its angle (a prism on the end would not)
            if let Some(fr) = self.frustum_info() {
                if face == fr.cap_base || face == fr.cap_top {
                    return self.pull_frustum_cap(face, distance);
                }
            }
            let touching = self.blend_map().touching(face);
            if !touching.is_empty() {
                return self.pull_that_changed(
                    info.area * distance,
                    self.pull_face_with_blends(face, distance, &touching)?,
                );
            }
            return self.pull_that_changed(info.area * distance, self.pull_face_plain(face, distance)?);
        }
        self.pull_face_plain(face, distance)
    }

    /// A pull of a flat face by a real distance changes the volume; the boolean was seen to give the body back as it was (a side of a prism pulled past a hole, R4-2).
    pub fn pull_that_changed(&self, asked: f64, r: OpResult) -> Result<OpResult> {
        let before = self.volume()?;
        let noise = 1e-9 * before.abs();
        if asked.abs() > 1e3 * noise && (r.solid.volume()? - before).abs() <= noise {
            return Err(KernelError::InvalidResult);
        }
        Ok(r)
    }

    /// R3-5: [`Self::pull_face_plain`] with the prism of the face (the tool of the pull) made larger all round by `grow` mm (smaller when negative), for a face
    /// whose border lies on the face of a thread, where the calculation fails with the tool as drawn. The prism starts twice `grow` behind the face and ends twice
    /// `grow` past the plane the pull asks for, so that after the offset (which moves its ends too) it still reaches from behind the face past that plane, and
    /// it is cut back to the plane of the face and to that plane: only its sides move, larger or smaller. Gives the result and the volume of the tool, for the
    /// check of what the pull removed or added.
    pub fn pull_face_grown(&self, face: FaceId, distance: f64, grow: f64) -> Result<(OpResult, f64)> {
        let info = self.face_info(face)?;
        if info.kind != FaceKind::Plane {
            return Err(KernelError::NotPlanar);
        }
        if !distance.is_finite() || !grow.is_finite() || grow == 0.0 {
            return Err(KernelError::Invalid("distance must be a finite number".into()));
        }
        if distance.abs() < 1e-6 {
            return Err(KernelError::ZeroDistance);
        }
        let n = info.normal.normalize();
        let dir = n * distance.signum();
        let g = grow.abs();
        let face_shape = native::face_shape(self.raw(), face.0)?;
        let prism = Solid::from_shape(native::prism(
            &face_shape,
            (dir * (distance.abs() + 4.0 * g)).to_array(),
        )?);
        let prism = prism.moved(-dir * 2.0 * g, DVec3::ZERO, DVec3::Z, 0.0)?.solid;
        let grown = prism.offset(grow, false)?;
        let end = info.origin + n * distance;
        let (_beyond, kept) = grown.split_by_plane(end, dir)?;
        let [kept] = &kept[..] else {
            return Err(KernelError::Invalid(
                "the pull did not change the solid as expected".into(),
            ));
        };
        // and at the plane of the face: the part behind it would stick out of the sides of the body by `grow`
        let (from_face, _behind) = kept.split_by_plane(info.origin, dir)?;
        let [tool] = &from_face[..] else {
            return Err(KernelError::Invalid(
                "the pull did not change the solid as expected".into(),
            ));
        };
        let tool_volume = tool.volume()?;
        let before = self.volume()?;
        let op = if distance > 0.0 {
            BooleanOp::Fuse
        } else {
            BooleanOp::Cut
        };
        let res = self.boolean(tool, op)?;
        let after = res.solid.volume()?;
        let ok = match op {
            BooleanOp::Fuse => after >= before - 1e-6,
            _ => after <= before + 1e-6,
        };
        if !ok || (after - before).abs() < 1e-9 {
            return Err(KernelError::Invalid(
                "the pull did not change the solid as expected".into(),
            ));
        }
        Ok((res, tool_volume))
    }

    /// [`Self::pull_face`] without looking at rounds and chamfers next to the face.
    pub fn pull_face_plain(&self, face: FaceId, distance: f64) -> Result<OpResult> {
        crate::journal::note("pull-plain", || {
            format!(
                "face {} distance {distance} on {} faces",
                face.0,
                self.face_count()
            )
        });
        let info = self.face_info(face)?;
        if info.kind != FaceKind::Plane {
            return Err(KernelError::NotPlanar);
        }
        if !distance.is_finite() {
            return Err(KernelError::Invalid("distance must be a finite number".into()));
        }
        if distance.abs() < 1e-6 {
            return Err(KernelError::ZeroDistance);
        }
        let face_shape = native::face_shape(self.raw(), face.0)?;
        let n = info.normal.normalize();
        let tool = crate::timing::stage("prism of the face", || -> Result<Solid> {
            Ok(Solid::from_shape(native::prism(
                &face_shape,
                (n * distance).to_array(),
            )?))
        })?;
        let before = crate::timing::stage("volume", || self.volume())?;
        let op = if distance > 0.0 {
            BooleanOp::Fuse
        } else {
            BooleanOp::Cut
        };
        let res = self.boolean(&tool, op)?;
        let after = crate::timing::stage("volume", || res.solid.volume())?;
        let ok = match op {
            BooleanOp::Fuse => after >= before - 1e-6,
            _ => after <= before + 1e-6,
        };
        if !ok || (after - before).abs() < 1e-9 {
            return Err(KernelError::Invalid(
                "the pull did not change the solid as expected".into(),
            ));
        }
        Ok(res)
    }

    /// Cross-section with a plane, as 2D-agnostic 3D segments.
    pub fn section(&self, origin: DVec3, normal: DVec3, tolerance: f64) -> Result<Vec<SectionCurve>> {
        let raw = native::section_plane(
            self.raw(),
            origin.to_array(),
            normal.normalize().to_array(),
            tolerance,
        )?;
        let mut out = Vec::new();
        let mut i = 0;
        let p = |i: usize| DVec3::new(raw[i], raw[i + 1], raw[i + 2]);
        while i < raw.len() {
            match raw[i] as i32 {
                1 => {
                    out.push(SectionCurve::Line {
                        a: p(i + 1),
                        b: p(i + 4),
                    });
                    i += 7;
                }
                2 => {
                    out.push(SectionCurve::Arc {
                        a: p(i + 1),
                        mid: p(i + 4),
                        b: p(i + 7),
                    });
                    i += 10;
                }
                3 => {
                    out.push(SectionCurve::Circle {
                        center: p(i + 1),
                        normal: p(i + 4),
                        radius: raw[i + 7],
                    });
                    i += 8;
                }
                _ => return Err(KernelError::Invalid("corrupt section data".into())),
            }
        }
        Ok(out)
    }

    /// Sews separate faces (each given as a one-face solid-less shape source) into a solid.
    pub fn sew_faces_of(sources: &[(&Solid, FaceId)], tolerance: f64) -> Result<Solid> {
        let mut sewer = native::new_sewer(tolerance)?;
        for (s, f) in sources {
            let face = native::face_shape(s.raw(), f.0)?;
            native::sewer_add(sewer.pin_mut(), &face)?;
        }
        Solid::from_shape(native::sewer_finish(sewer.pin_mut())?).validated()
    }
}

/// A profile of a loft: a flat sketch profile or a flat face of a solid.
pub enum LoftInput<'a> {
    Profile {
        profile: &'a Profile,
        origin: DVec3,
        normal: DVec3,
        x_dir: DVec3,
    },
    Face {
        solid: &'a Solid,
        face: FaceId,
    },
    /// A closed flat loop of one edge (for example the circular end of a tube).
    Edge {
        solid: &'a Solid,
        edge: EdgeId,
    },
}

impl Solid {
    /// The flat face a loft or sweep input stands for.
    pub(crate) fn profile_face(i: &LoftInput) -> Result<cxx::SharedPtr<native::Shape>> {
        Ok(match i {
            LoftInput::Profile {
                profile,
                origin,
                normal,
                x_dir,
            } => {
                if normal.length() < 1e-9 || x_dir.length() < 1e-9 {
                    return Err(KernelError::Invalid("plane directions must not be zero".into()));
                }
                let n = normal.normalize();
                let plane = [
                    origin.x, origin.y, origin.z, n.x, n.y, n.z, x_dir.x, x_dir.y, x_dir.z,
                ];
                native::make_planar_face(plane, &profile.encode())?
            }
            LoftInput::Face { solid, face } => native::face_shape(solid.raw(), face.0)?,
            LoftInput::Edge { solid, edge } => native::edge_face(solid.raw(), edge.0).map_err(|e| {
                KernelError::Invalid(format!(
                    "This edge cannot be a loft profile: {}",
                    e.what().rsplit(": ").next().unwrap_or("")
                ))
            })?,
        })
    }

    /// The frame of a profile given by a plane: origin, unit normal, unit x and y directions.
    fn profile_frame<'a>(i: &'a LoftInput<'a>) -> Option<(DVec3, DVec3, DVec3, DVec3, &'a Profile)> {
        let LoftInput::Profile {
            profile,
            origin,
            normal,
            x_dir,
        } = i
        else {
            return None;
        };
        if normal.length() < 1e-9 || x_dir.length() < 1e-9 {
            return None;
        }
        let n = normal.normalize();
        let x = (*x_dir - n * x_dir.dot(n)).normalize_or_zero();
        if x.length() < 0.5 {
            return None;
        }
        Some((*origin, n, x, n.cross(x), profile))
    }

    /// Two coaxial circles in parallel planes are a cone or a cylinder; two polygons whose sides are parallel in pairs (similar and equally
    /// turned) have flat sides. `None` for anything else (the general loft is used).
    fn loft_analytic(a: &LoftInput, b: &LoftInput) -> Option<Solid> {
        let (oa, na, xa, ya, pa) = Solid::profile_frame(a)?;
        let (ob, nb, xb, yb, pb) = Solid::profile_frame(b)?;
        if pa.loops.len() != 1 || pb.loops.len() != 1 || na.cross(nb).length() > 1e-9 {
            return None;
        }
        let (la, lb) = (&pa.loops[0], &pb.loops[0]);
        let at = |o: DVec3, x: DVec3, y: DVec3, p: [f64; 2]| o + x * p[0] + y * p[1];
        if let (
            [ProfileSegment::Circle {
                center: ca,
                radius: ra,
            }],
            [ProfileSegment::Circle {
                center: cb,
                radius: rb,
            }],
        ) = (la.as_slice(), lb.as_slice())
        {
            let (ca, cb, ra, rb) = (*ca, *cb, *ra, *rb);
            let (c1, c2) = (at(oa, xa, ya, ca), at(ob, xb, yb, cb));
            let d = c2 - c1;
            let h = d.dot(na);
            if h.abs() < 1e-9 || d.cross(na).length() > 1e-9 * (1.0 + d.length()) || ra <= 0.0 || rb <= 0.0 {
                return None;
            }
            let axis = na * h.signum();
            let solid = if (ra - rb).abs() <= 1e-12 * ra.max(rb) {
                Solid::cylinder(ra, h.abs(), c1, axis)
            } else {
                native::make_cone(ra, rb, h.abs(), c1.to_array(), axis.to_array())
                    .map_err(KernelError::from)
                    .and_then(|s| Solid::from_shape(s).validated_body())
            };
            return solid.ok();
        }
        // polygons
        let corners = |l: &Vec<ProfileSegment>, o: DVec3, x: DVec3, y: DVec3| -> Option<Vec<DVec3>> {
            let mut v = Vec::new();
            for s in l {
                match s {
                    ProfileSegment::Line { a, .. } => v.push(at(o, x, y, *a)),
                    _ => return None,
                }
            }
            (v.len() >= 3).then_some(v)
        };
        let pts_a = corners(la, oa, xa, ya)?;
        let pts_b = corners(lb, ob, xb, yb)?;
        if pts_a.len() != pts_b.len() {
            return None;
        }
        let n = pts_a.len();
        // the sides run the same way (parallel, not opposite) and every side face is flat
        let len: f64 = pts_a
            .iter()
            .zip(&pts_b)
            .map(|(p, q)| (*p - *q).length())
            .fold(0.0, f64::max)
            .max(1.0);
        for i in 0..n {
            let (ea, eb) = (pts_a[(i + 1) % n] - pts_a[i], pts_b[(i + 1) % n] - pts_b[i]);
            if ea.length() < 1e-9
                || eb.length() < 1e-9
                || ea.cross(eb).length() > 1e-9 * ea.length() * eb.length()
                || ea.dot(eb) <= 0.0
            {
                return None;
            }
            // the four corners lie in one plane
            let q = [pts_a[i], pts_a[(i + 1) % n], pts_b[(i + 1) % n], pts_b[i]];
            let nrm = ea.cross(pts_b[i] - pts_a[i]);
            if nrm.length() < 1e-9 || (q[2] - q[0]).dot(nrm.normalize()).abs() > 1e-9 * len {
                return None;
            }
        }
        let face = |q: &[DVec3]| -> Option<cxx::SharedPtr<native::Shape>> {
            let nrm = (q[1] - q[0]).cross(q[q.len() - 1] - q[0]);
            let nrm = if nrm.length() < 1e-12 {
                (q[1] - q[0]).cross(q[2] - q[0])
            } else {
                nrm
            };
            if nrm.length() < 1e-12 {
                return None;
            }
            let nn = nrm.normalize();
            let x = (q[1] - q[0]).normalize();
            let y = nn.cross(x);
            let two = |p: DVec3| [(p - q[0]).dot(x), (p - q[0]).dot(y)];
            let segs: Vec<ProfileSegment> = (0..q.len())
                .map(|k| ProfileSegment::Line {
                    a: two(q[k]),
                    b: two(q[(k + 1) % q.len()]),
                })
                .collect();
            let plane = [q[0].x, q[0].y, q[0].z, nn.x, nn.y, nn.z, x.x, x.y, x.z];
            native::make_planar_face(plane, &Profile { loops: vec![segs] }.encode()).ok()
        };
        let mut sewer = native::new_sewer(1e-7).ok()?;
        let mut add = |f: Option<cxx::SharedPtr<native::Shape>>| -> Option<()> {
            native::sewer_add(sewer.pin_mut(), &*f?).ok()
        };
        add(face(&pts_a))?;
        add(face(&pts_b))?;
        for i in 0..n {
            add(face(&[
                pts_a[i],
                pts_a[(i + 1) % n],
                pts_b[(i + 1) % n],
                pts_b[i],
            ]))?;
        }
        let shape = native::sewer_finish(sewer.pin_mut()).ok()?;
        Solid::from_shape(shape).validated_body().ok()
    }

    /// Joins two or more flat profiles (in the given order) into a solid. Holes of the profiles are
    /// lofted separately and subtracted; all profiles must have the same number of holes.
    pub fn loft(inputs: &[LoftInput], ruled: bool) -> Result<Solid> {
        if inputs.len() < 2 {
            return Err(KernelError::Invalid("a loft needs at least two profiles".into()));
        }
        // two coaxial circles give a real cone or cylinder, two similar polygons give flat sides: the faces are of the types they are
        // (a cone can be edited like a cone, and a STEP file holds them as such), not freeform surfaces that look the same
        if inputs.len() == 2 {
            if let Some(s) = Solid::loft_analytic(&inputs[0], &inputs[1]) {
                return Ok(s);
            }
        }
        let mut l = native::new_loft(ruled)?;
        let mut holes: Vec<usize> = Vec::new();
        let mut faces = Vec::new();
        for i in inputs {
            let face = Solid::profile_face(i)?;
            let n = native::face_frame(&face).ok().map_or(0, |v| v[8] as usize);
            // which profile has how many holes (the message of the kernel says only that they differ)
            if let Some(k) = holes.iter().position(|h| *h != n) {
                return Err(KernelError::Invalid(crate::fill_pattern(
                    HOLES_DIFFER,
                    &[
                        (k + 1).to_string(),
                        holes[k].to_string(),
                        (holes.len() + 1).to_string(),
                        n.to_string(),
                    ],
                )));
            }
            holes.push(n);
            native::loft_add(l.pin_mut(), &face).map_err(|e| {
                let m = e.what().to_string();
                if m.contains("same number of holes") {
                    KernelError::Invalid("All profiles must have the same number of holes".into())
                } else {
                    KernelError::Native(m)
                }
            })?;
            faces.push(face);
        }
        let shape = {
            let list: Vec<&native::Shape> = faces.iter().map(|f| &**f).collect();
            crate::remote::loft_finish(&list, ruled, l.pin_mut())?
        };
        Solid::from_shape(shape).validated_body()
    }
}

impl Solid {
    /// A body through sections that are rows of points (the same number in each, the points of the same number belonging together): every section is a closed smooth curve
    /// through its points, and the wall through the sections is ONE face. `start_tip` and `end_tip`: a point before the first and after the last section where the body closes
    /// in a round end; without them the ends are flat.
    pub fn loft_points(
        sections: &[Vec<DVec3>],
        start_tip: Option<DVec3>,
        end_tip: Option<DVec3>,
    ) -> Result<Solid> {
        let per = sections.first().map_or(0, Vec::len);
        if sections.len() < 2 || per < 3 || sections.iter().any(|s| s.len() != per) {
            return Err(KernelError::Invalid(
                "a loft through rows of points needs at least two sections with the same number of points (three or more)".into(),
            ));
        }
        let flat: Vec<f64> = sections.iter().flatten().flat_map(|p| [p.x, p.y, p.z]).collect();
        let tip = |t: Option<DVec3>| t.map_or([0.0; 4], |p| [1.0, p.x, p.y, p.z]);
        let (a, b) = (tip(start_tip), tip(end_tip));
        let shape = crate::remote::loft_points(&flat, per, [a[0], a[1], a[2], a[3], b[0], b[1], b[2], b[3]])?;
        Solid::from_shape(shape).validated_body()
    }

    /// The body with every face moved by `distance` along its outward normal (a negative distance: inwards): larger or smaller by the same amount all round. `round`: the edges
    /// that open are rounded (the true offset), otherwise the moved faces meet in an edge again.
    pub fn offset(&self, distance: f64, round: bool) -> Result<Solid> {
        if distance == 0.0 || !distance.is_finite() {
            return Err(KernelError::Invalid(
                "the distance of an offset must not be zero".into(),
            ));
        }
        let shape = crate::remote::offset_solid(&self.shape, distance, round)?;
        let out = Solid::from_shape(shape).validated_body()?;
        let (before, after) = (self.volume()?, out.volume()?);
        if (distance > 0.0) != (after > before) {
            return Err(KernelError::Invalid(
                "the offset did not come out as a body that is larger (or smaller) all round: the distance is larger than the body allows".into(),
            ));
        }
        Ok(out)
    }

    /// The two parts of the body on the two sides of the plane through `point` square to `normal`: first the part on the side of the normal. A side with nothing on it gives
    /// no part.
    pub fn split_by_plane(&self, point: DVec3, normal: DVec3) -> Result<(Vec<Solid>, Vec<Solid>)> {
        let n = normal.normalize_or_zero();
        if n == DVec3::ZERO {
            return Err(KernelError::Invalid(
                "the normal of the plane must not be zero".into(),
            ));
        }
        let p = self.props()?;
        // a slab on the side of the normal that holds all of the body there
        let reach = (p.max - p.min).length() * 2.0 + 10.0;
        let x = if n.x.abs() < 0.9 { DVec3::X } else { DVec3::Y };
        let x = (x - n * x.dot(n)).normalize();
        // the middle of the body, dropped onto the plane: the slab is centred there
        let mid = (p.min + p.max) * 0.5;
        let origin = mid - n * (mid - point).dot(n);
        let slab = Solid::extrude_profile(
            &Profile::rectangle(2.0 * reach, 2.0 * reach),
            origin - x * reach - n.cross(x) * reach,
            n,
            x,
            reach,
        )?;
        let front = self
            .boolean_pieces(&slab, BooleanOp::Common)
            .or_else(|e| match e {
                KernelError::Cancelled => Err(e),
                _ => Ok(Vec::new()),
            })?;
        let back = self.boolean_pieces(&slab, BooleanOp::Cut).or_else(|e| match e {
            KernelError::Cancelled => Err(e),
            _ => Ok(Vec::new()),
        })?;
        Ok((front, back))
    }

    /// How far each point is from the surface of the body (mm).
    pub fn surface_distances(&self, points: &[DVec3]) -> Result<Vec<f64>> {
        let flat: Vec<f64> = points.iter().flat_map(|p| [p.x, p.y, p.z]).collect();
        Ok(native::points_to_surface(&self.shape, &flat)?)
    }
}

/// How a loft of two profiles joins them (D155).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum LoftJoin {
    /// The shortest way: straight from the one outline to the other (the loft of the documents made before the choice was there).
    #[default]
    Direct,
    /// The join leaves each profile square to its plane (and so continues the walls of a body whose face the profile is). `start` and `end` say how far it runs straight on from each profile before it
    /// turns: 1 is the natural amount (a quarter turn comes out as a circle), a larger number a longer straight run.
    Tangent { start: f64, end: f64 },
    /// An elbow of a straight run, a circular arc and a straight run (D173): the same profiles whose axes meet. `radius` is the radius of the bend, None the largest the room allows.
    Arc { radius: Option<f64> },
    /// An elbow cut on the plane that halves the angle between the axes (D173): the same profiles whose axes meet.
    Mitre,
}

/// The message of a tangent join whose path turns more sharply than the profiles allow.
pub const LOFT_TOO_SHARP: &str = "The path between the profiles turns too sharply for their size: its smallest radius is {} mm and the profiles reach {} mm from their middles, so the wall would cut through itself. Make the tangents (the straight runs along the axes) shorter or longer, or move the profiles further apart";

/// What a tangent join was made as (for the tests and the notes of the program).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum JoinMade {
    /// A part of a torus: the profiles are the same and one circular arc is tangent to both their axes (the radius of the arc and its angle in radians).
    Arc { radius: f64, angle: f64 },
    /// A straight piece: the profiles are the same and face each other on one axis.
    Straight,
    /// A smooth path that leaves and arrives square to the profiles.
    Path,
}

/// What the window shows of a tangent join before it is made: the outline of the first profile carried along the path to the second one (the same sections the join is built through), the
/// natural lengths of the two tangents (mm) and what the join will be made as.
#[derive(Debug, Clone)]
pub struct TangentPreview {
    /// Outlines along the path, from the first profile to the second one (the same number of points each, the points in step).
    pub rings: Vec<Vec<DVec3>>,
    /// How far the path runs on along the axis of each profile before it turns, at the strength 1 (the length of the tangent of the path, mm).
    pub natural: [f64; 2],
    /// The same at the strengths given.
    pub lengths: [f64; 2],
    pub made: JoinMade,
}

impl Solid {
    /// Joins two flat profiles so that the join leaves each of them square to its plane. A profile that is a face of a body is left along the outward normal of the face (the join continues the walls
    /// of the body); a profile of a sketch on the side of the other profile. When the two profiles are the same shape and one circular arc is tangent to both their axes (the axes meet, and the profiles
    /// are equally far from where they meet), the result is exact: the profile turned along the arc, a part of a torus with one face per wall. Otherwise the outline changes smoothly from the one to
    /// the other along a path that is tangent at both ends; the sections are carried along the path without turning about it (a rotation minimizing frame) and the points of the two outlines are
    /// paired so that the join twists least. Profiles with a hole give a hollow join.
    pub fn loft_tangent(a: &LoftInput, b: &LoftInput, start: f64, end: f64) -> Result<(Solid, JoinMade)> {
        Solid::loft_tangent_out(a, b, start, end, [None, None])
    }

    /// The same, with the way out of a profile given (`out`, for each profile): a region of a sketch that lies on a face of a body is left along the outward normal of that face.
    pub fn loft_tangent_out(
        a: &LoftInput,
        b: &LoftInput,
        start: f64,
        end: f64,
        out: [Option<DVec3>; 2],
    ) -> Result<(Solid, JoinMade)> {
        let plan = TangentPlan::new(a, b, start, end, out)?;
        match plan.way {
            TangentWay::Straight => Ok((
                Solid::loft(&[clone_input(a), clone_input(b)], false)?,
                JoinMade::Straight,
            )),
            TangentWay::Arc {
                centre,
                axis,
                radius,
                angle,
            } => {
                let shape = native::revolve(&plan.fa, centre.to_array(), axis.to_array(), angle)?;
                Ok((
                    Solid::from_shape(shape).validated_body()?,
                    JoinMade::Arc { radius, angle },
                ))
            }
            TangentWay::Path(poles) => {
                let tightest = bezier_min_radius(&poles);
                if tightest < plan.reach * 1.02 {
                    return Err(KernelError::Invalid(crate::fill_pattern(
                        LOFT_TOO_SHARP,
                        &[crate::short_mm(tightest), crate::short_mm(plan.reach)],
                    )));
                }
                let frames = rotation_minimizing(
                    &bezier_stations(&poles, FRAME_STATIONS),
                    plan.ca,
                    plan.start_point,
                );
                let marks = plan.marks(&frames)?;
                // a curve beside the path, a part of the tightest radius away from it along the frame: the sweep turns the sections as the frame does
                let off = (0.3 * tightest).min(plan.reach.max(1.0));
                let aux: Vec<f64> = frames.iter().flat_map(|f| (f.p + f.r * off).to_array()).collect();
                let flat: Vec<f64> = poles.iter().flat_map(|p| p.to_array()).collect();
                let shape =
                    crate::remote::loft_along(&plan.fa, &plan.fb, &flat, &aux, &marks).map_err(|e| {
                        if e.to_string().contains("same number of holes") {
                            KernelError::Invalid("All profiles must have the same number of holes".into())
                        } else {
                            e
                        }
                    })?;
                Ok((Solid::from_shape(shape).validated_body()?, JoinMade::Path))
            }
        }
    }

    /// The path that `loft_tangent` of the same profiles follows, as points from the middle of the first profile to the middle of the second one.
    pub fn loft_tangent_path(a: &LoftInput, b: &LoftInput, start: f64, end: f64) -> Result<Vec<DVec3>> {
        let plan = TangentPlan::new(a, b, start, end, [None, None])?;
        Ok(plan.stations(PREVIEW_STATIONS).iter().map(|s| s.0).collect())
    }

    /// The preview of `loft_tangent_out`: the outline of the first profile carried along the path with the pairing of the join (see [`TangentPreview`]). A path that turns too sharply is an error,
    /// as in the join.
    pub fn loft_tangent_preview(
        a: &LoftInput,
        b: &LoftInput,
        start: f64,
        end: f64,
        out: [Option<DVec3>; 2],
    ) -> Result<TangentPreview> {
        let plan = TangentPlan::new(a, b, start, end, out)?;
        if let TangentWay::Path(poles) = &plan.way {
            let tightest = bezier_min_radius(poles);
            if tightest < plan.reach * 1.02 {
                return Err(KernelError::Invalid(crate::fill_pattern(
                    LOFT_TOO_SHARP,
                    &[crate::short_mm(tightest), crate::short_mm(plan.reach)],
                )));
            }
        }
        let frames = rotation_minimizing(&plan.stations(PREVIEW_STATIONS), plan.ca, plan.start_point);
        let (la, lb) = plan.outer_pair(&frames, PREVIEW_POINTS)?;
        // an outline that only grows grows along the S curve of the join (no growth at the ends); other outlines change evenly along the path
        let grows = {
            let dot = |p: [f64; 2], q: [f64; 2]| p[0] * q[0] + p[1] * q[1];
            let den: f64 = la.iter().map(|p| dot(*p, *p)).sum();
            let g = if den > 0.0 {
                la.iter().zip(&lb).map(|(p, q)| dot(*p, *q)).sum::<f64>() / den
            } else {
                0.0
            };
            g > 0.0
                && la.iter().zip(&lb).all(|(p, q)| {
                    ((q[0] - p[0] * g).powi(2) + (q[1] - p[1] * g).powi(2)).sqrt()
                        < 1e-3 * plan.reach.max(1.0)
                })
        };
        let last = frames.len() - 1;
        let rings = frames
            .iter()
            .enumerate()
            .map(|(i, f)| {
                let t = i as f64 / last as f64;
                let w = if grows { t * t * (3.0 - 2.0 * t) } else { t };
                la.iter()
                    .zip(&lb)
                    .map(|(x, y)| {
                        f.p + f.r * (x[0] * (1.0 - w) + y[0] * w) + f.s * (x[1] * (1.0 - w) + y[1] * w)
                    })
                    .collect()
            })
            .collect();
        Ok(TangentPreview {
            rings,
            natural: plan.natural,
            lengths: [plan.natural[0] * start, plan.natural[1] * end],
            made: match plan.way {
                TangentWay::Straight => JoinMade::Straight,
                TangentWay::Arc { radius, angle, .. } => JoinMade::Arc { radius, angle },
                TangentWay::Path(_) => JoinMade::Path,
            },
        })
    }
}

/// The stations of the frame along the path of a join, and of the preview.
const FRAME_STATIONS: usize = 96;
const PREVIEW_STATIONS: usize = 32;
/// The points of an outline in the preview, and in the pairing of the outlines of a join.
const PREVIEW_POINTS: usize = 96;
const PAIR_POINTS: usize = 240;

/// An outline in the plane of a frame: the points (x, y) in order.
type Outline2 = Vec<[f64; 2]>;

/// A point of a path with the frame carried along it: two directions square to the tangent `t` of the path there (`r`, and `s` = `t` × `r`).
#[derive(Debug, Clone, Copy)]
pub(crate) struct Frame {
    pub p: DVec3,
    pub r: DVec3,
    pub s: DVec3,
}

/// `n` + 1 points of a cubic Bezier curve and its unit tangents there, evenly in the parameter.
fn bezier_stations(p: &[DVec3; 4], n: usize) -> Vec<(DVec3, DVec3)> {
    (0..=n)
        .map(|i| {
            let t = i as f64 / n as f64;
            let s = 1.0 - t;
            let at =
                p[0] * (s * s * s) + p[1] * (3.0 * s * s * t) + p[2] * (3.0 * s * t * t) + p[3] * (t * t * t);
            let d =
                (p[1] - p[0]) * (3.0 * s * s) + (p[2] - p[1]) * (6.0 * s * t) + (p[3] - p[2]) * (3.0 * t * t);
            (at, d.normalize_or_zero())
        })
        .collect()
}

/// The rotation minimizing frame along the points of a path (the double reflection method of W. Wang, B. Jüttler, D. Zheng and Y. Liu, Computation of rotation minimizing frames, ACM Transactions
/// on Graphics 27 (2008)): the frame of a point is the one of the point before, reflected in the plane half way between the two points and then in the plane that brings its tangent onto the
/// tangent of the point. The first frame has `r` towards `towards` from `from` (laid square to the tangent), or any direction square to it.
pub(crate) fn rotation_minimizing(st: &[(DVec3, DVec3)], from: DVec3, towards: DVec3) -> Vec<Frame> {
    let mut out = Vec::with_capacity(st.len());
    let Some(&(p0, t0)) = st.first() else { return out };
    let d = towards - from;
    let mut r = d - t0 * d.dot(t0);
    if r.length() < 1e-9 {
        r = t0.any_orthonormal_vector();
    }
    let mut r = r.normalize();
    out.push(Frame {
        p: p0,
        r,
        s: t0.cross(r),
    });
    for w in st.windows(2) {
        let ((x0, t0), (x1, t1)) = (w[0], w[1]);
        let v1 = x1 - x0;
        let c1 = v1.dot(v1);
        let (rl, tl) = if c1 > 1e-24 {
            (r - v1 * (2.0 / c1 * v1.dot(r)), t0 - v1 * (2.0 / c1 * v1.dot(t0)))
        } else {
            (r, t0)
        };
        let v2 = t1 - tl;
        let c2 = v2.dot(v2);
        r = if c2 > 1e-24 {
            rl - v2 * (2.0 / c2 * v2.dot(rl))
        } else {
            rl
        };
        // what is left of the rounding: square to the tangent, unit
        r = (r - t1 * r.dot(t1)).normalize();
        out.push(Frame {
            p: x1,
            r,
            s: t1.cross(r),
        });
    }
    out
}

/// `n` points evenly spaced along the closed polyline `pts` by length, starting at its first point.
fn resample_closed(pts: &[DVec3], n: usize) -> Vec<DVec3> {
    let mut closed = pts.to_vec();
    if closed.len() < 2 {
        return closed;
    }
    if (closed[0] - closed[closed.len() - 1]).length() > 1e-9 {
        closed.push(closed[0]);
    }
    let lens: Vec<f64> = closed.windows(2).map(|w| (w[1] - w[0]).length()).collect();
    let total: f64 = lens.iter().sum();
    let mut out = Vec::with_capacity(n);
    let (mut i, mut acc) = (0usize, 0.0);
    for k in 0..n {
        let target = total * k as f64 / n as f64;
        while i + 1 < lens.len() && acc + lens[i] < target {
            acc += lens[i];
            i += 1;
        }
        let t = if lens[i] > 1e-12 {
            ((target - acc) / lens[i]).clamp(0.0, 1.0)
        } else {
            0.0
        };
        out.push(closed[i].lerp(closed[i + 1], t));
    }
    out
}

/// The loops of a profile face (the outer one first), each as `n` points evenly by length from where its wire starts, all running counter-clockwise about `along` (the start stays the first point).
fn profile_loops(face: &cxx::SharedPtr<native::Shape>, n: usize, along: DVec3) -> Result<Vec<Vec<DVec3>>> {
    let raw = native::face_loops(face, 32)?;
    let mut loops = Vec::new();
    let mut i = 0;
    while i < raw.len() {
        let count = raw[i] as usize;
        let pts: Vec<DVec3> = (0..count)
            .map(|k| DVec3::new(raw[i + 1 + 3 * k], raw[i + 2 + 3 * k], raw[i + 3 + 3 * k]))
            .collect();
        i += 1 + 3 * count;
        let mut l = resample_closed(&pts, n);
        let c = l.iter().copied().sum::<DVec3>() / l.len().max(1) as f64;
        let turn: f64 = (0..l.len())
            .map(|k| (l[k] - c).cross(l[(k + 1) % l.len()] - c).dot(along))
            .sum();
        if turn < 0.0 {
            l[1..].reverse();
        }
        loops.push(l);
    }
    if loops.is_empty() {
        return Err(KernelError::Invalid("a profile has no outline".into()));
    }
    Ok(loops)
}

/// The shift of `b` that pairs its points with those of `a` (both in the plane of their frames, about their middles) so that the outlines twist least: the smallest sum of the squared distances
/// between the paired points.
fn best_shift(a: &[[f64; 2]], b: &[[f64; 2]]) -> usize {
    let n = a.len().min(b.len());
    let mut best = (f64::MAX, 0);
    for k in 0..n {
        let d: f64 = (0..n)
            .map(|i| {
                let (p, q) = (a[i], b[(i + k) % n]);
                (p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2)
            })
            .sum();
        if d < best.0 {
            best = (d, k);
        }
    }
    best.1
}

/// The natural lengths of the two tangents of a path that leaves `ca` along `da` and arrives at `cb` along `eb`: the lengths of the gentlest bend, the cubic curve whose tightest radius is the
/// largest (so a join whose profiles are of a given size fits whenever any of these curves lets it). The search starts from the curve that is closest to a circular arc: when the axes come near
/// each other ahead of the profiles each tangent is (4/3)·tan(θ/4)/tan(θ/2) of the distance of its profile from that corner (θ the angle the path turns; the arc itself when the distances are
/// equal), otherwise both are the chord over 3·cos²(θ/4), the same arc measured by its chord.
fn natural_tangents(ca: DVec3, da: DVec3, cb: DVec3, eb: DVec3) -> [f64; 2] {
    let chord = (cb - ca).length();
    let theta = da.dot(eb).clamp(-1.0, 1.0).acos();
    let by_chord = chord / (3.0 * (theta / 4.0).cos().powi(2));
    let mut guess = [by_chord, by_chord];
    // the closest points of the axis of the first profile (ca + da·s) and of the axis of the second one behind it (cb - eb·t)
    let (u, v) = (da, -eb);
    let w0 = ca - cb;
    let b = u.dot(v);
    let (d, e) = (u.dot(w0), v.dot(w0));
    let den = 1.0 - b * b;
    if den > 1e-6 && theta > 1e-3 && theta < std::f64::consts::PI - 1e-3 {
        let s = (b * e - d) / den;
        let t = (e - b * d) / den;
        if s > 1e-6 * chord && t > 1e-6 * chord {
            let k = 4.0 / 3.0 * (theta / 4.0).tan() / (theta / 2.0).tan();
            guess = [k * s, k * t];
        }
    }
    let radius = |h: [f64; 2]| bezier_min_radius_n(&[ca, ca + da * h[0], cb - eb * h[1], cb], 96);
    // equal distances: the arc is the gentlest bend already
    if (guess[0] - guess[1]).abs() < 1e-9 * chord {
        return guess;
    }
    let (lo, hi) = (0.05 * chord, 1.2 * chord);
    let mut best = (radius(guess), guess);
    let n = 24;
    for i in 0..=n {
        for j in 0..=n {
            let h = [
                lo + (hi - lo) * i as f64 / n as f64,
                lo + (hi - lo) * j as f64 / n as f64,
            ];
            let r = radius(h);
            if r > best.0 {
                best = (r, h);
            }
        }
    }
    // then finer round the best one
    let mut step = (hi - lo) / n as f64;
    for _ in 0..6 {
        step /= 3.0;
        let c = best.1;
        for i in -3..=3 {
            for j in -3..=3 {
                let h = [(c[0] + step * i as f64).max(lo), (c[1] + step * j as f64).max(lo)];
                let r = radius(h);
                if r > best.0 {
                    best = (r, h);
                }
            }
        }
    }
    best.1
}

/// How a tangent join of two profiles will be made: worked out once, used to make it and to preview it.
struct TangentPlan {
    fa: cxx::SharedPtr<native::Shape>,
    fb: cxx::SharedPtr<native::Shape>,
    ca: DVec3,
    cb: DVec3,
    /// The way out of the first profile and the way into the second one.
    da: DVec3,
    eb: DVec3,
    /// How far the outlines reach from their middles.
    reach: f64,
    /// The start of the outline of the first profile (the first frame points there).
    start_point: DVec3,
    /// The natural lengths of the tangents (mm).
    natural: [f64; 2],
    way: TangentWay,
}

enum TangentWay {
    Straight,
    Arc {
        centre: DVec3,
        axis: DVec3,
        radius: f64,
        angle: f64,
    },
    Path([DVec3; 4]),
}

impl TangentPlan {
    fn new(
        a: &LoftInput,
        b: &LoftInput,
        start: f64,
        end: f64,
        out: [Option<DVec3>; 2],
    ) -> Result<TangentPlan> {
        if !(start.is_finite()
            && end.is_finite()
            && start > 0.01
            && end > 0.01
            && start <= 20.0
            && end <= 20.0)
        {
            return Err(KernelError::Invalid(
                "The strength of a tangent is a number between 0.01 and 20 (1 is the natural amount)".into(),
            ));
        }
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
        if holes_a != holes_b {
            return Err(KernelError::Invalid(crate::fill_pattern(
                HOLES_DIFFER,
                &["1".into(), holes_a.to_string(), "2".into(), holes_b.to_string()],
            )));
        }
        let chord = cb - ca;
        if chord.length() < 1e-6 {
            return Err(KernelError::Invalid(
                "The two profiles lie on each other: there is nothing to join".into(),
            ));
        }
        // the way out of the first profile and the way into the second one: a face of a body is left along its outward normal (the join goes on from the walls of the body), and so is a region of a
        // sketch that lies on a face of a body (`out`); any other profile of a sketch on the side of the other profile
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
        // the way into the second profile is against the way out of it
        let eb = -out_of(nb, out[1], of_body(b), -chord);
        let scale = chord.length().max(reach_a).max(reach_b);
        let reach = reach_a.max(reach_b);
        let same_size =
            (area_a - area_b).abs() < 1e-6 * area_a.max(area_b) && (reach_a - reach_b).abs() < 1e-6 * scale;
        let theta = da.dot(eb).clamp(-1.0, 1.0).acos();
        let mut way = None;
        if same_size && natural(start, end) {
            // the same axis, the profiles face each other: the straight join is the tangent one
            if theta < 1e-9 && chord.cross(da).length() < 1e-7 * scale && chord.dot(da) > 0.0 {
                way = Some(TangentWay::Straight);
            } else if theta > 1e-3 && theta < std::f64::consts::PI - 1e-3 {
                // one circular arc tangent to both axes
                let w = da.cross(eb).normalize();
                let u = w.cross(da);
                let (x, y, z) = (chord.dot(da), chord.dot(u), chord.dot(w));
                let (r1, r2) = (x / theta.sin(), y / (1.0 - theta.cos()));
                if z.abs() < 1e-7 * scale && r1 > 0.0 && (r1 - r2).abs() < 1e-7 * scale {
                    let centre = ca + u * r1;
                    if reach_a < r1 * (1.0 - 1e-9)
                        && native::face_matches_turned(&fa, &fb, centre.to_array(), w.to_array(), theta)
                            .unwrap_or(false)
                    {
                        way = Some(TangentWay::Arc {
                            centre,
                            axis: w,
                            radius: r1,
                            angle: theta,
                        });
                    }
                }
            }
        }
        // otherwise a smooth path: a cubic curve that leaves the first profile along `da` and arrives at the second one along `eb`, its tangents as long as the strengths say
        let natural = natural_tangents(ca, da, cb, eb);
        let way = way.unwrap_or(TangentWay::Path([
            ca,
            ca + da * (natural[0] * start),
            cb - eb * (natural[1] * end),
            cb,
        ]));
        let start_point = profile_loops(&fa, 8, da)?[0][0];
        Ok(TangentPlan {
            fa,
            fb,
            ca,
            cb,
            da,
            eb,
            reach,
            start_point,
            natural,
            way,
        })
    }

    /// `n` + 1 points of the path with its tangents.
    fn stations(&self, n: usize) -> Vec<(DVec3, DVec3)> {
        match &self.way {
            TangentWay::Straight => (0..=n)
                .map(|i| (self.ca.lerp(self.cb, i as f64 / n as f64), self.da))
                .collect(),
            TangentWay::Arc {
                centre, axis, angle, ..
            } => (0..=n)
                .map(|i| {
                    let q = glam::DQuat::from_axis_angle(*axis, angle * i as f64 / n as f64);
                    (*centre + q * (self.ca - *centre), q * self.da)
                })
                .collect(),
            TangentWay::Path(p) => bezier_stations(p, n),
        }
    }

    /// The outer outlines of the two profiles as `n` points each, in the planes of the first and the last frame about their middles, paired (the second one shifted) so that the join twists least.
    fn outer_pair(&self, frames: &[Frame], n: usize) -> Result<(Outline2, Outline2)> {
        let (f0, f1) = (&frames[0], &frames[frames.len() - 1]);
        let la = profile_loops(&self.fa, n, self.da)?;
        let lb = profile_loops(&self.fb, n, self.eb)?;
        let local = |l: &[DVec3], c: DVec3, f: &Frame| -> Vec<[f64; 2]> {
            l.iter().map(|q| [(*q - c).dot(f.r), (*q - c).dot(f.s)]).collect()
        };
        let (a, b) = (local(&la[0], self.ca, f0), local(&lb[0], self.cb, f1));
        let k = best_shift(&a, &b);
        let b = (0..b.len()).map(|i| b[(i + k) % b.len()]).collect();
        Ok((a, b))
    }

    /// The pairs of the wires of the two profiles for `loft_along`: for each the numbers of the two wires and where each starts with a point a little further along it, so that paired points
    /// belong together (the holes are paired by their places in the frames).
    fn marks(&self, frames: &[Frame]) -> Result<Vec<f64>> {
        let (f0, f1) = (&frames[0], &frames[frames.len() - 1]);
        let la = profile_loops(&self.fa, PAIR_POINTS, self.da)?;
        let lb = profile_loops(&self.fb, PAIR_POINTS, self.eb)?;
        if la.len() != lb.len() {
            return Err(KernelError::Invalid(
                "All profiles must have the same number of holes".into(),
            ));
        }
        let local = |l: &[DVec3], c: DVec3, f: &Frame| -> Vec<[f64; 2]> {
            l.iter().map(|q| [(*q - c).dot(f.r), (*q - c).dot(f.s)]).collect()
        };
        let middle = |l: &[[f64; 2]]| -> [f64; 2] {
            let n = l.len().max(1) as f64;
            [
                l.iter().map(|p| p[0]).sum::<f64>() / n,
                l.iter().map(|p| p[1]).sum::<f64>() / n,
            ]
        };
        let pa: Vec<Vec<[f64; 2]>> = la.iter().map(|l| local(l, self.ca, f0)).collect();
        let pb: Vec<Vec<[f64; 2]>> = lb.iter().map(|l| local(l, self.cb, f1)).collect();
        let mut used = vec![false; lb.len()];
        used[0] = true;
        let mut out = Vec::new();
        for i in 0..la.len() {
            let j = if i == 0 {
                0
            } else {
                let m = middle(&pa[i]);
                (1..lb.len())
                    .filter(|j| !used[*j])
                    .min_by(|x, y| {
                        let d = |j: usize| {
                            let q = middle(&pb[j]);
                            (q[0] - m[0]).powi(2) + (q[1] - m[1]).powi(2)
                        };
                        d(*x).total_cmp(&d(*y))
                    })
                    .ok_or_else(|| {
                        KernelError::Invalid("All profiles must have the same number of holes".into())
                    })?
            };
            used[j] = true;
            // the holes are paired about their own middles, the outlines about the middles of the faces
            let (ai, bj) = if i == 0 {
                (pa[0].clone(), pb[0].clone())
            } else {
                let (ma, mb) = (middle(&pa[i]), middle(&pb[j]));
                (
                    pa[i].iter().map(|p| [p[0] - ma[0], p[1] - ma[1]]).collect(),
                    pb[j]
                        .iter()
                        .map(|p| [p[0] - mb[0], p[1] - mb[1]])
                        .collect::<Vec<_>>(),
                )
            };
            let k = best_shift(&ai, &bj);
            let n = lb[j].len();
            // the second outline is the first one grown (or the same, 1) about the path: one section is swept; otherwise 0, the two are joined
            let (fa_, fb_) = (&pa[i], &pb[j]);
            let dot = |p: [f64; 2], q: [f64; 2]| p[0] * q[0] + p[1] * q[1];
            let num: f64 = (0..n).map(|m| dot(fa_[m], fb_[(m + k) % n])).sum();
            let den: f64 = (0..n).map(|m| dot(fa_[m], fa_[m])).sum();
            let grow = if den > 0.0 { num / den } else { 0.0 };
            let off = (0..n)
                .map(|m| {
                    let (p, q) = (fa_[m], fb_[(m + k) % n]);
                    ((q[0] - p[0] * grow).powi(2) + (q[1] - p[1] * grow).powi(2)).sqrt()
                })
                .fold(0.0, f64::max);
            let scale = if grow > 0.0 && off < 1e-5 * self.reach.max(1.0) {
                if (grow - 1.0).abs() < 1e-7 {
                    1.0
                } else {
                    grow
                }
            } else {
                0.0
            };
            out.extend([i as f64, j as f64]);
            out.extend(la[i][0].to_array());
            out.extend(la[i][1].to_array());
            out.extend(lb[j][k].to_array());
            out.extend(lb[j][(k + 1) % n].to_array());
            out.push(scale);
        }
        Ok(out)
    }
}

/// The message of profiles whose numbers of holes differ: which profile has how many.
pub const HOLES_DIFFER: &str =
    "All profiles must have the same number of holes: profile {} has {}, profile {} has {}";

pub(crate) fn clone_input<'a>(i: &LoftInput<'a>) -> LoftInput<'a> {
    match i {
        LoftInput::Profile {
            profile,
            origin,
            normal,
            x_dir,
        } => LoftInput::Profile {
            profile,
            origin: *origin,
            normal: *normal,
            x_dir: *x_dir,
        },
        LoftInput::Face { solid, face } => LoftInput::Face { solid, face: *face },
        LoftInput::Edge { solid, edge } => LoftInput::Edge { solid, edge: *edge },
    }
}

impl Solid {
    /// Whether a face of the solid cuts through another one (the check of the kernel; slow on big bodies).
    /// An error of the check (a job that was given up) counts as cutting itself: the answer is used to refuse a result.
    pub fn cuts_itself(&self) -> bool {
        crate::remote::has_self_intersections(self.raw()).unwrap_or(true)
    }
}

/// The strengths are the natural ones (the exact arc is the answer only then).
fn natural(start: f64, end: f64) -> bool {
    (start - 1.0).abs() < 1e-9 && (end - 1.0).abs() < 1e-9
}

/// The smallest radius of curvature of a cubic Bezier curve (sampled).
fn bezier_min_radius(p: &[DVec3; 4]) -> f64 {
    bezier_min_radius_n(p, 200)
}

fn bezier_min_radius_n(p: &[DVec3; 4], n: usize) -> f64 {
    let mut least = f64::MAX;
    for i in 0..=n {
        let t = i as f64 / n as f64;
        let s = 1.0 - t;
        let d1 =
            (p[1] - p[0]) * (3.0 * s * s) + (p[2] - p[1]) * (6.0 * s * t) + (p[3] - p[2]) * (3.0 * t * t);
        let d2 = (p[2] - p[1] * 2.0 + p[0]) * (6.0 * s) + (p[3] - p[2] * 2.0 + p[1]) * (6.0 * t);
        let c = d1.cross(d2).length();
        if c > 1e-12 {
            least = least.min(d1.length().powi(3) / c);
        }
    }
    least
}

/// An existing round or chamfer, for [`Solid::blend_with_neighbours`].
#[derive(Debug, Clone)]
pub struct BlendInput {
    pub faces: Vec<FaceId>,
    pub size: f64,
    pub chamfer: bool,
}

/// Faces of one blend in the result: of existing blend number `existing`, or the new one (`None`).
#[derive(Debug, Clone)]
pub struct BlendGroup {
    pub existing: Option<usize>,
    pub faces: Vec<FaceId>,
}

#[derive(Debug, Clone)]
pub struct BlendCombo {
    pub result: OpResult,
    pub groups: Vec<BlendGroup>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SectionCurve {
    Line {
        a: DVec3,
        b: DVec3,
    },
    Arc {
        a: DVec3,
        mid: DVec3,
        b: DVec3,
    },
    Circle {
        center: DVec3,
        normal: DVec3,
        radius: f64,
    },
}

/// A complete (360 degree) cylindrical face: a hole or a pin.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CylinderInfo {
    pub axis: DVec3,
    /// Point on the axis at the lower end of the face.
    pub base: DVec3,
    pub radius: f64,
    pub height: f64,
    /// True for a hole (material outside), false for a pin/boss (material inside).
    pub is_hole: bool,
}

/// A conical face: where the helix on it starts and how it opens.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ConeInfo {
    /// Unit axis, turned so that it points up (+Z) when it is not horizontal.
    pub axis: DVec3,
    /// Point on the axis at the lower end of the face (along `axis`).
    pub base: DVec3,
    pub height: f64,
    /// Radius at the lower end and at the upper end.
    pub r_base: f64,
    pub r_top: f64,
    /// Half angle in degrees, positive when the radius grows along `axis`, negative when it shrinks.
    pub half_angle_deg: f64,
}

impl Solid {
    /// Describes a conical face (the whole of it or a part): the axis, the lower end, the height and the radii at the ends.
    pub fn cone_info(&self, face: FaceId) -> Result<Option<ConeInfo>> {
        let info = self.face_info(face)?;
        if info.kind != FaceKind::Cone {
            return Ok(None);
        }
        let mut axis = info.normal.normalize();
        if axis.z < -1e-9
            || (axis.z.abs() <= 1e-9 && (axis.x < -1e-9 || (axis.x.abs() <= 1e-9 && axis.y < 0.0)))
        {
            axis = -axis;
        }
        let pts = self.face_outline(face, 0.05)?;
        // the radius at each height from the outline points; the ends are the lowest and the highest points
        let mut lo = (f64::MAX, 0.0);
        let mut hi = (f64::MIN, 0.0);
        for p in pts.iter().flatten() {
            let v = p.as_dvec3() - info.origin;
            let t = v.dot(axis);
            let r = (v - axis * t).length();
            if t < lo.0 {
                lo = (t, r);
            }
            if t > hi.0 {
                hi = (t, r);
            }
        }
        if lo.0 >= hi.0 {
            return Ok(None);
        }
        let height = hi.0 - lo.0;
        let slope = (hi.1 - lo.1) / height;
        Ok(Some(ConeInfo {
            axis,
            base: info.origin + axis * lo.0,
            height,
            r_base: lo.1,
            r_top: hi.1,
            half_angle_deg: slope.atan().to_degrees(),
        }))
    }

    /// Describes a full cylindrical face; `None` for partial cylinders (fillets) and other faces. Worked out once for a face (`Solid::answers`): on a body of many freeform faces
    /// the outline and the eight questions whether a point is inside take a tenth of a second.
    pub fn cylinder_info(&self, face: FaceId) -> Result<Option<CylinderInfo>> {
        if let Some(c) = self.cylinder_info_known(face) {
            return Ok(c);
        }
        let c = self.cylinder_info_now(face)?;
        self.keep_cylinder_info(face, c);
        Ok(c)
    }

    fn cylinder_info_now(&self, face: FaceId) -> Result<Option<CylinderInfo>> {
        let info = self.face_info(face)?;
        if info.kind != FaceKind::Cylinder {
            return Ok(None);
        }
        let axis = info.normal.normalize();
        let pts = self.face_outline(face, 0.05)?;
        let (mut lo, mut hi) = (f64::MAX, f64::MIN);
        for p in pts.iter().flatten() {
            let t = (p.as_dvec3() - info.origin).dot(axis);
            lo = lo.min(t);
            hi = hi.max(t);
        }
        if lo >= hi {
            return Ok(None);
        }
        let height = hi - lo;
        let full =
            (info.area - std::f64::consts::TAU * info.radius * height).abs() < 1e-4 * info.area.max(1.0);
        if !full {
            return Ok(None);
        }
        let base = info.origin + axis * lo;
        let mid = base + axis * (height * 0.5);
        // a hole has the material outside its wall, a pin (or the outside of a tube) inside it: asked just beside the wall, in four directions (the axis of a tube lies in its bore, so the
        // axis says nothing: the outside of a tube was taken for a hole, and a larger diameter cut the whole tube away)
        let x = if axis.cross(DVec3::Z).length() > 1e-6 {
            axis.cross(DVec3::Z).normalize()
        } else {
            DVec3::X
        };
        let y = axis.cross(x).normalize();
        let step = (info.radius * 1e-3).clamp(1e-5, 0.01);
        let (mut inside, mut outside) = (0, 0);
        for d in [x, y, -x, -y] {
            if self.contains_point(mid + d * (info.radius - step))? {
                inside += 1;
            }
            if self.contains_point(mid + d * (info.radius + step))? {
                outside += 1;
            }
        }
        let is_hole = outside > inside;
        Ok(Some(CylinderInfo {
            axis,
            base,
            radius: info.radius,
            height,
            is_hole,
        }))
    }

    /// For a flat circular face (a disc without holes) bounded by one circle that is also the edge of a
    /// full cylindrical face: that cylindrical face and the disc radius.
    pub fn disc_partner(&self, face: FaceId) -> Result<Option<(FaceId, f64)>> {
        let info = self.face_info(face)?;
        if info.kind != FaceKind::Plane || info.inner_wires != 0 {
            return Ok(None);
        }
        let edges = self.face_edges(face)?;
        if edges.len() != 1 {
            return Ok(None);
        }
        let e = self.edge_info(edges[0])?;
        if e.kind != EdgeKind::Circle {
            return Ok(None);
        }
        for f in self.faces() {
            if f != face && self.face_edges(f)?.contains(&edges[0]) && self.cylinder_info(f)?.is_some() {
                return Ok(Some((f, e.radius)));
            }
        }
        Ok(None)
    }
}

/// The volume of a result lies where the operation allows it: a merge between the larger input and the sum, a cut between
/// zero and the target, a common part between zero and the smaller input.
pub fn op_volume_ok(op: BooleanOp, target: f64, tool: f64, result: f64, tol: f64) -> bool {
    if !result.is_finite() {
        return false;
    }
    match op {
        BooleanOp::Fuse => result >= target.max(tool) - tol && result <= target + tool + tol,
        BooleanOp::Cut => result > 0.0 && result <= target + tol,
        BooleanOp::Common => result > 0.0 && result <= target.min(tool) + tol,
    }
}

/// The largest gap between faces that a merge closes with a tolerance (mm): faces further apart are not taken as lying on each other (D172).
pub const JOIN_GAP: f64 = 1e-3;

/// What two solids share where they touch (see [`Solid::contact_with`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Contact {
    /// A face of the one lies on a face of the other; `gap` is the gap of the closest such pair of faces (within one face the largest distance of its points that lie on the other
    /// solid; 0 when they lie exactly on each other).
    Face { gap: f64 },
    /// They touch only along an edge.
    Edge,
    /// They touch only at a point.
    Point,
    /// They do not touch; `gap` is their distance.
    Apart { gap: f64 },
}

/// The result of [`Solid::join`].
pub enum Joined {
    /// One solid; `tolerance` is the tolerance the merge needed (`None`: the exact merge).
    One {
        result: OpResult,
        tolerance: Option<f64>,
    },
    /// The merge gives no single solid: what the two share.
    Separate(Contact),
}

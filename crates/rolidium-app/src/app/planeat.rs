// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The tool "Sketch plane" (key N): the pointer over a point (the end of a curve, a vertex of a body, the centre of a round edge, a point of an edge)
//! shows the plane that would be chosen there; the mouse wheel goes through the proposals, a click starts a sketch on the plane. The last proposal
//! is a free plane: three rings round the point turn it in steps, the panel shows its angles to XY, XZ and YZ.

use super::*;
use crate::i18n::{parse_num, tr};
use rolidium_doc::{
    angles_to_base, in_steps, turned, with_angle_to_base, CurveEnd, CurveId, EndFrame, PlaneKind,
    SketchAnchor,
};

/// How near (pixels) the pointer must be to a point to take it.
const REACH_END: f32 = 16.0;
const REACH_POINT: f32 = 11.0;
const REACH_EDGE: f32 = 7.0;
/// The wheel moves to the next proposal after this much scrolling.
const WHEEL_STEP: f32 = 30.0;

/// One plane that can be chosen at the point.
#[derive(Clone)]
pub struct Prop {
    pub name: &'static str,
    pub plane: PlaneDef,
    /// Kept with the sketch when the point is the end of a curve.
    pub kind: Option<PlaneKind>,
    pub free: bool,
    /// The plane of this flat face: chosen as K chooses a face (the sketch belongs to the body and knows the outline of the face).
    pub face: Option<(BodyId, u32)>,
}

/// The point under the pointer and the planes that can be chosen there.
#[derive(Clone)]
pub struct Hover {
    pub point: DVec3,
    pub anchor: Option<(CurveId, CurveEnd)>,
    pub props: Vec<Prop>,
    /// The face under the pointer (D175): the wheel keeps its proposal while the pointer moves over the same face.
    pub face: Option<(BodyId, u32)>,
}

/// The free plane that is being turned.
pub struct FreeEdit {
    pub plane: PlaneDef,
    pub anchor: Option<(CurveId, CurveEnd)>,
    pub step: f64,
    /// A ring is being dragged: which one (0 = round X, 1 = round Y, 2 = round Z), the parameter where the drag began, the plane then.
    drag: Option<(usize, f64, PlaneDef)>,
    fields: [String; 3],
    key: [f64; 3],
}

#[derive(Default)]
pub struct PlaneAt {
    pub hover: Option<Hover>,
    /// The last point the pointer was at (the button "Free plane" takes the plane there).
    pub last: Option<Hover>,
    pub choice: usize,
    wheel: f32,
    /// When the wheel last moved to another proposal: one notch of some wheels comes as two events (the press and the release of the wheel button, up to about
    /// 0.2 s apart when the frames are slow), and they make one step; so at most four proposals a second.
    stepped: Option<std::time::Instant>,
    /// The frames since that step: when the frames are slow (a software drawing), the second event of a notch comes after a frame or two but later than the time.
    frames_since_step: u32,
    pub free: Option<FreeEdit>,
}

fn props_for(kinds: &[(&'static str, PlaneDef)], point: DVec3, free_from: Option<PlaneDef>) -> Vec<Prop> {
    let mut v: Vec<Prop> = kinds
        .iter()
        .map(|(n, p)| Prop {
            name: n,
            plane: *p,
            kind: None,
            free: false,
            face: None,
        })
        .collect();
    for (name, base) in [
        ("Plane parallel to XY", PlaneDef::base()),
        ("Plane parallel to XZ", PlaneDef::xz()),
        ("Plane parallel to YZ", PlaneDef::yz()),
    ] {
        v.push(Prop {
            name,
            plane: PlaneDef {
                origin: point,
                ..base
            },
            kind: None,
            free: false,
            face: None,
        });
    }
    v.push(Prop {
        name: "Free plane",
        plane: PlaneDef {
            origin: point,
            ..free_from.unwrap_or(PlaneDef::base())
        },
        kind: None,
        free: true,
        face: None,
    });
    v
}

/// The proposals without a plane that an earlier one already gives (the plane of a top face is the plane parallel to XY through its centre).
fn without_repeats(props: Vec<Prop>) -> Vec<Prop> {
    let mut out: Vec<Prop> = Vec::new();
    for p in props {
        let same = |q: &Prop| {
            !p.free
                && !q.free
                && p.plane.normal.dot(q.plane.normal).abs() > 1.0 - 1e-9
                && (p.plane.origin - q.plane.origin).dot(q.plane.normal).abs() < 1e-6
        };
        if !out.iter().any(same) {
            out.push(p);
        }
    }
    out
}

/// The circle through the points (the boundary of a round face): its centre and radius, when they all lie on one within 1 % of the radius.
fn circle_through(points: &[DVec3], n: DVec3) -> Option<(DVec3, f64)> {
    let a = *points.first()?;
    let b = *points
        .iter()
        .max_by(|p, q| (**p - a).length().total_cmp(&(**q - a).length()))?;
    let ab = (b - a).normalize_or_zero();
    let c = *points.iter().max_by(|p, q| {
        (**p - a)
            .cross(ab)
            .length()
            .total_cmp(&(**q - a).cross(ab).length())
    })?;
    let (u, v) = (b - a, c - a);
    let w = u.cross(v);
    if w.length() < 1e-9 || w.normalize().dot(n.normalize()).abs() < 0.999 {
        return None;
    }
    let centre =
        a + (w.cross(u) * v.length_squared() + v.cross(w) * u.length_squared()) / (2.0 * w.length_squared());
    let r = (a - centre).length();
    points
        .iter()
        .all(|p| ((*p - centre).length() - r).abs() < 0.01 * r)
        .then_some((centre, r))
}

/// The circle (or arc) a polyline lies on: its centre and the axis, when all its points are on one circle.
fn circle_of(points: &[Vec3]) -> Option<(DVec3, DVec3)> {
    if points.len() < 6 {
        return None;
    }
    // (on a closed circle the last point is the first one: take three points a third apart)
    let n = points.len();
    let closed = (points[0] - points[n - 1]).length() < 1e-4 * (points[0] - points[n / 2]).length().max(1e-6);
    let (a, b, c) = if closed {
        (
            points[0].as_dvec3(),
            points[n / 3].as_dvec3(),
            points[2 * n / 3].as_dvec3(),
        )
    } else {
        (
            points[0].as_dvec3(),
            points[n / 2].as_dvec3(),
            points[n - 1].as_dvec3(),
        )
    };
    let (ab, ac) = (b - a, c - a);
    let n = ab.cross(ac);
    if n.length() < 1e-9 {
        return None;
    }
    let centre = a
        + (n.cross(ab) * ac.length_squared() + ac.cross(n) * ab.length_squared())
            / (2.0 * n.length_squared());
    let r = (a - centre).length();
    let axis = n.normalize();
    let ok = points.iter().all(|p| {
        ((p.as_dvec3() - centre).length() - r).abs() < 0.02 * r
            && (p.as_dvec3() - centre).dot(axis).abs() < 0.02 * r
    });
    ok.then_some((centre, axis))
}

impl App {
    /// Starts the tool.
    pub(super) fn begin_plane_at(&mut self) {
        if !self.idle() {
            return;
        }
        self.cancel_pull();
        self.plane_move = None;
        self.plane_pick = false;
        self.quick_tool = None;
        self.plane_at = Some(PlaneAt::default());
        self.set_status(
            "Sketch plane: point at the end of a curve, a vertex, the centre of a round edge or a point of an edge; the wheel changes the plane, a click chooses it",
            false,
        );
        self.layers_changed = true;
    }

    /// The Free plane at a point: the rings to turn it.
    fn begin_free_plane(&mut self, h: &Hover, prop: &Prop) {
        if let Some(pa) = self.plane_at.as_mut() {
            pa.free = Some(FreeEdit {
                plane: prop.plane,
                anchor: h.anchor,
                step: 1.0,
                drag: None,
                fields: Default::default(),
                key: [f64::NAN; 3],
            });
        }
        self.set_status(
            "Free plane: drag a ring to turn the plane (the step is in the panel), type the angles, Enter chooses it, Esc cancels",
            false,
        );
        self.layers_changed = true;
    }

    /// The small panel of the tool: what it does, and the button that turns on the Free plane without the wheel.
    pub(super) fn plane_at_panel(&mut self, ctx: &egui::Context, rect: Rect) {
        let Some(pa) = &self.plane_at else { return };
        if pa.free.is_some() {
            return;
        }
        let last = pa.last.clone();
        let mut free = false;
        let mut cancel = false;
        let mut docks = std::mem::take(&mut self.docks);
        docks.panel(
            ctx,
            "plane_at",
            Pos2::new(rect.max.x - 250.0, rect.min.y + 10.0),
            None,
            230.0,
            &tr("Sketch plane"),
            false,
            |ui| {
                ui.label(tr(
                    "Point at the end of a curve, a vertex, the centre of a round edge or a point of an edge. Turn the wheel to switch the proposed planes; the last one is the Free plane.",
                ));
                ui.add_space(4.0);
                if ui
                    .add_enabled(last.is_some(), egui::Button::new(tr("Free plane")))
                    .on_hover_text(tr("Turns the Free plane on at the last point, without the wheel"))
                    .clicked()
                {
                    free = true;
                }
                if ui.button(tr("Cancel")).clicked() {
                    cancel = true;
                }
            },
        );
        self.docks = docks;
        if free {
            if let Some(h) = last {
                if let Some(prop) = h.props.iter().find(|p| p.free).cloned() {
                    self.begin_free_plane(&h, &prop);
                }
            }
        }
        if cancel {
            self.end_plane_at();
            self.set_status("Cancelled", false);
        }
    }

    pub(super) fn end_plane_at(&mut self) {
        if self.plane_at.take().is_some() {
            self.layers_changed = true;
        }
    }

    /// The point under the pointer (screen position) and what can be chosen there.
    pub(super) fn plane_hover_at(&self, p: Pos2, rect: Rect) -> Option<Hover> {
        let dist = |q: Vec3| self.project(q, rect).map(|s| s.distance(p));
        // 1. the ends of the curves
        let mut best: Option<(f32, Hover)> = None;
        for c in self.doc.curves().iter().filter(|c| c.visible) {
            for end in [CurveEnd::Start, CurveEnd::End] {
                let pts = self.curve_points(c.id);
                let q = match end {
                    CurveEnd::Start => pts.first(),
                    CurveEnd::End => pts.last(),
                };
                let Some(q) = q else { continue };
                let Some(d) = dist(*q).filter(|d| *d < REACH_END) else {
                    continue;
                };
                if best.as_ref().is_some_and(|(b, _)| *b <= d) {
                    continue;
                }
                let Ok(frame) = EndFrame::of(&c.def, end) else {
                    continue;
                };
                let props: Vec<Prop> = frame
                    .proposals(PlaneDef::base())
                    .into_iter()
                    .filter_map(|k| {
                        let plane = frame.plane(&k)?;
                        Some(Prop {
                            name: k.name(),
                            plane,
                            free: matches!(k, PlaneKind::Free { .. }),
                            kind: Some(k),
                            face: None,
                        })
                    })
                    .collect();
                best = Some((
                    d,
                    Hover {
                        point: frame.point,
                        anchor: Some((c.id, end)),
                        props,
                        face: None,
                    },
                ));
            }
        }
        if let Some((_, h)) = best {
            return Some(h);
        }
        // 2. vertices, centres of round edges and points of edges of the bodies
        let mut vertex: Option<(f32, DVec3, Option<DVec3>)> = None;
        let mut centre: Option<(f32, DVec3, DVec3)> = None;
        let mut on_edge: Option<(f32, DVec3, DVec3)> = None;
        for m in self.meshes.iter() {
            if !self.doc.body(m.id).is_some_and(|b| b.visible) {
                continue;
            }
            for e in &m.mesh.edges {
                let pts = &e.points;
                if pts.len() < 2 {
                    continue;
                }
                // a round edge: the tangent at a point of it is square to the radius there (the chords of the mesh are not), so the plane square to it goes through
                // the axis exactly (D175)
                let round = circle_of(pts).map(|(c, axis)| {
                    let r = (pts[0].as_dvec3() - c).length();
                    (self.onto_round_axis(c, axis, 1e-3 * r.max(1.0)), axis)
                });
                let tangent_at = |q: DVec3, chord: DVec3| match round {
                    Some((c, axis)) => {
                        let t = axis.cross(q - c).normalize_or_zero();
                        if t.dot(chord) < 0.0 {
                            -t
                        } else {
                            t
                        }
                    }
                    None => chord,
                };
                for (i, end) in [(0usize, pts[0]), (pts.len() - 1, pts[pts.len() - 1])] {
                    if let Some(d) = dist(end).filter(|d| *d < REACH_POINT) {
                        if vertex.as_ref().is_none_or(|v| d < v.0) {
                            let nb = if i == 0 { pts[1] } else { pts[pts.len() - 2] };
                            let t = tangent_at(end.as_dvec3(), (end - nb).as_dvec3().normalize_or_zero());
                            vertex = Some((d, end.as_dvec3(), (t.length() > 0.5).then_some(t)));
                        }
                    }
                }
                if let Some((c, axis)) = circle_of(pts) {
                    if let Some(d) = dist(c.as_vec3()).filter(|d| *d < REACH_POINT) {
                        if centre.as_ref().is_none_or(|v| d < v.0) {
                            centre = Some((d, c, axis));
                        }
                    }
                }
                for w in pts.windows(2) {
                    let (Some(a), Some(b)) = (self.project(w[0], rect), self.project(w[1], rect)) else {
                        continue;
                    };
                    let ab = b - a;
                    let t = if ab.length_sq() > 1e-6 {
                        ((p - a).dot(ab) / ab.length_sq()).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let d = (a + ab * t).distance(p);
                    if d < REACH_EDGE && on_edge.as_ref().is_none_or(|v| d < v.0) {
                        let q = w[0] + (w[1] - w[0]) * t;
                        let chord = (w[1] - w[0]).as_dvec3().normalize_or_zero();
                        on_edge = Some((d, q.as_dvec3(), tangent_at(q.as_dvec3(), chord)));
                    }
                }
            }
        }
        // the proposals keep the point as their origin while the pointer is there (the preview and the rings of the free plane turn about it); the sketch gets the origin
        // and the axes of the rule of every sketch plane when it starts (`start_sketch_on`, D175)
        let tangent_plane = |t: DVec3, o: DVec3| PlaneDef {
            origin: o,
            ..PlaneDef::through(o, t)
        };
        if let Some((_, o, t)) = vertex {
            let mut first = Vec::new();
            if let Some(t) = t {
                first.push(("Plane square to the edge", tangent_plane(t, o)));
            }
            return Some(Hover {
                point: o,
                anchor: None,
                props: props_for(&first, o, None),
                face: None,
            });
        }
        // a centre hidden behind a body is not offered (the bottom of a cylinder seen from above); one that lies in the flat face under the pointer gives way to the
        // face, whose proposals hold the plane of the round edge and more (D175)
        let centre = centre.filter(|(_, c, _)| {
            if self.point_hidden(c.as_vec3()) {
                return false;
            }
            !self.hovered_face().is_some_and(|(b, f)| {
                self.entry(b)
                    .and_then(|e| e.faces.get(f as usize).copied())
                    .is_some_and(|m| {
                        m.kind == FaceKind::Plane && (*c - m.origin).dot(m.normal.normalize()).abs() < 1e-3
                    })
            })
        });
        if let Some((_, c, axis)) = centre {
            let c = self.onto_round_axis(c, axis, 1e-3 + 1e-3 * self.camera.distance as f64);
            let plane = PlaneDef {
                origin: c,
                ..PlaneDef::through(c, axis)
            };
            return Some(Hover {
                point: c,
                anchor: None,
                props: props_for(&[("Plane of the round edge", plane)], c, None),
                face: None,
            });
        }
        if let Some((_, o, t)) = on_edge {
            let first: Vec<(&'static str, PlaneDef)> = if t.length() > 0.5 {
                vec![("Plane square to the edge", tangent_plane(t, o))]
            } else {
                Vec::new()
            };
            return Some(Hover {
                point: o,
                anchor: None,
                props: props_for(&first, o, None),
                face: None,
            });
        }
        // 3. a face (D175)
        self.plane_face_hover(p, rect)
    }

    /// The point of the axis of a flat face (the line square to it through the centre of its round outline, else through its centre) and the planes there: the plane of
    /// the face, the two planes square to it through the axis (the first one along the main axis nearest to the face, the other one turned by 90 degrees), the planes
    /// parallel to the base planes, the free plane. On a cylindrical face: the plane through its axis and the point under the pointer, the tangent plane and the plane
    /// square to the axis there, the free plane. On another round face: the tangent plane and the free plane.
    fn plane_face_hover(&self, p: Pos2, rect: Rect) -> Option<Hover> {
        let (b, f) = self.hovered_face()?;
        if !self.doc.body(b).is_some_and(|x| x.visible) && self.doc.mesh(b).is_none() {
            return None;
        }
        let entry = self.entry(b)?;
        let meta = *entry.faces.get(f as usize)?;
        let face_prop = |name: &'static str, plane: PlaneDef| Prop {
            name,
            plane,
            kind: None,
            free: false,
            face: None,
        };
        if meta.kind == FaceKind::Plane {
            let n = meta.normal.normalize();
            let a = self.face_axis_point(b, f, &meta);
            let x = PlaneDef::first_axis(n);
            let first = vec![
                (
                    "Plane of the face",
                    PlaneDef {
                        origin: a,
                        ..PlaneDef::from_face(a, n)
                    },
                ),
                (
                    "Plane square to the face through its axis",
                    PlaneDef {
                        origin: a,
                        ..PlaneDef::through(a, n.cross(x))
                    },
                ),
                (
                    "Plane square to the face through its axis, turned by 90 degrees",
                    PlaneDef {
                        origin: a,
                        ..PlaneDef::through(a, x)
                    },
                ),
            ];
            let mut props = props_for(&first, a, None);
            props[0].face = Some((b, f));
            return Some(Hover {
                point: a,
                anchor: None,
                props: without_repeats(props),
                face: Some((b, f)),
            });
        }
        let aspect = rect.width() / rect.height().max(1.0);
        let (o, d) = self.camera.ray(Self::ndc(p, rect), aspect);
        let (pt, normal) = self.ray_face_hit(b, f, o, d)?;
        let mut props = Vec::new();
        if meta.kind == FaceKind::Cylinder {
            let ax = meta.normal.normalize();
            let rel = pt - meta.origin;
            let radial = (rel - ax * ax.dot(rel)).normalize_or_zero();
            if radial.length() > 0.5 {
                props.push(face_prop(
                    "Plane through the axis of the face and the point",
                    PlaneDef {
                        origin: pt,
                        ..PlaneDef::through(pt, ax.cross(radial))
                    },
                ));
                props.push(face_prop(
                    "Plane tangent to the face",
                    PlaneDef {
                        origin: pt,
                        ..PlaneDef::from_face(pt, if radial.dot(normal) < 0.0 { -radial } else { radial })
                    },
                ));
                props.push(face_prop(
                    "Plane square to the axis of the face",
                    PlaneDef {
                        origin: pt,
                        ..PlaneDef::through(pt, ax)
                    },
                ));
            }
        }
        if props.is_empty() {
            props.push(face_prop(
                "Plane tangent to the face",
                PlaneDef {
                    origin: pt,
                    ..PlaneDef::from_face(pt, normal)
                },
            ));
        }
        props.push(Prop {
            name: "Free plane",
            plane: PlaneDef {
                origin: pt,
                ..PlaneDef::base()
            },
            kind: None,
            free: true,
            face: None,
        });
        Some(Hover {
            point: pt,
            anchor: None,
            props,
            face: Some((b, f)),
        })
    }

    /// The point where the axis of the flat face `f` of `b` meets it: the centre of its round outline (exact when a round face of the bodies has that axis), else
    /// the centre of the face.
    fn face_axis_point(&self, b: BodyId, f: u32, meta: &crate::worker::FaceMeta) -> DVec3 {
        let n = meta.normal.normalize();
        let on_face = |q: DVec3| q - n * (q - meta.origin).dot(n);
        if let Some(e) = self.entry(b) {
            let (segs, corners) = rolidium_render::face_boundary(&e.mesh, f);
            if corners.is_empty() && !segs.is_empty() {
                let pts: Vec<DVec3> = segs.iter().map(|(a, _)| a.as_dvec3()).collect();
                if let Some((c, r)) = circle_through(&pts, n) {
                    return on_face(self.onto_round_axis(c, n, 1e-3 * r.max(1.0)));
                }
                // a ring (the end of a tube): its outer circle
                let far = pts
                    .iter()
                    .map(|p| (*p - meta.centroid.as_dvec3()).length())
                    .fold(0.0, f64::max);
                let outer: Vec<DVec3> = pts
                    .iter()
                    .copied()
                    .filter(|p| (*p - meta.centroid.as_dvec3()).length() > 0.9 * far)
                    .collect();
                if let Some((c, r)) = circle_through(&outer, n) {
                    return on_face(self.onto_round_axis(c, n, 1e-3 * r.max(1.0)));
                }
            }
        }
        // the centre of the area of its triangles
        let centre = self.entry(b).and_then(|e| {
            let m = &e.mesh;
            let (mut area, mut c) = (0.0f64, DVec3::ZERO);
            for (t, tri) in m.indices.as_chunks::<3>().0.iter().enumerate() {
                if m.tri_face.get(t) != Some(&f) {
                    continue;
                }
                let [p0, p1, p2] = [0, 1, 2].map(|k| m.positions[tri[k] as usize].as_dvec3());
                let a = (p1 - p0).cross(p2 - p0).length() * 0.5;
                area += a;
                c += (p0 + p1 + p2) / 3.0 * a;
            }
            (area > 1e-12).then(|| c / area)
        });
        on_face(centre.unwrap_or(meta.centroid.as_dvec3()))
    }

    /// `c` moved onto the exact axis of a round face (a cylinder or a cone) of a visible body when that axis is parallel to `n` and passes within `tol` of `c` (the
    /// centre of a circle fitted to the single precision points of the mesh is a little off).
    pub(super) fn onto_round_axis(&self, c: DVec3, n: DVec3, tol: f64) -> DVec3 {
        let n = n.normalize();
        let mut best: Option<(f64, DVec3)> = None;
        for m in self.meshes.iter() {
            for meta in m.faces.iter() {
                if !matches!(meta.kind, FaceKind::Cylinder | FaceKind::Cone) {
                    continue;
                }
                let ax = meta.normal.normalize();
                if ax.dot(n).abs() < 1.0 - 1e-9 {
                    continue;
                }
                let q = meta.origin + ax * ax.dot(c - meta.origin);
                let d = (q - c).length();
                if d < tol && best.is_none_or(|x| d < x.0) {
                    best = Some((d, q));
                }
            }
        }
        best.map_or(c, |x| x.1)
    }

    /// The pointer, the wheel and the clicks while the tool is active.
    pub(super) fn plane_at_input(
        &mut self,
        resp: &egui::Response,
        pointer: Option<Pos2>,
        rect: Rect,
        scroll: f32,
    ) {
        let ctx = resp.ctx.clone();
        if self.plane_at.as_ref().is_some_and(|p| p.free.is_some()) {
            self.plane_free_input(resp, pointer, rect);
            return;
        }
        let hover = match (resp.hovered(), pointer) {
            (true, Some(p)) => self.plane_hover_at(p, rect),
            _ => None,
        };
        let Some(pa) = &mut self.plane_at else { return };
        // a new point starts again with the first proposal
        let same = match (&pa.hover, &hover) {
            (Some(a), Some(b)) => {
                ((a.point - b.point).length() < 1e-9 || (a.face.is_some() && a.face == b.face))
                    && a.props.len() == b.props.len()
            }
            (None, None) => true,
            _ => false,
        };
        if !same {
            pa.choice = 0;
            pa.wheel = 0.0;
        }
        pa.hover = hover;
        if pa.hover.is_some() {
            pa.last = pa.hover.clone();
        }
        let mut status = None;
        if let Some(h) = &pa.hover {
            let n = h.props.len();
            pa.wheel += scroll;
            // one step per notch of the wheel; what is left over does not carry into the next notch
            pa.frames_since_step = pa.frames_since_step.saturating_add(1);
            if pa.frames_since_step <= 6 {
                // the frames after a step are drawn even when nothing else moves, so that the window of six frames passes (at 60 frames a second in 0.1 s)
                ctx.request_repaint();
            }
            if pa
                .stepped
                .is_some_and(|t| t.elapsed().as_secs_f32() < 0.25 || pa.frames_since_step <= 6)
            {
                pa.wheel = 0.0;
            }
            if pa.wheel.abs() >= WHEEL_STEP {
                pa.stepped = Some(std::time::Instant::now());
                pa.frames_since_step = 0;
            }
            if pa.wheel >= WHEEL_STEP {
                pa.wheel = 0.0;
                pa.choice = (pa.choice + n - 1) % n;
            } else if pa.wheel <= -WHEEL_STEP {
                pa.wheel = 0.0;
                pa.choice = (pa.choice + 1) % n;
            }
            pa.choice = pa.choice.min(n - 1);
            status = Some(h.props[pa.choice].name);
        }
        if let Some(name) = status {
            self.set_status_quiet(trf(
                "Sketch plane: {}. Turn the wheel to switch the proposals, the last one is the Free plane; a click chooses",
                &[tr(name)],
            ));
        }
        let click = resp.clicked_by(PointerButton::Primary);
        if click {
            let chosen = self
                .plane_at
                .as_ref()
                .and_then(|p| p.hover.as_ref().map(|h| (h.clone(), p.choice)));
            if let Some((h, i)) = chosen {
                let prop = h.props[i.min(h.props.len() - 1)].clone();
                if prop.free {
                    self.begin_free_plane(&h, &prop);
                } else if let Some((b, f)) = prop.face {
                    // the plane of a flat face: as K takes a selected face (the sketch belongs to the body, snaps to its outline, continues a sketch there)
                    self.end_plane_at();
                    self.selection = vec![(b, f)];
                    self.enter_sketch_on(PlaneDef::base());
                } else {
                    self.start_sketch_on(prop.plane, h.anchor.map(|(c, e)| (c, e, prop.kind.clone())));
                }
            }
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.end_plane_at();
            self.set_status("Cancelled", false);
        }
    }

    /// The three rings of the free plane: 360 points of the ring round the world axis `k` (0 = X, 1 = Y, 2 = Z) about `c`, radius `r`.
    fn free_ring(c: DVec3, r: f64, k: usize) -> Vec<DVec3> {
        (0..360)
            .map(|i| {
                let a = (i as f64).to_radians();
                let (s, co) = (a.sin() * r, a.cos() * r);
                c + match k {
                    0 => DVec3::new(0.0, co, s),
                    1 => DVec3::new(co, 0.0, s),
                    _ => DVec3::new(co, s, 0.0),
                }
            })
            .collect()
    }

    /// The ring nearest to the pointer, the parameter (degrees) of the point of it nearest to the pointer, and the distance (pixels).
    fn free_nearest(
        &self,
        c: DVec3,
        r: f64,
        rect: Rect,
        p: Pos2,
        only: Option<usize>,
    ) -> Option<(usize, f64, f32)> {
        let mut best: Option<(usize, f64, f32)> = None;
        for k in (0..3).filter(|k| only.is_none_or(|o| o == *k)) {
            for (i, q) in Self::free_ring(c, r, k).iter().enumerate() {
                if let Some(s) = self.project(q.as_vec3(), rect) {
                    let d = s.distance(p);
                    if best.is_none_or(|b| d < b.2) {
                        best = Some((k, i as f64, d));
                    }
                }
            }
        }
        best
    }

    fn ring_radius(&self) -> f64 {
        (self.camera.distance * 0.16) as f64
    }

    fn plane_free_input(&mut self, resp: &egui::Response, pointer: Option<Pos2>, rect: Rect) {
        let ctx = resp.ctx.clone();
        let r = self.ring_radius();
        let Some(fe) = self.plane_at.as_ref().and_then(|p| p.free.as_ref()) else {
            return;
        };
        let c = fe.plane.origin;
        if resp.drag_started_by(PointerButton::Primary) {
            if let Some(p) = pointer {
                if let Some((k, t, d)) = self.free_nearest(c, r, rect, p, None) {
                    if d < 14.0 {
                        let fe = self.plane_at.as_mut().unwrap().free.as_mut().unwrap();
                        fe.drag = Some((k, t, fe.plane));
                    }
                }
            }
        }
        let drag = self.plane_at.as_ref().unwrap().free.as_ref().unwrap().drag;
        if let (Some((k, t0, start)), Some(p), true) =
            (drag, pointer, resp.dragged_by(PointerButton::Primary))
        {
            if let Some((_, t, _)) = self.free_nearest(c, r, rect, p, Some(k)) {
                let mut delta = t - t0;
                if delta > 180.0 {
                    delta -= 360.0;
                } else if delta < -180.0 {
                    delta += 360.0;
                }
                let fe = self.plane_at.as_mut().unwrap().free.as_mut().unwrap();
                let axis = [DVec3::X, DVec3::Y, DVec3::Z][k];
                fe.plane = turned(&start, axis, in_steps(delta, fe.step));
                self.layers_changed = true;
            }
        }
        if resp.drag_stopped() {
            if let Some(fe) = self.plane_at.as_mut().and_then(|p| p.free.as_mut()) {
                fe.drag = None;
            }
        }
        if ctx.input(|i| i.key_pressed(Key::Enter)) {
            self.confirm_free();
        } else if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.end_plane_at();
            self.set_status("Cancelled", false);
        }
    }

    fn confirm_free(&mut self) {
        let Some(fe) = self.plane_at.as_ref().and_then(|p| p.free.as_ref()) else {
            return;
        };
        let plane = fe.plane;
        let anchor = fe.anchor.map(|(c, e)| {
            (
                c,
                e,
                Some(PlaneKind::Free {
                    normal: plane.normal,
                    x_dir: plane.x_dir,
                }),
            )
        });
        self.start_sketch_on(plane, anchor);
    }

    /// A new sketch on `plane` (the empty sketch that is open moves to it); laid on the end of a curve when `anchor` says so.
    pub(super) fn start_sketch_on(
        &mut self,
        plane: PlaneDef,
        anchor: Option<(CurveId, CurveEnd, Option<PlaneKind>)>,
    ) {
        self.end_plane_at();
        self.cancel_pull();
        self.plane_pick = false;
        self.selection.clear();
        let anchor =
            anchor.and_then(|(curve, end, kind)| kind.map(|plane| SketchAnchor { curve, end, plane }));
        // the origin and the axes of every sketch plane (D175): the world origin projected onto it, the main axes where they lie in it; a sketch on the end of a curve
        // keeps its point as the origin, as it follows the end (its profile is swept from there)
        let plane = if anchor.is_none() {
            plane.canonical()
        } else {
            plane
        };
        // a visible sketch already lies in the plane: the drawing continues in it (D171); a sketch on the end of a curve is always a new one
        let existing = if anchor.is_none() {
            self.sketch_to_continue(&plane, None)
        } else {
            None
        };
        let (plane, body) = existing
            .and_then(|id| self.doc.sketch(id))
            .map_or((plane, None), |s| (s.plane, s.target));
        let mut sm = SketchMode::new(plane, body, existing);
        sm.anchor = anchor;
        self.quick_tool = None;
        self.shapes_cancel();
        self.sk = Some(sm);
        self.turn_to_sketch();
        self.layers_changed = true;
        self.set_status("Sketch on the chosen plane", false);
        if let Some(id) = existing {
            self.join_plane_sketches(id);
        }
    }

    /// The panel of the free plane: the angles to XY, XZ and YZ (typed numbers are taken with Enter), the step of the turning, the buttons.
    pub(super) fn plane_free_panel(&mut self, ctx: &egui::Context, rect: Rect) {
        let Some(fe) = self.plane_at.as_ref().and_then(|p| p.free.as_ref()) else {
            return;
        };
        let angles = angles_to_base(&fe.plane);
        let mut step = fe.step;
        let mut fields = fe.fields.clone();
        let mut key = fe.key;
        if key.iter().zip(angles).any(|(a, b)| !(a - b).abs().lt(&1e-9)) {
            key = angles;
            fields = angles.map(|a| format!("{a:.1}"));
        }
        let (mut ok, mut cancel) = (false, false);
        let mut typed: Option<(usize, f64)> = None;
        let mut docks = std::mem::take(&mut self.docks);
        docks.panel(
            ctx,
            "plane_free",
            Pos2::new(rect.max.x - 250.0, rect.min.y + 10.0),
            None,
            220.0,
            &tr("Free plane"),
            false,
            |ui| {
                ui.label(tr(
                    "Drag a ring to turn the plane, one step at a time. Type the angles to the base planes if you know them. Enter chooses the plane, Esc cancels.",
                ));
                ui.horizontal(|ui| {
                    ui.label(tr("Step"));
                    for s in [1.0, 5.0, 10.0, 15.0] {
                        ui.selectable_value(&mut step, s, format!("{s}°"));
                    }
                });
                for (i, name) in ["XY", "XZ", "YZ"].into_iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(trf("Angle to {}", &[name.to_string()]));
                        let r = ui.add(egui::TextEdit::singleline(&mut fields[i]).desired_width(52.0));
                        ui.label("°");
                        if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                            if let Some(v) = parse_num(&fields[i]) {
                                typed = Some((i, v));
                            }
                        }
                    });
                }
                ui.horizontal(|ui| {
                    if ui.button(tr("Choose")).clicked() {
                        ok = true;
                    }
                    if ui.button(tr("Cancel")).clicked() {
                        cancel = true;
                    }
                });
            },
        );
        self.docks = docks;
        if let Some(fe) = self.plane_at.as_mut().and_then(|p| p.free.as_mut()) {
            fe.step = step;
            fe.fields = fields;
            fe.key = key;
            if let Some((i, v)) = typed {
                fe.plane = with_angle_to_base(&fe.plane, i, v.clamp(0.0, 90.0));
                fe.key = [f64::NAN; 3];
                self.layers_changed = true;
            }
        }
        if ok {
            self.confirm_free();
        }
        if cancel {
            self.end_plane_at();
            self.set_status("Cancelled", false);
        }
    }

    /// The preview of the plane under the pointer (a sheet with its outline and the point) and the rings of the free plane.
    pub(super) fn plane_at_paint(&self, ui: &egui::Ui, rect: Rect) {
        let Some(pa) = &self.plane_at else { return };
        let painter = ui.painter().with_clip_rect(rect);
        let col = crate::theme::rgb(255, 190, 60);
        let sheet = |plane: &PlaneDef, half: f64, alpha: u8| {
            let (u, v) = (plane.x_dir, plane.y_dir());
            let corners: Option<Vec<Pos2>> = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
                .iter()
                .map(|(a, b)| self.project((plane.origin + u * a * half + v * b * half).as_vec3(), rect))
                .collect();
            if let Some(c) = corners {
                painter.add(egui::Shape::convex_polygon(
                    c,
                    Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), alpha),
                    Stroke::new(1.5, col),
                ));
            }
        };
        let half = (self.camera.distance * 0.2) as f64;
        if let Some(fe) = &pa.free {
            sheet(&fe.plane, half, 50);
            let r = self.ring_radius();
            for (k, colour) in [
                (0, crate::theme::rgb(255, 90, 90)),
                (1, crate::theme::rgb(90, 220, 110)),
                (2, crate::theme::rgb(100, 150, 255)),
            ] {
                let pts: Vec<Pos2> = Self::free_ring(fe.plane.origin, r, k)
                    .iter()
                    .filter_map(|q| self.project(q.as_vec3(), rect))
                    .collect();
                let thick = fe.drag.is_some_and(|d| d.0 == k);
                painter.add(egui::Shape::closed_line(
                    pts,
                    Stroke::new(if thick { 4.0 } else { 2.5 }, colour),
                ));
            }
            if let Some(c) = self.project(fe.plane.origin.as_vec3(), rect) {
                painter.circle_filled(c, 4.0, col);
            }
            return;
        }
        if let Some(h) = &pa.hover {
            let prop = &h.props[pa.choice.min(h.props.len() - 1)];
            sheet(&prop.plane, half, 55);
            if let Some(c) = self.project(h.point.as_vec3(), rect) {
                painter.circle_filled(c, 5.0, col);
                crate::viewlabel::text(
                    &painter,
                    c + Vec2::new(10.0, -10.0),
                    egui::Align2::LEFT_BOTTOM,
                    format!(
                        "{} ({}/{})",
                        tr(prop.name),
                        pa.choice.min(h.props.len() - 1) + 1,
                        h.props.len()
                    ),
                    egui::FontId::proportional(14.0),
                    col,
                );
            }
        }
    }

    /// The ends of the curves, the start green and the end orange, when a path is being chosen, the tool Sketch plane is active or a curve is selected.
    pub(super) fn paint_curve_ends(&self, ui: &egui::Ui, rect: Rect) {
        let active = self.tool == Tool::Sweep || self.plane_at.is_some();
        let painter = ui.painter().with_clip_rect(rect);
        let (start_col, end_col) = (crate::theme::rgb(70, 215, 110), crate::theme::rgb(255, 125, 50));
        for c in self.doc.curves().iter().filter(|c| c.visible) {
            if !(active || self.curve_sel == Some(c.id)) {
                continue;
            }
            let pts = self.curve_points(c.id);
            for (q, col, label) in [
                (pts.first(), start_col, tr("start")),
                (pts.last(), end_col, tr("end")),
            ] {
                let Some(s) = q.and_then(|q| self.project(*q, rect)) else {
                    continue;
                };
                painter.circle_filled(s, 6.0, col);
                painter.circle_stroke(s, 8.0, Stroke::new(1.5, col));
                crate::viewlabel::text(
                    &painter,
                    s + Vec2::new(11.0, -9.0),
                    egui::Align2::LEFT_BOTTOM,
                    label,
                    egui::FontId::proportional(12.0),
                    col,
                );
            }
        }
    }
}

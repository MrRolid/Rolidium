// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Interaction state of the sketch mode: tools, in-progress drawing with dimension fields, snapping.

use rolidium_doc::rolidium_sketch::edgedims::{EdgeDims, EdgeSnap};
use rolidium_doc::rolidium_sketch::{DVec2, Entity, PlaneDef, SnapKind};
use rolidium_doc::{BodyId, SketchId};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SkTool {
    None,
    Line,
    /// An auxiliary (dash-dotted) axis: drawn as a line, makes no shape.
    Axis,
    Rect,
    Circle,
    Arc,
}

/// The two numbers a person types over the live distances.
#[derive(Default, Clone, Debug, PartialEq)]
pub struct EdgeEdit {
    /// Typing has started (Tab was pressed or a digit typed): the fields are shown as fields.
    pub on: bool,
    pub text: [String; 2],
    pub active: usize,
}

impl EdgeEdit {
    pub fn clear(&mut self) {
        *self = EdgeEdit::default();
    }

    /// Tab: starts the typing in the first field, then goes from one field to the other.
    pub fn tab(&mut self) {
        if self.on {
            self.active = 1 - self.active;
        } else {
            self.on = true;
            self.active = 0;
        }
    }

    /// A typed character; `false` when it is not a part of a number.
    pub fn type_char(&mut self, ch: char) -> bool {
        let ch = if ch == ',' { '.' } else { ch };
        if !(ch.is_ascii_digit() || ch == '.') {
            return false;
        }
        self.on = true;
        let f = &mut self.text[self.active];
        if ch == '.' && f.contains('.') {
            return true;
        }
        f.push(ch);
        true
    }

    pub fn backspace(&mut self) -> bool {
        if !self.on {
            return false;
        }
        self.text[self.active].pop();
        true
    }

    /// The typed distances (`None`: not typed).
    pub fn values(&self) -> (Option<f64>, Option<f64>) {
        let v = |s: &str| {
            s.trim()
                .parse::<f64>()
                .ok()
                .filter(|x| x.is_finite() && *x >= 0.0)
        };
        (v(&self.text[0]), v(&self.text[1]))
    }

    pub fn any_typed(&self) -> bool {
        let (a, b) = self.values();
        a.is_some() || b.is_some()
    }
}

pub struct Field {
    pub label: &'static str,
    pub text: String,
}

pub struct Drawing {
    pub start: DVec2,
    pub fields: Vec<Field>,
    pub active: usize,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SnapLabel {
    Endpoint,
    Midpoint,
    Center,
    FaceVertex,
    FaceEdge,
    Grid,
    Free,
    /// Points of 3D features, projected into the plane.
    Vertex3D,
    Mid3D,
    Center3D,
    Edge3D,
    Intersection,
    Alignment,
    Extension,
    Parallel,
    Perpendicular,
    Symmetric,
    Tangent,
    EqualDistance,
    EdgeMiddle,
    Quadrant,
    /// The nearest point of a curve of the sketch.
    OnCurve,
    /// The exact centre of a round edge of a body (D178).
    EdgeCentre,
    /// The radius of a round edge whose axis passes through the centre of the circle (D178).
    EdgeRadius,
}

impl SnapLabel {
    pub fn text(self) -> &'static str {
        match self {
            SnapLabel::Endpoint => "endpoint",
            SnapLabel::Midpoint => "midpoint",
            SnapLabel::Center => "center",
            SnapLabel::FaceVertex => "face vertex",
            SnapLabel::FaceEdge => "on face edge",
            SnapLabel::Grid => "grid",
            SnapLabel::Free => "",
            SnapLabel::Vertex3D => "vertex (3D)",
            SnapLabel::Mid3D => "edge midpoint (3D)",
            SnapLabel::Center3D => "circle centre (3D)",
            SnapLabel::Edge3D => "on edge (3D)",
            SnapLabel::Intersection => "intersection",
            SnapLabel::Alignment => "aligned",
            SnapLabel::Extension => "extension",
            SnapLabel::Parallel => "parallel",
            SnapLabel::Perpendicular => "perpendicular",
            SnapLabel::Symmetric => "symmetric",
            SnapLabel::Tangent => "tangent",
            SnapLabel::EqualDistance => "equal distance",
            SnapLabel::EdgeMiddle => "edge middle",
            SnapLabel::Quadrant => "quadrant",
            SnapLabel::OnCurve => "on curve",
            // in the style of the other labels (lower case, D178)
            SnapLabel::EdgeCentre => "center",
            SnapLabel::EdgeRadius => "edge radius",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Snap {
    pub pos: DVec2,
    pub label: SnapLabel,
    pub horizontal: bool,
    pub vertical: bool,
}

/// Typed distances (in the sketch axes) from the reference point to the point being placed.
pub struct Place {
    pub fields: [String; 2],
    pub active: usize,
}

pub struct SketchMode {
    pub plane: PlaneDef,
    /// The plane before the offset was applied, and the offset (mm) along its normal.
    pub base_plane: PlaneDef,
    pub offset: f64,
    pub offset_text: String,
    pub body: Option<BodyId>,
    pub sketch: Option<SketchId>,
    pub tool: SkTool,
    pub drawing: Option<Drawing>,
    /// Boundary of the face being drawn on, in sketch coordinates.
    pub outline: Vec<(DVec2, DVec2)>,
    pub corners: Vec<DVec2>,
    pub snap: Option<Snap>,
    /// Dotted guide lines of the current snap and the real 3D point it was projected from.
    pub guides: Vec<(DVec2, DVec2)>,
    pub real3d: Option<glam::Vec3>,
    /// Weakly drawn helper points (mirrored copies).
    pub helpers: Vec<DVec2>,
    /// Reference of the distance fields shown while placing a point, and the typed distances.
    pub ref_point: Option<DVec2>,
    pub place: Option<Place>,
    /// Arc tool: the end point once it has been placed (the next click gives the point on the arc).
    pub arc_end: Option<DVec2>,
    /// Point the camera centres on when the view is turned to the sketch.
    pub focus: glam::Vec3,
    /// The end of a curve the sketch is laid on (the sketch made from it remembers it).
    pub anchor: Option<rolidium_doc::SketchAnchor>,
    /// The straight edges of the face the sketch is on (pairs of points of the plane): the live distances of a circle are measured to them.
    pub straight: Vec<(DVec2, DVec2)>,
    /// The distances typed over the live ones while a circle is placed, and the live ones at the snapped point.
    pub edge_edit: EdgeEdit,
    pub edge_dims: Option<EdgeDims>,
    /// The sketch was started from the 3D view by choosing a drawing tool first: the view is not turned, and Esc leaves it.
    pub quick: bool,
    pub edge_snap: Option<EdgeSnap>,
    /// What the circle that is being drawn is inside (a closed shape of straight walls, or a circle), found once for its centre: the centre it was found
    /// for and the answer.
    pub container: Option<(DVec2, Option<rolidium_doc::rolidium_sketch::multi::Container>)>,
    /// The right button made copies: the container and the number of pieces (round a circle; for a closed shape the copies are in its corners).
    pub multi: Option<Multi>,
    /// The field "Pieces" next to the diameter (inside a circle): it is being typed into, and what has been typed.
    pub pieces_edit: bool,
    pub pieces_text: String,
}

/// The copies of the circle that is being drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct Multi {
    pub container: rolidium_doc::rolidium_sketch::multi::Container,
    /// The number of pieces round a circle (2 to 10); not used for the corners of a shape.
    pub n: usize,
}

/// The snap of a point that is dragged (a handle of a shape): the end points, middles, centres and quadrants, then the crossing of two curves, then the nearest point of a
/// curve, the same order as for drawing. `None` when nothing is within 12 pixels (`mm_per_px` converts).
pub fn curve_snap(
    raw: DVec2,
    mm_per_px: f64,
    points: &[(DVec2, SnapKind)],
    curves: &[crate::snapcurves::Curve],
) -> Option<(DVec2, SnapLabel)> {
    let r_pt = 12.0 * mm_per_px;
    let mut best: Option<(f64, DVec2, SnapLabel)> = None;
    fn consider(best: &mut Option<(f64, DVec2, SnapLabel)>, r: f64, raw: DVec2, p: DVec2, l: SnapLabel) {
        let d = p.distance(raw);
        if d <= r && best.is_none_or(|(bd, _, _)| d < bd) {
            *best = Some((d, p, l));
        }
    }
    for (p, k) in points {
        let l = match k {
            SnapKind::Endpoint => SnapLabel::Endpoint,
            SnapKind::Midpoint => SnapLabel::Midpoint,
            SnapKind::Center => SnapLabel::Center,
            SnapKind::EdgeCentre => SnapLabel::EdgeCentre,
        };
        consider(&mut best, r_pt, raw, *p, l);
    }
    let near: Vec<&crate::snapcurves::Curve> =
        curves.iter().filter(|c| c.distance(raw) <= 3.0 * r_pt).collect();
    for c in &near {
        for q in c.quadrants() {
            consider(&mut best, r_pt, raw, q, SnapLabel::Quadrant);
        }
    }
    if let Some((_, p, l)) = best {
        return Some((p, l));
    }
    for (i, a) in near.iter().enumerate() {
        for b in near.iter().skip(i + 1) {
            for p in crate::snapcurves::intersections(a, b) {
                consider(&mut best, r_pt, raw, p, SnapLabel::Intersection);
            }
        }
    }
    if let Some((_, p, l)) = best {
        return Some((p, l));
    }
    for c in &near {
        consider(&mut best, r_pt, raw, c.nearest(raw), SnapLabel::OnCurve);
    }
    best.map(|(_, p, l)| (p, l))
}

fn closest_on_segment(a: DVec2, b: DVec2, p: DVec2) -> DVec2 {
    let d = b - a;
    let l2 = d.length_squared();
    if l2 < 1e-18 {
        return a;
    }
    a + d * ((p - a).dot(d) / l2).clamp(0.0, 1.0)
}

fn parse(f: &Field) -> Option<f64> {
    f.text.trim().parse::<f64>().ok().filter(|v| v.is_finite())
}

impl SketchMode {
    pub fn new(plane: PlaneDef, body: Option<BodyId>, sketch: Option<SketchId>) -> Self {
        SketchMode {
            plane,
            base_plane: plane,
            offset: 0.0,
            offset_text: "0".into(),
            body,
            sketch,
            tool: SkTool::None,
            drawing: None,
            outline: Vec::new(),
            corners: Vec::new(),
            snap: None,
            guides: Vec::new(),
            real3d: None,
            helpers: Vec::new(),
            ref_point: None,
            place: None,
            arc_end: None,
            focus: plane.origin.as_vec3(),
            anchor: None,
            straight: Vec::new(),
            edge_edit: EdgeEdit::default(),
            edge_dims: None,
            edge_snap: None,
            quick: false,
            container: None,
            multi: None,
            pieces_edit: false,
            pieces_text: String::new(),
        }
    }

    /// Moves the sketch plane along its normal (only meaningful while nothing is drawn on it).
    pub fn set_offset(&mut self, offset: f64) {
        self.offset = offset;
        self.plane = PlaneDef {
            origin: self.base_plane.origin + self.base_plane.normal.normalize() * offset,
            ..self.base_plane
        };
        self.focus = self.plane.origin.as_vec3();
    }

    pub fn set_tool(&mut self, t: SkTool) {
        self.tool = t;
        self.drawing = None;
        self.multi = None;
        self.pieces_edit = false;
        self.pieces_text.clear();
        self.edge_edit.clear();
    }

    /// Whether the live distances to the edges are shown and can be typed over (a circle is being placed).
    pub fn edge_typing(&self) -> bool {
        self.tool == SkTool::Circle && self.drawing.is_none() && self.edge_dims.is_some()
    }

    pub fn begin(&mut self, start: DVec2) {
        self.edge_edit.clear();
        self.multi = None;
        self.container = None;
        self.pieces_edit = false;
        self.pieces_text.clear();
        let labels: &[&'static str] = match self.tool {
            SkTool::Line | SkTool::Axis => &["Length", "Angle"],
            SkTool::Rect => &["Width", "Height"],
            SkTool::Circle => &["Diameter"],
            SkTool::Arc => &["Radius"],
            SkTool::None => return,
        };
        self.arc_end = None;
        self.drawing = Some(Drawing {
            start,
            fields: labels
                .iter()
                .map(|l| Field {
                    label: l,
                    text: String::new(),
                })
                .collect(),
            active: 0,
        });
    }

    /// Snapping of a raw plane position. `mm_per_px` converts the pixel radii; `grid` is the minor grid step.
    #[cfg(test)]
    pub fn compute_snap(&self, raw: DVec2, mm_per_px: f64, grid: f64, points: &[(DVec2, SnapKind)]) -> Snap {
        self.compute_snap_ex(raw, mm_per_px, grid, points, &[], false)
    }

    /// The snap of `raw`. The order of what wins: the end points, the middles, the centres and the quadrants (the nearest of them), then the crossing of two curves, then
    /// the foot of the perpendicular and the point of tangency seen from the last point, then the nearest point of a curve (and of the edges of the face), then the
    /// guides and the grid. `curves` are the lines, arcs and circles of the sketch; `off` (the Shift key) turns all of it off.
    pub fn compute_snap_ex(
        &self,
        raw: DVec2,
        mm_per_px: f64,
        grid: f64,
        points: &[(DVec2, SnapKind)],
        curves: &[crate::snapcurves::Curve],
        off: bool,
    ) -> Snap {
        if off {
            return Snap {
                pos: raw,
                label: SnapLabel::Free,
                horizontal: false,
                vertical: false,
            };
        }
        let r_pt = 12.0 * mm_per_px;
        let mut best: Option<(f64, DVec2, SnapLabel)> = None;
        let mut consider = |d: f64, p: DVec2, l: SnapLabel| {
            if d <= r_pt && best.is_none_or(|(bd, _, _)| d < bd) {
                best = Some((d, p, l));
            }
        };
        for (p, k) in points {
            let l = match k {
                SnapKind::Endpoint => SnapLabel::Endpoint,
                SnapKind::Midpoint => SnapLabel::Midpoint,
                SnapKind::Center => SnapLabel::Center,
                SnapKind::EdgeCentre => SnapLabel::EdgeCentre,
            };
            consider(p.distance(raw), *p, l);
        }
        for c in &self.corners {
            consider(c.distance(raw), *c, SnapLabel::FaceVertex);
        }
        // the curves that pass near the pointer: only they can give a quadrant, a crossing or a nearest point there
        let near: Vec<&crate::snapcurves::Curve> =
            curves.iter().filter(|c| c.distance(raw) <= 3.0 * r_pt).collect();
        for c in &near {
            for q in c.quadrants() {
                consider(q.distance(raw), q, SnapLabel::Quadrant);
            }
        }
        if let Some((_, p, l)) = best {
            return Snap {
                pos: p,
                label: l,
                horizontal: false,
                vertical: false,
            };
        }
        // the crossing of two curves
        let mut cross: Option<(f64, DVec2)> = None;
        for (i, a) in near.iter().enumerate() {
            for b in near.iter().skip(i + 1) {
                for p in crate::snapcurves::intersections(a, b) {
                    let d = p.distance(raw);
                    if d <= r_pt && cross.is_none_or(|(bd, _)| d < bd) {
                        cross = Some((d, p));
                    }
                }
            }
        }
        if let Some((_, p)) = cross {
            return Snap {
                pos: p,
                label: SnapLabel::Intersection,
                horizontal: false,
                vertical: false,
            };
        }
        // from the last point: the foot of the perpendicular and the point of tangency
        if let Some(d) = &self.drawing {
            let mut from_last: Option<(f64, DVec2, SnapLabel)> = None;
            for c in &near {
                for (p, l) in c
                    .feet_from(d.start)
                    .into_iter()
                    .map(|p| (p, SnapLabel::Perpendicular))
                    .chain(
                        c.tangent_points_from(d.start)
                            .into_iter()
                            .map(|p| (p, SnapLabel::Tangent)),
                    )
                {
                    let dist = p.distance(raw);
                    if dist <= r_pt
                        && p.distance(d.start) > 1e-9
                        && from_last.is_none_or(|(bd, _, _)| dist < bd)
                    {
                        from_last = Some((dist, p, l));
                    }
                }
            }
            if let Some((_, p, l)) = from_last {
                return Snap {
                    pos: p,
                    label: l,
                    horizontal: false,
                    vertical: false,
                };
            }
        }
        let mut edge: Option<(f64, DVec2)> = None;
        // a point of a curve of the sketch (after the edges of the face below: whichever is nearer)
        let mut on_curve: Option<(f64, DVec2)> = None;
        for c in &near {
            let q = c.nearest(raw);
            let d = q.distance(raw);
            if d <= r_pt && on_curve.is_none_or(|(bd, _)| d < bd) {
                on_curve = Some((d, q));
            }
        }
        for (a, b) in &self.outline {
            let q = closest_on_segment(*a, *b, raw);
            let d = q.distance(raw);
            if d <= r_pt && edge.is_none_or(|(bd, _)| d < bd) {
                edge = Some((d, q));
            }
        }
        match (edge, on_curve) {
            (Some((de, p)), Some((dc, q))) => {
                let (pos, label) = if dc < de {
                    (q, SnapLabel::OnCurve)
                } else {
                    (p, SnapLabel::FaceEdge)
                };
                return Snap {
                    pos,
                    label,
                    horizontal: false,
                    vertical: false,
                };
            }
            (Some((_, p)), None) => {
                return Snap {
                    pos: p,
                    label: SnapLabel::FaceEdge,
                    horizontal: false,
                    vertical: false,
                };
            }
            (None, Some((_, q))) => {
                return Snap {
                    pos: q,
                    label: SnapLabel::OnCurve,
                    horizontal: false,
                    vertical: false,
                };
            }
            (None, None) => {}
        }
        let mut pos = raw;
        let (mut h, mut v) = (false, false);
        if let Some(d) = &self.drawing {
            if (raw.y - d.start.y).abs() <= 6.0 * mm_per_px {
                pos.y = d.start.y;
                h = true;
            }
            if (raw.x - d.start.x).abs() <= 6.0 * mm_per_px {
                pos.x = d.start.x;
                v = true;
            }
        }
        let grid_on_screen = grid / mm_per_px;
        let mut label = SnapLabel::Free;
        if grid_on_screen >= 4.0 {
            if !v {
                pos.x = (pos.x / grid).round() * grid;
            }
            if !h {
                pos.y = (pos.y / grid).round() * grid;
            }
            label = SnapLabel::Grid;
        }
        Snap {
            pos,
            label,
            horizontal: h,
            vertical: v,
        }
    }

    /// The entity the current drawing would create, from the mouse position and the typed values.
    pub fn effective(&self, mouse: DVec2) -> Option<Entity> {
        let d = self.drawing.as_ref()?;
        let delta = mouse - d.start;
        let f = |i: usize| d.fields.get(i).and_then(parse);
        match self.tool {
            SkTool::Line | SkTool::Axis => {
                let len = f(0).map(f64::abs).unwrap_or(delta.length());
                let ang = f(1)
                    .map(f64::to_radians)
                    .unwrap_or_else(|| delta.y.atan2(delta.x));
                let (a, b) = (d.start, d.start + DVec2::new(ang.cos(), ang.sin()) * len);
                Some(if self.tool == SkTool::Axis {
                    Entity::Axis { a, b }
                } else {
                    Entity::Line { a, b }
                })
            }
            SkTool::Rect => {
                let sign = |v: f64| if v < 0.0 { -1.0 } else { 1.0 };
                let dim = |typed: Option<f64>, mouse: f64| match typed {
                    Some(t) => sign(mouse) * t.abs() * sign(t),
                    None => mouse,
                };
                Some(Entity::Rect {
                    a: d.start,
                    b: d.start + DVec2::new(dim(f(0), delta.x), dim(f(1), delta.y)),
                })
            }
            SkTool::Circle => Some(Entity::Circle {
                center: d.start,
                radius: f(0).map(|v| v.abs() / 2.0).unwrap_or(delta.length()),
            }),
            SkTool::Arc => match self.arc_end {
                None => Some(Entity::Line { a: d.start, b: mouse }),
                Some(end) => match f(0).map(f64::abs) {
                    Some(r) => Entity::arc_chord_radius(d.start, end, r, mouse),
                    None => Entity::arc_through(d.start, mouse, end),
                },
            },
            SkTool::None => None,
        }
    }

    /// Live values shown next to the cursor: (label, text, typed).
    pub fn field_texts(&self, mouse: DVec2) -> Vec<(&'static str, String, bool)> {
        let Some(d) = &self.drawing else { return Vec::new() };
        if self.tool == SkTool::Arc && self.arc_end.is_none() {
            return Vec::new();
        }
        let live: Vec<f64> = match self.effective(mouse) {
            Some(Entity::Line { a, b } | Entity::Axis { a, b }) => {
                vec![a.distance(b), (b - a).to_angle().to_degrees()]
            }
            Some(Entity::Rect { a, b }) => vec![(b.x - a.x).abs(), (b.y - a.y).abs()],
            Some(Entity::Circle { radius, .. }) => vec![radius * 2.0],
            Some(Entity::Arc { radius, .. }) if self.arc_end.is_some() => vec![radius],
            Some(Entity::Arc { .. }) => vec![],
            None => vec![],
        };
        d.fields
            .iter()
            .enumerate()
            .map(|(i, f)| {
                if f.text.is_empty() {
                    (
                        f.label,
                        crate::i18n::num(live.get(i).copied().unwrap_or(0.0), 2),
                        false,
                    )
                } else {
                    (f.label, f.text.clone(), true)
                }
            })
            .collect()
    }

    pub fn type_char(&mut self, ch: char) {
        let ch = if ch == ',' { '.' } else { ch };
        if self.edge_typing() && self.edge_edit.type_char(ch) {
            return;
        }
        if self.drawing.is_none() {
            if let Some(p) = &mut self.place {
                if ch.is_ascii_digit() || ch == '.' || ch == '-' {
                    let f = &mut p.fields[p.active];
                    if (ch == '-' && !f.is_empty()) || (ch == '.' && f.contains('.')) {
                        return;
                    }
                    f.push(ch);
                }
            }
            return;
        }
        if self.pieces_edit {
            if ch.is_ascii_digit() && self.pieces_text.len() < 3 {
                self.pieces_text.push(ch);
                self.apply_pieces();
            }
            return;
        }
        let Some(d) = &mut self.drawing else { return };
        if !(ch.is_ascii_digit() || ch == '.' || ch == '-') {
            return;
        }
        let f = &mut d.fields[d.active];
        if ch == '-' && !f.text.is_empty() {
            return;
        }
        if ch == '.' && f.text.contains('.') {
            return;
        }
        f.text.push(ch);
    }

    /// Where the typed distances from the reference put the point (the sign follows the mouse if not typed).
    pub fn place_target(&self, mouse: DVec2) -> Option<DVec2> {
        let (r, p) = (self.ref_point?, self.place.as_ref()?);
        let num = |i: usize, side: f64| -> Option<f64> {
            let t = p.fields[i].trim();
            if t.is_empty() {
                None
            } else {
                t.parse::<f64>().ok().map(|v| {
                    if t.starts_with('-') {
                        v
                    } else {
                        v.abs() * if side < 0.0 { -1.0 } else { 1.0 }
                    }
                })
            }
        };
        let d = mouse - r;
        Some(DVec2::new(
            num(0, d.x).map_or(mouse.x, |v| r.x + v),
            num(1, d.y).map_or(mouse.y, |v| r.y + v),
        ))
    }

    pub fn backspace(&mut self) {
        if self.edge_typing() && self.edge_edit.backspace() {
            return;
        }
        if let (None, Some(p)) = (&self.drawing, &mut self.place) {
            p.fields[p.active].pop();
        }
        if self.pieces_edit {
            self.pieces_text.pop();
            self.apply_pieces();
            return;
        }
        if let Some(d) = &mut self.drawing {
            d.fields[d.active].text.pop();
        }
    }

    /// The most pieces round a circle (the right button, or typed).
    pub const MAX_PIECES: usize = 100;

    /// Whether the circle that is drawn is inside a circle, so that the field of the number of pieces exists.
    pub fn pieces_available(&self) -> bool {
        self.tool == SkTool::Circle
            && self.drawing.is_some()
            && matches!(
                self.container.as_ref().and_then(|(_, c)| c.as_ref()),
                Some(rolidium_doc::rolidium_sketch::multi::Container::Circle(..))
            )
    }

    /// The number of pieces now (1: only the circle itself).
    pub fn pieces(&self) -> usize {
        self.multi.as_ref().map_or(1, |m| m.n)
    }

    /// Takes the typed number as the number of pieces.
    fn apply_pieces(&mut self) {
        let Some(c) = self
            .container
            .as_ref()
            .and_then(|(_, c)| c.clone())
            .filter(|c| matches!(c, rolidium_doc::rolidium_sketch::multi::Container::Circle(..)))
        else {
            return;
        };
        let n = self
            .pieces_text
            .parse::<usize>()
            .unwrap_or(1)
            .clamp(1, Self::MAX_PIECES);
        self.multi = (n > 1).then_some(Multi { container: c, n });
    }

    pub fn tab(&mut self) {
        if self.edge_typing() {
            self.edge_edit.tab();
            return;
        }
        // inside a circle the Tab goes from the diameter to the number of pieces and back
        if self.pieces_available() {
            self.pieces_edit = !self.pieces_edit;
            // the field shows the number now; what is typed replaces it
            self.pieces_text.clear();
            return;
        }
        if self.drawing.is_none() && self.tool != SkTool::None {
            match &mut self.place {
                None => {
                    self.place = Some(Place {
                        fields: [String::new(), String::new()],
                        active: 0,
                    });
                }
                Some(p) => p.active = 1 - p.active,
            }
            return;
        }
        if let Some(d) = &mut self.drawing {
            d.active = (d.active + 1) % d.fields.len();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mode(tool: SkTool) -> SketchMode {
        let mut m = SketchMode::new(PlaneDef::base(), None, None);
        m.set_tool(tool);
        m.begin(DVec2::new(10.0, 10.0));
        m
    }

    #[test]
    fn curves_give_crossings_quadrants_nearest_points_and_perpendiculars_in_this_order() {
        use crate::snapcurves::Curve;
        let m = mode(SkTool::Line);
        let l1 = Curve::Seg(DVec2::new(0.0, 0.0), DVec2::new(100.0, 100.0));
        let l2 = Curve::Seg(DVec2::new(0.0, 100.0), DVec2::new(100.0, 0.0));
        let circ = Curve::Arc {
            c: DVec2::new(50.0, 50.0),
            r: 20.0,
            start: 0.0,
            sweep: std::f64::consts::TAU,
        };
        // near the crossing of the two lines
        let s = m.compute_snap_ex(DVec2::new(50.3, 50.2), 0.1, 1.0, &[], &[l1, l2], false);
        assert_eq!(s.label, SnapLabel::Intersection);
        assert!(s.pos.distance(DVec2::new(50.0, 50.0)) < 1e-9);
        // a quadrant of the circle wins over the crossing of the circle with a line that is not nearer
        let s = m.compute_snap_ex(DVec2::new(70.2, 50.1), 0.1, 1.0, &[], &[l1, circ], false);
        assert_eq!(s.label, SnapLabel::Quadrant);
        // on a line, away from everything: the nearest point of the curve
        let s = m.compute_snap_ex(DVec2::new(20.0, 20.5), 0.1, 1.0, &[], &[l1], false);
        assert_eq!(s.label, SnapLabel::OnCurve);
        assert!((s.pos.x - s.pos.y).abs() < 1e-9);
        // an end point wins over a crossing at the same place
        let s = m.compute_snap_ex(
            DVec2::new(0.2, 0.1),
            0.1,
            1.0,
            &[(DVec2::ZERO, SnapKind::Endpoint)],
            &[l1, l2],
            false,
        );
        assert_eq!(s.label, SnapLabel::Endpoint);
        // Shift: nothing
        let s = m.compute_snap_ex(DVec2::new(50.3, 50.2), 0.1, 1.0, &[], &[l1, l2], true);
        assert_eq!(s.label, SnapLabel::Free);
        assert_eq!(s.pos, DVec2::new(50.3, 50.2));
    }

    #[test]
    fn from_the_last_point_the_foot_of_the_perpendicular_and_the_tangent_are_offered() {
        use crate::snapcurves::Curve;
        let m = mode(SkTool::Line); // the line is started at (10, 10)
        let wall = Curve::Seg(DVec2::new(-50.0, 40.0), DVec2::new(100.0, 40.0));
        let s = m.compute_snap_ex(DVec2::new(10.3, 40.0), 0.1, 1.0, &[], &[wall], false);
        assert_eq!(s.label, SnapLabel::Perpendicular);
        assert!(s.pos.distance(DVec2::new(10.0, 40.0)) < 1e-9);
        let circ = Curve::Arc {
            c: DVec2::new(60.0, 10.0),
            r: 10.0,
            start: 0.0,
            sweep: std::f64::consts::TAU,
        };
        let t = circ.tangent_points_from(DVec2::new(10.0, 10.0));
        let s = m.compute_snap_ex(t[0] + DVec2::new(0.1, 0.0), 0.1, 1.0, &[], &[circ], false);
        assert_eq!(s.label, SnapLabel::Tangent);
    }

    #[test]
    fn typed_line_length_keeps_mouse_direction() {
        let mut m = mode(SkTool::Line);
        for c in "25".chars() {
            m.type_char(c);
        }
        let e = m.effective(DVec2::new(10.0, 50.0)).unwrap();
        match e {
            Entity::Line { a, b } => {
                assert!((b - a).length() - 25.0 < 1e-9);
                assert!((b.x - 10.0).abs() < 1e-9 && (b.y - 35.0).abs() < 1e-9);
            }
            _ => panic!(),
        }
        m.tab();
        for c in "90".chars() {
            m.type_char(c);
        }
        assert!(
            matches!(m.effective(DVec2::new(99.0, 10.0)), Some(Entity::Line { b, .. }) if (b.x - 10.0).abs() < 1e-9 && (b.y - 35.0).abs() < 1e-9)
        );
    }

    #[test]
    fn rect_and_circle_fields() {
        let mut m = mode(SkTool::Rect);
        m.type_char('3');
        m.type_char('0');
        m.tab();
        m.type_char('2');
        m.type_char('0');
        match m.effective(DVec2::new(0.0, 0.0)).unwrap() {
            // mouse is down-left of the start, typed sizes keep that direction
            Entity::Rect { a, b } => assert_eq!((b - a), DVec2::new(-30.0, -20.0)),
            _ => panic!(),
        }
        let mut c = mode(SkTool::Circle);
        c.type_char('1');
        c.type_char('0');
        assert!(
            matches!(c.effective(DVec2::new(11.0, 10.0)), Some(Entity::Circle { radius, .. }) if (radius - 5.0).abs() < 1e-12)
        );
    }

    #[test]
    fn snapping_priorities() {
        let m = mode(SkTool::Line);
        let pts = [(DVec2::new(30.0, 30.0), SnapKind::Endpoint)];
        // near an endpoint: endpoint wins over grid
        let s = m.compute_snap(DVec2::new(30.4, 29.8), 0.1, 10.0, &pts);
        assert_eq!(s.label, SnapLabel::Endpoint);
        assert_eq!(s.pos, DVec2::new(30.0, 30.0));
        // horizontal to the start point
        let s = m.compute_snap(DVec2::new(47.3, 10.2), 0.1, 10.0, &[]);
        assert!(s.horizontal && (s.pos.y - 10.0).abs() < 1e-12);
        // grid
        let s = m.compute_snap(DVec2::new(61.9, 80.3), 0.1, 10.0, &[]);
        assert_eq!(s.label, SnapLabel::Grid);
        assert_eq!(s.pos, DVec2::new(60.0, 80.0));
        // far from everything with a tiny grid: free
        let s = m.compute_snap(DVec2::new(61.9, 80.3), 1.0, 1.0, &[]);
        assert_eq!(s.label, SnapLabel::Free);
    }

    #[test]
    fn typed_distances_to_the_edges() {
        let mut e = EdgeEdit::default();
        assert!(!e.any_typed() && e.values() == (None, None));
        // digits start the typing in the first field, Tab goes to the second, a second point is ignored
        assert!(e.type_char('5'));
        assert!(e.type_char('.'));
        assert!(e.type_char(','));
        assert!(e.type_char('5'));
        e.tab();
        assert!(e.type_char('7'));
        assert!(!e.type_char('x') && !e.type_char('-'));
        assert_eq!(e.values(), (Some(5.5), Some(7.0)));
        assert!(e.backspace());
        assert_eq!(e.values(), (Some(5.5), None));
        e.tab();
        assert_eq!(e.active, 0);
        e.clear();
        assert!(!e.on && !e.any_typed());
        // a circle is placed: the keys belong to the distances only while the live distances are shown
        let mut m = mode(SkTool::Circle);
        assert!(!m.edge_typing());
        m.type_char('5');
        assert!(
            !m.edge_edit.any_typed(),
            "without live distances the digits go to the old fields"
        );
    }
}

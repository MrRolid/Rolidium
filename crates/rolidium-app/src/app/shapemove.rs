// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Moving and turning shapes of a sketch (D168). A shape of several pieces (an ellipse, a wing profile, a spline, an offset outline) is one shape: a click takes
//! all its pieces, a drag on it moves it whole. Several selected shapes (Ctrl+click, a rectangle) are dragged together; a rectangle alone is dragged by its middle.
//! The place snaps to the grid and to the points of the other shapes (Shift: free). The arrow keys move the selection by a step of the grid; the tool Move (M)
//! in a sketch has the fields dX, dY and the angle about a point. Each move is one command (one Undo); the regions are found again, bodies stay as they are.

use super::shapedrag::ShapeHandle;
use super::*;
use rolidium_doc::rolidium_sketch::EntityId;

/// A drag of whole shapes.
pub struct ShapesMove {
    pub sketch: SketchId,
    /// The pieces of the shapes that move, with their places before.
    pub olds: Vec<(EntityId, Entity)>,
    pub plane: PlaneDef,
    /// Where the pointer took hold (in the plane) and the point of the shapes nearest to it (the one that snaps).
    pub grab: DVec2,
    pub anchor: DVec2,
    pub delta: DVec2,
    pub grid: f64,
    /// The points of the other shapes in the plane.
    pub points: Vec<DVec2>,
    /// The point the anchor snapped to.
    pub snapped: Option<DVec2>,
}

/// The fields of the tool Move in a sketch.
#[derive(Default)]
pub struct SketchMoveUi {
    pub on: bool,
    pub dx: String,
    pub dy: String,
    pub angle: String,
    pub px: String,
    pub py: String,
    pub error: Option<String>,
}

fn num(t: &str) -> Option<f64> {
    let t = t.trim().replace(',', ".");
    if t.is_empty() {
        return Some(0.0);
    }
    t.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// What a press in an open sketch takes hold of (D170).
pub(super) enum PressTarget {
    /// Whole shapes that move; `true`: by the handle or the inside (the middle snaps).
    Move(SketchId, Vec<EntityId>, bool),
    /// A grip that changes the size of a shape of one piece.
    Grip(SketchId, EntityId, super::shapedrag::ShapeHandle),
}

/// Whether the pieces close: every end meets another end.
fn closed_outline(lines: &[Vec<DVec2>]) -> bool {
    let ends: Vec<DVec2> = lines
        .iter()
        .filter(|l| l.len() >= 2)
        .flat_map(|l| [l[0], l[l.len() - 1]])
        .collect();
    if ends.is_empty() {
        return false;
    }
    let size = ends
        .iter()
        .fold(0.0f64, |m, p| m.max(p.abs().max_element()))
        .max(1.0);
    ends.iter().enumerate().all(|(i, p)| {
        ends.iter()
            .enumerate()
            .any(|(j, q)| i != j && p.distance(*q) <= 1e-6 * size)
    })
}

/// The even-odd rule: a ray from `q` along +X crosses the outline an odd number of times.
fn inside(lines: &[Vec<DVec2>], q: DVec2) -> bool {
    let mut odd = false;
    for l in lines {
        for w in l.windows(2) {
            let (a, b) = (w[0], w[1]);
            if (a.y > q.y) != (b.y > q.y) {
                let x = a.x + (q.y - a.y) / (b.y - a.y) * (b.x - a.x);
                if x > q.x {
                    odd = !odd;
                }
            }
        }
    }
    odd
}

/// The shape moved by `d`.
fn moved(e: &Entity, d: DVec2) -> Entity {
    match *e {
        Entity::Line { a, b } => Entity::Line { a: a + d, b: b + d },
        Entity::Axis { a, b } => Entity::Axis { a: a + d, b: b + d },
        Entity::Rect { a, b } => Entity::Rect { a: a + d, b: b + d },
        Entity::Circle { center, radius } => Entity::Circle {
            center: center + d,
            radius,
        },
        Entity::Arc {
            center,
            radius,
            start,
            sweep,
        } => Entity::Arc {
            center: center + d,
            radius,
            start,
            sweep,
        },
    }
}

impl App {
    /// The selected shapes are taken whole: every piece of a shape of several pieces is in the selection (D168).
    pub(super) fn whole_shapes_selected(&mut self) {
        let mut all: Vec<(SketchId, EntityId)> = Vec::new();
        for (s, e) in self.entity_multi.iter().chain(self.entity_sel.iter()) {
            for p in self.doc.sketch(*s).map_or(vec![*e], |k| k.sketch.shape_of(*e)) {
                if !all.contains(&(*s, p)) {
                    all.push((*s, p));
                }
            }
        }
        if all.len() > 1 {
            self.entity_multi = all;
        }
    }

    /// The selected shapes of one sketch (the sketch of the last one): the sketch and all the pieces.
    pub(super) fn selected_shapes(&self) -> Option<(SketchId, Vec<EntityId>)> {
        let (s, _) = self.entity_sel.or_else(|| self.entity_multi.last().copied())?;
        let sk = self.doc.sketch(s)?;
        let ids: Vec<EntityId> = self
            .entity_multi
            .iter()
            .chain(self.entity_sel.iter())
            .filter(|(k, _)| *k == s)
            .map(|(_, e)| *e)
            .collect();
        let whole = sk.sketch.whole_shapes(&ids);
        (!whole.is_empty()).then_some((s, whole))
    }

    /// How many shapes are selected (a shape of several pieces counts once).
    pub(super) fn selected_shape_count(&self) -> usize {
        let mut seen: Vec<(SketchId, EntityId)> = Vec::new();
        let mut n = 0;
        for (s, e) in self.entity_multi.iter().chain(self.entity_sel.iter()) {
            if seen.contains(&(*s, *e)) {
                continue;
            }
            let shape = self.doc.sketch(*s).map_or(vec![*e], |k| k.sketch.shape_of(*e));
            seen.extend(shape.iter().map(|p| (*s, *p)));
            n += 1;
        }
        n
    }

    /// The shapes a drag that starts at `press` moves whole: a shape of several pieces, the selection of several shapes when the press is on one of them, or a
    /// rectangle by its middle. `None`: the drag is the one of the handles (a centre, an end, a corner, a rim, a side).
    fn shapes_move_target(&self, press: Pos2, rect: Rect) -> Option<(SketchId, Vec<EntityId>)> {
        let selected = self.selected_shapes();
        if let Some((s, e, _)) = self.shape_handle_at(press, rect) {
            let sk = self.doc.sketch(s)?;
            let shape = sk.sketch.shape_of(e);
            if let Some((ss, ids)) = &selected {
                if *ss == s && ids.contains(&e) && (shape.len() > 1 || self.selected_shape_count() > 1) {
                    return Some((s, ids.clone()));
                }
            }
            if shape.len() > 1 {
                return Some((s, shape));
            }
        }
        // a rectangle by its middle
        for sk in self.doc.sketches().iter().filter(|s| s.visible) {
            for (id, e) in sk.sketch.entities() {
                if let Entity::Rect { a, b } = *e {
                    let Some(q) = self.project(sk.plane.to_3d((a + b) * 0.5).as_vec3(), rect) else {
                        continue;
                    };
                    if q.distance(press) <= 9.0 {
                        if let Some((ss, ids)) = &selected {
                            if *ss == sk.id && ids.contains(id) {
                                return Some((sk.id, ids.clone()));
                            }
                        }
                        return Some((sk.id, vec![*id]));
                    }
                }
            }
        }
        None
    }

    /// The points of the shapes in the plane of `sketch`, except the pieces `skip`.
    fn shape_points_except(&self, plane: &PlaneDef, sketch: SketchId, skip: &[EntityId]) -> Vec<DVec2> {
        let mut out = Vec::new();
        for s in self
            .doc
            .sketches()
            .iter()
            .filter(|s| s.visible && s.plane.same_plane(plane))
        {
            for (id, e) in s.sketch.entities() {
                if s.id == sketch && skip.contains(id) {
                    continue;
                }
                out.extend(e.snap_points().into_iter().map(|(p, _)| p));
            }
        }
        out
    }

    /// Starts a drag of whole shapes when the press is on one (see `shapes_move_target`); `true`: it started.
    pub(super) fn shapes_move_begin(&mut self, resp: &egui::Response, press: Pos2, rect: Rect) -> bool {
        let Some((s, ids)) = self.shapes_move_target(press, rect) else {
            return false;
        };
        self.shapes_move_start(resp, press, rect, s, ids, false)
    }

    /// The handle of the move of the selected shapes in an open sketch with no drawing tool (D170): the middle of the selection, on the screen.
    pub(super) fn move_handle(&self, rect: Rect) -> Option<(SketchId, Vec<EntityId>, Pos2)> {
        let sm = self.sk.as_ref()?;
        if sm.tool != SkTool::None
            || sm.drawing.is_some()
            || self.shapes_placing()
            || self.trim.on
            || self.spline.on
            || self.helpers_hidden()
        {
            return None;
        }
        let (s, ids) = self.selected_shapes()?;
        let sk = self.doc.sketch(s)?;
        let c = rolidium_cli::shapes_cmd::middle_of(&sk.sketch, &ids);
        let q = self.project(sk.plane.to_3d(c).as_vec3(), rect)?;
        Some((s, ids, q))
    }

    /// The shape whose outline is under the pointer (within 7 points).
    fn outline_at(&self, p: Pos2, rect: Rect) -> Option<(SketchId, EntityId)> {
        self.outline_at_among(p, rect, None)
    }

    /// The same among the pieces `among` of one sketch (all the shapes when `None`).
    fn outline_at_among(
        &self,
        p: Pos2,
        rect: Rect,
        among: Option<&(SketchId, Vec<EntityId>)>,
    ) -> Option<(SketchId, EntityId)> {
        let mut best: Option<(f32, SketchId, EntityId)> = None;
        let mut n = 0;
        for sk in self.doc.sketches().iter().filter(|s| s.visible) {
            if among.is_some_and(|(s, _)| *s != sk.id) {
                continue;
            }
            for (id, e) in sk.sketch.entities() {
                if among.is_some_and(|(_, ids)| !ids.contains(id)) {
                    continue;
                }
                n += 1;
                if n > 3000 {
                    return best.map(|b| (b.1, b.2));
                }
                for pl in e.polylines() {
                    let pts: Vec<Option<Pos2>> = pl
                        .iter()
                        .map(|q| self.project(sk.plane.to_3d(*q).as_vec3(), rect))
                        .collect();
                    for w in pts.windows(2) {
                        if let (Some(a), Some(b)) = (w[0], w[1]) {
                            let (d, _) = pick::dist_to_segment(p, a, b);
                            if d <= 7.0 && best.as_ref().is_none_or(|x| d < x.0) {
                                best = Some((d, sk.id, *id));
                            }
                        }
                    }
                }
            }
        }
        best.map(|b| (b.1, b.2))
    }

    /// Whether `press` is inside one of the closed shapes among `ids` (of the sketch `s`).
    fn inside_shapes(&self, s: SketchId, ids: &[EntityId], press: Pos2, rect: Rect) -> bool {
        let Some(sk) = self.doc.sketch(s) else {
            return false;
        };
        let aspect = rect.width() / rect.height().max(1.0);
        let (o, d) = self.camera.ray(Self::ndc(press, rect), aspect);
        let Some((q, _)) = sk.plane.ray_hit(o.as_dvec3(), d.as_dvec3()) else {
            return false;
        };
        let mut done: Vec<EntityId> = Vec::new();
        for id in ids {
            if done.contains(id) {
                continue;
            }
            let shape = sk.sketch.shape_of(*id);
            done.extend(shape.iter().copied());
            let lines: Vec<Vec<DVec2>> = shape
                .iter()
                .filter_map(|i| sk.sketch.entity(*i))
                .flat_map(|e| e.polylines())
                .collect();
            if closed_outline(&lines) && inside(&lines, q) {
                return true;
            }
        }
        false
    }

    /// What a press in an open sketch takes (D170): the handle of the move of the selection, a grip that changes the size of a shape of one piece, the
    /// outline of a shape (the selection when the shape is in it, else that shape) or the inside of a selected closed shape.
    pub(super) fn sketch_press_target(&self, press: Pos2, rect: Rect) -> Option<PressTarget> {
        let handle = self.move_handle(rect);
        if let Some((s, ids, q)) = &handle {
            if q.distance(press) <= 11.0 {
                return Some(PressTarget::Move(*s, ids.clone(), true));
            }
        }
        // a grip of the size, or the centre of a circle or an arc and the middle of a line (they move the shape): the nearer one
        let screen_of = |s: SketchId, q: DVec2| {
            self.doc
                .sketch(s)
                .and_then(|k| self.project(k.plane.to_3d(q).as_vec3(), rect))
                .map_or(f32::MAX, |p| p.distance(press))
        };
        // the grips of the size work only on a selected shape, where they are drawn; a press on a shape that is not selected selects it and moves it
        let selected = self.selected_shapes();
        let in_selection = |s: SketchId, e: EntityId| {
            selected
                .as_ref()
                .is_some_and(|(ss, ids)| *ss == s && ids.contains(&e))
        };
        let grip = self
            .shape_handle_at_ex(press, rect, true)
            .filter(|(s, e, _)| in_selection(*s, *e))
            .map(|(s, e, h)| {
                let d = self
                    .doc
                    .sketch(s)
                    .and_then(|k| k.sketch.entity(e))
                    .map_or(f32::MAX, |en| {
                        super::shapedrag::grip_points(en)
                            .into_iter()
                            .filter(|(g, _)| *g == h)
                            .map(|(_, q)| screen_of(s, q))
                            .fold(f32::MAX, f32::min)
                    });
                (s, e, h, d)
            });
        let centre = self
            .shape_handle_at(press, rect)
            .filter(|(_, _, h)| matches!(h, ShapeHandle::Centre | ShapeHandle::Mid))
            .and_then(|(s, e, h)| {
                let sk = self.doc.sketch(s)?;
                if sk.sketch.shape_of(e).len() > 1 {
                    return None;
                }
                let q = match (*sk.sketch.entity(e)?, h) {
                    (Entity::Circle { center, .. } | Entity::Arc { center, .. }, _) => center,
                    (Entity::Line { a, b } | Entity::Axis { a, b }, _) => (a + b) * 0.5,
                    _ => return None,
                };
                Some((s, e, screen_of(s, q)))
            });
        // the outline of a selected shape comes before the centre of a shape that is not selected (a small circle on the end of a selected ellipse)
        if centre.as_ref().is_some_and(|c| !in_selection(c.0, c.1)) {
            if let (Some((ss, ids)), Some((s, e))) =
                (&selected, self.outline_at_among(press, rect, selected.as_ref()))
            {
                if *ss == s && ids.contains(&e) {
                    let sk = &self.doc.sketch(s)?.sketch;
                    let compound = ids.iter().any(|i| sk.shape_of(*i).len() > 1);
                    return Some(PressTarget::Move(s, ids.clone(), compound));
                }
            }
        }
        match (grip, centre) {
            (Some((s, e, h, dg)), c) if c.is_none_or(|c| dg <= c.2) => {
                return Some(PressTarget::Grip(s, e, h))
            }
            (_, Some((s, e, _))) => {
                let shape = self.doc.sketch(s)?.sketch.shape_of(e);
                return Some(PressTarget::Move(s, shape, true));
            }
            _ => {}
        }
        if let Some((s, e)) = self.outline_at(press, rect) {
            // a shape of several pieces snaps by its middle (its pieces have no points of their own to snap by), the others by their point nearest to the grab
            let sk = &self.doc.sketch(s)?.sketch;
            let compound = |ids: &[EntityId]| ids.iter().any(|i| sk.shape_of(*i).len() > 1);
            if let Some((ss, ids)) = &selected {
                if *ss == s && ids.contains(&e) {
                    return Some(PressTarget::Move(s, ids.clone(), compound(ids)));
                }
            }
            let shape = sk.shape_of(e);
            let by_middle = compound(&shape);
            return Some(PressTarget::Move(s, shape, by_middle));
        }
        if let Some((s, ids)) = &selected {
            if handle.is_some() && self.inside_shapes(*s, ids, press, rect) {
                return Some(PressTarget::Move(*s, ids.clone(), true));
            }
        }
        None
    }

    /// Starts a drag of the shapes `ids`; `by_middle`: the middle of the selection is the point that snaps (else the point of the shapes nearest to the grab).
    pub(super) fn shapes_move_start(
        &mut self,
        resp: &egui::Response,
        press: Pos2,
        rect: Rect,
        s: SketchId,
        ids: Vec<EntityId>,
        by_middle: bool,
    ) -> bool {
        let Some(sk) = self.doc.sketch(s) else {
            return false;
        };
        let plane = sk.plane;
        let aspect = rect.width() / rect.height().max(1.0);
        let (o, d) = self.camera.ray(Self::ndc(press, rect), aspect);
        let Some((grab, _)) = plane.ray_hit(o.as_dvec3(), d.as_dvec3()) else {
            return false;
        };
        let olds: Vec<(EntityId, Entity)> = ids
            .iter()
            .filter_map(|i| sk.sketch.entity(*i).map(|e| (*i, *e)))
            .collect();
        // the point of the shapes nearest to the grab is the one that snaps
        let anchor = if by_middle {
            rolidium_cli::shapes_cmd::middle_of(&sk.sketch, &ids)
        } else {
            olds.iter()
                .flat_map(|(_, e)| e.snap_points().into_iter().map(|(p, _)| p))
                .min_by(|a, b| a.distance(grab).total_cmp(&b.distance(grab)))
                .unwrap_or(grab)
        };
        let points = self.shape_points_except(&plane, s, &ids);
        // the selection is the shapes that move
        self.clear_selection();
        self.entity_multi = ids.iter().map(|i| (s, *i)).collect();
        self.entity_sel = self.entity_multi.last().copied();
        resp.ctx.memory_mut(|m| {
            if let Some(id) = m.focused() {
                m.surrender_focus(id);
            }
        });
        let grid = if self.settings.snap && !resp.ctx.input(|i| i.modifiers.ctrl) {
            self.settings.grid_step
        } else {
            0.0
        };
        self.shapes_move = Some(ShapesMove {
            sketch: s,
            olds,
            plane,
            grab,
            anchor,
            delta: DVec2::ZERO,
            grid,
            points,
            snapped: None,
        });
        self.set_status("Drag the shapes: they snap to the grid and to the points of the other shapes (Shift: freely); Esc cancels", false);
        self.layers_changed = true;
        true
    }

    pub(super) fn shapes_move_drag(&mut self, resp: &egui::Response, pointer: Option<Pos2>, rect: Rect) {
        if self.shapes_move.is_none() {
            return;
        }
        if resp.dragged_by(PointerButton::Primary) {
            if let (Some(p), Some(m)) = (pointer, self.shapes_move.as_ref()) {
                let aspect = rect.width() / rect.height().max(1.0);
                let (o, d) = self.camera.ray(Self::ndc(p, rect), aspect);
                let free = resp.ctx.input(|i| i.modifiers.shift);
                let mpp = self.mm_per_px(&m.plane, m.anchor, rect);
                if let Some((hit, _)) = m.plane.ray_hit(o.as_dvec3(), d.as_dvec3()) {
                    let m = self.shapes_move.as_mut().unwrap();
                    let target = m.anchor + (hit - m.grab);
                    let near = m
                        .points
                        .iter()
                        .copied()
                        .filter(|q| q.distance(target) <= 9.0 * mpp)
                        .min_by(|a, b| a.distance(target).total_cmp(&b.distance(target)));
                    let (to, snapped) = match (free, near) {
                        (true, _) => (target, None),
                        (false, Some(q)) => (q, Some(q)),
                        (false, None) if m.grid > 0.0 => ((target / m.grid).round() * m.grid, None),
                        _ => (target, None),
                    };
                    m.delta = to - m.anchor;
                    m.snapped = snapped;
                }
            }
            self.layers_changed = true;
        }
        if resp.drag_stopped_by(PointerButton::Primary) {
            self.shapes_move_commit();
        }
    }

    pub(super) fn shapes_move_cancel(&mut self) -> bool {
        if self.shapes_move.take().is_some() {
            self.layers_changed = true;
            self.set_status("Cancelled", false);
            return true;
        }
        false
    }

    fn shapes_move_commit(&mut self) {
        let Some(m) = self.shapes_move.take() else { return };
        self.layers_changed = true;
        if m.delta.length() < 1e-12 {
            self.set_status("The shapes stay where they are", false);
            return;
        }
        let ids: Vec<EntityId> = m.olds.iter().map(|(i, _)| *i).collect();
        self.transform_shapes(m.sketch, ids, m.delta, 0.0, DVec2::ZERO);
    }

    /// Moves and turns shapes in one command; the selection follows (the pieces that a turned rectangle becomes).
    pub(super) fn transform_shapes(
        &mut self,
        sketch: SketchId,
        ids: Vec<EntityId>,
        delta: DVec2,
        angle: f64,
        pivot: DVec2,
    ) {
        if !self.idle() {
            return;
        }
        let n = self
            .doc
            .sketch(sketch)
            .map_or(0, |s| s.sketch.copy_shapes(&ids).len());
        match self.doc.apply(Command::TransformEntities {
            sketch,
            entities: ids,
            delta,
            angle,
            pivot,
        }) {
            Ok(c) => {
                self.clear_selection();
                self.entity_multi = c.created_entities.iter().map(|e| (sketch, *e)).collect();
                self.entity_sel = self.entity_multi.last().copied();
                self.layers_changed = true;
                self.set_status(
                    crate::i18n::trf(
                        "{} shapes moved by ({}, {}) mm (Ctrl+Z takes it back)",
                        &[
                            n.to_string(),
                            format!("{:.2}", delta.x),
                            format!("{:.2}", delta.y),
                        ],
                    ),
                    false,
                );
            }
            Err(e) => self.set_status(tr(&e.to_string()), true),
        }
    }

    /// The shapes at the place they are dragged to.
    pub(super) fn shapes_move_layers(&self) -> Vec<PreviewDraw> {
        let Some(m) = &self.shapes_move else {
            return Vec::new();
        };
        let lift = m.plane.normal.normalize() * 0.02;
        let mut lines = Vec::new();
        for (_, e) in &m.olds {
            for pl in moved(e, m.delta).polylines() {
                for w in pl.windows(2) {
                    lines.push((m.plane.to_3d(w[0]) + lift).as_vec3());
                    lines.push((m.plane.to_3d(w[1]) + lift).as_vec3());
                }
            }
        }
        vec![PreviewDraw {
            thick: lines,
            thick_color: [1.0, 0.85, 0.35, 1.0],
            ..Default::default()
        }]
    }

    pub(super) fn shapes_move_paint(&self, ui: &egui::Ui, rect: Rect) {
        // for the window tests: a point on the curve of the last selected shape, where a drag takes it
        if self.probe.is_some() && self.shapes_move.is_none() {
            if let Some((s, e)) = self.entity_sel {
                let grip = self.doc.sketch(s).and_then(|k| {
                    let pl = k.sketch.entity(e)?.polylines().into_iter().next()?;
                    let q = *pl.get(pl.len() / 2)?;
                    self.project(k.plane.to_3d(q).as_vec3(), rect)
                });
                if let Some(g) = grip {
                    self.probe_widget("selected_shape_grip", Rect::from_center_size(g, Vec2::splat(2.0)));
                }
            }
        }
        if self.shapes_move.is_none() && self.shape_drag.is_none() {
            self.move_handle_paint(ui, rect);
        }
        let Some(m) = &self.shapes_move else { return };
        let painter = ui.painter().with_clip_rect(rect);
        let at = m.anchor + m.delta;
        let Some(p) = self.project(m.plane.to_3d(at).as_vec3(), rect) else {
            return;
        };
        let col = crate::theme::rgb(120, 255, 160);
        if m.snapped.is_some() {
            painter.circle_stroke(p, 7.0, Stroke::new(2.0, col));
        }
        crate::viewlabel::text(
            &painter,
            p + Vec2::new(14.0, 10.0),
            egui::Align2::LEFT_TOP,
            format!(
                "dX {}  dY {}",
                crate::i18n::num(m.delta.x, 2),
                crate::i18n::num(m.delta.y, 2)
            ),
            egui::FontId::proportional(13.0),
            col,
        );
    }

    /// The handle of the move in the middle of the selection (a cross with four arrows) and the grips of the size of the selected shapes of one piece (D170).
    fn move_handle_paint(&self, ui: &egui::Ui, rect: Rect) {
        let Some((s, ids, q)) = self.move_handle(rect) else {
            return;
        };
        let painter = ui.painter().with_clip_rect(rect);
        let Some(sk) = self.doc.sketch(s) else { return };
        let grip_col = crate::theme::rgb(255, 215, 90);
        let mut outline_probe: Option<Pos2> = None;
        for id in &ids {
            let Some(e) = sk.sketch.entity(*id) else { continue };
            if outline_probe.is_none() {
                // a point of the outline away from the grips: a quarter into the segment an eighth along it
                if let Some(pl) = e.polylines().into_iter().next() {
                    let k = (pl.len().saturating_sub(1)) / 8;
                    if let (Some(a), Some(b)) = (pl.get(k), pl.get(k + 1)) {
                        outline_probe = self.project(sk.plane.to_3d(a.lerp(*b, 0.25)).as_vec3(), rect);
                    }
                }
            }
            if sk.sketch.shape_of(*id).len() > 1 {
                continue;
            }
            for (_, g) in super::shapedrag::grip_points(e) {
                if let Some(p) = self.project(sk.plane.to_3d(g).as_vec3(), rect) {
                    let r = Rect::from_center_size(p, Vec2::splat(7.0));
                    painter.rect_filled(r, 1.0, Color32::from_black_alpha(200));
                    painter.rect_stroke(r, 1.0, Stroke::new(1.5, grip_col), egui::StrokeKind::Inside);
                }
            }
        }
        let col = crate::theme::rgb(120, 220, 255);
        painter.circle_filled(q, 11.0, Color32::from_black_alpha(170));
        for dir in [Vec2::X, -Vec2::X, Vec2::Y, -Vec2::Y] {
            let tip = q + dir * 10.0;
            painter.line_segment([q, tip - dir * 2.0], Stroke::new(2.0, col));
            let n = Vec2::new(-dir.y, dir.x);
            painter.add(egui::Shape::convex_polygon(
                vec![tip, tip - dir * 4.5 + n * 3.5, tip - dir * 4.5 - n * 3.5],
                col,
                Stroke::NONE,
            ));
        }
        self.probe_widget("shape_move_handle", Rect::from_center_size(q, Vec2::splat(2.0)));
        if let Some(o) = outline_probe {
            self.probe_widget(
                "selected_shape_outline",
                Rect::from_center_size(o, Vec2::splat(2.0)),
            );
        }
        // the pointer over the handle or the inside of the selection says that a drag moves
        if let Some(h) = ui.ctx().pointer_hover_pos().filter(|h| rect.contains(*h)) {
            let over_handle = h.distance(q) <= 11.0;
            if over_handle || self.inside_shapes(s, &ids, h, rect) {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Move);
            }
        }
    }

    /// The arrow keys move the selected shapes by a step of the grid, in the direction on the screen (the axis of the sketch that is nearest to it).
    pub(super) fn shapes_arrow_key(&mut self, key: Key, rect: Rect) -> bool {
        let dir = match key {
            Key::ArrowRight => Vec2::new(1.0, 0.0),
            Key::ArrowLeft => Vec2::new(-1.0, 0.0),
            Key::ArrowUp => Vec2::new(0.0, -1.0),
            Key::ArrowDown => Vec2::new(0.0, 1.0),
            _ => return false,
        };
        let Some((s, ids)) = self.selected_shapes() else {
            return false;
        };
        let Some(plane) = self.doc.sketch(s).map(|k| k.plane) else {
            return false;
        };
        let step = if self.settings.grid_step > 0.0 {
            self.settings.grid_step
        } else {
            1.0
        };
        let o = self.project(plane.origin.as_vec3(), rect);
        let mut best: Option<(f32, DVec2)> = None;
        for axis in [DVec2::X, -DVec2::X, DVec2::Y, -DVec2::Y] {
            let Some((a, b)) = o.zip(self.project(plane.to_3d(axis).as_vec3(), rect)) else {
                continue;
            };
            let sd = (b - a).normalized();
            let score = sd.dot(dir);
            if best.is_none_or(|(s0, _)| score > s0) {
                best = Some((score, axis));
            }
        }
        let Some((score, axis)) = best else { return false };
        if score < 0.3 {
            return false;
        }
        self.transform_shapes(s, ids, axis * step, 0.0, DVec2::ZERO);
        true
    }

    /// M in a sketch: the fields of the move of the selected shapes.
    pub(super) fn toggle_sketch_move(&mut self) {
        if self.sk_move.on {
            self.sk_move.on = false;
            return;
        }
        let Some((s, ids)) = self.selected_shapes() else {
            self.set_status(
                "Select the shapes to move first (a click, Ctrl+click or a rectangle)",
                true,
            );
            return;
        };
        let c = self.doc.sketch(s).map_or(DVec2::ZERO, |k| {
            rolidium_cli::shapes_cmd::middle_of(&k.sketch, &ids)
        });
        self.sk_move = SketchMoveUi {
            on: true,
            dx: "0".into(),
            dy: "0".into(),
            angle: "0".into(),
            px: format!("{:.3}", c.x),
            py: format!("{:.3}", c.y),
            error: None,
        };
        self.set_status(
            "Move: type dX, dY and the angle about the point, then Apply",
            false,
        );
    }

    pub(super) fn sketch_move_panel(&mut self, ctx: &egui::Context, rect: Rect) {
        if !self.sk_move.on {
            return;
        }
        let Some((s, ids)) = self.selected_shapes() else {
            self.sk_move.on = false;
            return;
        };
        let n = self.selected_shape_count();
        let mut docks = std::mem::take(&mut self.docks);
        let mut u = std::mem::take(&mut self.sk_move);
        let (mut apply, mut copy, mut close, mut centre) = (false, false, false, false);
        let probe_w: std::cell::RefCell<Vec<(&'static str, Rect)>> = std::cell::RefCell::new(Vec::new());
        docks.panel(
            ctx,
            "sketch_move",
            Pos2::new(rect.max.x - 300.0, rect.min.y + 10.0),
            None,
            260.0,
            &tr("Move shapes"),
            false,
            |ui| {
                ui.label(crate::i18n::trf("{} shapes selected", &[n.to_string()]));
                let field =
                    |ui: &mut egui::Ui, label: &str, text: &mut String, unit: &str, name: &'static str| {
                        ui.label(tr(label));
                        let r = ui.add(egui::TextEdit::singleline(text).desired_width(80.0));
                        probe_w.borrow_mut().push((name, r.rect));
                        ui.label(unit);
                        ui.end_row();
                    };
                egui::Grid::new("sketch_move_fields")
                    .num_columns(3)
                    .show(ui, |ui| {
                        field(ui, "dX", &mut u.dx, "mm", "skmove_dx");
                        field(ui, "dY", &mut u.dy, "mm", "skmove_dy");
                        field(ui, "Angle", &mut u.angle, "°", "skmove_angle");
                        field(ui, "Turn about X", &mut u.px, "mm", "skmove_px");
                        field(ui, "Turn about Y", &mut u.py, "mm", "skmove_py");
                    });
                let r = ui.small_button(tr("The middle of the selection"));
                probe_w.borrow_mut().push(("skmove_centre", r.rect));
                if r.clicked() {
                    centre = true;
                }
                if let Some(e) = &u.error {
                    ui.colored_label(crate::theme::rgb(255, 120, 120), tr(e));
                }
                ui.horizontal(|ui| {
                    let r = ui.button(tr("Apply"));
                    probe_w.borrow_mut().push(("skmove_apply", r.rect));
                    apply |= r.clicked();
                    let r = ui
                        .button(tr("Copy"))
                        .on_hover_text(tr("Moved and turned copies; the shapes stay"));
                    probe_w.borrow_mut().push(("skmove_copy", r.rect));
                    copy |= r.clicked();
                    close |= ui.button(tr("Close")).clicked();
                });
            },
        );
        self.docks = docks;
        for (name, r) in probe_w.into_inner() {
            self.probe_widget(name, r);
        }
        if centre {
            let c = self.doc.sketch(s).map_or(DVec2::ZERO, |k| {
                rolidium_cli::shapes_cmd::middle_of(&k.sketch, &ids)
            });
            u.px = format!("{:.3}", c.x);
            u.py = format!("{:.3}", c.y);
        }
        self.sk_move = u;
        if close {
            self.sk_move.on = false;
            return;
        }
        if apply || copy {
            let u = &self.sk_move;
            let vals = (num(&u.dx), num(&u.dy), num(&u.angle), num(&u.px), num(&u.py));
            let (Some(dx), Some(dy), Some(a), Some(px), Some(py)) = vals else {
                self.sk_move.error = Some("A field does not hold a number".into());
                return;
            };
            self.sk_move.error = None;
            let (delta, angle, pivot) = (DVec2::new(dx, dy), a.to_radians(), DVec2::new(px, py));
            if copy {
                self.copy_shapes_moved(s, &ids, delta, angle, pivot);
            } else {
                self.transform_shapes(s, ids, delta, angle, pivot);
            }
        }
    }

    pub(super) fn shapes_move_probe(&self) -> serde_json::Value {
        serde_json::json!({
            "dragging": self.shapes_move.as_ref().map(|m| [m.delta.x, m.delta.y]),
            "panel": self.sk_move.on,
            "selected_shapes": self.selected_shape_count(),
            "selected_pieces": self.selected_shapes().map_or(0, |(_, v)| v.len()),
        })
    }
}

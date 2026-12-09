// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Moving and turning shapes of a sketch (D168). A shape of several pieces (an ellipse, a wing profile, a spline, an offset outline) is one shape: a click takes
//! all its pieces, a drag on it moves it whole. Several selected shapes (Ctrl+click, a rectangle) are dragged together; a rectangle alone is dragged by its middle.
//! The place snaps to the grid and to the points of the other shapes (Shift: free). The arrow keys move the selection by a step of the grid; the tool Move (M)
//! in a sketch has the fields dX, dY and the angle about a point. Each move is one command (one Undo); the regions are found again, bodies stay as they are.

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
        let anchor = olds
            .iter()
            .flat_map(|(_, e)| e.snap_points().into_iter().map(|(p, _)| p))
            .min_by(|a, b| a.distance(grab).total_cmp(&b.distance(grab)))
            .unwrap_or(grab);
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
        let grid = if self.settings.snap {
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
            format!("dX {:.2}  dY {:.2}", m.delta.x, m.delta.y),
            egui::FontId::proportional(13.0),
            col,
        );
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

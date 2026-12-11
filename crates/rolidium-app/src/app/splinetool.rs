// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The Spline tool of the sketch (W, 0.5): a smooth curve through points that are clicked in the plane of the sketch. A click puts a point, a press on a point takes it and the drag moves it (the curve
//! follows while it is moved), at the ends of an open curve a square handle sets the direction in which the curve leaves the first point and arrives at the last, the panel chooses an open curve, a closed
//! one (the last point joins the first) or an open one closed by a straight line between its ends (for the half of a symmetric section: the ends lie on the plane of symmetry). Enter or Apply makes the curve:
//! the same chain of arcs with the same tangent at every point as the tool `sketch_spline` of the MCP (`rolidium_cli::spline_cmd::spline_entities`, D104), so that it works with the pull, the revolve,
//! the loft and the sweep like any other shape of a sketch. Backspace takes the last point away, Esc leaves the tool.

use super::*;
use crate::i18n::tr;
use rolidium_cli::spline_cmd::spline_entities;
use rolidium_doc::rolidium_sketch::Entity;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Grab {
    Point(usize),
    Start,
    End,
}

#[derive(Default)]
pub(super) struct SplineUi {
    pub on: bool,
    pub points: Vec<DVec2>,
    pub closed: bool,
    pub to_axis: bool,
    /// The directions at the two ends that were set with the handles (None: the curve decides).
    pub start: Option<DVec2>,
    pub end: Option<DVec2>,
    grab: Option<Grab>,
    pub error: Option<String>,
}

/// The polyline of the entities that the curve is made of (the arcs sampled).
pub(super) fn sample(entities: &[Entity]) -> Vec<Vec<DVec2>> {
    let mut out = Vec::new();
    for e in entities {
        match e {
            Entity::Line { a, b } => out.push(vec![*a, *b]),
            Entity::Arc {
                center,
                radius,
                start,
                sweep,
            } => {
                let n = ((sweep.abs() / 0.08).ceil() as usize).clamp(2, 200);
                out.push(
                    (0..=n)
                        .map(|i| {
                            let a = start + sweep * i as f64 / n as f64;
                            *center + DVec2::new(a.cos(), a.sin()) * *radius
                        })
                        .collect(),
                );
            }
            _ => {}
        }
    }
    out
}

impl SplineUi {
    fn entities(&self) -> Result<Vec<Entity>, String> {
        let closed = self.closed && !self.to_axis;
        let (mut es, _) = spline_entities(
            &self.points,
            closed,
            self.start.filter(|_| !closed),
            self.end.filter(|_| !closed),
        )?;
        if self.to_axis && self.points.len() >= 2 {
            let (a, b) = (self.points[self.points.len() - 1], self.points[0]);
            if (a - b).length() > 1e-9 {
                es.push(Entity::Line { a, b });
            }
        }
        Ok(es)
    }

    /// Where the handle of the direction at an end is: a fifth of the chord from the end, along the direction (the direction of the first segment where none was set).
    fn handle(&self, end: bool) -> Option<DVec2> {
        let n = self.points.len();
        if n < 2 || self.closed {
            return None;
        }
        let (p, q, set) = if end {
            (self.points[n - 1], self.points[n - 2], self.end)
        } else {
            (self.points[0], self.points[1], self.start)
        };
        let dir = set.or_else(|| {
            Some((if end { p - q } else { q - p }).normalize_or_zero()).filter(|d| *d != DVec2::ZERO)
        })?;
        let len = ((p - q).length() * 0.4).max(1e-6);
        Some(p + dir * len)
    }
}

impl App {
    pub(super) fn toggle_spline(&mut self) {
        if self.sk.is_none() {
            self.set_status("Spline works in a sketch: press K to start one", true);
            return;
        }
        self.spline.on = !self.spline.on;
        self.spline.grab = None;
        if self.spline.on {
            self.trim.on = false;
            self.shapes_cancel();
            if let Some(sm) = &mut self.sk {
                sm.set_tool(SkTool::None);
            }
            self.set_status(
                "Spline: click the points of the curve, drag a point to move it, the squares at the ends set the direction of the curve there, Enter makes the curve (W or Esc ends)",
                false,
            );
        } else {
            self.spline.points.clear();
        }
        self.layers_changed = true;
    }

    pub(super) fn spline_cancel(&mut self) {
        self.spline = SplineUi::default();
        self.layers_changed = true;
    }

    /// Makes the curve in the sketch.
    pub(super) fn spline_apply(&mut self) {
        let es = match self.spline.entities() {
            Ok(e) => e,
            Err(e) => {
                self.spline.error = Some(e);
                return;
            }
        };
        if self.add_entities_as(es, true) {
            self.spline.points.clear();
            self.spline.start = None;
            self.spline.end = None;
            self.spline.error = None;
            self.regions_rev = u64::MAX;
            self.set_status("The curve is made", false);
        }
    }

    fn spline_snap(&self, p: DVec2) -> DVec2 {
        // Ctrl held: no grid, as when drawing (D175)
        if !self.settings.snap || self.settings.grid_step <= 0.0 || self.egui_ctx.input(|i| i.modifiers.ctrl)
        {
            return p;
        }
        let g = self.settings.grid_step;
        DVec2::new((p.x / g).round() * g, (p.y / g).round() * g)
    }

    /// The pointer in the plane of the sketch while the tool is on. Gives true when the tool took the input.
    pub(super) fn spline_input(
        &mut self,
        resp: &egui::Response,
        raw: Option<DVec2>,
        mpp: f64,
        rect: Rect,
        pointer: Option<Pos2>,
    ) -> bool {
        if !self.spline.on {
            return false;
        }
        let Some(plane) = self.sk.as_ref().map(|s| s.plane) else {
            return false;
        };
        let tol = mpp * 9.0;
        let (pressed, down) = resp
            .ctx
            .input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down()));
        if pressed && resp.hovered() {
            if let Some(at) = raw {
                // a press on a handle or a point takes it, else it is a new point
                let s = &self.spline;
                let _ = (rect, pointer);
                let grab = if s.handle(false).is_some_and(|h| h.distance(at) < tol) {
                    Some(Grab::Start)
                } else if s.handle(true).is_some_and(|h| h.distance(at) < tol) {
                    Some(Grab::End)
                } else {
                    s.points
                        .iter()
                        .position(|p| p.distance(at) < tol)
                        .map(Grab::Point)
                };
                match grab {
                    Some(g) => self.spline.grab = Some(g),
                    None => {
                        let p = self.spline_snap(at);
                        if !self.spline.points.iter().any(|q| q.distance(p) < 1e-6) {
                            self.spline.points.push(p);
                            self.spline.error = None;
                        }
                    }
                }
                self.layers_changed = true;
            }
        }
        if down {
            if let (Some(g), Some(at)) = (self.spline.grab, raw) {
                match g {
                    Grab::Point(i) => {
                        let p = self.spline_snap(at);
                        if i < self.spline.points.len() {
                            self.spline.points[i] = p;
                        }
                    }
                    Grab::Start => {
                        let d = (at - self.spline.points[0]).normalize_or_zero();
                        if d != DVec2::ZERO {
                            self.spline.start = Some(d);
                        }
                    }
                    Grab::End => {
                        let d = (at - *self.spline.points.last().unwrap()).normalize_or_zero();
                        if d != DVec2::ZERO {
                            self.spline.end = Some(d);
                        }
                    }
                }
                resp.ctx.request_repaint();
            }
        } else {
            self.spline.grab = None;
        }
        let _ = plane;
        true
    }

    /// The curve, the points and the handles over the sketch.
    pub(super) fn spline_paint(&self, ui: &egui::Ui, rect: Rect) {
        let (true, Some(sm)) = (self.spline.on, &self.sk) else {
            return;
        };
        let painter = ui.painter().with_clip_rect(rect);
        let to_screen = |p: DVec2| self.project(sm.plane.to_3d(p).as_vec3(), rect);
        let orange = crate::theme::rgb(255, 184, 64);
        let s = &self.spline;
        if s.points.len() >= 2 {
            if let Ok(es) = s.entities() {
                for poly in sample(&es) {
                    let pts: Vec<Pos2> = poly.iter().filter_map(|p| to_screen(*p)).collect();
                    for w in pts.windows(2) {
                        painter.line_segment([w[0], w[1]], Stroke::new(2.5, orange));
                    }
                }
            } else {
                // the points are joined by straight lines until the curve can be made
                let pts: Vec<Pos2> = s.points.iter().filter_map(|p| to_screen(*p)).collect();
                for w in pts.windows(2) {
                    painter.line_segment([w[0], w[1]], Stroke::new(1.5, crate::theme::rgb(230, 120, 100)));
                }
            }
        }
        for (i, p) in s.points.iter().enumerate() {
            if let Some(q) = to_screen(*p) {
                painter.circle_filled(
                    q,
                    5.5,
                    if i == 0 {
                        crate::theme::rgb(120, 255, 160)
                    } else {
                        orange
                    },
                );
                painter.circle_stroke(q, 5.5, Stroke::new(1.5, Color32::BLACK));
            }
        }
        for end in [false, true] {
            if let (Some(h), Some(p)) = (
                s.handle(end),
                if end { s.points.last() } else { s.points.first() },
            ) {
                if let (Some(a), Some(b)) = (to_screen(h), to_screen(*p)) {
                    painter.line_segment([b, a], Stroke::new(1.0, crate::theme::rgb(200, 200, 200)));
                    painter.rect_filled(
                        Rect::from_center_size(a, Vec2::splat(9.0)),
                        1.0,
                        crate::theme::rgb(90, 170, 255),
                    );
                    painter.rect_stroke(
                        Rect::from_center_size(a, Vec2::splat(9.0)),
                        1.0,
                        Stroke::new(1.0, Color32::BLACK),
                        egui::StrokeKind::Outside,
                    );
                }
            }
        }
    }

    #[allow(deprecated)]
    pub(super) fn spline_panel(&mut self, ctx: &egui::Context, rect: Rect) {
        if !self.spline.on || self.sk.is_none() {
            return;
        }
        let mut docks = std::mem::take(&mut self.docks);
        let mut u = std::mem::take(&mut self.spline);
        let mut apply = false;
        let mut cancel = false;
        let probe_w: std::cell::RefCell<Vec<(&'static str, Rect)>> = std::cell::RefCell::new(Vec::new());
        docks.panel(
            ctx,
            "spline",
            Pos2::new(rect.max.x - 290.0, rect.min.y + 10.0),
            None,
            270.0,
            &tr("Spline"),
            false,
            |ui| {
                ui.label(crate::i18n::trf("{} points", &[u.points.len().to_string()]));
                ui.horizontal(|ui| {
                    let r1 = ui.selectable_label(!u.closed && !u.to_axis, tr("Open"));
                    let r2 = ui.selectable_label(u.closed && !u.to_axis, tr("Closed"));
                    let r3 = ui
                        .selectable_label(u.to_axis, tr("Closed to the axis"))
                        .on_hover_text(tr("An open curve whose two ends lie on the plane of symmetry, closed by a straight line between the ends: the half of a symmetric section"));
                    probe_w.borrow_mut().push(("spline_open", r1.rect));
                    probe_w.borrow_mut().push(("spline_closed", r2.rect));
                    probe_w.borrow_mut().push(("spline_axis", r3.rect));
                    if r1.clicked() {
                        u.closed = false;
                        u.to_axis = false;
                    }
                    if r2.clicked() {
                        u.closed = true;
                        u.to_axis = false;
                    }
                    if r3.clicked() {
                        u.closed = false;
                        u.to_axis = true;
                    }
                });
                if (u.start.is_some() || u.end.is_some())
                    && ui.small_button(tr("Directions at the ends: let the curve decide")).clicked()
                {
                    u.start = None;
                    u.end = None;
                }
                if let Some(e) = &u.error {
                    ui.colored_label(crate::theme::rgb(255, 120, 120), crate::i18n::tr_joined(e));
                }
                ui.weak(tr("Click to add a point, drag a point or a square handle, Backspace takes the last point away"));
                ui.horizontal(|ui| {
                    let ok = u.points.len() >= if u.closed { 3 } else { 2 };
                    let r = ui.add_enabled(ok, egui::Button::new(tr("Make the curve")));
                    probe_w.borrow_mut().push(("spline_apply", r.rect));
                    if r.clicked() {
                        apply = true;
                    }
                    if ui.button(tr("Cancel")).clicked() {
                        cancel = true;
                    }
                });
            },
        );
        self.docks = docks;
        for (n, r) in probe_w.into_inner() {
            self.probe_widget(n, r);
        }
        self.spline = u;
        self.layers_changed = true;
        if cancel {
            self.spline_cancel();
        } else if apply {
            self.spline_apply();
        }
    }

    /// The keys of the tool: Enter makes the curve, Backspace takes the last point away.
    pub(super) fn spline_key(&mut self, key: Key) -> bool {
        if !self.spline.on {
            return false;
        }
        match key {
            Key::Enter => self.spline_apply(),
            Key::Backspace => {
                self.spline.points.pop();
                self.layers_changed = true;
            }
            Key::Escape => self.spline_cancel(),
            _ => return false,
        }
        true
    }

    pub(super) fn spline_probe(&self) -> serde_json::Value {
        let s = &self.spline;
        serde_json::json!({
            "on": s.on, "points": s.points.len(), "closed": s.closed, "to_axis": s.to_axis,
            "start": s.start.map(|d| [d.x, d.y]), "end": s.end.map(|d| [d.x, d.y]),
            "error": s.error,
        })
    }
}

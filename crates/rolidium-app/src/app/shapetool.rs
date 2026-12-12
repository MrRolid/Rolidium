// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The Shapes of the sketch (E, 0.5, D170): the button Shapes opens a section of the top bar with an icon for each shape; nothing is drawn until one is chosen. Its window has its
//! sizes, a click in the sketch or Enter places it (the centre, or the nose of a profile), Esc cancels. The shapes: an ellipse, a superellipse, a wing profile of the four-digit or
//! the five-digit series and a profile from a file of coordinates (one smooth curve, so a body made from it has one face along it), a regular polygon, a star, a slot, a rounded
//! rectangle and an annulus (`rolidium_cli::figures`). Each is ONE shape (D168). The offset of a closed outline is a tool of its own (the button Offset beside Trim). The same as
//! the tools `sketch_ellipse` … `sketch_annulus` and `sketch_offset` of the MCP.

use super::*;
use crate::i18n::tr;
use rolidium_cli::curves_cmd::{file_profile, naca_entities, offset_at, superellipse_entities, Naca4};
use rolidium_doc::rolidium_sketch::Entity;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub(super) enum ShapeKind {
    #[default]
    Ellipse,
    Superellipse,
    Profile,
    ProfileFile,
    Polygon,
    Star,
    Slot,
    RoundedRect,
    Annulus,
}

/// The icons of the section Shapes (D170): the shape, its icon, its name and what it is (the tooltip), in the language of the program.
pub(super) fn shape_icons() -> [(ShapeKind, &'static str, String, String); 9] {
    [
        (ShapeKind::Ellipse, "shape_ellipse", tr("Ellipse"), tr("Two half axes and an angle; one smooth curve")),
        (ShapeKind::Superellipse, "shape_superellipse", tr("Superellipse"), tr("Between an ellipse (exponent 2) and a rectangle with round corners; one smooth curve")),
        (ShapeKind::Profile, "shape_profile", tr("Wing profile"), tr("A profile of the four-digit or the five-digit series by the formulas of the literature")),
        (ShapeKind::ProfileFile, "shape_profile_file", tr("Profile from a file"), tr("A profile from your file of coordinates, scaled to the chord")),
        (ShapeKind::Polygon, "shape_polygon", tr("Polygon"), tr("A regular polygon of 3 to 64 sides by the radius of the circumscribed or the inscribed circle")),
        (ShapeKind::Star, "shape_star", tr("Star"), tr("3 to 64 tips, the outer and the inner radius")),
        (ShapeKind::Slot, "shape_slot", tr("Slot"), tr("A long hole: the distance of the centres and the width")),
        (ShapeKind::RoundedRect, "shape_rounded_rect", tr("Rounded rectangle"), tr("The width, the height and the radius of the corners")),
        (ShapeKind::Annulus, "shape_annulus", tr("Annulus"), tr("A ring: the outer and the inner diameter, one region with a hole")),
    ]
}

pub(super) struct ShapeUi {
    /// The section Shapes in the top bar is open (button Shapes, E).
    pub on: bool,
    /// The shape whose window is open: it is placed by a click in the sketch or by Enter.
    pub chosen: Option<ShapeKind>,
    /// The tool Offset (its own button beside Trim): a click in a closed region makes its offset.
    pub offset_on: bool,
    pub rx: String,
    pub ry: String,
    pub exponent: String,
    pub angle: String,
    pub code: String,
    pub chord: String,
    pub points: String,
    pub open_edge: bool,
    /// The file of coordinates and its text.
    pub file: Option<(std::path::PathBuf, String)>,
    pub distance: String,
    pub sides: String,
    pub radius: String,
    /// The radius of the polygon is the one of the inscribed circle.
    pub inscribed: bool,
    pub tips: String,
    pub outer: String,
    pub inner: String,
    pub length: String,
    pub width: String,
    pub rw: String,
    pub rh: String,
    pub rr: String,
    pub dout: String,
    pub din: String,
    /// Where the shape went last (the centre, or the nose of a profile); Enter puts it under the pointer, or here when the pointer is not in the view.
    pub at: DVec2,
    /// The place under the pointer in the plane of the sketch (on the grid when it snaps).
    pub hover: Option<DVec2>,
    pub error: Option<String>,
}

impl Default for ShapeUi {
    fn default() -> Self {
        ShapeUi {
            on: false,
            chosen: None,
            offset_on: false,
            rx: "30".into(),
            ry: "15".into(),
            exponent: "2.5".into(),
            angle: "0".into(),
            code: "2412".into(),
            chord: "100".into(),
            points: "40".into(),
            open_edge: false,
            file: None,
            distance: "2".into(),
            sides: "6".into(),
            radius: "20".into(),
            inscribed: false,
            tips: "5".into(),
            outer: "20".into(),
            inner: "8".into(),
            length: "40".into(),
            width: "10".into(),
            rw: "60".into(),
            rh: "40".into(),
            rr: "8".into(),
            dout: "40".into(),
            din: "20".into(),
            at: DVec2::ZERO,
            hover: None,
            error: None,
        }
    }
}

fn number(text: &str, what: &str) -> Result<f64, String> {
    crate::i18n::parse_num(text)
        .filter(|v| v.is_finite())
        .ok_or_else(|| crate::i18n::trf("{}: a number is needed", &[tr(what)]))
}

fn whole(text: &str, what: &str) -> Result<usize, String> {
    let v = number(text, what)?;
    if v.fract() != 0.0 || v < 0.0 {
        return Err(crate::i18n::trf("{}: a whole number is needed", &[tr(what)]));
    }
    Ok(v as usize)
}

/// What the number of a wing profile means, or what numbers are allowed (D170).
pub(super) fn naca_meaning(code: &str) -> Result<String, String> {
    let n = Naca4::from_code(code).map_err(|_| {
        tr("Not a profile of the series. Allowed: four digits MPXX (M the camber 0 to 9 % of the chord, P its place 1 to 9 tenths of the chord, XX the thickness 1 to 40 %, for example 2412), or five digits LPQXX (L 1 to 9: the design lift coefficient 0.15·L, P 1 to 5: the largest camber at 5·P % of the chord, Q 0: a plain mean line or 1: a reflexed one with P 2 to 5, XX the thickness 1 to 40 %, for example 23012 or 23112)")
    })?;
    let code = code.trim();
    let pct = |v: f64| fmt_num(v * 100.0);
    Ok(match n.five {
        Some(f) => {
            let v = [
                code.to_string(),
                format!("{:.2}", f.lift),
                pct(f.position),
                pct(n.thickness),
            ];
            if f.reflex {
                crate::i18n::trf("{}: design lift coefficient {}, the largest camber at {} % of the chord, a reflexed mean line, thickness {} %", &v)
            } else {
                crate::i18n::trf("{}: design lift coefficient {}, the largest camber at {} % of the chord, a plain mean line, thickness {} %", &v)
            }
        }
        None if n.camber == 0.0 => crate::i18n::trf(
            "{}: symmetric, thickness {} %",
            &[code.to_string(), pct(n.thickness)],
        ),
        None => crate::i18n::trf(
            "{}: camber {} % at {} % of the chord, thickness {} %",
            &[code.to_string(), pct(n.camber), pct(n.position), pct(n.thickness)],
        ),
    })
}

impl ShapeUi {
    /// The pieces of the chosen shape at `at` and whether they are the pieces of one smooth curve.
    fn entities_at(&self, kind: ShapeKind, at: DVec2) -> Result<(Vec<Entity>, bool), String> {
        use rolidium_cli::figures::*;
        let angle = || number(&self.angle, "Angle");
        Ok(match kind {
            ShapeKind::Ellipse | ShapeKind::Superellipse => {
                let e = if kind == ShapeKind::Ellipse {
                    2.0
                } else {
                    number(&self.exponent, "Exponent")?
                };
                let es = superellipse_entities(
                    number(&self.rx, "Half axis X")?,
                    number(&self.ry, "Half axis Y")?,
                    e,
                    at,
                    angle()?,
                )?
                .0;
                (es, true)
            }
            ShapeKind::Profile => {
                let mut n =
                    Naca4::from_code(&self.code).map_err(|_| naca_meaning(&self.code).unwrap_err())?;
                n.closed = !self.open_edge;
                let es = naca_entities(
                    &n,
                    number(&self.chord, "Chord")?,
                    whole(&self.points, "Points on a side")?,
                    at,
                    angle()?,
                )?;
                (es, true)
            }
            ShapeKind::ProfileFile => {
                let (_, text) = self
                    .file
                    .as_ref()
                    .ok_or_else(|| tr("Choose a file of coordinates"))?;
                (
                    file_profile(text, number(&self.chord, "Chord")?, at, angle()?)?.entities,
                    true,
                )
            }
            ShapeKind::Polygon => (
                polygon_entities(
                    whole(&self.sides, "Sides")?,
                    number(&self.radius, "Radius")?,
                    self.inscribed,
                    at,
                    angle()?,
                )?,
                false,
            ),
            ShapeKind::Star => (
                star_entities(
                    whole(&self.tips, "Tips")?,
                    number(&self.outer, "Outer radius")?,
                    number(&self.inner, "Inner radius")?,
                    at,
                    angle()?,
                )?,
                false,
            ),
            ShapeKind::Slot => (
                slot_entities(
                    number(&self.length, "Distance of the centres")?,
                    number(&self.width, "Width")?,
                    at,
                    angle()?,
                )?,
                false,
            ),
            ShapeKind::RoundedRect => (
                rounded_rect_entities(
                    number(&self.rw, "Width")?,
                    number(&self.rh, "Height")?,
                    number(&self.rr, "Radius of the corners")?,
                    at,
                    angle()?,
                )?,
                false,
            ),
            ShapeKind::Annulus => (
                annulus_entities(
                    number(&self.dout, "Outer diameter")?,
                    number(&self.din, "Inner diameter")?,
                    at,
                )?,
                false,
            ),
        })
    }

    /// Where the shape goes now: under the pointer, or where it went last.
    fn place(&self) -> DVec2 {
        self.hover.unwrap_or(self.at)
    }
}

fn kind_name(kind: ShapeKind) -> String {
    shape_icons()
        .into_iter()
        .find(|k| k.0 == kind)
        .map_or_else(|| tr("Shapes"), |k| k.2)
}

impl App {
    /// The button Shapes and E: the section of the shapes in the top bar opens or closes; nothing is drawn until a shape is chosen.
    pub(super) fn toggle_shapes(&mut self) {
        if self.sk.is_none() {
            self.set_status("Shapes work in a sketch: press K to start one", true);
            return;
        }
        let open = !self.shapes.on;
        self.shapes_cancel();
        self.shapes.on = open;
        if open {
            self.trim.on = false;
            self.spline_cancel();
            if let Some(sm) = &mut self.sk {
                sm.set_tool(SkTool::None);
            }
            self.set_status("Shapes: choose a shape in the top bar", false);
        }
        self.layers_changed = true;
    }

    /// A shape chosen by its icon: its window opens; a click in the sketch or Enter places it.
    pub(super) fn choose_shape(&mut self, kind: ShapeKind) {
        if self.sk.is_none() {
            return;
        }
        if self.shapes.chosen == Some(kind) {
            self.shapes.chosen = None;
            self.layers_changed = true;
            return;
        }
        self.shapes.on = true;
        self.shapes.chosen = Some(kind);
        self.shapes.offset_on = false;
        self.shapes.error = None;
        self.trim.on = false;
        self.spline_cancel();
        if let Some(sm) = &mut self.sk {
            sm.set_tool(SkTool::None);
        }
        self.set_status(
            "Click in the sketch where the shape goes, or press Enter; Esc cancels",
            false,
        );
        self.layers_changed = true;
    }

    /// The button Offset (beside Trim).
    pub(super) fn toggle_offset(&mut self) {
        if self.sk.is_none() {
            self.set_status("Offset works in a sketch: press K to start one", true);
            return;
        }
        let on = !self.shapes.offset_on;
        self.shapes.chosen = None;
        self.shapes.offset_on = on;
        if on {
            self.shapes.on = false;
        }
        self.shapes.error = None;
        if on {
            self.trim.on = false;
            self.spline_cancel();
            if let Some(sm) = &mut self.sk {
                sm.set_tool(SkTool::None);
            }
            self.set_status(
                "Offset: type the distance and click a closed region (a positive distance makes it larger)",
                false,
            );
        }
        self.layers_changed = true;
    }

    /// A drawing tool of the sketch (line, rectangle, circle, arc, axis) is chosen: it is the one tool that is on, so the section Shapes, the offset, the
    /// spline, Trim and a pick of the plane left from the 3D view end (the button of each lights only while it is on).
    pub(super) fn choose_draw_tool(&mut self, t: SkTool) {
        self.quick_tool = None;
        self.shapes_cancel();
        self.spline_cancel();
        self.trim.on = false;
        self.trim.down = false;
        self.trim.preview = None;
        if let Some(sm) = &mut self.sk {
            sm.set_tool(t);
        }
        // a message that asked for a tool is answered
        if self.status.text == tr("Choose a tool first: L line, R rectangle, C circle") {
            self.status = Status {
                text: String::new(),
                error: false,
                action: None,
            };
        }
        self.layers_changed = true;
    }

    /// A shape waits to be placed, or the tool Offset is on: the pointer of the sketch is for it.
    pub(super) fn shapes_placing(&self) -> bool {
        self.sk.is_some() && (self.shapes.chosen.is_some() || self.shapes.offset_on)
    }

    /// Ends all of it: the section, the chosen shape and the offset (a drawing tool was chosen, the sketch ended).
    pub(super) fn shapes_cancel(&mut self) {
        self.shapes.on = false;
        self.shapes.chosen = None;
        self.shapes.offset_on = false;
        self.shapes.error = None;
        self.shapes.hover = None;
        self.layers_changed = true;
    }

    /// Esc: the chosen shape is cancelled first, then the offset, then the section closes.
    fn shapes_escape(&mut self) {
        if self.shapes.chosen.take().is_some() {
            self.set_status("Cancelled", false);
        } else if self.shapes.offset_on {
            self.shapes.offset_on = false;
        } else {
            self.shapes.on = false;
        }
        self.shapes.error = None;
        self.shapes.hover = None;
        self.layers_changed = true;
    }

    /// Makes the chosen shape at `at` in the sketch: one shape (D168, D170).
    pub(super) fn shapes_apply_at(&mut self, at: DVec2) {
        let Some(kind) = self.shapes.chosen else { return };
        match self.shapes.entities_at(kind, at) {
            Ok((es, smooth)) => {
                let ok = if smooth {
                    self.add_entities_as(es, true)
                } else {
                    self.add_one_shape(es)
                };
                if ok {
                    self.shapes.at = at;
                    self.shapes.error = None;
                    self.regions_rev = u64::MAX;
                    self.set_status(
                        "The shape is made (Ctrl+Z takes it back); click for another one, Esc ends",
                        false,
                    );
                }
            }
            Err(e) => self.shapes.error = Some(e),
        }
    }

    /// Adds pieces as ONE shape that is not a smooth curve (a polygon, a star, a slot, a rounded rectangle, an annulus).
    fn add_one_shape(&mut self, pieces: Vec<Entity>) -> bool {
        let Some(sm) = &self.sk else { return false };
        let target = match sm.sketch {
            Some(id) if self.doc.sketch(id).is_some() => SketchTarget::Existing(id),
            _ => match &sm.anchor {
                Some(anchor) => SketchTarget::Anchored {
                    anchor: anchor.clone(),
                },
                None => SketchTarget::New {
                    plane: sm.plane,
                    body: sm.body,
                },
            },
        };
        let shapes = vec![rolidium_doc::rolidium_sketch::ShapeCopy {
            smooth: vec![false; pieces.len()],
            pieces,
        }];
        match self.doc.apply(Command::AddShapes { target, shapes }) {
            Ok(c) => {
                if let (Some(id), Some(sm)) = (c.created_sketch, self.sk.as_mut()) {
                    sm.sketch = Some(id);
                }
                self.layers_changed = true;
                true
            }
            Err(e) => {
                self.shapes.error = Some(e.to_string());
                false
            }
        }
    }

    /// The offset of the closed region under `p`: of the sketch that is open, or else of another visible sketch in the same plane (an outline made in an earlier visit of the plane is
    /// still drawn there, and a click into it means it). The offset goes into the sketch of the outline, so that the two make a ring, and that sketch is the open one from then on.
    fn shapes_offset_at(&mut self, p: DVec2) {
        let made = (|| -> Result<(SketchId, Vec<Entity>, bool), String> {
            let d = number(&self.shapes.distance, "Distance")?;
            let sm = self.sk.as_ref().ok_or("No closed region there")?;
            let here = sm.plane;
            let mut order: Vec<SketchId> = sm.sketch.into_iter().collect();
            order.extend(
                self.doc
                    .sketches()
                    .iter()
                    .filter(|s| {
                        // the same plane, whichever way its normal points (a sketch on a face of a body and a sketch on the base plane there)
                        s.visible
                            && Some(s.id) != sm.sketch
                            && s.plane.normal.dot(here.normal).abs() > 1.0 - 1e-9
                            && (s.plane.origin - here.origin).dot(here.normal).abs() < 1e-6
                    })
                    .map(|s| s.id),
            );
            let mut last = None;
            for id in order {
                let Some(sd) = self.doc.sketch(id) else { continue };
                let q = sd.plane.to_2d(here.to_3d(p));
                match offset_at(&sd.sketch, q, d) {
                    Ok((es, smooth)) => return Ok((id, es, smooth)),
                    Err(e) if e == "No closed region there" => {}
                    Err(e) => last = Some(e),
                }
            }
            Err(last.unwrap_or_else(|| "No closed region there".into()))
        })();
        match made {
            Ok((id, es, smooth)) => {
                if let Some(sm) = self.sk.as_mut() {
                    if sm.sketch != Some(id) {
                        sm.sketch = Some(id);
                        sm.plane = self.doc.sketch(id).map_or(sm.plane, |s| s.plane);
                    }
                }
                // the offset outline is one shape (D168)
                let shapes = vec![rolidium_doc::rolidium_sketch::ShapeCopy {
                    smooth: vec![smooth; es.len()],
                    pieces: es,
                }];
                let ok = match self.doc.apply(Command::AddShapes {
                    target: SketchTarget::Existing(id),
                    shapes,
                }) {
                    Ok(_) => {
                        self.layers_changed = true;
                        true
                    }
                    Err(e) => {
                        self.shapes.error = Some(e.to_string());
                        false
                    }
                };
                if ok {
                    self.shapes.error = None;
                    self.regions_rev = u64::MAX;
                    self.set_status("The offset is made", false);
                }
            }
            Err(e) => self.shapes.error = Some(e),
        }
    }

    /// The pointer in the plane of the sketch while a shape waits to be placed or the offset is on. Gives true when the tool took the input.
    pub(super) fn shapes_input(&mut self, resp: &egui::Response, raw: Option<DVec2>) -> bool {
        if !self.shapes_placing() {
            return false;
        }
        let g = self.settings.grid_step;
        let snapped = raw.map(|at| {
            // Ctrl held: no grid, as when drawing (D175)
            if self.settings.snap && g > 0.0 && !resp.ctx.input(|i| i.modifiers.ctrl) {
                DVec2::new((at.x / g).round() * g, (at.y / g).round() * g)
            } else {
                at
            }
        });
        // the pointer out of the view (in the window of the shape, on the bar) leaves no place behind: Enter then places at the point of the window
        let hover = if resp.hovered() { snapped } else { None };
        if self.shapes.hover != hover {
            self.shapes.hover = hover;
            self.layers_changed = true;
        }
        if resp.clicked_by(PointerButton::Primary) {
            if let (Some(at), Some(sn)) = (raw, snapped) {
                if self.shapes.offset_on {
                    self.shapes_offset_at(at);
                } else {
                    self.shapes_apply_at(sn);
                }
                self.layers_changed = true;
            }
        }
        true
    }

    pub(super) fn shapes_paint(&self, ui: &egui::Ui, rect: Rect) {
        let (Some(kind), Some(sm)) = (self.shapes.chosen, &self.sk) else {
            return;
        };
        let painter = ui.painter().with_clip_rect(rect);
        let to_screen = |p: DVec2| self.project(sm.plane.to_3d(p).as_vec3(), rect);
        let orange = crate::theme::rgb(255, 184, 64);
        let at = self.shapes.place();
        if let Ok((es, _)) = self.shapes.entities_at(kind, at) {
            for poly in super::splinetool::sample(&es) {
                let pts: Vec<Pos2> = poly.iter().filter_map(|p| to_screen(*p)).collect();
                for w in pts.windows(2) {
                    painter.line_segment([w[0], w[1]], Stroke::new(2.5, orange));
                }
            }
        }
        if let Some(q) = to_screen(at) {
            painter.circle_filled(q, 5.0, crate::theme::rgb(120, 255, 160));
            painter.circle_stroke(q, 5.0, Stroke::new(1.5, Color32::BLACK));
        }
    }

    /// The icons of the section Shapes (in the top bar, or on a row of its own when they do not fit beside the other buttons).
    pub(super) fn shapes_section(&mut self, ui: &mut egui::Ui, icon_w: f32) {
        ui.label(egui::RichText::new(tr("Shapes")).small().weak());
        let mut chosen = None;
        for (kind, id, name, what) in shape_icons() {
            let b = egui::Button::image(crate::icons::icon(id, 27.0))
                .selected(self.shapes.chosen == Some(kind))
                .min_size(egui::Vec2::new(icon_w, 34.0));
            let r = ui.add(b).on_hover_ui(|ui| {
                ui.set_max_width(260.0);
                ui.strong(name);
                ui.label(what);
            });
            self.probe_widget(&format!("tb_{id}"), r.rect);
            if r.clicked() {
                chosen = Some(kind);
            }
        }
        if let Some(k) = chosen {
            self.choose_shape(k);
        }
    }

    /// The width the section of the shapes takes in a row.
    pub(super) fn shapes_section_width(&self, ui: &egui::Ui, icon_w: f32) -> f32 {
        let gap = ui.spacing().item_spacing.x;
        let font = egui::TextStyle::Small.resolve(ui.style());
        let caption = ui
            .painter()
            .layout_no_wrap(tr("Shapes"), font, Color32::WHITE)
            .size()
            .x;
        caption + gap + shape_icons().len() as f32 * (icon_w + gap) + 8.0 + gap
    }

    pub(super) fn shapes_panel(&mut self, ctx: &egui::Context, rect: Rect) {
        if self.sk.is_none() || !(self.shapes.chosen.is_some() || self.shapes.offset_on) {
            return;
        }
        let mut docks = std::mem::take(&mut self.docks);
        let mut u = std::mem::take(&mut self.shapes);
        let (mut apply, mut cancel, mut choose) = (false, false, false);
        let probe_w: std::cell::RefCell<Vec<(&'static str, Rect)>> = std::cell::RefCell::new(Vec::new());
        // Enter in a field places the shape (where the pointer was in the sketch), Esc in a field cancels it
        let keys: std::cell::Cell<(bool, bool)> = std::cell::Cell::new((false, false));
        let title = match u.chosen {
            Some(k) => kind_name(k),
            None => tr("Offset"),
        };
        docks.panel(
            ctx,
            "shapes",
            Pos2::new(rect.max.x - 300.0, rect.min.y + 10.0),
            None,
            280.0,
            &title,
            false,
            |ui| {
                let field = |ui: &mut egui::Ui, label: String, text: &mut String, unit: &str, name: &'static str| {
                    ui.label(label);
                    // the five digits of a wing profile (and a sign and decimals of the sizes) fit with room to spare
                    let width = if name == "shape_code" { 110.0 } else { 72.0 };
                    let r = ui.add(egui::TextEdit::singleline(text).desired_width(width).clip_text(false));
                    probe_w.borrow_mut().push((name, r.rect));
                    if r.lost_focus() {
                        let (enter, esc) = ui.input(|i| (i.key_pressed(Key::Enter), i.key_pressed(Key::Escape)));
                        let (e0, x0) = keys.get();
                        keys.set((e0 || enter, x0 || esc));
                    }
                    ui.label(unit);
                    ui.end_row();
                };
                let kind = u.chosen;
                egui::Grid::new("shapes_fields").num_columns(3).show(ui, |ui| {
                    match kind {
                        Some(ShapeKind::Ellipse) | Some(ShapeKind::Superellipse) => {
                            field(ui, tr("Half axis X"), &mut u.rx, "mm", "shape_rx");
                            field(ui, tr("Half axis Y"), &mut u.ry, "mm", "shape_ry");
                            if kind == Some(ShapeKind::Superellipse) {
                                field(ui, tr("Exponent"), &mut u.exponent, "", "shape_exponent");
                            }
                        }
                        Some(ShapeKind::Profile) => {
                            field(ui, tr("Profile (four or five digits)"), &mut u.code, "", "shape_code");
                            field(ui, tr("Chord"), &mut u.chord, "mm", "shape_chord");
                            field(ui, tr("Points on a side"), &mut u.points, "", "shape_points");
                        }
                        Some(ShapeKind::ProfileFile) => {
                            field(ui, tr("Chord"), &mut u.chord, "mm", "shape_chord");
                        }
                        Some(ShapeKind::Polygon) => {
                            field(ui, tr("Sides"), &mut u.sides, "", "shape_sides");
                            field(ui, tr("Radius"), &mut u.radius, "mm", "shape_radius");
                        }
                        Some(ShapeKind::Star) => {
                            field(ui, tr("Tips"), &mut u.tips, "", "shape_tips");
                            field(ui, tr("Outer radius"), &mut u.outer, "mm", "shape_outer");
                            field(ui, tr("Inner radius"), &mut u.inner, "mm", "shape_inner");
                        }
                        Some(ShapeKind::Slot) => {
                            field(ui, tr("Distance of the centres"), &mut u.length, "mm", "shape_length");
                            field(ui, tr("Width"), &mut u.width, "mm", "shape_width");
                        }
                        Some(ShapeKind::RoundedRect) => {
                            field(ui, tr("Width"), &mut u.rw, "mm", "shape_rw");
                            field(ui, tr("Height"), &mut u.rh, "mm", "shape_rh");
                            field(ui, tr("Radius of the corners"), &mut u.rr, "mm", "shape_rr");
                        }
                        Some(ShapeKind::Annulus) => {
                            field(ui, tr("Outer diameter"), &mut u.dout, "mm", "shape_dout");
                            field(ui, tr("Inner diameter"), &mut u.din, "mm", "shape_din");
                        }
                        None => {
                            field(ui, tr("Distance"), &mut u.distance, "mm", "shape_distance");
                        }
                    }
                    if kind.is_some_and(|k| k != ShapeKind::Annulus) {
                        field(ui, tr("Angle"), &mut u.angle, "°", "shape_angle");
                    }
                });
                match kind {
                    Some(ShapeKind::Profile) => {
                        ui.checkbox(&mut u.open_edge, tr("Trailing edge with a thickness"));
                        match naca_meaning(&u.code) {
                            Ok(t) => {
                                ui.weak(t);
                            }
                            Err(e) => {
                                ui.colored_label(crate::theme::rgb(255, 120, 120), e);
                            }
                        }
                    }
                    Some(ShapeKind::ProfileFile) => {
                        ui.horizontal(|ui| {
                            let r = ui.button(tr("Choose the file…"));
                            probe_w.borrow_mut().push(("shape_choose", r.rect));
                            if r.clicked() {
                                choose = true;
                            }
                            if let Some((p, _)) = &u.file {
                                ui.label(p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default());
                            }
                        });
                        ui.weak(tr("A text file with rows of x y, from the trailing edge over the nose and back, or the upper and the lower side as two blocks"));
                    }
                    Some(ShapeKind::Polygon) => {
                        let r = ui.radio_value(&mut u.inscribed, false, tr("Radius of the circumscribed circle (to the corners)"));
                        probe_w.borrow_mut().push(("shape_circumscribed", r.rect));
                        let r = ui.radio_value(&mut u.inscribed, true, tr("Radius of the inscribed circle (to the middles of the sides)"));
                        probe_w.borrow_mut().push(("shape_inscribed", r.rect));
                    }
                    Some(ShapeKind::Annulus) => {
                        ui.weak(tr("The ring between the circles is one region with a hole"));
                    }
                    None => {
                        ui.weak(tr("Click a closed region: a positive distance makes its outline larger, a negative one smaller"));
                    }
                    _ => {}
                }
                if kind.is_some() {
                    ui.weak(tr("Click in the sketch where it goes (the centre, or the nose of a profile), or press Enter; Esc cancels"));
                }
                if let Some(e) = &u.error {
                    ui.colored_label(crate::theme::rgb(255, 120, 120), crate::i18n::tr_joined(e));
                }
                ui.horizontal(|ui| {
                    if kind.is_some() {
                        let r = ui.button(tr("Place (Enter)"));
                        probe_w.borrow_mut().push(("shape_apply", r.rect));
                        if r.clicked() {
                            apply = true;
                        }
                    }
                    let r = ui.button(tr("Close"));
                    probe_w.borrow_mut().push(("shape_close", r.rect));
                    if r.clicked() {
                        cancel = true;
                    }
                });
            },
        );
        self.docks = docks;
        for (n, r) in probe_w.into_inner() {
            self.probe_widget(n, r);
        }
        self.shapes = u;
        self.layers_changed = true;
        let (enter, esc) = keys.get();
        if cancel || esc {
            self.shapes_escape();
        } else if enter && self.shapes.chosen.is_some() {
            let at = self.shapes.place();
            self.shapes_apply_at(at);
        } else if apply {
            // the button is outside the view: the shape goes where it went last
            let at = self.shapes.at;
            self.shapes_apply_at(at);
        } else if choose {
            self.file_dialog = Some(self.new_file_dialog(crate::filedialog::Purpose::ProfileFile, ""));
        }
    }

    /// The file of coordinates that was chosen in the dialog.
    pub(super) fn shapes_file_chosen(&mut self, path: std::path::PathBuf) {
        match std::fs::read_to_string(&path) {
            Ok(text) => match rolidium_cli::curves_cmd::profile_points(&text) {
                Ok(pts) => {
                    self.set_status(
                        crate::i18n::trf("The file has {} points of a profile", &[pts.len().to_string()]),
                        false,
                    );
                    self.shapes.file = Some((path, text));
                    self.shapes.error = None;
                }
                Err(e) => self.shapes.error = Some(e),
            },
            Err(e) => self.shapes.error = Some(format!("The file cannot be read: {e}")),
        }
        self.layers_changed = true;
    }

    /// The keys of the tool: Enter places the chosen shape (under the pointer), Esc cancels it (then the offset, then the section).
    pub(super) fn shapes_key(&mut self, key: Key) -> bool {
        if self.sk.is_none() || !(self.shapes.on || self.shapes.offset_on) {
            return false;
        }
        match key {
            Key::Enter if self.shapes.chosen.is_some() => {
                let at = self.shapes.place();
                self.shapes_apply_at(at);
            }
            Key::Escape => self.shapes_escape(),
            _ => return false,
        }
        true
    }

    pub(super) fn shapes_probe(&self) -> serde_json::Value {
        let s = &self.shapes;
        serde_json::json!({
            "on": s.on, "chosen": s.chosen.map(|k| format!("{k:?}")), "offset": s.offset_on, "at": [s.at.x, s.at.y], "error": s.error,
            "hover": s.hover.map(|h| [h.x, h.y]),
            "file": s.file.as_ref().map(|f| f.0.to_string_lossy().to_string()),
            "meaning": naca_meaning(&s.code).unwrap_or_else(|e| e),
        })
    }
}

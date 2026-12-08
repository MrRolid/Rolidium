// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The Shapes tool of the sketch (E, 0.5): the curves that are given by a formula or by a table. An ellipse, a superellipse, a wing profile of the four-digit series, a profile
//! from a file of coordinates, and the offset of a closed outline. The sizes are typed in the panel, a click in the sketch says where the shape goes (the centre, or the nose of a
//! profile) and Enter makes it; for the offset a click in a closed region makes its offset. The shapes are the same as the tools `sketch_ellipse`, `sketch_superellipse`,
//! `sketch_naca`, `sketch_profile_file` and `sketch_offset` of the MCP (`rolidium_cli::curves_cmd`): one smooth curve of the sketch, so a body made from it has one face along it.

use super::*;
use crate::i18n::tr;
use rolidium_cli::curves_cmd::{file_profile, naca_entities, offset_region, superellipse_entities, Naca4};
use rolidium_doc::rolidium_sketch::Entity;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub(super) enum ShapeKind {
    #[default]
    Ellipse,
    Superellipse,
    Profile,
    ProfileFile,
    Offset,
}

pub(super) struct ShapeUi {
    pub on: bool,
    pub kind: ShapeKind,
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
    /// Where the shape goes: the centre, or the nose of a profile.
    pub at: DVec2,
    pub error: Option<String>,
}

impl Default for ShapeUi {
    fn default() -> Self {
        ShapeUi {
            on: false,
            kind: ShapeKind::Ellipse,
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
            at: DVec2::ZERO,
            error: None,
        }
    }
}

fn number(text: &str, what: &str) -> Result<f64, String> {
    text.trim()
        .replace(',', ".")
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .ok_or_else(|| format!("{what}: a number is needed"))
}

impl ShapeUi {
    /// The entities of the shape as the fields say (not for the offset, which needs a region).
    fn entities(&self) -> Result<Vec<Entity>, String> {
        let angle = number(&self.angle, "Angle")?;
        match self.kind {
            ShapeKind::Ellipse | ShapeKind::Superellipse => {
                let e = if self.kind == ShapeKind::Ellipse {
                    2.0
                } else {
                    number(&self.exponent, "Exponent")?
                };
                Ok(superellipse_entities(
                    number(&self.rx, "Half axis X")?,
                    number(&self.ry, "Half axis Y")?,
                    e,
                    self.at,
                    angle,
                )?
                .0)
            }
            ShapeKind::Profile => {
                let mut n = Naca4::from_code(&self.code)?;
                n.closed = !self.open_edge;
                naca_entities(
                    &n,
                    number(&self.chord, "Chord")?,
                    number(&self.points, "Points on a side")? as usize,
                    self.at,
                    angle,
                )
            }
            ShapeKind::ProfileFile => {
                let (_, text) = self.file.as_ref().ok_or("Choose a file of coordinates")?;
                Ok(file_profile(text, number(&self.chord, "Chord")?, self.at, angle)?.entities)
            }
            ShapeKind::Offset => Err("Click a closed region to offset it".into()),
        }
    }
}

impl App {
    pub(super) fn toggle_shapes(&mut self) {
        if self.sk.is_none() {
            self.set_status("Shapes work in a sketch: press K to start one", true);
            return;
        }
        self.shapes.on = !self.shapes.on;
        self.shapes.error = None;
        if self.shapes.on {
            self.trim.on = false;
            self.spline_cancel();
            if let Some(sm) = &mut self.sk {
                sm.set_tool(SkTool::None);
            }
            self.set_status(
                "Shapes: choose the shape and type its sizes, click in the sketch where it goes, Enter makes it; for an offset click a closed region",
                false,
            );
        }
        self.layers_changed = true;
    }

    pub(super) fn shapes_cancel(&mut self) {
        self.shapes.on = false;
        self.shapes.error = None;
        self.layers_changed = true;
    }

    /// Makes the shape in the sketch.
    pub(super) fn shapes_apply(&mut self) {
        match self.shapes.entities() {
            Ok(es) => {
                if self.add_entities_as(es, true) {
                    self.shapes.error = None;
                    self.regions_rev = u64::MAX;
                    self.set_status("The shape is made", false);
                }
            }
            Err(e) => self.shapes.error = Some(e),
        }
    }

    /// The offset of the closed region under `p`.
    fn shapes_offset_at(&mut self, p: DVec2) {
        let made = (|| -> Result<(Vec<Entity>, bool), String> {
            let d = number(&self.shapes.distance, "Distance")?;
            let id = self
                .sk
                .as_ref()
                .and_then(|s| s.sketch)
                .ok_or("No closed region there")?;
            let regions = self
                .doc
                .sketch(id)
                .ok_or("No closed region there")?
                .sketch
                .regions();
            // the smallest region that holds the point
            let r = regions
                .iter()
                .filter(|r| r.contains(p))
                .min_by(|a, b| a.area().abs().total_cmp(&b.area().abs()))
                .ok_or("No closed region there")?;
            offset_region(r, d)
        })();
        match made {
            Ok((es, smooth)) => {
                if self.add_entities_as(es, smooth) {
                    self.shapes.error = None;
                    self.regions_rev = u64::MAX;
                    self.set_status("The offset is made", false);
                }
            }
            Err(e) => self.shapes.error = Some(e),
        }
    }

    /// The pointer in the plane of the sketch while the tool is on. Gives true when the tool took the input.
    pub(super) fn shapes_input(&mut self, resp: &egui::Response, raw: Option<DVec2>) -> bool {
        if !self.shapes.on {
            return false;
        }
        let pressed = resp.ctx.input(|i| i.pointer.primary_pressed());
        if pressed && resp.hovered() {
            if let Some(at) = raw {
                if self.shapes.kind == ShapeKind::Offset {
                    self.shapes_offset_at(at);
                } else {
                    let g = self.settings.grid_step;
                    self.shapes.at = if self.settings.snap {
                        DVec2::new((at.x / g).round() * g, (at.y / g).round() * g)
                    } else {
                        at
                    };
                    self.shapes.error = None;
                }
                self.layers_changed = true;
            }
        }
        true
    }

    pub(super) fn shapes_paint(&self, ui: &egui::Ui, rect: Rect) {
        let (true, Some(sm)) = (self.shapes.on, &self.sk) else {
            return;
        };
        if self.shapes.kind == ShapeKind::Offset {
            return;
        }
        let painter = ui.painter().with_clip_rect(rect);
        let to_screen = |p: DVec2| self.project(sm.plane.to_3d(p).as_vec3(), rect);
        let orange = crate::theme::rgb(255, 184, 64);
        if let Ok(es) = self.shapes.entities() {
            for poly in super::splinetool::sample(&es) {
                let pts: Vec<Pos2> = poly.iter().filter_map(|p| to_screen(*p)).collect();
                for w in pts.windows(2) {
                    painter.line_segment([w[0], w[1]], Stroke::new(2.5, orange));
                }
            }
        }
        if let Some(q) = to_screen(self.shapes.at) {
            painter.circle_filled(q, 5.0, crate::theme::rgb(120, 255, 160));
            painter.circle_stroke(q, 5.0, Stroke::new(1.5, Color32::BLACK));
        }
    }

    pub(super) fn shapes_panel(&mut self, ctx: &egui::Context, rect: Rect) {
        if !self.shapes.on || self.sk.is_none() {
            return;
        }
        let mut docks = std::mem::take(&mut self.docks);
        let mut u = std::mem::take(&mut self.shapes);
        let (mut apply, mut cancel, mut choose) = (false, false, false);
        let probe_w: std::cell::RefCell<Vec<(&'static str, Rect)>> = std::cell::RefCell::new(Vec::new());
        docks.panel(
            ctx,
            "shapes",
            Pos2::new(rect.max.x - 300.0, rect.min.y + 10.0),
            None,
            280.0,
            &tr("Shapes"),
            false,
            |ui| {
                ui.horizontal_wrapped(|ui| {
                    for (kind, label, name) in [
                        (ShapeKind::Ellipse, "Ellipse", "shape_ellipse"),
                        (ShapeKind::Superellipse, "Superellipse", "shape_superellipse"),
                        (ShapeKind::Profile, "Wing profile", "shape_profile"),
                        (ShapeKind::ProfileFile, "Profile from a file", "shape_file"),
                        (ShapeKind::Offset, "Offset", "shape_offset"),
                    ] {
                        let r = ui.selectable_label(u.kind == kind, tr(label));
                        probe_w.borrow_mut().push((name, r.rect));
                        if r.clicked() {
                            u.kind = kind;
                            u.error = None;
                        }
                    }
                });
                let field = |ui: &mut egui::Ui, label: &str, text: &mut String, unit: &str, name: &'static str| {
                    ui.label(tr(label));
                    let r = ui.add(egui::TextEdit::singleline(text).desired_width(64.0));
                    probe_w.borrow_mut().push((name, r.rect));
                    ui.label(unit);
                    ui.end_row();
                };
                egui::Grid::new("shapes_fields").num_columns(3).show(ui, |ui| {
                    match u.kind {
                        ShapeKind::Ellipse | ShapeKind::Superellipse => {
                            field(ui, "Half axis X", &mut u.rx, "mm", "shape_rx");
                            field(ui, "Half axis Y", &mut u.ry, "mm", "shape_ry");
                            if u.kind == ShapeKind::Superellipse {
                                field(ui, "Exponent", &mut u.exponent, "", "shape_exponent");
                            }
                        }
                        ShapeKind::Profile => {
                            field(ui, "Profile (four digits)", &mut u.code, "", "shape_code");
                            field(ui, "Chord", &mut u.chord, "mm", "shape_chord");
                            field(ui, "Points on a side", &mut u.points, "", "shape_points");
                        }
                        ShapeKind::ProfileFile => {
                            field(ui, "Chord", &mut u.chord, "mm", "shape_chord");
                        }
                        ShapeKind::Offset => {
                            field(ui, "Distance", &mut u.distance, "mm", "shape_distance");
                        }
                    }
                    if u.kind != ShapeKind::Offset {
                        field(ui, "Angle", &mut u.angle, "°", "shape_angle");
                    }
                });
                match u.kind {
                    ShapeKind::Profile => {
                        ui.checkbox(&mut u.open_edge, tr("Trailing edge with a thickness"));
                        ui.weak(tr("2412: camber 2 % at 40 % of the chord, thickness 12 %"));
                    }
                    ShapeKind::ProfileFile => {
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
                    ShapeKind::Offset => {
                        ui.weak(tr("Click a closed region: a positive distance makes its outline larger, a negative one smaller"));
                    }
                    _ => {}
                }
                if u.kind != ShapeKind::Offset {
                    ui.weak(crate::i18n::trf(
                        "Click in the sketch to place it (now at {}, {})",
                        &[format!("{:.2}", u.at.x), format!("{:.2}", u.at.y)],
                    ));
                }
                if let Some(e) = &u.error {
                    ui.colored_label(crate::theme::rgb(255, 120, 120), crate::i18n::tr_joined(e));
                }
                ui.horizontal(|ui| {
                    if u.kind != ShapeKind::Offset {
                        let r = ui.button(tr("Make the shape"));
                        probe_w.borrow_mut().push(("shape_apply", r.rect));
                        if r.clicked() {
                            apply = true;
                        }
                    }
                    if ui.button(tr("Close")).clicked() {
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
        if cancel {
            self.shapes_cancel();
        } else if apply {
            self.shapes_apply();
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

    /// The keys of the tool: Enter makes the shape, Esc leaves the tool.
    pub(super) fn shapes_key(&mut self, key: Key) -> bool {
        if !self.shapes.on {
            return false;
        }
        match key {
            Key::Enter if self.shapes.kind != ShapeKind::Offset => self.shapes_apply(),
            Key::Escape => self.shapes_cancel(),
            _ => return false,
        }
        true
    }

    pub(super) fn shapes_probe(&self) -> serde_json::Value {
        let s = &self.shapes;
        serde_json::json!({
            "on": s.on, "kind": format!("{:?}", s.kind), "at": [s.at.x, s.at.y], "error": s.error,
            "file": s.file.as_ref().map(|f| f.0.to_string_lossy().to_string()),
        })
    }
}

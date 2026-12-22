// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The two ways of looking inside a model that change only the picture, never the model: the **X-ray** view (Q: every body is half transparent with all its edges)
//! and the **section** (Y: a plane cuts the picture, the cut is filled with colour). They are drawn by the graphics (a clip plane in the shader), work with every tool
//! and are used by the Shell tool to show the thickness of a wall.

use super::*;
use crate::i18n::{tr, trf};

/// The section: a plane across the model.
#[derive(Clone, Debug)]
pub struct SectionUi {
    pub on: bool,
    /// 0, 1, 2: the X, Y or Z axis; 3: the plane of a face that was clicked.
    pub axis: usize,
    pub normal: DVec3,
    pub pos: f64,
    pub flip: bool,
    /// A click on a flat face takes its plane.
    pub pick: bool,
    /// The range of the position (the box of the model along the axis).
    pub lo: f64,
    pub hi: f64,
    /// The section was turned on by a tool (the Shell), not by the person: the tool turns it off again.
    pub by_tool: bool,
}

impl Default for SectionUi {
    fn default() -> Self {
        SectionUi {
            on: false,
            axis: 1,
            normal: DVec3::Y,
            pos: 0.0,
            flip: false,
            pick: false,
            lo: -50.0,
            hi: 50.0,
            by_tool: false,
        }
    }
}

impl SectionUi {
    pub fn axis_normal(&self) -> DVec3 {
        match self.axis {
            0 => DVec3::X,
            1 => DVec3::Y,
            2 => DVec3::Z,
            _ => self.normal,
        }
    }

    /// The plane for the graphics: what lies where `n . p + d` is negative is cut away.
    pub fn plane(&self) -> [f32; 4] {
        let n = self.axis_normal();
        let s = if self.flip { -1.0 } else { 1.0 };
        [
            (n.x * s) as f32,
            (n.y * s) as f32,
            (n.z * s) as f32,
            (-self.pos * s) as f32,
        ]
    }
}

impl App {
    /// The section plane for the frame, `None` when it is off.
    pub(super) fn view_clip(&self) -> Option<[f32; 4]> {
        self.section.on.then(|| self.section.plane())
    }

    fn model_box(&self) -> Option<(DVec3, DVec3)> {
        let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        scene_bounds(&self.meshes, &mut lo, &mut hi);
        (lo.x <= hi.x).then(|| (lo.as_dvec3(), hi.as_dvec3()))
    }

    /// The box of everything that is shown (for a picture that has to show all of it).
    pub(super) fn model_box_pub(&self) -> Option<(DVec3, DVec3)> {
        self.model_box()
    }

    /// The range of the position along the axis (for the tool `set_section` of the live MCP).
    pub(super) fn section_range_pub(&mut self) {
        self.section_range();
    }

    /// The range of the position along the axis, and the middle of it as the start.
    fn section_range(&mut self) {
        if let Some((lo, hi)) = self.model_box() {
            let n = self.section.axis_normal();
            let corners = [lo.x, hi.x].into_iter().flat_map(|x| {
                [lo.y, hi.y]
                    .into_iter()
                    .flat_map(move |y| [lo.z, hi.z].into_iter().map(move |z| DVec3::new(x, y, z)))
            });
            let (mut a, mut b) = (f64::MAX, f64::MIN);
            for c in corners {
                a = a.min(c.dot(n));
                b = b.max(c.dot(n));
            }
            self.section.lo = a;
            self.section.hi = b;
        }
    }

    pub(super) fn toggle_xray(&mut self) {
        self.xray = !self.xray;
        self.layers_changed = true;
        self.set_status(
            if self.xray {
                "X-ray view: every body is half transparent (Q turns it off)"
            } else {
                "Solid view"
            },
            false,
        );
    }

    pub(super) fn toggle_section(&mut self) {
        self.section.on = !self.section.on;
        self.section.by_tool = false;
        if self.section.on {
            self.section_range();
            if self.section.pos < self.section.lo
                || self.section.pos > self.section.hi
                || self.section.pos == 0.0
            {
                self.section.pos = (self.section.lo + self.section.hi) / 2.0;
            }
            self.set_status(
                "Section: choose the plane in the panel (X, Y, Z or a click on a flat face); Y turns it off",
                false,
            );
        } else {
            self.section.pick = false;
        }
        self.pick_dirty = true;
        self.layers_changed = true;
    }

    /// A tool shows what is inside: a section through the middle of the body, looking at the cut (unless the person has a section or the X-ray on already). The view as it
    /// was before is kept, and when the tool ends (`on` false) it is given back, whatever happened to the section meanwhile.
    pub(super) fn section_for_tool(&mut self, on: bool, centre: Option<DVec3>, normal: Option<DVec3>) {
        if on {
            if self.tool_view_saved.is_none() {
                self.tool_view_saved = Some((self.xray, self.section.clone()));
            }
            if self.section.on || self.xray {
                return;
            }
            // the axis that points most at the camera: the cut is seen from the front, the half near the camera is cut away
            let fwd = (self.camera.target - self.camera.eye()).normalize_or_zero();
            let f = fwd.abs();
            let axis = if f.x >= f.y && f.x >= f.z {
                0
            } else if f.y >= f.z {
                1
            } else {
                2
            };
            // parallel to a wall that was given: its own axis when it lies along one, else its plane
            let wall = normal.map(|n| n.normalize_or_zero()).filter(|n| n.length() > 0.5);
            let axis = match wall {
                Some(n) => {
                    let (ax, big) =
                        (0..3)
                            .map(|i| (i, n[i].abs()))
                            .fold((0, 0.0), |a, b| if b.1 > a.1 { b } else { a });
                    if big > 0.999 {
                        ax
                    } else {
                        self.section.normal = n;
                        3
                    }
                }
                None => axis,
            };
            self.section.axis = axis;
            let along = self.section.axis_normal();
            self.section.flip = fwd.as_dvec3().dot(along) < 0.0;
            self.section_range();
            self.section.pos = centre.map_or((self.section.lo + self.section.hi) / 2.0, |c| c.dot(along));
            self.section.on = true;
            self.section.by_tool = true;
        } else if let Some((xray, section)) = self.tool_view_saved.take() {
            self.xray = xray;
            self.section = section;
        } else {
            return;
        }
        self.pick_dirty = true;
        self.layers_changed = true;
    }

    /// While a section or the X-ray is on, a label in the view says so (the part that is cut away is not there, which looks like a fault of the drawing).
    pub(super) fn view_mode_chip_paint(&self, ui: &egui::Ui, rect: Rect) {
        let mut parts: Vec<String> = Vec::new();
        if self.section.on {
            let axis = ["X", "Y", "Z", ""][self.section.axis.min(3)];
            parts.push(trf(
                "Section is on ({} {} mm): part of the model is cut away. Y turns it off",
                &[axis.to_string(), format!("{:.1}", self.section.pos)],
            ));
        }
        if self.xray {
            parts.push(tr("X-ray is on. Q turns it off"));
        }
        if parts.is_empty() {
            return;
        }
        let painter = ui.painter().with_clip_rect(rect);
        let mut y = rect.min.y + 10.0;
        for t in parts {
            let r = crate::viewlabel::text(
                &painter,
                Pos2::new(rect.center().x, y),
                egui::Align2::CENTER_TOP,
                t,
                egui::FontId::proportional(14.0),
                crate::theme::rgb(255, 190, 90),
            );
            y = r.max.y + 6.0;
        }
    }

    /// A click on a flat face while the section waits for a face: its plane is the section.
    pub(super) fn section_pick_click(
        &mut self,
        resp: &egui::Response,
        hovered_face: Option<(BodyId, u32)>,
    ) -> bool {
        if !(self.section.on && self.section.pick) || !resp.clicked_by(PointerButton::Primary) {
            return false;
        }
        let Some((b, f)) = hovered_face else { return true };
        let Some(meta) = self.entry(b).and_then(|m| m.faces.get(f as usize)).cloned() else {
            return true;
        };
        if meta.kind != FaceKind::Plane {
            self.set_status(
                "The section takes the plane of a flat face; this face is curved",
                true,
            );
            return true;
        }
        let n = meta.normal.normalize_or_zero();
        self.section.axis = 3;
        self.section.normal = n;
        self.section.pos = n.dot(meta.centroid.as_dvec3());
        // the part in front of the face is cut away: the body behind it stays
        self.section.flip = true;
        self.section.pick = false;
        self.section_range();
        self.pick_dirty = true;
        self.layers_changed = true;
        true
    }

    #[allow(deprecated)]
    pub(super) fn section_panel(&mut self, ctx: &egui::Context, rect: Rect) {
        if !self.section.on {
            return;
        }
        let mut docks = std::mem::take(&mut self.docks);
        let mut s = self.section.clone();
        let mut close = false;
        let probe_w: std::cell::RefCell<Vec<(&'static str, Rect)>> = std::cell::RefCell::new(Vec::new());
        docks.panel(
            ctx,
            "section",
            Pos2::new(rect.min.x + 12.0, rect.max.y - 190.0),
            None,
            260.0,
            &tr("Section"),
            false,
            |ui| {
                ui.horizontal(|ui| {
                    for (i, n) in ["X", "Y", "Z"].into_iter().enumerate() {
                        let r = ui.selectable_label(s.axis == i, n);
                        probe_w
                            .borrow_mut()
                            .push((["section_x", "section_y", "section_z"][i], r.rect));
                        if r.clicked() {
                            s.axis = i;
                        }
                    }
                    let r = ui.selectable_label(s.axis == 3 || s.pick, tr("A face"));
                    probe_w.borrow_mut().push(("section_face", r.rect));
                    if r.clicked() {
                        s.pick = !s.pick;
                    }
                });
                if s.pick {
                    ui.colored_label(crate::theme::rgb(255, 200, 100), tr("Click a flat face"));
                }
                ui.horizontal(|ui| {
                    ui.label(tr("Position"));
                    let r = ui.add(crate::numfield::drag(&mut s.pos).speed(0.5).suffix(" mm"));
                    probe_w.borrow_mut().push(("section_pos", r.rect));
                });
                let (lo, hi) = (s.lo, s.hi.max(s.lo + 1e-6));
                ui.add(crate::numfield::slider(&mut s.pos, lo..=hi).show_value(false));
                ui.horizontal(|ui| {
                    let r = ui.checkbox(&mut s.flip, tr("The other side"));
                    probe_w.borrow_mut().push(("section_flip", r.rect));
                    if ui.button(tr("Turn off")).clicked() {
                        close = true;
                    }
                });
                ui.weak(tr("Only the picture is cut; the model is not changed"));
            },
        );
        self.docks = docks;
        for (n, r) in probe_w.into_inner() {
            self.probe_widget(n, r);
        }
        let axis_changed = s.axis != self.section.axis;
        let changed = s.axis != self.section.axis
            || s.pos != self.section.pos
            || s.flip != self.section.flip
            || s.pick != self.section.pick;
        self.section = s;
        if axis_changed {
            self.section_range();
            self.section.pos = (self.section.lo + self.section.hi) / 2.0;
        }
        if close {
            self.section.on = false;
            self.section.pick = false;
            self.section.by_tool = false;
        }
        if changed || close {
            self.pick_dirty = true;
            self.layers_changed = true;
        }
    }

    /// The colour swatches of the right button menu of a body (one click chooses), and a picker for any other colour; gives the colour that was chosen.
    fn colour_choice(
        ui: &mut egui::Ui,
        current: [f32; 3],
        seen: &mut Vec<(&'static str, Rect)>,
    ) -> Option<[f32; 3]> {
        const SWATCHES: [[f32; 3]; 12] = [
            [0.72, 0.76, 0.82],
            [0.90, 0.30, 0.30],
            [0.95, 0.60, 0.20],
            [0.95, 0.85, 0.30],
            [0.45, 0.78, 0.40],
            [0.30, 0.75, 0.70],
            [0.30, 0.55, 0.90],
            [0.55, 0.40, 0.85],
            [0.88, 0.45, 0.75],
            [0.95, 0.95, 0.95],
            [0.45, 0.45, 0.48],
            [0.12, 0.12, 0.14],
        ];
        let mut chosen = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(3.0, 3.0);
            for (i, c) in SWATCHES.into_iter().enumerate() {
                let col = Color32::from_rgb((c[0] * 255.0) as u8, (c[1] * 255.0) as u8, (c[2] * 255.0) as u8);
                let r = ui.add(egui::Button::new("").fill(col).min_size(egui::vec2(20.0, 20.0)));
                if i == 1 {
                    seen.push(("ctx_swatch_red", r.rect));
                }
                if r.clicked() {
                    chosen = Some(c);
                }
            }
        });
        let mut rgb = current;
        ui.horizontal(|ui| {
            ui.label(tr("Other colour"));
            if ui.color_edit_button_rgb(&mut rgb).changed() {
                chosen = Some(rgb);
            }
        });
        chosen
    }

    /// The part of the right button menu of a body that is about how it looks: X-ray of this body alone, the colour of the body, the colour of the face under the pointer.
    /// Gives the command when a colour was chosen.
    pub(super) fn body_look_menu(
        &mut self,
        ui: &mut egui::Ui,
        body: BodyId,
        face: Option<u32>,
    ) -> Option<Command> {
        let mut cmd = None;
        // a body that is one of several marked bodies: the X-ray and the colour are for all of them
        let marked = self.marked_bodies();
        let group: Vec<BodyId> = if marked.len() > 1 && marked.contains(&body) {
            marked
        } else {
            vec![body]
        };
        let mut on = self.xray_bodies.contains(&body);
        let r = ui.checkbox(&mut on, tr("X-ray of this body only"));
        self.probe_widget("ctx_xray_body", r.rect);
        if r.clicked() {
            for id in &group {
                if on {
                    self.xray_bodies.insert(*id);
                } else {
                    self.xray_bodies.remove(id);
                }
            }
            self.layers_changed = true;
            ui.close();
        }
        let r = ui.add(
            crate::numfield::slider(&mut self.xray_transparency, 0.0..=0.95).text(tr("X-ray transparency")),
        );
        self.probe_widget("ctx_xray_transparency", r.rect);
        if r.changed() {
            self.layers_changed = true;
        }
        let current = self.doc.body(body).map_or([0.7; 3], |b| b.color);
        let mut seen: Vec<(&'static str, Rect)> = Vec::new();
        let m = ui.menu_button(tr("Body colour"), |ui| {
            if let Some(c) = Self::colour_choice(ui, current, &mut seen) {
                cmd = Some(if group.len() > 1 {
                    Command::SetBodiesColor {
                        bodies: group.clone(),
                        color: c,
                    }
                } else {
                    Command::SetBodyColor { body, color: c }
                });
            }
        });
        self.probe_widget("ctx_body_colour", m.response.rect);
        for (n, r) in seen.drain(..) {
            self.probe_widget(n, r);
        }
        // the material of all the marked bodies (the list of the strength analysis, as in the Selection panel)
        let m = ui.menu_button(tr("Material"), |ui| {
            for (i, mat) in rolidium_materials::all().iter().enumerate() {
                let d = (mat.density_g_cm3() * 1000.0).round() / 1000.0;
                let item = ui.button(format!("{} ({d} g/cm³)", mat.name));
                self.probe_widget(&format!("ctx_material_{i}"), item.rect);
                if item.clicked() {
                    cmd = Some(Command::SetBodiesMaterial {
                        bodies: group.clone(),
                        material: if i == 0 {
                            None
                        } else {
                            Some(rolidium_doc::Material {
                                name: mat.name.clone(),
                                density: d,
                            })
                        },
                    });
                    ui.close();
                }
            }
        });
        self.probe_widget("ctx_material", m.response.rect);
        if let Some(f) = face {
            let mut seen_face: Vec<(&'static str, Rect)> = Vec::new();
            let m = ui.menu_button(tr("Face colour"), |ui| {
                let has = self
                    .doc
                    .face_colors_of(body)
                    .iter()
                    .find(|(x, _)| *x == f)
                    .map(|(_, c)| *c);
                if let Some(c) = Self::colour_choice(ui, has.unwrap_or(current), &mut seen_face) {
                    cmd = Some(Command::SetFaceColor {
                        body,
                        face: FaceId(f),
                        color: Some(c),
                    });
                }
                if has.is_some() && ui.button(tr("Back to the colour of the body")).clicked() {
                    cmd = Some(Command::SetFaceColor {
                        body,
                        face: FaceId(f),
                        color: None,
                    });
                }
            });
            self.probe_widget("ctx_face_colour", m.response.rect);
            for (n, r) in seen_face.drain(..) {
                let n = if n == "ctx_swatch_red" {
                    "ctx_face_swatch_red"
                } else {
                    n
                };
                self.probe_widget(n, r);
            }
        }
        cmd
    }
}

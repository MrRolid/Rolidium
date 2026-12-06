// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The Combine tool: pick a target body and one or more tool bodies, then merge, cut or intersect.

use super::*;
use crate::i18n::tr;
use rolidium_doc::CombineOp;

pub struct CombineUi {
    pub target: Option<BodyId>,
    pub tools: Vec<BodyId>,
    pub op: CombineOp,
    pub keep: bool,
    /// A merge keeps the colour of every body on the faces that come from it (on by default).
    pub source_colors: bool,
}

impl Default for CombineUi {
    fn default() -> Self {
        CombineUi {
            target: None,
            tools: Vec::new(),
            op: CombineOp::Merge,
            keep: false,
            source_colors: true,
        }
    }
}

impl App {
    /// All edges of a body as line pairs (for highlighting a whole body).
    pub(super) fn body_edge_lines(&self, body: BodyId) -> Vec<Vec3> {
        self.entry(body)
            .map(|m| {
                m.mesh
                    .edges
                    .iter()
                    .flat_map(|e| e.points.windows(2).flat_map(|w| [w[0], w[1]]).collect::<Vec<_>>())
                    .collect()
            })
            .unwrap_or_default()
    }

    pub(super) fn combine_input(&mut self, resp: &egui::Response) {
        let hover = if resp.hovered() {
            self.hovered_face().map(|(b, _)| b)
        } else {
            None
        };
        if hover != self.hover_body {
            self.hover_body = hover;
            self.layers_changed = true;
        }
        if resp.clicked_by(PointerButton::Primary) {
            if let Some(b) = hover {
                let c = &mut self.combine;
                if c.target.is_none() {
                    c.target = Some(b);
                } else if c.target == Some(b) {
                    c.target = None;
                } else if let Some(i) = c.tools.iter().position(|t| *t == b) {
                    c.tools.remove(i);
                } else {
                    c.tools.push(b);
                }
                self.layers_changed = true;
            }
        }
    }

    /// The name of a solid or a mesh.
    fn body_or_mesh_name(&self, id: BodyId) -> Option<String> {
        self.doc
            .body(id)
            .map(|b| b.name.clone())
            .or_else(|| self.doc.mesh(id).map(|m| m.name.clone()))
    }

    pub(super) fn apply_combine(&mut self) {
        let (Some(target), false) = (self.combine.target, self.combine.tools.is_empty()) else {
            self.set_status("Click the target body, then the bodies to combine with it", true);
            return;
        };
        if !self.idle() {
            return;
        }
        self.pending = None;
        let cmd = Command::Combine {
            tolerance: 0.0,
            target,
            tools: self.combine.tools.clone(),
            op: self.combine.op,
            keep_tools: self.combine.keep,
            source_colors: self.combine.source_colors,
        };
        self.combine_sent = Some(cmd.clone());
        self.submit(cmd);
        self.combine.target = None;
        self.combine.tools.clear();
        self.layers_changed = true;
        self.set_status("Computing…", false);
    }

    pub(super) fn combine_layers(&self) -> Vec<PreviewDraw> {
        let mut out = Vec::new();
        if let Some(b) = self.hover_body {
            out.push(PreviewDraw {
                thick: self.body_edge_lines(b),
                thick_color: [1.0, 0.72, 0.25, 1.0],
                ..Default::default()
            });
        }
        if self.tool != Tool::Combine {
            return out;
        }
        if let Some(t) = self.combine.target {
            out.push(PreviewDraw {
                thick: self.body_edge_lines(t),
                thick_color: [0.25, 0.85, 1.0, 1.0],
                ..Default::default()
            });
        }
        let tools: Vec<Vec3> = self
            .combine
            .tools
            .iter()
            .flat_map(|t| self.body_edge_lines(*t))
            .collect();
        if !tools.is_empty() {
            out.push(PreviewDraw {
                thick: tools,
                thick_color: [0.95, 0.35, 0.95, 1.0],
                ..Default::default()
            });
        }
        out
    }

    #[allow(deprecated)]
    pub(super) fn combine_panel(&mut self, ctx: &egui::Context, rect: Rect) {
        if self.tool != Tool::Combine {
            return;
        }
        let mut apply = false;
        let mut cancel = false;
        let mut docks = std::mem::take(&mut self.docks);
        let dock = docks.panel(
            ctx,
            "combine",
            Pos2::new(rect.max.x - 250.0, rect.min.y + 10.0),
            if docks.is_moved("combine") {
                self.combine.target.and_then(|b| self.body_center_screen(b, rect))
            } else {
                None
            },
            230.0,
            &tr("Combine"),
            false,
            |ui| {
                let t = match self.combine.target.and_then(|b| self.body_or_mesh_name(b)) {
                    Some(n) => n,
                    None => tr("click the target body"),
                };
                ui.horizontal(|ui| {
                    ui.colored_label(crate::theme::rgb(64, 217, 255), tr("Target"));
                    ui.label(t);
                });
                let names: Vec<String> = self
                    .combine
                    .tools
                    .iter()
                    .filter_map(|b| self.body_or_mesh_name(*b))
                    .collect();
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(crate::theme::rgb(242, 89, 242), tr("Tools"));
                    ui.label(if names.is_empty() {
                        tr("click the other bodies")
                    } else {
                        names.join(", ")
                    });
                });
                ui.horizontal(|ui| {
                    for (o, n) in [
                        (CombineOp::Merge, "Merge"),
                        (CombineOp::Cut, "Cut"),
                        (CombineOp::Intersect, "Intersect"),
                    ] {
                        let r = ui.selectable_value(&mut self.combine.op, o, tr(n));
                        self.probe_widget(&format!("combine_op_{}", n.to_lowercase()), r.rect);
                    }
                });
                ui.add_enabled(
                    self.combine.op != CombineOp::Merge,
                    egui::Checkbox::new(&mut self.combine.keep, tr("Keep tools")),
                )
                .on_hover_text(tr("The subtracted or intersected bodies stay in the document"));
                let r = ui
                    .add_enabled(
                        self.combine.op == CombineOp::Merge,
                        egui::Checkbox::new(
                            &mut self.combine.source_colors,
                            tr("Keep the colours of the bodies"),
                        ),
                    )
                    .on_hover_text(tr("The faces that come from a body keep the colour of that body"));
                self.probe_widget("combine_source_colors", r.rect);
                ui.horizontal(|ui| {
                    let r = ui.button(tr("Apply"));
                    self.probe_widget("combine_apply", r.rect);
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
        let _ = dock;
        if apply {
            self.apply_combine();
        }
        if cancel {
            self.combine.target = None;
            self.combine.tools.clear();
            self.layers_changed = true;
        }
    }
}

impl App {
    /// The question when bodies that should be merged do not touch exactly (a gap of a clearance): fill it with a tolerance, or leave the bodies as they are (D134).
    #[allow(deprecated)]
    pub(super) fn combine_window(&mut self, ctx: &egui::Context) {
        let Some((_, gap, _)) = &self.combine_ask else {
            return;
        };
        let gap = *gap;
        let text = trf(
            "The bodies do not touch exactly, the gap or overlap is about {} mm. Merge with a tolerance of {} mm?",
            &[format!("{gap:.2}"), format!("{gap:.2}")],
        );
        let mut answer = None;
        egui::Window::new(tr("The bodies do not touch exactly"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_max_width(380.0);
                ui.label(text);
                ui.weak(tr("The gap is filled by the merge: the faces on the two sides of it are taken as one. If the gap is a clearance that must stay (a rail and its carriage), leave the bodies as two."));
                ui.horizontal(|ui| {
                    let r = ui.button(tr("Merge with the tolerance"));
                    self.probe_widget("combine_tolerance_yes", r.rect);
                    if r.clicked() {
                        answer = Some(true);
                    }
                    let c = ui.button(tr("Cancel"));
                    self.probe_widget("combine_tolerance_no", c.rect);
                    if c.clicked() {
                        answer = Some(false);
                    }
                });
            });
        match answer {
            Some(true) => {
                if let Some((cmd, gap, _)) = self.combine_ask.take() {
                    self.combine_sent = Some(cmd.clone());
                    self.submit(cmd);
                    self.set_status(
                        trf("Merging with a tolerance of {} mm", &[format!("{gap:.2}")]),
                        false,
                    );
                }
            }
            Some(false) => self.combine_ask = None,
            None => {}
        }
    }
}

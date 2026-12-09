// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Copies in a sketch (D168): Ctrl+C, Ctrl+V and Ctrl+D for the selected shapes and for a whole sketch chosen in the tree. The clipboard of the program is one for
//! bodies and shapes: Ctrl+V puts in what was copied last. Shapes are pasted into the open sketch (moved a little when it is the plane they came from), or, outside
//! a sketch, into a new sketch on the marked flat face, on the plane of the sketch chosen in the tree, or on their own plane. What is pasted is selected, so a drag
//! takes it away at once. Each paste is one command (one Undo).

use super::clipboard::{Clip, ShapeClip, CLIP_TEXT};
use super::*;
use rolidium_doc::rolidium_sketch::{EntityId, ShapeCopy, Sketch};

/// What the menu of a sketch in the tree asked for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SketchClipAct {
    Copy,
    Duplicate,
    Paste,
}

/// The shapes moved and turned (about `pivot`).
fn moved_copies(shapes: &[ShapeCopy], delta: DVec2, angle: f64, pivot: DVec2) -> Vec<ShapeCopy> {
    if delta == DVec2::ZERO && angle == 0.0 {
        return shapes.to_vec();
    }
    let mut tmp = Sketch::new();
    let Ok(ids) = tmp.paste_shapes(shapes) else {
        return shapes.to_vec();
    };
    if tmp.transform(&ids, delta, angle, pivot).is_err() {
        return shapes.to_vec();
    }
    let all: Vec<EntityId> = tmp.entities().iter().map(|(i, _)| *i).collect();
    tmp.copy_shapes(&all)
}

impl App {
    /// The step by which a paste or a duplicate on the plane it came from is moved: five steps of the grid (5 mm without a grid).
    fn paste_step(&self) -> DVec2 {
        let g = if self.settings.grid_step > 0.0 {
            self.settings.grid_step
        } else {
            1.0
        };
        DVec2::splat(5.0 * g)
    }

    /// The shapes that Ctrl+C would take now: the selected shapes, or the whole sketch chosen in the tree (when no body is marked).
    fn shape_clip_now(&self) -> Option<ShapeClip> {
        if let Some((s, ids)) = self.selected_shapes() {
            let sk = self.doc.sketch(s)?;
            return Some(ShapeClip {
                shapes: sk.sketch.copy_shapes(&ids),
                plane: sk.plane,
                body: sk.target,
                sketch_name: None,
            });
        }
        if self.marked_bodies().is_empty() {
            if let Some(s) = self.sketch_sel {
                return self.sketch_clip(s);
            }
        }
        None
    }

    fn sketch_clip(&self, s: SketchId) -> Option<ShapeClip> {
        let sk = self.doc.sketch(s)?;
        let all: Vec<EntityId> = sk.sketch.entities().iter().map(|(i, _)| *i).collect();
        (!all.is_empty()).then(|| ShapeClip {
            shapes: sk.sketch.copy_shapes(&all),
            plane: sk.plane,
            body: sk.target,
            sketch_name: Some(sk.name.clone()),
        })
    }

    /// Ctrl+C on shapes: `true` when shapes were copied (else the bodies are, as before).
    pub(super) fn copy_shapes_marked(&mut self, ctx: &egui::Context) -> bool {
        let Some(sc) = self.shape_clip_now() else {
            return false;
        };
        self.put_shape_clip(ctx, sc);
        true
    }

    fn put_shape_clip(&mut self, ctx: &egui::Context, sc: ShapeClip) {
        let n = sc.shapes.len();
        ctx.request_repaint();
        self.clip_text = Some(format!("{CLIP_TEXT}{n} shapes"));
        let whole = sc.sketch_name.is_some();
        self.clip = Some(Clip {
            copies: Vec::new(),
            group: None,
            shapes: Some(sc),
        });
        self.set_status(
            if whole {
                tr("The sketch is copied (Ctrl+V puts a copy on the marked face, on the plane of the sketch chosen in the tree, or on its own plane)")
            } else {
                crate::i18n::trf("{} shapes copied (Ctrl+V puts copies into the sketch)", &[n.to_string()])
            },
            false,
        );
    }

    /// The menu of a sketch in the tree.
    pub(super) fn sketch_clip_act(&mut self, ctx: &egui::Context, act: SketchClipAct, s: SketchId) {
        match act {
            SketchClipAct::Copy => {
                if let Some(sc) = self.sketch_clip(s) {
                    self.put_shape_clip(ctx, sc);
                }
            }
            SketchClipAct::Duplicate => {
                if let Some(sc) = self.sketch_clip(s) {
                    let shapes = moved_copies(&sc.shapes, self.paste_step(), 0.0, DVec2::ZERO);
                    self.paste_new_sketch(sc.plane, sc.body, shapes);
                }
            }
            SketchClipAct::Paste => {
                self.sketch_sel = Some(s);
                self.paste_clip();
            }
        }
    }

    /// Ctrl+V of shapes.
    pub(super) fn paste_shape_clip(&mut self, sc: ShapeClip) {
        if !self.idle() {
            return;
        }
        // into the open sketch
        if let Some(sm) = &self.sk {
            let same = sm.plane.same_plane(&sc.plane);
            let shapes = if same {
                moved_copies(&sc.shapes, self.paste_step(), 0.0, DVec2::ZERO)
            } else {
                sc.shapes.clone()
            };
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
            self.paste_into(target, shapes);
            return;
        }
        // a new sketch: on the marked flat face, on the plane of the sketch chosen in the tree, or on its own plane
        let face = self
            .selection
            .first()
            .copied()
            .filter(|_| self.selection.len() == 1)
            .and_then(|(b, f)| {
                let solid = &self.doc.body(b)?.solid;
                let i = solid.face_info(rolidium_kernel::FaceId(f)).ok()?;
                (i.kind == FaceKind::Plane).then(|| (PlaneDef::from_face(i.origin, i.normal), Some(b)))
            });
        // shapes (not a whole sketch) go into the sketch chosen in the tree, or back into a sketch of the plane they came from
        let whole = sc.sketch_name.is_some();
        let chosen = self
            .sketch_sel
            .and_then(|s| self.doc.sketch(s))
            .map(|k| (k.id, k.plane, k.target));
        let home = self
            .doc
            .sketches()
            .iter()
            .find(|k| k.target == sc.body && k.plane.same_plane(&sc.plane))
            .map(|k| k.id);
        let (target, same) = match (face, chosen) {
            (Some((p, b)), _) => (SketchTarget::New { plane: p, body: b }, false),
            (None, Some((id, p, b))) => (
                if whole {
                    SketchTarget::New { plane: p, body: b }
                } else {
                    SketchTarget::Existing(id)
                },
                p.same_plane(&sc.plane),
            ),
            (None, None) => match home.filter(|_| !whole) {
                Some(id) => (SketchTarget::Existing(id), true),
                None => (
                    SketchTarget::New {
                        plane: sc.plane,
                        body: sc.body,
                    },
                    true,
                ),
            },
        };
        let shapes = if same {
            moved_copies(&sc.shapes, self.paste_step(), 0.0, DVec2::ZERO)
        } else {
            sc.shapes.clone()
        };
        self.paste_into(target, shapes);
    }

    fn paste_new_sketch(&mut self, plane: PlaneDef, body: Option<BodyId>, shapes: Vec<ShapeCopy>) {
        self.paste_into(SketchTarget::New { plane, body }, shapes);
    }

    /// Puts the shapes in with one command and selects them.
    fn paste_into(&mut self, target: SketchTarget, shapes: Vec<ShapeCopy>) {
        if !self.idle() {
            return;
        }
        let n = shapes.len();
        let into = match &target {
            SketchTarget::Existing(id) => Some(*id),
            _ => None,
        };
        match self.doc.apply(Command::AddShapes { target, shapes }) {
            Ok(c) => {
                let s = c.created_sketch.or(into);
                if let (Some(id), Some(sm)) = (c.created_sketch, self.sk.as_mut()) {
                    if sm.sketch.is_none() {
                        sm.sketch = Some(id);
                    }
                }
                self.clear_selection();
                if let Some(s) = s {
                    self.entity_multi = c.created_entities.iter().map(|e| (s, *e)).collect();
                    self.entity_sel = self.entity_multi.last().copied();
                }
                self.layers_changed = true;
                self.set_status(
                    crate::i18n::trf(
                        "{} shapes pasted: drag them away, or press M to move them by a number (Ctrl+Z takes them back)",
                        &[n.to_string()],
                    ),
                    false,
                );
            }
            Err(e) => self.set_status(tr(&e.to_string()), true),
        }
    }

    /// Ctrl+D on shapes: copies in the same sketch, moved a little, selected. `true`: there were shapes to duplicate.
    pub(super) fn duplicate_shapes(&mut self) -> bool {
        if let Some((s, ids)) = self.selected_shapes() {
            self.copy_shapes_moved(s, &ids, self.paste_step(), 0.0, DVec2::ZERO);
            return true;
        }
        if self.marked_bodies().is_empty() {
            if let Some(s) = self.sketch_sel {
                if let Some(sc) = self.sketch_clip(s) {
                    let shapes = moved_copies(&sc.shapes, self.paste_step(), 0.0, DVec2::ZERO);
                    self.paste_new_sketch(sc.plane, sc.body, shapes);
                    return true;
                }
            }
        }
        false
    }

    /// Copies of the shapes `ids` of the sketch `s`, moved and turned, in the same sketch.
    pub(super) fn copy_shapes_moved(
        &mut self,
        s: SketchId,
        ids: &[EntityId],
        delta: DVec2,
        angle: f64,
        pivot: DVec2,
    ) {
        let Some(sk) = self.doc.sketch(s) else { return };
        let shapes = moved_copies(&sk.sketch.copy_shapes(ids), delta, angle, pivot);
        self.paste_into(SketchTarget::Existing(s), shapes);
    }

    /// The shapes that border a region (whole), for the menu of a region.
    pub(super) fn region_shapes(&self, s: SketchId, region: usize) -> Vec<EntityId> {
        let Some(sk) = self.doc.sketch(s) else {
            return Vec::new();
        };
        let Some(r) = sk.sketch.regions().into_iter().nth(region) else {
            return Vec::new();
        };
        sk.sketch.whole_shapes(&r.border_entities)
    }

    /// The items Copy, Duplicate and Paste of the menu over a shape or a region (`ids`: the shapes under the menu).
    pub(super) fn shape_menu_items(&mut self, ui: &mut egui::Ui, s: SketchId, ids: Vec<EntityId>) {
        let ctx = ui.ctx().clone();
        let r = ui.button(tr("Copy"));
        self.probe_widget("ctx_copy_shapes", r.rect);
        if r.clicked() {
            // the shapes under the menu, with the others that are selected when it is one of them
            let ids = match self.selected_shapes() {
                Some((ss, sel)) if ss == s && ids.iter().any(|i| sel.contains(i)) => sel,
                _ => ids.clone(),
            };
            if let Some(sk) = self.doc.sketch(s) {
                let sc = ShapeClip {
                    shapes: sk.sketch.copy_shapes(&ids),
                    plane: sk.plane,
                    body: sk.target,
                    sketch_name: None,
                };
                self.put_shape_clip(&ctx, sc);
            }
            ui.close();
        }
        let r = ui.button(tr("Duplicate"));
        self.probe_widget("ctx_duplicate_shapes", r.rect);
        if r.clicked() {
            let ids = match self.selected_shapes() {
                Some((ss, sel)) if ss == s && ids.iter().any(|i| sel.contains(i)) => sel,
                _ => ids,
            };
            self.copy_shapes_moved(s, &ids, self.paste_step(), 0.0, DVec2::ZERO);
            ui.close();
        }
        let can = self.clip.is_some();
        let r = ui.add_enabled(can, egui::Button::new(tr("Paste")));
        self.probe_widget("ctx_paste", r.rect);
        if r.clicked() {
            self.paste_clip();
            ui.close();
        }
    }
}

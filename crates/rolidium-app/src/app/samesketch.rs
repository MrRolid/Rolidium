// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! One sketch per plane (D171): a sketch started on a plane or a face where a visible sketch already lies continues in it, and opening a sketch joins the other
//! visible sketches of its plane into it (one step of Undo), so the shapes of the plane cut each other and close regions together. A sketch laid on the end of a
//! curve and a sketch that is a source of a body (a loft, a sweep, a path, a fill) are left as they are. Documents are not changed when they are opened.

use super::trimtool::coplanar;
use super::*;

impl App {
    /// The visible sketches lying in `plane` (with either normal) that may be joined.
    fn joinable_sketches(&self, plane: &PlaneDef) -> Vec<SketchId> {
        self.doc
            .sketches()
            .iter()
            .filter(|s| {
                s.visible && s.anchor.is_none() && coplanar(&s.plane, plane) && !self.doc.sketch_is_used(s.id)
            })
            .map(|s| s.id)
            .collect()
    }

    /// The sketch to continue in on `plane`: the one of the body `body` first, then any other.
    pub(super) fn sketch_to_continue(&self, plane: &PlaneDef, body: Option<BodyId>) -> Option<SketchId> {
        let list = self.joinable_sketches(plane);
        list.iter()
            .copied()
            .find(|id| self.doc.sketch(*id).is_some_and(|s| s.target == body))
            .or(list.first().copied())
    }

    /// Joins the other visible sketches of the plane of `keep` into it and says so in the status line.
    pub(super) fn join_plane_sketches(&mut self, keep: SketchId) {
        let Some(k) = self.doc.sketch(keep) else {
            return;
        };
        if k.anchor.is_some() || self.doc.sketch_is_used(keep) {
            return;
        }
        let plane = k.plane;
        let into = k.name.clone();
        let from: Vec<SketchId> = self
            .joinable_sketches(&plane)
            .into_iter()
            .filter(|id| *id != keep)
            .collect();
        if from.is_empty() {
            return;
        }
        let names: Vec<String> = from
            .iter()
            .filter_map(|id| self.doc.sketch(*id))
            .map(|s| format!("'{}'", s.name))
            .collect();
        match self.doc.apply(Command::JoinSketches { into: keep, from }) {
            Ok(_) => {
                self.layers_changed = true;
                self.regions_rev = u64::MAX;
                self.set_status(
                    trf(
                        "The sketches of this plane are one sketch now: {} joined into '{}' (Ctrl+Z takes it back)",
                        &[names.join(", "), into],
                    ),
                    false,
                );
            }
            Err(e) => self.set_status(e.to_string(), true),
        }
    }
}

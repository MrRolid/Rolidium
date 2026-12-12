// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Questions to the kernel that the window needs in every frame (is a cylindrical face a whole pin or hole, does a region lie on the material of a body): on a body of many
//! freeform faces (a thread along a helix) one answer takes a tenth of a second, and asked in every frame it took the window down to a few frames a second. The answer is kept
//! by the solid (`Solid::cylinder_info_known`, `Solid::contains_point_known`); when it is not known yet the question runs on a thread of its own, the window goes on with what it
//! knew and draws again when the answer is there. Nothing of this calls the kernel on the thread of the window.

use super::App;
use rolidium_kernel::{CylinderInfo, DVec3, FaceId, Solid};
use std::collections::HashSet;
use std::sync::{Arc, Mutex};

/// The questions that are being answered (a question is asked once at a time).
#[derive(Default)]
pub(crate) struct Asked(Arc<Mutex<HashSet<String>>>);

impl App {
    fn ask(&self, key: String, solid: Solid, job: impl FnOnce(&Solid) + Send + 'static) {
        let Ok(mut g) = self.bg_asked.0.lock() else { return };
        if !g.insert(key.clone()) {
            return;
        }
        drop(g);
        let asked = self.bg_asked.0.clone();
        let ctx = self.egui_ctx.clone();
        let started = std::thread::Builder::new()
            .name("rolidium-ask".into())
            .stack_size(64 << 20)
            .spawn(move || {
                job(&solid);
                if let Ok(mut g) = asked.lock() {
                    g.remove(&key);
                }
                ctx.request_repaint();
            });
        if started.is_err() {
            if let Ok(mut g) = self.bg_asked.0.lock() {
                g.clear();
            }
        }
    }

    /// `Solid::cylinder_info` without waiting: `None` while it is being worked out.
    pub(super) fn cylinder_info_soon(&self, solid: &Solid, face: FaceId) -> Option<Option<CylinderInfo>> {
        if let Some(c) = solid.cylinder_info_known(face) {
            return Some(c);
        }
        self.ask(
            format!("cyl:{}:{}", solid.shape_id(), face.0),
            solid.clone(),
            move |s| {
                let _ = s.cylinder_info(face);
            },
        );
        None
    }

    /// `Solid::contains_point` without waiting: `None` while it is being worked out.
    pub(super) fn contains_point_soon(&self, solid: &Solid, p: DVec3) -> Option<bool> {
        if let Some(v) = solid.contains_point_known(p) {
            return Some(v);
        }
        self.ask(
            format!(
                "in:{}:{:x}:{:x}:{:x}",
                solid.shape_id(),
                p.x.to_bits(),
                p.y.to_bits(),
                p.z.to_bits()
            ),
            solid.clone(),
            move |s| {
                let _ = s.contains_point(p);
            },
        );
        None
    }

    /// The outline of a face without waiting: `None` while it is being worked out.
    pub(super) fn face_outline_soon(
        &self,
        solid: &Solid,
        face: FaceId,
        deflection: f64,
    ) -> Option<Vec<Vec<glam::Vec3>>> {
        if let Some(o) = solid.face_outline_known(face, deflection) {
            return Some(o);
        }
        self.ask(
            format!("outline:{}:{}:{}", solid.shape_id(), face.0, deflection),
            solid.clone(),
            move |s| {
                let _ = s.face_outline(face, deflection);
            },
        );
        None
    }
}

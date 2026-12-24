// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The probe for the scripted window tests: with `ROLIDIUM_PROBE=<file>` the program writes a small JSON file several times a second with what a
//! script needs to drive and to check the window: where points of the model are on the screen (`ROLIDIUM_PROBE_POINTS="name=x,y,z;..."`), the status
//! line, the tool, the bodies with their volumes and the holes in them, the links, the hovered face and the live distances. Nothing is written
//! without the variable, and nothing is ever sent anywhere.

use super::*;
use crate::sketchmode::EdgeEdit;
use serde_json::{json, Value};
use std::time::{Duration, Instant};

pub struct Probe {
    path: std::path::PathBuf,
    points: Vec<(String, DVec3)>,
    last: Option<Instant>,
    frame: u64,
    ppp: f32,
    /// `ROLIDIUM_PROBE_IDLE=1`: the probe does not wake the window and is written at every frame, so that the frame counter shows the frames the program draws by itself.
    idle: bool,
}

impl Probe {
    /// Reads the variables; `None` without `ROLIDIUM_PROBE`.
    pub fn from_env() -> Option<Probe> {
        let path = std::env::var_os("ROLIDIUM_PROBE")?;
        let mut points = Vec::new();
        if let Ok(list) = std::env::var("ROLIDIUM_PROBE_POINTS") {
            for item in list.split(';') {
                let Some((name, xyz)) = item.split_once('=') else {
                    continue;
                };
                let v: Vec<f64> = xyz.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                if let [x, y, z] = v[..] {
                    points.push((name.trim().to_string(), DVec3::new(x, y, z)));
                }
            }
        }
        Some(Probe {
            path: path.into(),
            points,
            last: None,
            frame: 0,
            ppp: 1.0,
            idle: std::env::var_os("ROLIDIUM_PROBE_IDLE").is_some(),
        })
    }
}

impl App {
    /// The rectangles of the fields and of the labels drawn beside the cursor in the last frame.
    fn probe_view_labels(&self) -> serde_json::Value {
        let (f, l) = crate::viewlabel::last_frame();
        let r = |v: Vec<Rect>| -> Vec<serde_json::Value> {
            v.iter()
                .map(|r| {
                    json!([
                        round3(f64::from(r.min.x)),
                        round3(f64::from(r.min.y)),
                        round3(f64::from(r.max.x)),
                        round3(f64::from(r.max.y))
                    ])
                })
                .collect()
        };
        json!({"fields": r(f), "labels": r(l)})
    }

    /// Notes where a widget is (the middle of `r`, in points), so that a script can click it. Nothing happens without the probe.
    pub(super) fn probe_widget(&self, name: &str, r: Rect) {
        if self.probe.is_some() {
            let mut w = self.probe_widgets.borrow_mut();
            w.retain(|(n, _)| n != name);
            w.push((name.to_string(), r));
        }
    }

    /// Called once per frame: writes the file when it is time (and keeps the window repainting so that a script always sees a recent state).
    pub(super) fn probe_tick(&mut self, ctx: &egui::Context) {
        let Some(mut p) = self.probe.take() else { return };
        p.frame += 1;
        let numbers = crate::numfield::take_drawn();
        p.ppp = ctx.pixels_per_point();
        if p.idle || p.last.is_none_or(|t| t.elapsed() >= Duration::from_millis(120)) {
            p.last = Some(Instant::now());
            let v = self.probe_json(&p, &numbers);
            self.probe_widgets.borrow_mut().clear();
            let tmp = p.path.with_extension("tmp");
            if std::fs::write(&tmp, v.to_string()).is_ok() {
                let _ = std::fs::rename(&tmp, &p.path);
            }
        }
        if !p.idle {
            ctx.request_repaint_after(Duration::from_millis(120));
        }
        self.probe = Some(p);
    }

    fn probe_json(&self, p: &Probe, numbers: &[crate::numfield::Drawn]) -> Value {
        let ppp = p.ppp;
        let r = self.viewport_rect;
        let points: serde_json::Map<String, Value> = p
            .points
            .iter()
            .map(|(n, v)| {
                let s = self
                    .project(v.as_vec3(), r)
                    .map(|s| json!([(s.x * ppp).round(), (s.y * ppp).round()]));
                (n.clone(), s.unwrap_or(Value::Null))
            })
            .collect();
        // the facts of the bodies are made once for a state of the document (they cost as much as the kernel needs for every face; the probe is written every frame)
        let cached = self
            .probe_bodies
            .borrow()
            .as_ref()
            .filter(|(r, _)| *r == self.doc.revision() ^ (Arc::as_ptr(self.doc.state()) as u64))
            .map(|(_, v)| v.clone());
        let bodies: Vec<Value> = if let Some(v) = cached {
            v
        } else {
            let v: Vec<Value> = self
            .doc
            .bodies()
            .iter()
            .take(24)
            .map(|b| {
                let holes: Vec<Value> = b
                    .solid
                    .faces()
                    .take(300)
                    .filter_map(|f| b.solid.cylinder_info(f).ok().flatten())
                    .map(|c| json!({"x": round3(c.base.x), "y": round3(c.base.y), "z": round3(c.base.z), "r": round3(c.radius), "hole": c.is_hole}))
                    .collect();
                let bb = b.solid.bounding_box().ok();
                json!({
                    "id": b.id,
                    "name": b.name,
                    "visible": b.visible,
                    "volume": b.solid.volume().map(round3).unwrap_or(0.0),
                    "faces": b.solid.face_count(),
                    "bbox": bb.map(|(lo, hi)| json!([round3(lo.x), round3(lo.y), round3(lo.z), round3(hi.x), round3(hi.y), round3(hi.z)])),
                    "holes": holes,
                })
            })
            .collect();
            *self.probe_bodies.borrow_mut() = Some((
                self.doc.revision() ^ (Arc::as_ptr(self.doc.state()) as u64),
                v.clone(),
            ));
            v
        };
        let st = self.doc.state();
        let links: Vec<Value> = st
            .links
            .iter()
            .map(|l| json!({"id": l.id, "name": l.name, "kind": l.kind.title(), "error": l.error, "results": l.results, "follows": l.fill.is_some(), "count": link_count(&l.kind)}))
            .collect();
        let sketches: Vec<Value> = self
            .doc
            .sketches()
            .iter()
            .map(|s| {
                json!({
                    "id": s.id,
                    "name": s.name,
                    "shapes": s.sketch.shape_count(),
                    "pieces": s.sketch.entities().len(),
                    "normal": [round3(s.plane.normal.x), round3(s.plane.normal.y), round3(s.plane.normal.z)],
                    "origin": [s.plane.origin.x, s.plane.origin.y, s.plane.origin.z],
                    "circles": s.sketch.entities().iter().filter_map(|(_, e)| match e {
                        rolidium_doc::rolidium_sketch::Entity::Circle { center, radius } => {
                            let c = s.plane.to_3d(*center);
                            Some(json!({"c2": [center.x, center.y], "c3": [c.x, c.y, c.z], "r": radius}))
                        }
                        _ => None,
                    }).collect::<Vec<_>>(),
                    "middles": s.sketch.shapes().iter().map(|ids| {
                        let m = rolidium_cli::shapes_cmd::middle_of(&s.sketch, ids);
                        [round3(m.x), round3(m.y)]
                    }).collect::<Vec<_>>(),
                    "axes": s.sketch.entities().iter().filter(|(_, e)| e.is_axis()).count(),
                    "regions": s.sketch.regions().len(),
                    "outline": s.sketch.entities().iter().filter(|(i, _)| s.sketch.is_boundary(*i)).count(),
                })
            })
            .collect();
        let hover = self.hovered_face().map(|(b, f)| {
            let meta = self.entry(b).and_then(|m| m.faces.get(f as usize));
            let kind = meta.map(|m| format!("{:?}", m.kind));
            let normal = meta.map(|m| json!([round3(m.normal.x), round3(m.normal.y), round3(m.normal.z)]));
            json!({"body": b, "face": f, "kind": kind, "normal": normal})
        });
        let edge_dims = self.probe_edge_dims();
        json!({
            "frame": p.frame,
            "ppp": p.ppp,
            "viewport": [(r.min.x * ppp).round(), (r.min.y * ppp).round(), (r.width() * ppp).round(), (r.height() * ppp).round()],
            "status": self.status.text,
            "file_dialog": self.file_dialog.is_some(),
            "crash_notice": self.crash_notice.as_ref().map(|p| p.display().to_string()),
            "status_error": self.status.error,
            "hint": self.hint(),
            "tool": format!("{:?}", self.tool),
            "sketching": self.sk.as_ref().map(|s| format!("{:?}", s.tool)),
            "busy": !self.idle(),
            "bodies": bodies,
            "links": links,
            "sketches": sketches,
            "groups": st.groups.len(),
            "selection": self.selection.iter().map(|(b, f)| json!([b, f])).collect::<Vec<_>>(),
            "edge_sel": self.edge_sel.iter().map(|(b, e)| json!([b, e])).collect::<Vec<_>>(),
            "curve_sel": self.curve_sel,
            "entity_sel": self.entity_sel.map(|(s, e)| json!([s, e])),
            "hover": hover,
            "analysis": self.analysis_probe(),
            "hole": self.hole_probe(),
            "spline": self.spline_probe(),
            "shape_tool": self.shapes_probe(),
            "shapes_move": self.shapes_move_probe(),
            "clip": self.clip.as_ref().map(|c| json!({"bodies": c.copies.len(), "shapes": c.shapes.as_ref().map(|s| s.shapes.len()), "sketch": c.shapes.as_ref().and_then(|s| s.sketch_name.clone())})),
            "plane_section": self.plane_section_probe(),
            "hover_obj": self.hover_obj.map(|o| format!("{o:?}")),
            "link_pick": format!("{:?}", self.link_ui.pick),
            "multi_hint": self.multi_hint(),
            "multi_copies": self.multi_centres().len(),
            "multi_on": self.sk.as_ref().is_some_and(|m| m.multi.is_some()),
            "link_armed": self.link_ui.armed,
            "link_want": format!("{:?}", self.link_ui.want),
            "link_path": self.link_ui.p.path.len(),
            "link_path_closed": self.link_ui.p.path_closed,
            "link_orient": self.link_ui.p.orient,
            "link_mode": format!("{:?}", self.link_ui.p.mode),
            "link_second": self.link_ui.p.second,
            "link_count2": self.link_ui.p.count2,
            "link_spacing": self.link_ui.p.spacing,
            "link_spacing2": self.link_ui.p.spacing2,
            "link_dir2": [self.link_ui.p.dir2.x, self.link_ui.p.dir2.y, self.link_ui.p.dir2.z],
            "link_angle": self.link_ui.p.angle,
            "link_full": self.link_ui.p.full,
            "link_sources": self.link_sources().len(),
            "link_feature": self.link_ui.feature.is_some(),
            "link_rect": self.link_ui.rect_face.is_some() || self.link_ui.rect_sketch.is_some(),
            "link_cursor_hint": self.link_ui.cursor_hint,
            "link_dir": [self.link_ui.p.dir.x, self.link_ui.p.dir.y, self.link_ui.p.dir.z],
            "link_count": self.link_ui.p.count,
            "link_axis": [self.link_ui.p.axis.origin.x, self.link_ui.p.axis.origin.y, self.link_ui.p.axis.origin.z, self.link_ui.p.axis.dir.x, self.link_ui.p.axis.dir.y, self.link_ui.p.axis.dir.z],
            "link_plane": [self.link_ui.p.plane.origin.x, self.link_ui.p.plane.origin.y, self.link_ui.p.plane.origin.z, self.link_ui.p.plane.dir.x, self.link_ui.p.plane.dir.y, self.link_ui.p.plane.dir.z],
            "edge_dims": edge_dims,
            "points": points,
            "widgets": self.probe_widgets.borrow().iter().map(|(n, r)| (n.clone(), json!([(r.center().x * ppp).round(), (r.center().y * ppp).round()]))).collect::<serde_json::Map<String, Value>>(),
            "number_fields": numbers.iter().map(|f| json!({"at": f.made_at, "text": f.text, "enabled": f.enabled, "place": [(f.rect.center().x * ppp).round(), (f.rect.center().y * ppp).round()]})).collect::<Vec<_>>(),
            "derived_ask": self.derived_ask.is_some(),
            "helpers_hidden": self.helpers_hidden(),
            "circles": self.probe_circles(),
            "shapes": self.probe_shapes(),
            "drawing": self.sk.as_ref().is_some_and(|m| m.drawing.is_some()),
            "click_total": self.click_total,
            "click_log": self.click_log.iter().rev().take(120).collect::<Vec<_>>(),
            "shape_drag": self.shape_drag.is_some(),
            "hole_drag": self.hole_drag.is_some(),
            "meshes": self.probe_meshes(),
            "panel": self.panel_fields(),
            "panel_title": self.panel_title(),
            "combine": self.probe_combine(),
            "pick": json!({"ms": round3(self.pick_stats.get().0 as f64), "bvh": self.pick_stats.get().1, "count": self.pick_stats.get().2}),
            "triangles_shown": self.meshes.iter().map(|m| m.mesh.triangle_count()).sum::<usize>(),
            "display": self.meshes.iter().map(|m| json!({"id": m.id, "stamp": m.stamp, "faces": m.faces.len(), "triangles": m.mesh.triangle_count(), "volume": round3(mesh_volume(&m.mesh))})).collect::<Vec<_>>(),
            "face": self.probe_face(),
            "mesh_job": self.mesh_ui.job.as_ref().map(|j| round3(j.fraction() as f64)),
            "stl_dialog": self.probe_dialog(),
            "dropped": self.mesh_ui.dropped,
            "extra": self.probe_extra(),
            "live": self.live_probe(),
            "record": self.record_probe(),
            "replay": self.replay_probe(),
        })
    }

    /// Where the arrows of the Move tool are on the screen (physical pixels): the centre and the tip of each axis.
    fn probe_checks(&self) -> Value {
        use rolidium_cli::check_cmd::CollisionKind;
        json!({
            "running": self.checks.running(),
            "progress": self.checks.progress(),
            "error": self.checks.error,
            "report": self.checks.report.as_ref().map(|(r, rev)| json!({
                "overlap": r.count(CollisionKind::Overlap), "touch": r.count(CollisionKind::Touch), "near": r.count(CollisionKind::Near),
                "pairs": r.pairs.iter().map(|p| json!({"a": p.a, "b": p.b, "kind": format!("{:?}", p.kind), "value": round3(p.value)})).collect::<Vec<_>>(),
                "fresh": *rev == self.doc.revision(),
                "cancelled": r.cancelled, "unchecked": r.unchecked, "measured": r.measured, "reused": r.reused,
            })),
            "shape": self.body_sel.and_then(|id| self.checks.cached_shape(id)).map(|i| json!({
                "closed": i.topology.closed, "open_edges": i.topology.open_edges, "parts": i.topology.parts, "cavities": i.topology.cavities, "through_holes": i.topology.through_holes,
                "shadow": [round3(i.shadow[0]), round3(i.shadow[1]), round3(i.shadow[2])],
            })),
        })
    }

    fn probe_move_arrows(&self) -> Value {
        if self.tool != Tool::Move {
            return Value::Null;
        }
        let r = self.viewport_rect;
        let ppp = self.probe.as_ref().map_or(1.0, |p| p.ppp);
        let Some((a, b)) = self.move_bbox() else {
            return Value::Null;
        };
        let c = (a + b) * 0.5;
        let len = 120.0 / (r.height() / (2.0 * self.camera.distance * (self.camera.fov_y * 0.5).tan()));
        let px = |p: glam::Vec3| {
            self.project(p, r)
                .map(|s| json!([(s.x * ppp).round(), (s.y * ppp).round()]))
        };
        json!({"centre": px(c), "x": px(c + glam::Vec3::X * len), "y": px(c + glam::Vec3::Y * len), "z": px(c + glam::Vec3::Z * len)})
    }

    fn dims_bodies_for_probe(&self) -> Vec<u64> {
        self.move_sel.iter().copied().chain(self.body_sel).collect()
    }

    /// The state of the newer pieces: the sizes of a selected body, the quick sketch, the pull that cannot be made, the check of a mesh.
    fn probe_extra(&self) -> Value {
        let mut regions_selected: Vec<(u64, usize)> = self.region_multi.clone();
        if let Some(r) = self.region_sel {
            if !regions_selected.contains(&r) {
                regions_selected.push(r);
            }
        }
        json!({
            "body_dims": self.body_dims.shown.map(|s| json!([round3(s[0]), round3(s[1]), round3(s[2])])),
            "body_dims_editing": self.body_dims.editing,
            "gfx": json!({"samples": self.gfx.samples, "scale": self.gfx.scale, "lowered": self.gfx.lowered, "gpu_bytes": self.gfx.gpu_bytes, "target_bytes": self.gfx.target_bytes, "errors": crate::graphics::error_count()}),
            "busy_secs": (!self.idle()).then(|| self.busy_since.map(|t| t.elapsed().as_secs_f32())).flatten(),
            "cancelling": self.cancelling,
            "late_answers": self.worker.late_answers,
            "remeshes": self.remesh.count,
            "meshes_set": self.meshes_set,
            "helpers_ended": rolidium_kernel::remote::ended_early(),
            // where the heavy calls of the kernel run ("On": in a helper process), and how many calls a helper answered
            "helper": format!("{:?}", rolidium_kernel::remote::state()),
            "helper_calls": rolidium_kernel::remote::served(),
            "search_try": rolidium_doc::progress::tries().map(|t| [t.0, t.1]),
            "body_dims_bodies": self.dims_bodies_for_probe(),
            "quick_tool": self.quick_tool.map(|t| format!("{t:?}")),
            "toolbar_lit": self.toolbar_lit(),
            "export_name": self.export.open.then(|| self.export.name.clone()),
            "export_listed": self.export.open.then(|| self.export.listed()),
            "file_dialog_listed": self.file_dialog.as_ref().map(|d| d.listed()),
            "plane_pick": self.plane_pick,
            "plane_hover": self.plane_hover.map(|h| json!({"face": h.face, "normal": [round3(h.normal.x), round3(h.normal.y), round3(h.normal.z)], "point": [round3(h.point.x), round3(h.point.y), round3(h.point.z)]})),
            "sketch_quick": self.sk.as_ref().map(|s| s.quick),
            "sketch_plane": self.sk.as_ref().map(|s| json!({"x_dir": [round3(s.plane.x_dir.x), round3(s.plane.x_dir.y), round3(s.plane.x_dir.z)], "y_dir": [round3(s.plane.y_dir().x), round3(s.plane.y_dir().y), round3(s.plane.y_dir().z)], "origin": [round3(s.plane.origin.x), round3(s.plane.origin.y), round3(s.plane.origin.z)], "normal": [round3(s.plane.normal.x), round3(s.plane.normal.y), round3(s.plane.normal.z)]})),
            "camera": [round3(self.camera.yaw as f64), round3(self.camera.pitch as f64)],
            "camera_distance": round3(self.camera.distance as f64),
            "plane_at": self.plane_at.as_ref().and_then(|pa| pa.hover.as_ref().map(|h| {
                let i = pa.choice.min(h.props.len().saturating_sub(1));
                let pl = h.props.get(i).map(|x| x.plane).unwrap_or(rolidium_doc::rolidium_sketch::PlaneDef::base());
                json!({
                    "name": h.props.get(i).map(|x| x.name),
                    "choice": i,
                    "count": h.props.len(),
                    "point": [round3(h.point.x), round3(h.point.y), round3(h.point.z)],
                    "normal": [round3(pl.normal.x), round3(pl.normal.y), round3(pl.normal.z)],
                    "through": [round3(pl.origin.x), round3(pl.origin.y), round3(pl.origin.z)],
                    "face": h.face.map(|f| f.1),
                })
            })),
            "preview_mesh": self.preview_mesh.as_ref().map(|p| json!({"triangles": p.mesh.triangles.len(), "hides": p.hides, "bbox": p.mesh.bounding_box().map(|(lo, hi)| json!([round3(lo[0]), round3(lo[1]), round3(lo[2]), round3(hi[0]), round3(hi[1]), round3(hi[2])]))})),
            "simplify": self.simplify_probe(),
            "stretch": json!({"plane": self.stretch.plane.as_ref().map(|(p, n, l)| json!({"label": l, "point": [round3(p.x), round3(p.y), round3(p.z)], "normal": [round3(n.x), round3(n.y), round3(n.z)]})), "pick": self.stretch.pick, "distance": self.stretch.distance, "position": self.stretch.position, "preview": self.stretch.preview}),
            "pull_blocked": self.mesh_ui.blocked.as_ref().map(super::meshtool::short_reason),
            "pull_active": self.pull.is_some(),
            "pull_kind": self.pull.as_ref().map(|p| match p.kind {
                PullKind::Region { .. } => "region",
                PullKind::Face { .. } => "face",
                PullKind::Edges { .. } => "edges",
            }),
            "up_to": self.up_to.is_some(),
            "pull_distance": self.pull.as_ref().map(|p| round3(self.effective_distance(p.kind, p.distance()) as f64)),
            "pull_mode": format!("{:?}", self.pull_mode),
            "pull_typed": self.pull.as_ref().map(|p| p.typed.clone()),
            "pull_group": self.pull.as_ref().map_or(0, |p| p.group.len()),
            "regions_selected": regions_selected,
            "sk_pattern": json!({"open": self.link_ui.sk_open.map(|m| format!("{m:?}")), "want": self.link_ui.sk_want.map(|w| format!("{w:?}")), "guided": self.link_ui.sk_guided, "preview": self.link_ui.sk_preview.len(), "drawn": self.drawn_sk_preview, "all": self.link_ui.sk_all, "second": self.link_ui.sk_second, "path": self.link_ui.sk_path.as_ref().map(|p| p.0.len()), "path_closed": self.link_ui.sk_path.as_ref().map(|p| p.1), "full": self.link_ui.sk_full, "fit": self.link_ui.sk_fit, "step": round3(self.link_ui.sk_step_angle), "count": self.link_ui.sk_count, "angle": round3(self.link_ui.sk_angle), "centre": [round3(self.link_ui.sk_cx), round3(self.link_ui.sk_cy)]}),
            "shell": json!({"body": self.shell.body, "open": self.shell.open.len(), "thickness": self.shell.thickness, "side": format!("{:?}", self.shell.side), "editing": self.shell.editing, "preview": self.shell.preview_on, "calculating": self.shell.job_running(), "error": self.shell.error, "notes": self.shell.notes, "heavier": self.shell.heavier.len()}),
            "text": json!({"target": self.text.target.map(|t| format!("{t:?}")), "text": self.text.text, "outline": self.text.outline.len(), "engrave": self.text.engrave, "height": self.text.height, "depth": self.text.depth, "error": self.text.error, "editing": self.text.editing, "family": self.text.family, "origin": [self.text.origin.x, self.text.origin.y, self.text.origin.z], "x_dir": [round3(self.text.x_dir.x), round3(self.text.x_dir.y), round3(self.text.x_dir.z)]}),
            "perf": json!({"window_cpu_ms": round3(crate::prof::frame_cpu_ms()), "window_ms": round3(self.work_ms[0] as f64), "viewport_ms": round3(self.work_ms[1] as f64), "pointer_ms": round3(self.work_ms[2] as f64), "frame_ms": round3(self.frame_ms as f64), "worst_frame_ms": round3(f64::from(self.work_peak.replace(0.0))), "faces": self.meshes.iter().map(|m| m.faces.len()).sum::<usize>(), "parts": crate::prof::all_text(), "worst_kernel": format!("{:?}", crate::prof::worst_kernel_call()), "kernel_calls": crate::prof::kernel_calls(), "kernel_calls_peak": crate::prof::kernel_calls_peak()}),
            "props": self.prop_cache.as_ref().map(|(_, v)| v.iter().map(|p| json!([p.label, p.value])).collect::<Vec<_>>()),
            "long_beeps": self.long_beeps,
            "round_size": self.edge_size_text,
            "view_labels": self.probe_view_labels(),
            "sweep": json!({"profile": self.sweep.profile.is_some(), "path": self.sweep.path.is_some(), "preview": self.sweep.preview.len()}),
            "tool_state": json!({"tool": format!("{:?}", self.tool), "preview_mesh": self.preview_mesh.is_some(), "preview": self.preview.is_some(), "loft": self.loft.profiles.len(), "loft_tangent": self.loft.kind == rolidium_kernel::JoinKind::Smooth, "loft_kind": format!("{:?}", self.loft.kind), "loft_radius": self.loft.radius.clone(), "loft_largest": self.loft.largest, "loft_offer_mitre": self.loft.offer_mitre, "loft_revision": self.loft.revision, "revision": self.doc.revision(), "loft_profiles": self.loft.profiles.iter().map(|p| format!("{p:?}")).collect::<Vec<_>>(), "loft_note": self.loft_path_note, "loft_shown": self.loft.shown, "loft_lengths": [self.loft.start.clone(), self.loft.end.clone()], "loft_working": self.loft.job.is_some(), "preview_triangles": self.preview.as_ref().map_or(0, |p| p.triangles.len() / 3)}),
            "trim": json!({"on": self.trim.on, "preview": self.trim.preview.as_ref().map(|p| p.len())}),
            "colors": self.doc.bodies().iter().map(|b| json!({"id": b.id, "color": b.color, "faces": self.doc.face_colors_of(b.id).len(), "material": b.material.as_ref().map(|m| m.name.clone())})).collect::<Vec<_>>(),
            "sketch_entities": self.doc.sketches().iter().map(|s| s.sketch.entities().iter().map(|(_, e)| format!("{e:?}")).collect::<Vec<_>>()).collect::<Vec<_>>(),
            "shell_ui": json!({"closed": self.shell.closed, "round_fit": self.shell.round_fit, "thicken": self.shell.thicken, "saved_view": self.tool_view_saved.is_some()}),
            "body_dim_rects": self.body_dims.rects,
            "measure_shadows": self.measure_shadows,
            "view": json!({"xray": self.xray, "xray_transparency": self.xray_transparency, "xray_bodies": self.xray_bodies.iter().collect::<Vec<_>>(), "section": {"on": self.section.on, "axis": self.section.axis, "pos": round3(self.section.pos), "flip": self.section.flip, "lo": round3(self.section.lo), "hi": round3(self.section.hi), "by_tool": self.section.by_tool}}),
            "entities_selected": self.entity_multi.len().max(usize::from(self.entity_sel.is_some())),
            "pieces": self.sk.as_ref().map(|s| json!({"available": s.pieces_available(), "editing": s.pieces_edit, "text": s.pieces_text, "n": s.pieces()})),
            "box_sel": self.box_sel.map(|b| json!({"window": b.window()})),
            "snap": self.sk.as_ref().and_then(|s| s.snap).map(|s| json!({"label": s.label.text(), "x": round3(s.pos.x), "y": round3(s.pos.y)})),
            "snap_exact": self.sk.as_ref().and_then(|s| s.snap).map(|s| [s.pos.x, s.pos.y]),
            "guides": self.sk.as_ref().map(|s| s.guides.iter().map(|(a, b)| [[round3(a.x), round3(a.y)], [round3(b.x), round3(b.y)]]).collect::<Vec<_>>()),
            "tilt": self.mesh_ui.tilt,
            "conversion": self.body_sel.and_then(rolidium_doc::meshes::conversion_report).map(|r| json!({"kinds": r.kinds, "single": r.single, "single_share": round3(r.single_share), "deviation": round3(r.max_deviation), "volume_solid": round3(r.volume_solid), "volume_mesh": round3(r.volume_mesh), "seconds": round3(r.seconds), "kept": r.kept})),
            "move_arrows": self.probe_move_arrows(),
            "checks": self.probe_checks(),
            "move_panel": self.docks.rect("move").map(|r| json!([round3(r.min.x as f64), round3(r.min.y as f64), round3(r.max.x as f64), round3(r.max.y as f64)])),
            "mesh_check": self.mesh_ui.report.as_ref().map(|(_, a)| super::meshtool::findings_text(a)),
            "preview_thick": self.preview.as_ref().map(|p| p.thick.len()),
            "preview_color": self.preview.as_ref().map(|p| [round3(p.color[0] as f64), round3(p.color[1] as f64), round3(p.color[2] as f64)]),
            "preview_triangles": self.preview.as_ref().map(|p| p.triangles.len()),
            "mesh_cyls": self.doc.meshes().iter().map(|m| rolidium_doc::display::regions_of(&m.mesh).map(|r| r.cylinders.iter().map(|c| json!({"d": round3(c.radius * 2.0), "hole": c.is_hole, "facets": c.facets, "arc": round3(c.arc), "axis": [round3(c.axis[0]), round3(c.axis[1]), round3(c.axis[2])]})).collect::<Vec<_>>())).collect::<Vec<_>>(),
        })
    }

    /// The target and the tools of the Combine tool.
    fn probe_combine(&self) -> Value {
        json!({"target": self.combine.target, "tools": self.combine.tools})
    }

    /// The facts about the one selected face (a wall or a hole of a mesh, a face of a body).
    fn probe_face(&self) -> Value {
        let [(b, f)] = self.selection[..] else {
            return Value::Null;
        };
        let Some(meta) = self.entry(b).and_then(|m| m.faces.get(f as usize)) else {
            return Value::Null;
        };
        json!({"body": b, "face": f, "kind": format!("{:?}", meta.kind), "area": round3(meta.area), "diameter": meta.cyl_diameter.map(round3),
               "normal": [round3(meta.normal.x), round3(meta.normal.y), round3(meta.normal.z)], "mesh": self.doc.mesh(b).is_some()})
    }

    /// The dialog of the STL import: the files, the units and the check.
    fn probe_dialog(&self) -> Value {
        let Some(d) = self.mesh_ui.dialog.as_ref() else {
            return Value::Null;
        };
        let items: Vec<Value> = d
            .items
            .iter()
            .map(|i| {
                let f = d.factor().unwrap_or(1.0);
                let size = i
                    .mesh
                    .bounding_box()
                    .map(|(lo, hi)| (0..3).map(|k| round3((hi[k] - lo[k]) * f)).collect::<Vec<f64>>());
                json!({"name": i.name, "triangles": i.mesh.triangles.len(), "size": size, "clean": i.analysis.is_clean(), "check": super::meshtool::findings_text(&i.analysis), "note": i.note})
            })
            .collect();
        json!({"units": format!("{:?}", d.units), "factor": d.factor(), "items": items, "as_solid": d.as_solid, "advice": super::meshtool::import_advice_text(&d.items)})
    }

    /// The meshes (STL) of the document: their size, what was found in them, and how they are shown.
    fn probe_meshes(&self) -> Vec<Value> {
        self.doc
            .meshes()
            .iter()
            .take(24)
            .map(|m| {
                let r = rolidium_doc::display::regions_of(&m.mesh);
                let bb = m.mesh.bounding_box();
                json!({
                    "id": m.id,
                    "name": m.name,
                    "visible": m.visible,
                    "group": self.doc.state().groups.iter().find(|g| g.bodies.contains(&m.id)).map(|g| g.name.clone()),
                    "triangles": m.mesh.triangles.len(),
                    "bbox": bb.map(|(lo, hi)| json!([round3(lo[0]), round3(lo[1]), round3(lo[2]), round3(hi[0]), round3(hi[1]), round3(hi[2])])),
                    "volume": round3(m.mesh.signed_volume()),
                    "walls": r.as_ref().map(|r| r.planes.len()),
                    "holes": r.as_ref().map(|r| r.cylinders.iter().map(|c| json!({"d": round3(c.radius * 2.0), "hole": c.is_hole, "x": round3(c.point[0]), "y": round3(c.point[1]), "z": round3(c.point[2])})).collect::<Vec<_>>()),
                    "shown": self.entry(m.id).map(|e| e.mesh.triangle_count()),
                    "stamp": self.entry(m.id).map(|e| e.stamp),
                })
            })
            .collect()
    }

    /// The live distances that are shown now (a circle being placed, a hole being dragged, the second piece being placed), for the scripts.
    fn probe_edge_dims(&self) -> Value {
        let pack = |d: &rolidium_doc::rolidium_sketch::edgedims::EdgeDims,
                    at: DVec2,
                    typed: &EdgeEdit,
                    snap: Option<rolidium_doc::rolidium_sketch::edgedims::EdgeSnap>| {
            json!({
                "at": [round3(at.x), round3(at.y)],
                "d1": round3(d.first.dist),
                "d2": d.second.map(|e| round3(e.dist)),
                "typed": [typed.text[0], typed.text[1]],
                "snap": snap.map(|s| format!("{s:?}")),
            })
        };
        if let Some(h) = &self.shape_drag {
            if let Some(d) = &h.dims {
                let mut v = pack(d, h.at, &h.edit, h.snap);
                v["what"] = json!("shape");
                return v;
            }
        }
        if let Some(h) = &self.hole_drag {
            if let Some(d) = &h.dims {
                let mut v = pack(d, h.cur, &h.edit, h.snap);
                v["what"] = json!("hole");
                return v;
            }
        }
        if let Some(sm) = &self.sk {
            if let (Some(d), Some(s)) = (&sm.edge_dims, sm.snap) {
                let mut v = pack(d, s.pos, &sm.edge_edit, sm.edge_snap);
                v["what"] = json!("circle");
                return v;
            }
        }
        if let Some(h) = &self.link_ui.second {
            if let Some(d) = &h.dims {
                let mut v = pack(d, h.at, &self.link_ui.second_edit, h.snap);
                v["what"] = json!("second");
                return v;
            }
        }
        Value::Null
    }
}

impl App {
    /// Every shape of the sketches with its numbers, for the scripts.
    fn probe_shapes(&self) -> Vec<Value> {
        let mut v = Vec::new();
        for s in self.doc.sketches() {
            for (id, e) in s.sketch.entities() {
                let j = match *e {
                    Entity::Circle { center, radius } => {
                        json!({"kind": "circle", "x": round3(center.x), "y": round3(center.y), "r": round3(radius)})
                    }
                    Entity::Arc {
                        center,
                        radius,
                        start,
                        sweep,
                    } => {
                        json!({"kind": "arc", "x": round3(center.x), "y": round3(center.y), "r": round3(radius), "start": round3(start), "sweep": round3(sweep)})
                    }
                    Entity::Line { a, b } => {
                        json!({"kind": "line", "a": [round3(a.x), round3(a.y)], "b": [round3(b.x), round3(b.y)]})
                    }
                    Entity::Axis { a, b } => {
                        json!({"kind": "axis", "a": [round3(a.x), round3(a.y)], "b": [round3(b.x), round3(b.y)]})
                    }
                    Entity::Rect { a, b } => {
                        json!({"kind": "rect", "a": [round3(a.x), round3(a.y)], "b": [round3(b.x), round3(b.y)]})
                    }
                };
                let mut j = j;
                j["sketch"] = json!(s.id);
                j["id"] = json!(id);
                v.push(j);
            }
        }
        v
    }

    /// The circles of the sketches (centre and radius), for the scripts.
    fn probe_circles(&self) -> Vec<Value> {
        let mut v = Vec::new();
        for s in self.doc.sketches() {
            for (_, e) in s.sketch.entities() {
                if let Entity::Circle { center, radius } = e {
                    v.push(json!({"sketch": s.id, "x": round3(center.x), "y": round3(center.y), "r": round3(*radius)}));
                }
            }
        }
        v
    }
}

fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

fn link_count(k: &rolidium_doc::LinkKind) -> u32 {
    match k {
        rolidium_doc::LinkKind::Linear(p, _) => p.count * p.second.as_ref().map_or(1, |s| s.count),
        rolidium_doc::LinkKind::Circular(p, _) => p.count,
        rolidium_doc::LinkKind::Path(p, _) => rolidium_doc::path_places(p).map_or(0, |v| v.len() as u32),
        _ => 0,
    }
}

/// The volume the display mesh of a body encloses (what the window draws), to be compared with the volume of the solid.
fn mesh_volume(m: &rolidium_kernel::Mesh) -> f64 {
    m.indices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|t| {
            let (a, b, c) = (
                m.positions[t[0] as usize],
                m.positions[t[1] as usize],
                m.positions[t[2] as usize],
            );
            a.as_dvec3().dot(b.as_dvec3().cross(c.as_dvec3())) / 6.0
        })
        .sum()
}

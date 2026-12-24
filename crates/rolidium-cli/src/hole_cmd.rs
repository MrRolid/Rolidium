// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The hole as one operation (0.4.2, G): a diameter or a screw size (M2 to M10: the hole for the thread, the through hole for the screw, the counterbore for the head), a depth or through, the
//! teardrop shape for a horizontal hole that is printed, at many points at once. The numbers of the screws come from the standards of the screws (the tap drills of the coarse thread,
//! the clearance holes of the medium series, the heads of the socket screws) and are written in `docs/MCP.md`.

use super::{select_face, Runner};
use glam::DVec3;
use rolidium_doc::{BodyId, CombineOp, Command};
use rolidium_kernel::{Profile, ProfileSegment, Solid};

/// A screw size: the name, the tap drill of the coarse thread (the hole the thread is cut in), the clearance hole of the medium series (the screw goes through), the diameter and the
/// height of the head of the socket screw, and the diameter and the depth of the counterbore that takes it (the head and half a millimetre more).
pub struct Screw {
    pub name: &'static str,
    pub tap: f64,
    pub clearance: f64,
    pub head: f64,
    pub head_height: f64,
}

/// M2 to M10 (ISO 261 and 262 for the thread, ISO 273 medium for the clearance, ISO 4762 for the head).
pub const SCREWS: &[Screw] = &[
    Screw {
        name: "M2",
        tap: 1.6,
        clearance: 2.4,
        head: 3.8,
        head_height: 2.0,
    },
    Screw {
        name: "M2.5",
        tap: 2.05,
        clearance: 2.9,
        head: 4.5,
        head_height: 2.5,
    },
    Screw {
        name: "M3",
        tap: 2.5,
        clearance: 3.4,
        head: 5.5,
        head_height: 3.0,
    },
    Screw {
        name: "M4",
        tap: 3.3,
        clearance: 4.5,
        head: 7.0,
        head_height: 4.0,
    },
    Screw {
        name: "M5",
        tap: 4.2,
        clearance: 5.5,
        head: 8.5,
        head_height: 5.0,
    },
    Screw {
        name: "M6",
        tap: 5.0,
        clearance: 6.6,
        head: 10.0,
        head_height: 6.0,
    },
    Screw {
        name: "M8",
        tap: 6.8,
        clearance: 9.0,
        head: 13.0,
        head_height: 8.0,
    },
    Screw {
        name: "M10",
        tap: 8.5,
        clearance: 11.0,
        head: 16.0,
        head_height: 10.0,
    },
];

pub fn screw(name: &str) -> Option<&'static Screw> {
    SCREWS.iter().find(|s| s.name.eq_ignore_ascii_case(name))
}

/// A disc of the plane `(origin, normal, x_dir)` as a prism of `depth` going against the normal (into the body); with `teardrop` the profile is a circle with a point at the top
/// (`up` in the plane): the point is two lines at 45 degrees to the vertical, tangent to the circle, so that a hole whose axis is horizontal can be printed without support.
fn tool(
    origin: DVec3,
    normal: DVec3,
    x_dir: DVec3,
    radius: f64,
    depth: f64,
    teardrop: bool,
) -> Result<Solid, String> {
    let profile = if teardrop {
        let k = std::f64::consts::FRAC_1_SQRT_2;
        let (t1, t2, apex) = (
            [radius * k, radius * k],
            [-radius * k, radius * k],
            [0.0, radius / k],
        );
        Profile {
            loops: vec![vec![
                ProfileSegment::Arc {
                    a: t2,
                    mid: [0.0, -radius],
                    b: t1,
                },
                ProfileSegment::Line { a: t1, b: apex },
                ProfileSegment::Line { a: apex, b: t2 },
            ]],
        }
    } else {
        Profile {
            loops: vec![vec![ProfileSegment::Circle {
                center: [0.0, 0.0],
                radius,
            }]],
        }
    };
    Solid::extrude_profile(&profile, origin, normal, x_dir, -depth).map_err(|e| e.to_string())
}

impl Runner {
    /// Runs `hole`. `Ok(false)`: the word is not this command.
    pub(crate) fn run_hole_command(&mut self, w: &[&str]) -> Result<bool, String> {
        if w[0] != "hole" {
            return Ok(false);
        }
        let word = |name: &str| -> Option<&str> {
            let i = w.iter().position(|t| *t == name)?;
            w.get(i + 1).copied()
        };
        let num = |name: &str| -> Result<Option<f64>, String> {
            match word(name) {
                Some(t) => t
                    .replace(',', ".")
                    .parse::<f64>()
                    .map(Some)
                    .map_err(|_| format!("'{name}' needs a number")),
                None => Ok(None),
            }
        };
        let sel = word("face").unwrap_or("top");
        let id = self.first_body()?;
        let solid = self.doc.body(id).ok_or("the body is gone")?.solid.clone();
        let face = select_face(&solid, sel)?;
        let info = solid.face_info(face).map_err(|e| e.to_string())?;
        if info.kind != rolidium_kernel::FaceKind::Plane {
            return Err(format!(
                "the face {sel} is not flat: a hole starts in a flat face (to change the diameter of a round hole use pull_face on its wall)"
            ));
        }
        let n = info.normal.normalize();
        // the points: x y z, one after another, projected onto the plane of the face
        let pp = w
            .iter()
            .position(|t| *t == "points")
            .ok_or("'points' is missing: the places of the holes, x y z for each")?;
        let mut coords = Vec::new();
        for t in &w[pp + 1..] {
            match t.replace(',', ".").parse::<f64>() {
                Ok(v) => coords.push(v),
                Err(_) => break,
            }
        }
        if coords.is_empty() || coords.len() % 3 != 0 {
            return Err("'points' needs x y z for every hole (a multiple of three numbers)".into());
        }
        let points: Vec<DVec3> = coords
            .chunks(3)
            .map(|c| {
                let p = DVec3::new(c[0], c[1], c[2]);
                p - n * (p - info.origin).dot(n)
            })
            .collect();
        // the diameters
        let thread = word("thread")
            .map(|t| {
                screw(t).ok_or_else(|| {
                    format!(
                        "unknown thread '{t}'; the sizes are {}",
                        SCREWS.iter().map(|s| s.name).collect::<Vec<_>>().join(", ")
                    )
                })
            })
            .transpose()?;
        let through = w.contains(&"through");
        let depth = num("depth")?;
        let fit = word("fit").unwrap_or(if thread.is_some() {
            if through {
                "clearance"
            } else {
                "tap"
            }
        } else {
            ""
        });
        let (shank, head): (f64, Option<(f64, f64)>) = match (thread, num("diameter")?) {
            (Some(s), None) => match fit {
                "tap" => (s.tap, None),
                "clearance" => (s.clearance, None),
                "counterbore" => (s.clearance, Some((s.head + 0.5, s.head_height + 0.5))),
                o => return Err(format!("unknown fit '{o}' (tap, clearance or counterbore)")),
            },
            (None, Some(d)) => (d, None),
            (Some(_), Some(_)) => return Err("give a diameter or a thread, not both".into()),
            (None, None) => return Err("give a diameter, or a thread (M2 to M10) with a fit".into()),
        };
        if !(shank > 0.0 && shank < 1000.0) {
            return Err("the diameter must be a positive number".into());
        }
        let extent = {
            let (lo, hi) = solid.bounding_box().map_err(|e| e.to_string())?;
            let corners = [lo, hi].into_iter().flat_map(|a| {
                [lo, hi]
                    .into_iter()
                    .flat_map(move |b| [lo, hi].into_iter().map(move |c| DVec3::new(a.x, b.y, c.z)))
            });
            let (mut a, mut b) = (f64::MAX, f64::MIN);
            for c in corners {
                a = a.min(c.dot(n));
                b = b.max(c.dot(n));
            }
            b - a
        };
        let hole_depth = match (through, depth) {
            (true, _) => extent + 1.0,
            (false, Some(d)) if d > 0.0 => d,
            _ => return Err("give a depth (mm) or through".into()),
        };
        if let Some((_, h)) = head {
            if hole_depth <= h {
                return Err(format!("the hole is {hole_depth} mm deep and the counterbore for the head is {h} mm: make the hole deeper or through"));
            }
        }
        // a teardrop needs a face that stands: its point looks up along the face
        let up = DVec3::Z - n * DVec3::Z.dot(n);
        let teardrop = w.contains(&"teardrop");
        let mut notes = Vec::new();
        let tear = if teardrop && up.length() < 0.2 {
            notes.push("a teardrop needs a face that stands (a horizontal hole): this face lies flat, so the holes are round".to_string());
            false
        } else {
            teardrop
        };
        let (x_dir, up) = if tear {
            let u = up.normalize();
            (u.cross(n).normalize(), u)
        } else {
            let any = if n.x.abs() < 0.9 { DVec3::X } else { DVec3::Y };
            ((any - n * any.dot(n)).normalize(), DVec3::ZERO)
        };
        let _ = up;
        // the tools
        let mut tools: Vec<(Solid, String)> = Vec::new();
        for p in &points {
            tools.push((tool(*p, n, x_dir, shank / 2.0, hole_depth, tear)?, "Hole".into()));
            if let Some((hd, hh)) = head {
                tools.push((tool(*p, n, x_dir, hd / 2.0, hh, false)?, "Counterbore".into()));
            }
        }
        // a hole that lies beside the body is refused before anything is made (and the answer names it)
        let apart: Vec<String> = points
            .iter()
            .enumerate()
            .filter(|(k, _)| {
                let t = &tools[k * if head.is_some() { 2 } else { 1 }].0;
                solid.distance_to(t).map(|d| d > 1e-6).unwrap_or(false)
            })
            .map(|(_, p)| format!("({:.2} {:.2} {:.2})", p.x, p.y, p.z))
            .collect();
        if !apart.is_empty() {
            return Err(format!(
                "the hole(s) at {} do not touch the body: the points are projected on the plane of the face {sel} (through {:.2} {:.2} {:.2}, normal {:.2} {:.2} {:.2}); check that they lie on the face",
                apart.join(", "),
                info.origin.x, info.origin.y, info.origin.z, n.x, n.y, n.z
            ));
        }
        let n_tools = tools.len();
        let backup = self.doc.clone();
        let before = self
            .doc
            .body(id)
            .and_then(|b| b.solid.volume().ok())
            .unwrap_or(0.0);
        let r = (|| -> Result<(), String> {
            let c = self
                .doc
                .apply(Command::AddNamedSolids { solids: tools })
                .map_err(|e| e.to_string())?;
            let _ = c;
            let k = self.doc.bodies().len();
            let ids: Vec<BodyId> = self.doc.bodies()[k - n_tools..].iter().map(|b| b.id).collect();
            self.doc
                .apply(Command::Combine {
                    tolerance: 0.0,
                    target: id,
                    tools: ids,
                    op: CombineOp::Cut,
                    keep_tools: false,
                    source_colors: true,
                })
                .map_err(|e| e.to_string())?;
            Ok(())
        })();
        if let Err(e) = r {
            self.doc = backup;
            return Err(e);
        }
        // (a hole at a border can divide the body: the parts are new bodies)
        let parts: Vec<BodyId> = self
            .doc
            .bodies()
            .iter()
            .map(|b| b.id)
            .filter(|b| backup.body(*b).is_none())
            .collect();
        let after: f64 = std::iter::once(&id)
            .chain(&parts)
            .filter_map(|b| self.doc.body(*b)?.solid.volume().ok())
            .sum();
        if before - after < 1e-6 * before.max(1.0) {
            self.doc = backup;
            return Err(format!(
                "the {} hole(s) do not touch the body: the points are projected on the plane of the face {sel} (through {:.2} {:.2} {:.2}, normal {:.2} {:.2} {:.2}); check that they lie on the face",
                points.len(),
                info.origin.x, info.origin.y, info.origin.z, n.x, n.y, n.z
            ));
        }
        self.sync_numbers();
        let what = match (thread, fit) {
            (Some(s), "tap") => format!(
                "{} hole for the thread (drill {} mm; no thread is modelled)",
                s.name, shank
            ),
            (Some(s), "clearance") => format!("{} through hole for the screw ({} mm)", s.name, shank),
            (Some(s), _) => format!(
                "{} hole with a counterbore for the head ({} mm, head {} mm deep {} mm)",
                s.name,
                shank,
                head.map_or(0.0, |h| h.0),
                head.map_or(0.0, |h| h.1)
            ),
            (None, _) => format!("hole of {shank} mm"),
        };
        let mut text = format!(
            "{} x {what}, {}{}; removed {:.3} mm3 from body {}",
            points.len(),
            if through {
                "through".to_string()
            } else {
                format!("{hole_depth} mm deep")
            },
            if tear { ", teardrop (point up)" } else { "" },
            before - after,
            self.body_label(id)
        );
        if !parts.is_empty() {
            notes.push(format!(
                "the holes divided the body: {} more bodies were made of its smaller parts",
                parts.len()
            ));
        }
        for n in notes {
            text.push_str(&format!(". Note: {n}"));
        }
        self.say(text);
        Ok(true)
    }
}

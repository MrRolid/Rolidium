// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The panel Analysis of the document column (0.5, D122): the strength analysis of a body. The material comes from the list of the materials, the faces that are held and the faces that are loaded
//! (a force in newtons with a direction, or a pressure) are the ones marked in the view when the button is pressed, a printed material asks for the direction of printing. The calculation runs on
//! a thread of its own with a progress and Cancel, on up to three meshes until the stress that can be believed has settled; the result is the map of the von Mises stress with a scale, the
//! deformation that a slider makes larger, the smallest safety factor with its place and the state of the settling. The setup is saved in the file (`analysis` in `manifest.json`, docs/FILE-FORMAT.md),
//! and the tool `analyze` of the MCP uses the same setup when it is given none.

use super::*;
// R3-1: the numbers of the texts of the analysis are written with the decimal mark of the language ("10,1 GB" in Czech)
use crate::i18n::{tr, trf, trn};
use rolidium_cli::analyze::{stress_image_with, Settled, SetupFile};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Mutex;

/// A face that holds or loads, found again by a point on it (the numbers of faces change with every operation).
#[derive(Clone, Debug, PartialEq)]
pub struct FaceSpec {
    pub body: usize,
    pub point: [f64; 3],
    /// The way the face faces at the point (outward): the face is no longer taken to be there when the body changed and the surface at the point faces another way.
    pub normal: Option<[f64; 3]>,
    pub label: String,
    /// For a face that is held: the directions that are held (all three: it does not move; fewer: it slides in the others, a symmetry or a guide).
    pub dofs: [bool; 3],
}

#[derive(Clone, Debug, PartialEq)]
pub enum LoadSpec {
    /// A force in newtons: the direction (a vector of length 1) and the size.
    /// On one face or on several: with several the force is the TOTAL, shared among them by their areas, unless `each` (the full force on every face).
    Force {
        faces: Vec<FaceSpec>,
        newtons: f64,
        dir: [f64; 3],
        each: bool,
    },
    /// A pressure on one face or on several.
    Pressure { faces: Vec<FaceSpec>, mpa: f64 },
    /// The TOTAL force of a wing or a beam on its skin (the faces), spread along the span (the axis 0 to 2) by the shape.
    Span {
        faces: Vec<FaceSpec>,
        newtons: f64,
        dir: [f64; 3],
        axis: usize,
        shape: SpanKind,
    },
    /// A force on an edge (the points of its polyline) or at a point (one point), spread over `width` mm (0: over the elements next to it, and the place is not believed).
    Near {
        body: usize,
        curve: Vec<[f64; 3]>,
        newtons: f64,
        dir: [f64; 3],
        width: f64,
        label: String,
    },
}

/// How a load along the span is spread (the window's form of `rolidium_fea::SpanShape`: the table is the text that was typed).
#[derive(Clone, Debug, PartialEq)]
pub enum SpanKind {
    Uniform,
    Linear(f64),
    Elliptic,
    /// `position:value,position:value,...`
    Table(String),
}

impl SpanKind {
    fn word(&self) -> String {
        match self {
            SpanKind::Uniform => "uniform".into(),
            SpanKind::Linear(t) => format!("linear {t}"),
            SpanKind::Elliptic => "elliptic".into(),
            SpanKind::Table(t) => format!("table {t}"),
        }
    }
}

/// A virtual strain gauge of the setup.
#[derive(Clone, Debug, PartialEq)]
pub struct GaugeSpec {
    pub at: [f64; 3],
    pub dir: [f64; 3],
}

/// The notice of a result that is out of date (the first line of the summary then).
pub(super) const STALE_NOTICE: &str = "Out of date: the body, what is held, the loads or the material changed after the calculation. The numbers below are those of the setup before the change: calculate again";
/// Why an out-of-date result is not written as a report.
pub(super) const STALE_NO_REPORT: &str = "The result is out of date (the model or the setup changed after the calculation): calculate again, then export the report";

/// The setup of the analysis that is saved in the file.
#[derive(Clone, Debug, PartialEq)]
pub struct Saved {
    pub material: String,
    /// The material is the one of the body (follows it when it is changed); false once the person chose another in the panel.
    pub material_follows: bool,
    pub size: String,
    pub fixed: Vec<FaceSpec>,
    pub loads: Vec<LoadSpec>,
    /// Virtual strain gauges: the readings are shown with the result.
    pub gauges: Vec<GaugeSpec>,
    /// The direction of printing (0, 1, 2: X, Y, Z) and the strength across the layers in per cent of the strength along them.
    pub print_axis: usize,
    pub print_percent: f64,
}

impl Default for Saved {
    fn default() -> Self {
        Saved {
            material: "aluminium 6061-T6".into(),
            material_follows: true,
            size: String::new(),
            fixed: Vec::new(),
            loads: Vec::new(),
            gauges: Vec::new(),
            print_axis: 2,
            print_percent: 50.0,
        }
    }
}

fn face_json(f: &FaceSpec) -> Value {
    let mut v = json!({"body": f.body, "point": f.point, "label": f.label});
    if let Some(n) = f.normal {
        v["normal"] = json!(n);
    }
    if f.dofs != [true; 3] {
        v["dofs"] = json!(f.dofs);
    }
    v
}

fn face_from(v: &Value) -> Option<FaceSpec> {
    let p = v.get("point")?.as_array()?;
    Some(FaceSpec {
        body: v.get("body")?.as_u64()? as usize,
        point: [p.first()?.as_f64()?, p.get(1)?.as_f64()?, p.get(2)?.as_f64()?],
        normal: vec3_from(v.get("normal")),
        label: v.get("label").and_then(|x| x.as_str()).unwrap_or("").to_string(),
        dofs: {
            let d = v.get("dofs").and_then(|d| d.as_array());
            let on = |i: usize| d.and_then(|d| d.get(i)).and_then(|x| x.as_bool()).unwrap_or(true);
            [on(0), on(1), on(2)]
        },
    })
}

fn vec3_from(v: Option<&Value>) -> Option<[f64; 3]> {
    let a = v?.as_array()?;
    Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?, a.get(2)?.as_f64()?])
}

impl Saved {
    pub fn to_json(&self) -> Value {
        json!({
            "version": 1,
            "material": self.material,
            "material_follows": self.material_follows,
            "size": self.size,
            "fixed": self.fixed.iter().map(face_json).collect::<Vec<_>>(),
            "loads": self.loads.iter().map(|l| match l {
                LoadSpec::Force { faces, newtons, dir, each } => json!({"kind": "force", "faces": faces.iter().map(face_json).collect::<Vec<_>>(), "newtons": newtons, "dir": dir, "each": each}),
                LoadSpec::Pressure { faces, mpa } => json!({"kind": "pressure", "faces": faces.iter().map(face_json).collect::<Vec<_>>(), "mpa": mpa}),
                LoadSpec::Near { body, curve, newtons, dir, width, label } => json!({"kind": "force_near", "body": body, "curve": curve, "newtons": newtons, "dir": dir, "width": width, "label": label}),
                LoadSpec::Span { faces, newtons, dir, axis, shape } => json!({"kind": "span", "faces": faces.iter().map(face_json).collect::<Vec<_>>(), "newtons": newtons, "dir": dir, "axis": axis, "shape": shape.word()}),
            }).collect::<Vec<_>>(),
            "gauges": self.gauges.iter().map(|g| json!({"at": g.at, "dir": g.dir})).collect::<Vec<_>>(),
            "print_axis": self.print_axis,
            "print_percent": self.print_percent,
        })
    }

    pub fn from_json(v: &Value) -> Option<Saved> {
        let d = Saved::default();
        let fixed = v.get("fixed")?.as_array()?.iter().filter_map(face_from).collect();
        let loads = v
            .get("loads")?
            .as_array()?
            .iter()
            .filter_map(|l| {
                if l.get("kind")?.as_str()? == "force_near" {
                    let curve: Vec<[f64; 3]> = l
                        .get("curve")?
                        .as_array()?
                        .iter()
                        .filter_map(|p| vec3_from(Some(p)))
                        .collect();
                    return Some(LoadSpec::Near {
                        body: l.get("body")?.as_u64()? as usize,
                        curve,
                        newtons: l.get("newtons")?.as_f64()?,
                        dir: vec3_from(l.get("dir"))?,
                        width: l.get("width").and_then(|x| x.as_f64()).unwrap_or(0.0),
                        label: l.get("label").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                    });
                }
                // "faces" (a list) in the files of this version, "face" (one) in the older ones
                let faces: Vec<FaceSpec> = match l.get("faces").and_then(|f| f.as_array()) {
                    Some(list) => list.iter().filter_map(face_from).collect(),
                    None => vec![face_from(l.get("face")?)?],
                };
                if faces.is_empty() {
                    return None;
                }
                match l.get("kind")?.as_str()? {
                    "force" => {
                        let a = l.get("dir")?.as_array()?;
                        Some(LoadSpec::Force {
                            faces,
                            newtons: l.get("newtons")?.as_f64()?,
                            dir: [a.first()?.as_f64()?, a.get(1)?.as_f64()?, a.get(2)?.as_f64()?],
                            each: l.get("each").and_then(|x| x.as_bool()).unwrap_or(false),
                        })
                    }
                    "pressure" => Some(LoadSpec::Pressure {
                        faces,
                        mpa: l.get("mpa")?.as_f64()?,
                    }),
                    "span" => {
                        let word = l.get("shape")?.as_str()?;
                        let mut it = word.split_whitespace();
                        let shape = match it.next()? {
                            "uniform" => SpanKind::Uniform,
                            "linear" => SpanKind::Linear(it.next()?.parse().ok()?),
                            "elliptic" => SpanKind::Elliptic,
                            "table" => SpanKind::Table(it.next()?.to_string()),
                            _ => return None,
                        };
                        Some(LoadSpec::Span {
                            faces,
                            newtons: l.get("newtons")?.as_f64()?,
                            dir: vec3_from(l.get("dir"))?,
                            axis: l.get("axis")?.as_u64()? as usize,
                            shape,
                        })
                    }
                    _ => None,
                }
            })
            .collect();
        Some(Saved {
            // a file of an earlier version chose its material: it stays
            material_follows: v
                .get("material_follows")
                .and_then(|x| x.as_bool())
                .unwrap_or(false),
            material: v
                .get("material")
                .and_then(|x| x.as_str())
                .unwrap_or(&d.material)
                .to_string(),
            size: v.get("size").and_then(|x| x.as_str()).unwrap_or("").to_string(),
            fixed,
            loads,
            gauges: v
                .get("gauges")
                .and_then(|g| g.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|g| {
                            Some(GaugeSpec {
                                at: vec3_from(g.get("at"))?,
                                dir: vec3_from(g.get("dir"))?,
                            })
                        })
                        .collect()
                })
                .unwrap_or_default(),
            print_axis: v
                .get("print_axis")
                .and_then(|x| x.as_u64())
                .map_or(d.print_axis, |x| (x as usize).min(2)),
            print_percent: v
                .get("print_percent")
                .and_then(|x| x.as_f64())
                .unwrap_or(d.print_percent),
        })
    }

    /// The setup as the analysis wants it (an error that says what is missing).
    pub fn setup_file(&self) -> Result<SetupFile, String> {
        rolidium_cli::analyze::setup_from_saved(&self.to_json()).map_err(|e| tr(&e))
    }
}

/// A calculation that is running on its thread.
pub(super) struct Job {
    rx: Receiver<Result<Settled, String>>,
    progress: Arc<Mutex<String>>,
    cancel: Arc<AtomicBool>,
    started: std::time::Instant,
    body: BodyId,
}

/// The copy of the unsaved work before a calculation that does not fit in the free memory.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub(super) enum Backup {
    #[default]
    None,
    Writing,
    /// It could not be written, and the person was told.
    Failed,
}

/// What is shown of the last result.
pub(super) struct Shown {
    pub(super) settled: Settled,
    body_name: String,
    seconds: f64,
    /// How much larger than the natural size the deformation is drawn (1: the size chosen so that it is seen; 0: the part as it was).
    pub(super) exaggeration: f32,
    drawn: f32,
    texture: Option<egui::TextureHandle>,
    /// What was held, what was loaded and the material when this result was asked for: the result is out of date when the panel says something else now.
    pub(super) asked: (String, Vec<FaceSpec>, Vec<LoadSpec>),
}

/// How the direction of a new force is given.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum DirMode {
    Axis(usize),
    /// Square to the faces, pointing into the part (the way a load presses): one direction, the mean of the normals of the marked faces weighted by their areas.
    NormalIn,
    /// Square to the faces, pointing out of the part (the way a suction pulls).
    NormalOut,
    /// By the three numbers of a vector, or the two angles.
    Vector,
}

/// What a force is put on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Place {
    Faces,
    Edges,
    EdgeStart,
    EdgeEnd,
    EdgeMiddle,
}

pub struct AnalysisUi {
    pub saved: Saved,
    /// The document the setup was read from (a new or opened document is read again).
    lineage: Option<u64>,
    force_newtons: String,
    /// The unit of the force that is typed (0 N, 1 kN, 2 MN) and of the pressure (0 Pa, 1 kPa, 2 MPa).
    force_unit: usize,
    pressure_unit: usize,
    pub(super) dir_mode: DirMode,
    /// The vector of a force by components, and by two angles (the direction in the plane XY from +X, and the elevation from that plane; degrees).
    pub(super) vector: [f64; 3],
    pub(super) angles: [f64; 2],
    pub(super) place: Place,
    /// The width of the contact of a force on an edge or at a point (mm; empty: not given).
    pub(super) width: String,
    /// The directions that a new hold takes away.
    pub(super) hold_dofs: [bool; 3],
    pressure_mpa: String,
    /// A force on several faces acts in full on every one of them (else it is the total, shared by the areas).
    pub(super) force_each: bool,
    /// The rectangle of the Select tool takes faces (not bodies) while the analysis is set up.
    pub(super) face_box: bool,
    /// The panel is open: a click near an edge takes the face unless it is very near (a wing of many strips has an edge every few pixels).
    pub(super) panel_open: bool,
    /// The faces that are marked for a force and are held too: the question whether to leave them out is asked; the answer (true: leave them out).
    pub(super) held_question: Option<Vec<String>>,
    pub(super) held_answer: Option<bool>,
    /// The row of the list of loads that is being changed.
    pub(super) edit_row: Option<usize>,
    /// The faces of the setup that were found to be on the body still: (the revision of the document, the answers).
    pub(super) validity: std::cell::RefCell<(u64, std::collections::HashMap<String, bool>)>,
    /// The next click in the view puts the force that is set at the corner (a vertex) of the body that is nearest to it.
    pub(super) pick_point: bool,
    /// "Select connected faces" takes the faces of the same side only (the normal turns away from the marked face by less than 90 degrees).
    pub(super) same_side: bool,
    /// The next click in the view puts a virtual strain gauge on the surface where it hits.
    pub(super) pick_gauge: bool,
    /// The load along the span: the axis (0 to 2), the shape (0 uniform, 1 linear, 2 elliptic, 3 table), the intensity at the tip over the root, the table.
    pub(super) span_axis: usize,
    pub(super) span_shape: usize,
    pub(super) span_tip: String,
    pub(super) span_table: String,
    /// The button "Recalculate" was pressed (the calculation starts after the panel is drawn).
    pub(super) recalc: bool,
    /// The time that the check of the settling has, in seconds (empty: the program decides by the size of the task).
    pub(super) check_seconds: String,
    /// The forecast of the calculation shown under the size (the key it was made for, the forecast).
    pub(super) forecast: Option<(String, Option<rolidium_cli::analyze::Forecast>)>,
    /// The forecast that is being worked out on a thread of its own (the key, the answer): the size of the elements and the estimate take seconds on a big body and must not stop the window.
    pub(super) forecast_job: Option<(String, Receiver<Option<rolidium_cli::analyze::Forecast>>)>,
    /// "Refine further" was pressed.
    pub(super) refine_more: bool,
    pub(super) job: Option<Job>,
    /// The body that the check before the analysis refused: the button Repair the body is shown under the message.
    repair_offer: Option<BodyId>,
    /// The copy of the unsaved work before "Calculate anyway" (R3-7), and what is said when it could not be written.
    backup: Backup,
    error_note: Option<String>,
    pub(super) shown: Option<Shown>,
    error: Option<String>,
    /// Why the last calculation was refused, with the size to offer and the parts of the mesh to show (D179).
    pub(super) refusal: Option<rolidium_fea::refusal::Refusal>,
    /// The setup that was last written into the document.
    written: Option<Saved>,
    // the view (analysis_view.rs)
    pub(super) view: Option<super::analysis_view::ResultView>,
    pub(super) show_result: bool,
    pub(super) swing: bool,
    pub(super) show_marks: bool,
    /// The view shows the number of elements through the walls instead of the stress.
    pub(super) show_walls: bool,
    /// The summary of the result was not shown yet since it arrived: the panel scrolls to it once.
    pub(super) summary_scroll: bool,
    /// The lines of the summary as they are shown (for "Copy summary" and for the tests of the window).
    pub(super) summary_lines: Vec<String>,
    /// The lines of the panel about the memory, the first mesh and the meshes calculated, as shown in the last frame (for the probe of the window tests).
    pub(super) panel_lines: Vec<String>,
    /// Where the block of the summary is in the window (left, top, right, bottom).
    pub(super) summary_rect: Option<[f32; 4]>,
    /// What the last export of the report said (the file, or why it could not be written).
    pub(super) report_note: Option<(String, bool)>,
    /// The marks of the last frame for the tests of the window: the mark of the smallest safety or not, where it is on the model and on the screen.
    pub(super) mark_probe: Vec<(bool, [f32; 3], [f32; 2], bool)>,
    pub(super) sent_serial: u64,
    pub(super) next_serial: u64,
    pub(super) hover_value: Option<f32>,
    /// The force whose arrow is being aimed with the mouse.
    pub(super) aim: Option<usize>,
    pub(super) labels: std::cell::RefCell<Vec<(Vec3, String, [f32; 4])>>,
    pub(super) handles: std::cell::RefCell<Vec<super::analysis_view::AimHandle>>,
}

impl Default for AnalysisUi {
    fn default() -> Self {
        AnalysisUi {
            saved: Saved::default(),
            lineage: None,
            force_newtons: "100".into(),
            force_unit: 0,
            pressure_unit: 2,
            force_each: false,
            face_box: false,
            pick_point: false,
            same_side: true,
            pick_gauge: false,
            span_axis: 0,
            span_shape: 2,
            span_tip: "0.3".into(),
            span_table: String::new(),
            recalc: false,
            check_seconds: String::new(),
            forecast: None,
            forecast_job: None,
            panel_open: false,
            held_question: None,
            held_answer: None,
            edit_row: None,
            validity: Default::default(),
            refine_more: false,
            dir_mode: DirMode::Axis(0),
            vector: [1.0, 0.0, 0.0],
            angles: [0.0, 0.0],
            place: Place::Faces,
            width: String::new(),
            hold_dofs: [true; 3],
            pressure_mpa: "1".into(),
            job: None,
            repair_offer: None,
            backup: Backup::None,
            error_note: None,
            shown: None,
            error: None,
            written: None,
            view: None,
            show_result: true,
            swing: false,
            show_marks: true,
            show_walls: false,
            summary_scroll: false,
            summary_lines: Vec::new(),
            panel_lines: Vec::new(),
            summary_rect: None,
            report_note: None,
            refusal: None,
            mark_probe: Vec::new(),
            sent_serial: 0,
            next_serial: 0,
            hover_value: None,
            aim: None,
            labels: Default::default(),
            handles: Default::default(),
        }
    }
}

const DIRECTIONS: [(&str, [f64; 3]); 6] = [
    ("+X", [1.0, 0.0, 0.0]),
    ("-X", [-1.0, 0.0, 0.0]),
    ("+Y", [0.0, 1.0, 0.0]),
    ("-Y", [0.0, -1.0, 0.0]),
    ("+Z", [0.0, 0.0, 1.0]),
    ("-Z", [0.0, 0.0, -1.0]),
];

/// The direction of a force for the list: the name of the axis, or the vector.
fn dir_text(d: &[f64; 3]) -> String {
    match DIRECTIONS
        .iter()
        .find(|x| (0..3).all(|k| (x.1[k] - d[k]).abs() < 1e-9))
    {
        Some(x) => x.0.to_string(),
        None => crate::i18n::point(*d, 2),
    }
}

/// The units of the force and the pressure that can be typed, and the size of each (pressure: in MPa).
const FORCE_UNITS: [&str; 3] = ["N", "kN", "MN"];
const FORCE_N: [f64; 3] = [1.0, 1.0e3, 1.0e6];
const PRESSURE_UNITS: [&str; 3] = ["Pa", "kPa", "MPa"];
const PRESSURE_MPA: [f64; 3] = [1.0e-6, 1.0e-3, 1.0];

/// A pressure (MPa) in the unit that reads well: Pa below a kilopascal, kPa below a megapascal, MPa above.
fn pressure_text(mpa: f64) -> String {
    let (v, unit) = if mpa.abs() < 1.0e-3 && mpa != 0.0 {
        (mpa * 1.0e6, "Pa")
    } else if mpa.abs() < 1.0 && mpa != 0.0 {
        (mpa * 1.0e3, "kPa")
    } else {
        (mpa, "MPa")
    };
    let digits = if v.abs() >= 100.0 {
        0
    } else if v.abs() >= 10.0 {
        1
    } else {
        2
    };
    format!("{v:.digits$} {unit}")
}

/// A number with an optional unit (`12 kN`, `3500`, `2,5MN`) to newtons; a number without a unit is in newtons.
fn parse_force(text: &str) -> Option<f64> {
    parse_with_unit(text, &[("mn", 1.0e6), ("kn", 1.0e3), ("n", 1.0)], 1.0)
}

/// A number with an optional unit (`300 kPa`, `0,2 MPa`, `50 Pa`) to MPa; a number without a unit is in MPa.
fn parse_pressure(text: &str) -> Option<f64> {
    parse_with_unit(text, &[("mpa", 1.0), ("kpa", 1.0e-3), ("pa", 1.0e-6)], 1.0)
}

fn parse_with_unit(text: &str, units: &[(&str, f64)], default: f64) -> Option<f64> {
    let t = text.trim().to_lowercase();
    for (u, f) in units {
        if let Some(num) = t.strip_suffix(u) {
            return crate::numfield::parse(num).map(|v| v * f);
        }
    }
    crate::numfield::parse(&t).map(|v| v * default)
}

/// The size of a load in the unit that reads well, and the index of that unit: N below a kilonewton, kN below a meganewton, MN above (a
/// pressure: Pa, kPa, MPa as [`pressure_text`]).
fn shown_in_unit(value: f64, pressure: bool) -> (f64, usize) {
    let a = value.abs();
    let u = if pressure {
        if a < 1.0e-3 && a != 0.0 {
            0
        } else if a < 1.0 && a != 0.0 {
            1
        } else {
            2
        }
    } else if a >= 1.0e6 {
        2
    } else if a >= 1.0e3 {
        1
    } else {
        0
    };
    let size = if pressure { PRESSURE_MPA[u] } else { FORCE_N[u] };
    (value / size, u)
}

/// The fields of a load in its row of the list: the kind, the size, its unit and (not for a pressure) the direction. A new unit keeps the
/// number (100 N becomes 100 kN). True when the load was changed.
fn load_row_fields(app: &App, ui: &mut egui::Ui, i: usize, l: &mut LoadSpec) -> bool {
    let mut changed = false;
    let (kind, value, pressure) = match l {
        LoadSpec::Force { newtons, .. } | LoadSpec::Near { newtons, .. } => (tr("Force"), newtons, false),
        LoadSpec::Span { newtons, .. } => (tr("Force along the span"), newtons, false),
        LoadSpec::Pressure { mpa, .. } => (tr("Pressure"), mpa, true),
    };
    ui.label(kind);
    let (mut shown, u) = shown_in_unit(*value, pressure);
    let (units, sizes): (&[&str; 3], &[f64; 3]) = if pressure {
        (&PRESSURE_UNITS, &PRESSURE_MPA)
    } else {
        (&FORCE_UNITS, &FORCE_N)
    };
    let speed = (shown.abs() * 0.01).max(0.01);
    let r = ui.add(
        crate::numfield::drag(&mut shown)
            .speed(speed)
            .max_decimals(4)
            .update_while_editing(false),
    );
    app.probe_widget(&format!("analysis_value_{i}"), r.rect);
    if r.changed() && shown.is_finite() {
        *value = shown * sizes[u];
        changed = true;
    }
    let mut k = u;
    let c = egui::ComboBox::from_id_salt(("load_unit", i))
        .width(44.0)
        .selected_text(units[u])
        .show_ui(ui, |ui| {
            for (j, name) in units.iter().enumerate() {
                let r = ui.selectable_value(&mut k, j, *name);
                app.probe_widget(&format!("analysis_unit_{i}_{name}"), r.rect);
            }
        });
    app.probe_widget(&format!("analysis_unit_{i}"), c.response.rect);
    if k != u {
        *value = shown * sizes[k];
        changed = true;
    }
    if let LoadSpec::Force { dir, .. } | LoadSpec::Span { dir, .. } | LoadSpec::Near { dir, .. } = l {
        let mut d = *dir;
        let c = egui::ComboBox::from_id_salt(("load_dir", i))
            .width(64.0)
            .selected_text(dir_text(dir))
            .show_ui(ui, |ui| {
                for (name, v) in DIRECTIONS.iter() {
                    let r = ui.selectable_value(&mut d, *v, *name);
                    app.probe_widget(&format!("analysis_dir_{i}_{name}"), r.rect);
                }
            });
        app.probe_widget(&format!("analysis_dir_{i}"), c.response.rect);
        if d != *dir {
            *dir = d;
            changed = true;
        }
    }
    changed
}

const IMAGE_W: usize = 560;
const IMAGE_H: usize = 320;

impl App {
    /// Reads the saved setup when another document is shown, and writes it into the document when it changed.
    fn analysis_sync(&mut self) {
        let lineage = self.doc.lineage();
        if self.analysis.lineage != Some(lineage) {
            self.analysis.lineage = Some(lineage);
            self.analysis.shown = None;
            self.analysis.view = None;
            self.analysis.aim = None;
            self.layers_changed = true;
            self.analysis.error = None;
            self.analysis.refusal = None;
            self.analysis.saved = self
                .doc
                .extras
                .manifest
                .get("analysis")
                .and_then(Saved::from_json)
                .unwrap_or_default();
            self.analysis.written = Some(self.analysis.saved.clone());
        } else if self.analysis.written.as_ref() != Some(&self.analysis.saved) {
            let empty = self.analysis.saved.fixed.is_empty() && self.analysis.saved.loads.is_empty();
            let before = self.doc.extras.manifest.get("analysis").cloned();
            if empty {
                self.doc.extras.manifest.remove("analysis");
            } else {
                self.doc
                    .extras
                    .manifest
                    .insert("analysis".into(), self.analysis.saved.to_json());
            }
            // the setup is work of the person too (R3-7): the document has an unsaved change, for the autosave and for the question at the end (the setup is not in its state)
            if self.doc.extras.manifest.get("analysis") != before.as_ref() {
                self.doc.mark_dirty();
                self.autosave_state = None;
                self.kept_unsaved = None;
            }
            self.analysis.written = Some(self.analysis.saved.clone());
            self.layers_changed = true;
        }
    }

    /// A point on a face of a body (the middle of its largest triangle), for the setup.
    fn analysis_face(&self, body: BodyId, face: u32) -> Option<FaceSpec> {
        let index = self.doc.bodies().iter().position(|b| b.id == body)?;
        let m = self.meshes.iter().find(|m| m.id == body)?;
        let mesh = &m.mesh;
        let (point, normal) =
            rolidium_cli::analyze::face_reference(&mesh.positions, &mesh.indices, &mesh.tri_face, face)?;
        Some(FaceSpec {
            body: index + 1,
            point,
            normal: Some(normal),
            label: format!("{} #{}", self.doc.bodies()[index].name, face),
            dofs: [true; 3],
        })
    }

    /// Adds to the marked faces all the faces that join them smoothly, up to the sharp edges.
    fn analysis_select_connected(&mut self) {
        let marked = self.selection.clone();
        if marked.is_empty() {
            self.set_status("Mark a face of the body in the view first", true);
            return;
        }
        for (b, f) in marked {
            let Some(body) = self.doc.body(b) else { continue };
            let solid = body.solid.clone();
            let Ok(surface) = rolidium_cli::analyze::surface_of(&solid, 1.0) else {
                continue;
            };
            for id in rolidium_cli::analyze::faces_connected(&surface, f, self.analysis.same_side) {
                if !self.selection.contains(&(b, id)) {
                    self.selection.push((b, id));
                }
            }
        }
        self.layers_changed = true;
        self.set_status(
            trf("{} faces selected", &[self.selection.len().to_string()]),
            false,
        );
    }

    /// Adds to the marked faces all the faces of the bodies that are like them (the same kind and lie: the same plane normal, the same axis and radius).
    fn analysis_select_similar(&mut self) {
        let marked = self.selection.clone();
        if marked.is_empty() {
            self.set_status("Mark a face of the body in the view first", true);
            return;
        }
        for (b, f) in marked {
            let Some(body) = self.doc.body(b) else { continue };
            let solid = body.solid.clone();
            let mut ids: Vec<u32> = self
                .meshes
                .iter()
                .find(|m| m.id == b)
                .map(|m| m.mesh.tri_face.clone())
                .unwrap_or_default();
            ids.sort_unstable();
            ids.dedup();
            for id in rolidium_cli::analyze::faces_like(&solid, ids, f) {
                if !self.selection.contains(&(b, id)) {
                    self.selection.push((b, id));
                }
            }
        }
        self.layers_changed = true;
        let n = self.selection.len();
        self.set_status(trf("{} faces selected", &[n.to_string()]), false);
    }

    /// The force that is typed, in newtons (the unit chosen next to the field).
    fn analysis_force_value(&self) -> f64 {
        self.analysis
            .force_newtons
            .replace(',', ".")
            .trim()
            .parse::<f64>()
            .unwrap_or(0.0)
            * FORCE_N[self.analysis.force_unit.min(2)]
    }

    fn analysis_selected_faces(&self) -> Vec<FaceSpec> {
        self.selection
            .iter()
            .filter_map(|(b, f)| self.analysis_face(*b, *f))
            .collect()
    }

    fn analysis_start(&mut self) {
        self.analysis_start_with(None, false);
    }

    /// "Calculate anyway" (R3-7): the system may end the program in such a calculation, so the unsaved work is written as an autosave first, and the calculation starts when it is on the
    /// disk. When it cannot be written the person is told before anything starts; the next press starts without it.
    fn analysis_start_anyway(&mut self) {
        if self.analysis.job.is_some() || self.analysis.backup == Backup::Writing {
            return;
        }
        self.analysis_sync();
        if !self.work_at_risk() || self.analysis.backup == Backup::Failed {
            self.analysis.backup = Backup::None;
            self.analysis_start_with(None, true);
            return;
        }
        self.analysis.backup = Backup::Writing;
        self.set_status("Saving a copy of the unsaved work before the calculation…", false);
        // (an autosave that is being written now is of an older state: this one follows it)
        if !self.autosave_inflight {
            self.autosave_now();
        }
    }

    /// An autosave ended: the calculation that waited for it starts, or the person is told why it did not.
    pub(super) fn analysis_after_backup(&mut self, written: Result<(), String>) {
        if self.analysis.backup != Backup::Writing {
            return;
        }
        match written {
            Ok(()) if self.work_at_risk() => self.autosave_now(),
            Ok(()) => {
                self.analysis.backup = Backup::None;
                crate::logging::log_sync("analysis: the unsaved work was written before the calculation that does not fit in the free memory");
                self.analysis_start_with(None, true);
            }
            Err(e) => {
                self.analysis.backup = Backup::Failed;
                let text = trf(
                    "The calculation was not started: the copy of the unsaved work could not be written ({}). Save the document, or press “Calculate anyway” once more to calculate without the copy",
                    &[e],
                );
                self.analysis.error_note = Some(text.clone());
                self.set_status(text, true);
            }
        }
    }

    /// The line under the size: how many elements, how long and how much memory the calculation is expected to need, and a button for a coarser size when it would not fit in the memory.
    fn analysis_forecast_ui(&mut self, ui: &mut egui::Ui) {
        let Some(sf) = self.analysis.saved.setup_file().ok() else {
            return;
        };
        let Some(body) = self.doc.bodies().get(sf.body.saturating_sub(1)) else {
            return;
        };
        let key = format!(
            "{}|{}|{:?}|{}",
            body.id,
            self.analysis.saved.size,
            sf.size,
            self.doc.revision()
        );
        if self.analysis.forecast.as_ref().is_none_or(|(k, _)| *k != key)
            && self.analysis.forecast_job.as_ref().is_none_or(|(k, _)| *k != key)
        {
            let solid = body.solid.clone();
            let size = sf.size;
            let (tx, rx) = channel();
            let ctx = self.egui_ctx.clone();
            let _ = std::thread::Builder::new()
                .name("rolidium-forecast".into())
                .stack_size(64 << 20)
                .spawn(move || {
                    let size = size.or_else(|| rolidium_cli::analyze::automatic_size(&solid).ok());
                    let _ = tx.send(size.and_then(|s| rolidium_cli::analyze::forecast(&solid, s).ok()));
                    ctx.request_repaint();
                });
            self.analysis.forecast_job = Some((key.clone(), rx));
        }
        if let Some((k, rx)) = &self.analysis.forecast_job {
            match rx.try_recv() {
                Ok(f) => {
                    self.analysis.forecast = Some((k.clone(), f));
                    self.analysis.forecast_job = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ui.weak(tr("Estimating the elements, the time and the memory ..."));
                    self.egui_ctx
                        .request_repaint_after(std::time::Duration::from_millis(250));
                }
                Err(_) => self.analysis.forecast_job = None,
            }
        }
        let Some((_, Some(f))) = self.analysis.forecast.clone() else {
            return;
        };
        let text = trf(rolidium_cli::analyze::FORECAST_PATTERN, &f.args());
        // D181: one line of the memory of the first mesh before the calculation
        if let Some(m) = f.memory_args() {
            let line = trf(rolidium_cli::analyze::MEMORY_LINE, &m);
            self.analysis.panel_lines.push(line.clone());
            ui.weak(line);
        }
        // the refusal of a calculation that was asked for says the same with its buttons under the button Calculate: said once
        let refused = self.analysis.refusal.as_ref().is_some_and(|r| r.memory.is_some());
        if f.too_big && refused {
            // (said under the button Calculate)
        } else if f.too_big {
            ui.colored_label(
                crate::theme::rgb(255, 120, 90),
                trf(rolidium_cli::analyze::REFUSAL_PATTERN, &f.refusal_args()),
            );
            ui.horizontal_wrapped(|ui| {
                if let Some(s) = f.suggested_size {
                    let b = ui.button(trf("Use elements of {} mm", &[rolidium_fea::mm(s)]));
                    self.probe_widget("analysis_forecast_size", b.rect);
                    if b.clicked() {
                        self.analysis.saved.size = rolidium_fea::mm(s);
                    }
                }
                if f.anyway {
                    let b = ui.add_enabled(
                        self.analysis.job.is_none(),
                        egui::Button::new(tr("Calculate anyway")),
                    );
                    self.probe_widget("analysis_forecast_anyway", b.rect);
                    if b.on_hover_text(tr(rolidium_fea::refusal::ANYWAY_WARNING))
                        .clicked()
                    {
                        self.analysis_start_anyway();
                    }
                }
            });
            if f.anyway {
                ui.colored_label(
                    crate::theme::rgb(255, 190, 70),
                    tr(rolidium_fea::refusal::ANYWAY_WARNING),
                );
            } else if let Some(total) = f.total_mb {
                ui.weak(trf(
                    rolidium_fea::refusal::NEVER_NOTE,
                    &[
                        rolidium_fea::refusal::memory_text(f.estimate.memory_first_mb),
                        rolidium_fea::refusal::memory_text(total),
                    ],
                ));
            }
        } else if let Some((nodes, elements)) = self.analysis.shown.as_ref().and_then(|s| {
            // D179: once the mesh is made, its real numbers replace the forecast (the forecast of a body with a thread was wrong by far)
            let (sz, a, _) = s.settled.levels.first()?;
            ((sz - f.size).abs() < 1e-9 && s.body_name == body.name)
                .then_some((a.stats.nodes, a.stats.elements))
        }) {
            let line = trf(
                "The first mesh: {} elements, {} nodes, about {} of memory by its nodes (the forecast said about {} elements)",
                &[
                    elements.to_string(),
                    nodes.to_string(),
                    rolidium_fea::refusal::memory_text(rolidium_fea::machine::memory_for_nodes_mb(nodes)),
                    f.estimate.elements.to_string(),
                ],
            );
            self.analysis.panel_lines.push(line.clone());
            ui.weak(line);
        } else {
            ui.weak(text);
        }
    }

    /// Starts the calculation; `resume` is the result of an earlier check of the settling to go on from ("Refine further").
    fn analysis_start_with(&mut self, resume: Option<Settled>, anyway: bool) {
        if self.analysis.job.is_some() {
            return;
        }
        self.analysis.error = None;
        self.analysis.error_note = None;
        self.analysis.refusal = None;
        self.analysis.repair_offer = None;
        let sf = match self.analysis.saved.setup_file() {
            Ok(s) => s,
            Err(e) => {
                self.analysis.error = Some(e);
                return;
            }
        };
        let Some(body) = self.doc.bodies().get(sf.body.saturating_sub(1)) else {
            self.analysis.error = Some(tr("The body of the analysis is not in the document"));
            return;
        };
        {
            let saved = &self.analysis.saved;
            let lost = saved
                .fixed
                .iter()
                .chain(saved.loads.iter().flat_map(|l| match l {
                    LoadSpec::Force { faces, .. }
                    | LoadSpec::Pressure { faces, .. }
                    | LoadSpec::Span { faces, .. } => faces.iter(),
                    LoadSpec::Near { .. } => [].iter(),
                }))
                .filter(|f| !self.analysis_face_valid(f))
                .count();
            if lost > 0 {
                self.analysis.error = Some(trf(
                    "{} faces of the setup are not on the body any more (they are red in the list): mark the faces again or remove them",
                    &[lost.to_string()],
                ));
                return;
            }
        }
        let (solid, name, body_id) = (body.solid.clone(), body.name.clone(), body.id);
        // on the disk before anything is calculated: when a library ends the program, the log says what was running
        crate::logging::log_sync(&format!(
            "analysis: started: body {} '{}' ({} faces), material {}, size {}, {} held, {} loads{}",
            sf.body,
            name,
            solid.face_count(),
            sf.material.as_ref().map_or("of the body", |m| m.name.as_str()),
            sf.size.map_or("auto".to_string(), |s| format!("{s} mm")),
            sf.supports.len(),
            sf.loads.len(),
            if resume.is_some() {
                ", going on from the meshes that are there"
            } else {
                ""
            }
        ));
        // the size of the elements, the forecast and the refusal for the memory are worked out in the thread of the calculation (a big body takes seconds to say)
        let size_given = sf.size;
        let limit_s = self
            .analysis
            .check_seconds
            .replace(',', ".")
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|v| *v > 0.0);
        let (tx, rx) = channel();
        let progress = Arc::new(Mutex::new(String::new()));
        let cancel = Arc::new(AtomicBool::new(false));
        let (p2, c2, ctx) = (progress.clone(), cancel.clone(), self.egui_ctx.clone());
        let started = std::time::Instant::now();
        let _ = std::thread::Builder::new()
            .name("rolidium-analysis".into())
            .stack_size(256 << 20)
            .spawn(move || {
                let tell = |s: &str| {
                    if let Ok(mut g) = p2.lock() {
                        *g = s.to_string();
                    }
                    ctx.request_repaint();
                };
                let stop = || c2.load(Ordering::Relaxed);
                // for the tests of the log of a crash: the program is ended here the way a library ends it (a message on the standard error, then abort)
                if std::env::var_os("ROLIDIUM_TEST_ABORT_IN_ANALYSIS").is_some() {
                    eprintln!("test: a library ends the program inside the analysis");
                    std::process::abort();
                }
                let options = rolidium_cli::analyze::SettleOptions {
                    limit_s,
                    resume,
                    anyway,
                };
                let size = match size_given {
                    Some(s) => Ok(s),
                    None => rolidium_cli::analyze::automatic_size(&solid)
                        .map_err(|_| tr("The size of the body is not known")),
                };
                let r = size.and_then(|size| {
                    rolidium_cli::analyze::solve_settled_with(
                        &sf, &solid, size, false, &options, &tell, &stop,
                    )
                });
                let _ = tx.send(r);
                ctx.request_repaint();
            });
        self.analysis.job = Some(Job {
            rx,
            progress,
            cancel,
            started,
            body: body_id,
        });
        self.analysis.shown = Some(Shown {
            settled: Settled {
                ended: rolidium_cli::analyze::Ended::default(),
                total_s: 0.0,
                wasted_s: 0.0,
                refine: Vec::new(),
                levels: Vec::new(),
                text: String::new(),
                settled: None,
            },
            body_name: name,
            seconds: 0.0,
            exaggeration: 1.0,
            drawn: -1.0,
            texture: None,
            asked: self.analysis_asked(),
        });
        self.set_status("Calculating the strength of the body", false);
    }

    /// What decides the result besides the body: the material, the faces that are held and the loads of the panel as they are now.
    pub(super) fn analysis_asked(&self) -> (String, Vec<FaceSpec>, Vec<LoadSpec>) {
        let s = &self.analysis.saved;
        (s.material.clone(), s.fixed.clone(), s.loads.clone())
    }

    /// The result of an `analyze` of the agent (live MCP): shown on the body in the view like the result of the panel, so that the person sees what the agent calculated.
    pub(super) fn analysis_from_agent(&mut self, r: rolidium_cli::analyze::LastResult) {
        let Some(body) = self.doc.bodies().get(r.body.saturating_sub(1)) else {
            return;
        };
        let (id, name) = (body.id, body.name.clone());
        let Some((_, a, _)) = r.settled.levels.last() else {
            return;
        };
        let a = a.clone();
        // what the agent set (the faces it named, the places and edges of its forces) is the setup of the panel from now on: the holds and the loads are drawn in the view, and the panel can calculate it again
        if let Some((_, _, setup)) = r.settled.levels.last() {
            let saved = self.analysis_saved_from_setup(r.body, &a, setup);
            if saved != self.analysis.saved {
                self.analysis.saved = saved;
                self.layers_changed = true;
            }
        }
        self.analysis.shown = Some(Shown {
            settled: r.settled,
            body_name: name,
            seconds: r.seconds,
            exaggeration: 1.0,
            drawn: -1.0,
            texture: None,
            asked: self.analysis_asked(),
        });
        self.analysis.summary_scroll = true;
        self.analysis.report_note = None;
        self.analysis_make_view(id, &a);
    }

    /// The setup of the panel that says what `setup` (of a calculation that the agent asked for) says: the faces are found by a point of their surface mesh.
    fn analysis_saved_from_setup(
        &self,
        body: usize,
        a: &rolidium_fea::Analysis,
        setup: &rolidium_fea::Setup,
    ) -> Saved {
        use rolidium_fea::Load;
        let spec = |face: u32, dofs: [bool; 3]| -> Option<FaceSpec> {
            let b = a.mesh.boundary.iter().find(|b| b.face == face)?;
            let p = |k: usize| a.mesh.nodes[b.nodes[k] as usize];
            let c = [
                (p(0)[0] + p(1)[0] + p(2)[0]) / 3.0,
                (p(0)[1] + p(1)[1] + p(2)[1]) / 3.0,
                (p(0)[2] + p(1)[2] + p(2)[2]) / 3.0,
            ];
            let name = self
                .doc
                .bodies()
                .get(body.saturating_sub(1))
                .map_or(String::new(), |b| b.name.clone());
            Some(FaceSpec {
                body,
                point: c,
                normal: None,
                label: format!("{name} #{face}"),
                dofs,
            })
        };
        let split = |f: [f64; 3]| -> (f64, [f64; 3]) {
            let n = (f[0] * f[0] + f[1] * f[1] + f[2] * f[2]).sqrt();
            if n > 0.0 {
                (n, [f[0] / n, f[1] / n, f[2] / n])
            } else {
                (0.0, [0.0, 0.0, 1.0])
            }
        };
        let mut saved = Saved {
            material: setup.material.name.clone(),
            size: rolidium_fea::mm(setup.size),
            ..Default::default()
        };
        for s in &setup.supports {
            if let Some(f) = spec(s.face, [s.x, s.y, s.z]) {
                saved.fixed.push(f);
            }
        }
        for l in &setup.loads {
            match l {
                Load::Force { face, force } => {
                    let (newtons, dir) = split(*force);
                    if let Some(f) = spec(*face, [true; 3]) {
                        saved.loads.push(LoadSpec::Force {
                            faces: vec![f],
                            newtons,
                            dir,
                            each: true,
                        });
                    }
                }
                Load::ForceMany { faces, force } => {
                    let (newtons, dir) = split(*force);
                    let list: Vec<FaceSpec> = faces.iter().filter_map(|f| spec(*f, [true; 3])).collect();
                    if !list.is_empty() {
                        saved.loads.push(LoadSpec::Force {
                            faces: list,
                            newtons,
                            dir,
                            each: false,
                        });
                    }
                }
                Load::Pressure { face, pressure } => {
                    if let Some(f) = spec(*face, [true; 3]) {
                        saved.loads.push(LoadSpec::Pressure {
                            faces: vec![f],
                            mpa: *pressure,
                        });
                    }
                }
                Load::Span {
                    faces,
                    axis,
                    shape,
                    force,
                } => {
                    let (newtons, dir) = split(*force);
                    let list: Vec<FaceSpec> = faces.iter().filter_map(|f| spec(*f, [true; 3])).collect();
                    if !list.is_empty() {
                        let shape = match shape {
                            rolidium_fea::SpanShape::Uniform => SpanKind::Uniform,
                            rolidium_fea::SpanShape::Linear { tip } => SpanKind::Linear(*tip),
                            rolidium_fea::SpanShape::Elliptic => SpanKind::Elliptic,
                            rolidium_fea::SpanShape::Table(t) => SpanKind::Table(
                                t.iter()
                                    .map(|(a, b)| format!("{a}:{b}"))
                                    .collect::<Vec<_>>()
                                    .join(","),
                            ),
                        };
                        saved.loads.push(LoadSpec::Span {
                            faces: list,
                            newtons,
                            dir,
                            axis: *axis,
                            shape,
                        });
                    }
                }
                // a moment is a load of the checks of the solver; the panel has no row for it
                Load::Moment { .. } => {}
                Load::ForceNear { curve, force, width } => {
                    let (newtons, dir) = split(*force);
                    saved.loads.push(LoadSpec::Near {
                        body,
                        curve: curve.clone(),
                        newtons,
                        dir,
                        width: *width,
                        label: tr("the place the agent named"),
                    });
                }
            }
        }
        if let Some(p) = &setup.print {
            saved.print_axis = (0..3)
                .max_by(|i, j| p.axis[*i].abs().total_cmp(&p.axis[*j].abs()))
                .unwrap_or(2);
            saved.print_percent = p.factor * 100.0;
        }
        saved
    }

    /// Once a frame: takes the result of the calculation when it is ready.
    pub(super) fn analysis_tick(&mut self) {
        let Some(job) = &self.analysis.job else { return };
        self.egui_ctx
            .request_repaint_after(std::time::Duration::from_millis(300));
        match job.rx.try_recv() {
            Ok(Ok(settled)) => {
                let secs = job.started.elapsed().as_secs_f64();
                let body = job.body;
                self.analysis.job = None;
                // the time of every stage of every mesh goes to the log (the person can send it from a machine where the calculation is slow)
                for (i, (size, a, _)) in settled.levels.iter().enumerate() {
                    crate::logging::log(&format!("mesh {} of {size:.2} mm: {}", i + 1, a.stats.log_line()));
                }
                if let Some((_, a, _)) = settled.levels.last() {
                    let a = a.clone();
                    self.analysis_make_view(body, &a);
                }
                if let Some(s) = &mut self.analysis.shown {
                    s.settled = settled;
                    s.seconds = secs;
                    s.drawn = -1.0;
                }
                self.analysis.summary_scroll = true;
                self.analysis.report_note = None;
                match self.analysis.shown.as_ref().map(|s| s.settled.ended) {
                    // (the guard of the memory ended a finer mesh: why, and that the result of the others stays)
                    Some(e @ rolidium_cli::analyze::Ended::LowMemory { .. }) => {
                        self.set_status(trf(e.text(), &e.values()), true);
                    }
                    _ => self.set_status("The strength analysis is done", false),
                }
            }
            Ok(Err(e)) => {
                let body = self.analysis.job.as_ref().map(|j| j.body).unwrap_or_default();
                self.analysis.job = None;
                self.analysis.shown = None;
                // D181: the status line says that the calculation did not run and why (it said "Calculating ..." on)
                let low = rolidium_fea::refusal::refusal_for(&e)
                    .filter(|r| r.pattern == rolidium_fea::refusal::LOW_MEMORY);
                if let Some(r) = low {
                    self.set_status(trf(r.pattern, &r.values), true);
                } else if !e.contains("Cancelled") {
                    let memory = rolidium_fea::refusal::refusal_for(&e).is_some_and(|r| r.memory.is_some());
                    self.set_status(
                        if memory {
                            "The strength analysis was not run: it would not fit in the free memory (see the panel Analysis)"
                        } else {
                            "The strength analysis did not run to the end: the panel Analysis says why"
                        },
                        true,
                    );
                }
                if e.contains("Cancelled") {
                    self.set_status("The strength analysis was cancelled", false);
                } else if e.starts_with(rolidium_cli::analyze::BODY_CHECK) {
                    // the check of the body before the analysis: said in the language of the program, with the repair one click away
                    let found = self
                        .doc
                        .bodies()
                        .iter()
                        .find(|b| b.id == body)
                        .and_then(|b| rolidium_cli::analyze::check_body_parts(&b.solid).err());
                    self.analysis.error = Some(match found {
                        Some((pattern, values)) => trf(pattern, &values),
                        None => e,
                    });
                    self.analysis.repair_offer = Some(body);
                } else if let Some(r) = rolidium_fea::refusal::refusal_for(&e) {
                    // said in the language of the program, with the size that fits and the parts of the mesh in the view
                    // a value may be a list of texts (the movements that nothing stops): each is translated
                    let values: Vec<String> = r
                        .values
                        .iter()
                        .map(|v| v.split(", ").map(tr).collect::<Vec<_>>().join(", "))
                        .collect();
                    self.analysis.error = Some(trf(r.pattern, &values));
                    self.analysis.refusal = Some(r);
                } else {
                    self.analysis.error = Some(e);
                }
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.analysis.job = None;
            }
        }
    }

    /// Draws the map of the stress again when the slider moved (the deformation is drawn by the processor, a fraction of a second).
    fn analysis_image(&mut self, ctx: &egui::Context) {
        let Some(s) = &mut self.analysis.shown else { return };
        let Some((_, a, _)) = s.settled.levels.last() else {
            return;
        };
        if (s.drawn - s.exaggeration).abs() < 1e-6 && s.texture.is_some() {
            return;
        }
        let rgba = stress_image_with(
            a,
            "iso",
            IMAGE_W as u32,
            IMAGE_H as u32,
            f64::from(s.exaggeration),
        );
        let img = egui::ColorImage::from_rgba_unmultiplied([IMAGE_W, IMAGE_H], &rgba);
        s.texture = Some(ctx.load_texture("analysis-stress", img, egui::TextureOptions::LINEAR));
        s.drawn = s.exaggeration;
    }

    fn face_rows(&mut self, ui: &mut egui::Ui, what: &str) {
        let mut remove: Option<usize> = None;
        match what {
            "fixed" => {
                // the faces that are held in the same directions are one row (30 faces are not 30 rows)
                let mut groups: Vec<([bool; 3], Vec<usize>, String)> = Vec::new();
                for (i, f) in self.analysis.saved.fixed.iter().enumerate() {
                    match groups.iter_mut().find(|g| g.0 == f.dofs) {
                        Some(g) => g.1.push(i),
                        None => groups.push((f.dofs, vec![i], f.label.clone())),
                    }
                }
                let mut remove_group: Option<usize> = None;
                let mut mark_again: Option<usize> = None;
                for (gi, (dofs, members, label)) in groups.iter().enumerate() {
                    let lost = members
                        .iter()
                        .filter(|k| !self.analysis_face_valid(&self.analysis.saved.fixed[**k]))
                        .count();
                    ui.horizontal(|ui| {
                        let held = if *dofs == [true; 3] {
                            String::new()
                        } else {
                            format!(
                                " ({})",
                                ["X", "Y", "Z"]
                                    .iter()
                                    .zip(dofs)
                                    .filter(|(_, on)| **on)
                                    .map(|(n, _)| *n)
                                    .collect::<String>()
                            )
                        };
                        let what = if members.len() == 1 {
                            label.clone()
                        } else {
                            trn("{} faces", "{} face", members.len())
                        };
                        let text = format!("{} {what}{held}", tr("Held:"));
                        if lost > 0 {
                            ui.colored_label(
                                crate::theme::rgb(240, 120, 110),
                                format!("{text} - {}", tr("not on the body any more")),
                            );
                            let r = ui
                                .small_button(tr("Use the marked faces"))
                                .on_hover_text(tr("The body was changed and this face is not there any more: mark the face that holds the part now and press this"));
                            self.probe_widget(&format!("analysis_use_marked_fixed_{gi}"), r.rect);
                            if r.clicked() {
                                mark_again = Some(gi);
                            }
                        } else {
                            ui.label(text);
                        }
                        if ui.small_button("x").clicked() {
                            remove_group = Some(gi);
                        }
                    });
                }
                if let Some(gi) = mark_again {
                    let marked = self.analysis_selected_faces();
                    if marked.is_empty() {
                        self.set_status("Mark a face of the body in the view first", true);
                    } else {
                        let dofs = groups[gi].0;
                        let drop: Vec<usize> = groups[gi].1.clone();
                        let mut k = 0;
                        self.analysis.saved.fixed.retain(|_| {
                            let keep = !drop.contains(&k);
                            k += 1;
                            keep
                        });
                        for mut f in marked {
                            f.dofs = dofs;
                            self.analysis.saved.fixed.push(f);
                        }
                        self.clear_selection();
                    }
                }
                if let Some(gi) = remove_group {
                    let drop: Vec<usize> = groups[gi].1.clone();
                    let mut k = 0;
                    self.analysis.saved.fixed.retain(|_| {
                        let keep = !drop.contains(&k);
                        k += 1;
                        keep
                    });
                }
                let _ = remove;
            }
            _ => {
                let mut aim = self.analysis.aim;
                let mut edit = self.analysis.edit_row;
                let mut mark_again: Option<usize> = None;
                let mut set: Option<(usize, LoadSpec)> = None;
                for (i, l) in self.analysis.saved.loads.iter().enumerate() {
                    let lost = match l {
                        LoadSpec::Force { faces, .. }
                        | LoadSpec::Pressure { faces, .. }
                        | LoadSpec::Span { faces, .. } => faces.iter().any(|f| !self.analysis_face_valid(f)),
                        LoadSpec::Near { .. } => false,
                    };
                    ui.horizontal(|ui| {
                        let text = match l {
                            LoadSpec::Force {
                                faces, newtons, each, ..
                            } => {
                                let what = if faces.len() == 1 {
                                    faces[0].label.clone()
                                } else if *each {
                                    trf(
                                        "{} faces, {} on each",
                                        &[faces.len().to_string(), rolidium_cli::verdict::force_text(*newtons)],
                                    )
                                } else {
                                    trf(
                                        "{} faces, {} in all",
                                        &[faces.len().to_string(), rolidium_cli::verdict::force_text(*newtons)],
                                    )
                                };
                                format!("- {what}")
                            }
                            LoadSpec::Span {
                                faces, axis, shape, ..
                            } => format!(
                                "- {} {}, {} {}",
                                trn("{} faces", "{} face", faces.len()),
                                ["X", "Y", "Z"][(*axis).min(2)],
                                tr("shape"),
                                tr(shape.word().split_whitespace().next().unwrap_or("uniform"))
                            ),
                            LoadSpec::Pressure { faces, .. } => {
                                let what = if faces.len() == 1 {
                                    faces[0].label.clone()
                                } else {
                                    trn("{} faces", "{} face", faces.len())
                                };
                                format!("- {what}")
                            }
                            LoadSpec::Near { width, label, .. } => {
                                let w = if *width > 0.0 {
                                    format!(", {} {width} mm", tr("width"))
                                } else {
                                    String::new()
                                };
                                format!("{w} - {label}")
                            }
                        };
                        if lost {
                            ui.colored_label(
                                crate::theme::rgb(240, 120, 110),
                                format!("{text} - {}", tr("not on the body any more")),
                            );
                            let r = ui
                                .small_button(tr("Use the marked faces"))
                                .on_hover_text(tr("The body was changed and a face of this load is not there any more: mark the faces that carry the load now and press this"));
                            self.probe_widget(&format!("analysis_use_marked_{i}"), r.rect);
                            if r.clicked() {
                                mark_again = Some(i);
                            }
                        } else {
                            // the size with its unit and the direction are changed in the row itself; the rest of the text says where the load is
                            let mut m = l.clone();
                            if load_row_fields(self, ui, i, &mut m) {
                                set = Some((i, m));
                            }
                            let r = ui
                                .selectable_label(edit == Some(i), text)
                                .on_hover_text(tr("Click to change the size and the direction of this load"));
                            self.probe_widget(&format!("analysis_row_{i}"), r.rect);
                            if r.clicked() {
                                edit = if edit == Some(i) { None } else { Some(i) };
                            }
                        }
                        if !matches!(l, LoadSpec::Pressure { .. }) {
                            let on = aim == Some(i);
                            let r = ui.selectable_label(on, tr("Aim")).on_hover_text(tr(
                                "Turn the arrow of this force in the view by dragging its end with the mouse",
                            ));
                            self.probe_widget(&format!("analysis_aim_{i}"), r.rect);
                            if r.clicked() {
                                aim = if on { None } else { Some(i) };
                            }
                        }
                        let x = ui.small_button("x");
                        self.probe_widget(&format!("analysis_remove_{i}"), x.rect);
                        if x.clicked() {
                            remove = Some(i);
                        }
                    });
                }
                self.analysis.aim = aim;
                self.analysis.edit_row = edit;
                if let Some((i, m)) = set {
                    // a changed load: the arrows are drawn again, and the result (made for the old load) is out of date
                    self.analysis.saved.loads[i] = m;
                    self.layers_changed = true;
                }
                if let Some(i) = mark_again {
                    let marked = self.analysis_selected_faces();
                    if marked.is_empty() {
                        self.set_status("Mark a face of the body in the view first", true);
                    } else {
                        match &mut self.analysis.saved.loads[i] {
                            LoadSpec::Force { faces, .. }
                            | LoadSpec::Pressure { faces, .. }
                            | LoadSpec::Span { faces, .. } => *faces = marked,
                            LoadSpec::Near { .. } => {}
                        }
                        self.clear_selection();
                    }
                }
                if let Some(i) = remove {
                    self.analysis.saved.loads.remove(i);
                    self.analysis.aim = None;
                    self.analysis.edit_row = None;
                }
            }
        }
    }

    /// The row of a load that is being changed: its size and direction, changed in place (the arrows are drawn again at once; the result is out of date).
    fn analysis_edit_ui(&mut self, ui: &mut egui::Ui) {
        let Some(i) = self.analysis.edit_row else { return };
        let Some(mut load) = self.analysis.saved.loads.get(i).cloned() else {
            self.analysis.edit_row = None;
            return;
        };
        let mut changed = false;
        ui.horizontal(|ui| {
            ui.label(tr("Change"));
            match &mut load {
                LoadSpec::Force { newtons, dir, .. }
                | LoadSpec::Span { newtons, dir, .. }
                | LoadSpec::Near { newtons, dir, .. } => {
                    let speed = (newtons.abs() * 0.01).max(1.0);
                    let r = ui.add(crate::numfield::drag(newtons).speed(speed).text(
                        |n, _| crate::i18n::local_number(&rolidium_cli::verdict::force_text(n)),
                        parse_force,
                    ));
                    self.probe_widget("analysis_edit_value", r.rect);
                    changed |= r.changed();
                    for (k, n) in ["x", "y", "z"].iter().enumerate() {
                        ui.label(*n);
                        let r = ui.add(crate::numfield::drag(&mut dir[k]).speed(0.02).range(-1.0..=1.0));
                        self.probe_widget(&format!("analysis_edit_dir_{n}"), r.rect);
                        if r.changed() {
                            let l = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
                            if l > 1e-9 {
                                for c in dir.iter_mut() {
                                    *c /= l;
                                }
                            }
                            changed = true;
                        }
                    }
                }
                LoadSpec::Pressure { mpa, .. } => {
                    let speed = (mpa.abs() * 0.01).max(1e-6);
                    let r = ui.add(crate::numfield::drag(mpa).speed(speed).text(
                        |n, _| crate::i18n::local_number(&pressure_text(n)),
                        parse_pressure,
                    ));
                    self.probe_widget("analysis_edit_value", r.rect);
                    changed |= r.changed();
                }
            }
        });
        if changed {
            self.analysis.saved.loads[i] = load;
            self.layers_changed = true;
        }
    }

    /// The question when a force is put on faces that are held too.
    fn analysis_held_question_ui(&mut self, ui: &mut egui::Ui) {
        let Some(list) = self.analysis.held_question.clone() else {
            return;
        };
        ui.colored_label(
            crate::theme::rgb(255, 200, 110),
            trf(
                "The marked faces include faces that are held ({}). Leave them out of the force?",
                &[list.join(", ")],
            ),
        );
        ui.horizontal(|ui| {
            let leave = ui.button(tr("Leave them out"));
            self.probe_widget("analysis_held_leave", leave.rect);
            let keep = ui.button(tr("Keep them"));
            self.probe_widget("analysis_held_keep", keep.rect);
            let cancel = ui.button(tr("Cancel"));
            if leave.clicked() || keep.clicked() {
                self.analysis.held_answer = Some(leave.clicked());
                self.analysis_add_force(Place::Faces);
            } else if cancel.clicked() {
                self.analysis.held_question = None;
            }
        });
    }

    /// The total force that is set, along the span of the marked faces.
    fn analysis_add_span(&mut self) {
        let n = self.analysis_force_value();
        let faces = self.analysis_selected_faces();
        if n == 0.0 || faces.is_empty() {
            self.set_status("Mark the faces of the skin and give the total force", true);
            return;
        }
        let first = faces[0].clone();
        let normal = self
            .analysis_face_at(first.body, first.point)
            .map_or(Vec3::Z, |x| x.1);
        let Some(dir) = self.analysis_new_direction(normal) else {
            self.set_status("The direction of the force has length zero", true);
            return;
        };
        let shape = match self.analysis.span_shape {
            0 => SpanKind::Uniform,
            1 => SpanKind::Linear(
                self.analysis
                    .span_tip
                    .replace(',', ".")
                    .trim()
                    .parse::<f64>()
                    .unwrap_or(0.0)
                    .max(0.0),
            ),
            2 => SpanKind::Elliptic,
            _ => {
                let t = self.analysis.span_table.replace(' ', "");
                let ok = t.split(',').filter(|p| !p.is_empty()).count() >= 2
                    && t.split(',').filter(|p| !p.is_empty()).all(|p| {
                        p.split_once(':')
                            .is_some_and(|(a, b)| a.parse::<f64>().is_ok() && b.parse::<f64>().is_ok())
                    });
                if !ok {
                    self.set_status("The table is pairs position:intensity separated by commas, at least two (0:1,300:0.6)", true);
                    return;
                }
                SpanKind::Table(t)
            }
        };
        // auto: the longest side of the box of the marked faces is the span
        let axis = if self.analysis.span_axis == 0 {
            let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
            for f in &faces {
                let Some(id) = self.doc.bodies().get(f.body.saturating_sub(1)).map(|b| b.id) else {
                    continue;
                };
                let Some(m) = self.meshes.iter().find(|m| m.id == id) else {
                    continue;
                };
                let Some((face, _)) = self.analysis_face_at(f.body, f.point) else {
                    continue;
                };
                for (t, tri) in m.mesh.indices.as_chunks::<3>().0.iter().enumerate() {
                    if m.mesh.tri_face[t] != face {
                        continue;
                    }
                    for v in tri {
                        let p = m.mesh.positions[*v as usize];
                        for k in 0..3 {
                            lo[k] = lo[k].min(p[k]);
                            hi[k] = hi[k].max(p[k]);
                        }
                    }
                }
            }
            (0..3)
                .max_by(|a, b| (hi[*a] - lo[*a]).total_cmp(&(hi[*b] - lo[*b])))
                .unwrap_or(1)
        } else {
            self.analysis.span_axis.min(3) - 1
        };
        self.analysis.saved.loads.push(LoadSpec::Span {
            faces,
            newtons: n,
            dir,
            axis,
            shape,
        });
        self.layers_changed = true;
    }

    /// A click in the view while "Strain gauge" is on: the gauge is put where the ray of the pointer hits the surface of a body, and reads along the direction that is set.
    pub(super) fn analysis_pick_gauge(&mut self, resp: &egui::Response, pointer: Option<Pos2>, rect: Rect) {
        if !resp.clicked_by(PointerButton::Primary) {
            return;
        }
        let Some(pointer) = pointer else { return };
        let aspect = rect.width() / rect.height().max(1.0);
        let (o, d) = self.camera.ray(Self::ndc(pointer, rect), aspect);
        let mut best: Option<(f32, usize, Vec3, Vec3)> = None;
        for (bi, body) in self.doc.bodies().iter().enumerate() {
            if !body.visible {
                continue;
            }
            let Some(e) = self.meshes.iter().find(|m| m.id == body.id) else {
                continue;
            };
            let m = &e.mesh;
            for t in m.indices.as_chunks::<3>().0 {
                let (a, b, c) = (
                    m.positions[t[0] as usize],
                    m.positions[t[1] as usize],
                    m.positions[t[2] as usize],
                );
                let (e1, e2) = (b - a, c - a);
                let p = d.cross(e2);
                let det = e1.dot(p);
                if det.abs() < 1e-12 {
                    continue;
                }
                let inv = 1.0 / det;
                let r = o - a;
                let u = r.dot(p) * inv;
                if !(0.0..=1.0).contains(&u) {
                    continue;
                }
                let q = r.cross(e1);
                let v = d.dot(q) * inv;
                if v < 0.0 || u + v > 1.0 {
                    continue;
                }
                let tt = e2.dot(q) * inv;
                if tt > 0.0 && best.is_none_or(|b| tt < b.0) {
                    best = Some((tt, bi, o + d * tt, e1.cross(e2).normalize_or_zero()));
                }
            }
        }
        let Some((_, bi, hit, normal)) = best else {
            self.set_status("Click a place on the part for the strain gauge", true);
            return;
        };
        let Some(dir) = self.analysis_new_direction(normal) else {
            self.set_status("The direction of the force has length zero", true);
            return;
        };
        let _ = bi;
        self.analysis.saved.gauges.push(GaugeSpec {
            at: [f64::from(hit.x), f64::from(hit.y), f64::from(hit.z)],
            dir,
        });
        self.analysis.pick_gauge = false;
        self.layers_changed = true;
        self.set_status("The strain gauge is glued on", false);
    }

    /// A click in the view while "At a corner" is on: the force that is set goes to the corner (the end of an edge) of a body that is nearest to the click.
    pub(super) fn analysis_pick_point(&mut self, resp: &egui::Response, pointer: Option<Pos2>, rect: Rect) {
        if !resp.clicked_by(PointerButton::Primary) {
            return;
        }
        let Some(pointer) = pointer else { return };
        let mut best: Option<(f32, usize, Vec3)> = None;
        for (bi, body) in self.doc.bodies().iter().enumerate() {
            if !body.visible {
                continue;
            }
            let Some(e) = self.meshes.iter().find(|m| m.id == body.id) else {
                continue;
            };
            for poly in &e.mesh.edges {
                for p in [poly.points.first(), poly.points.last()].into_iter().flatten() {
                    if let Some(s) = self.project(*p, rect) {
                        let d = s.distance(pointer);
                        if d < 18.0 && best.is_none_or(|b| d < b.0) {
                            best = Some((d, bi, *p));
                        }
                    }
                }
            }
        }
        let Some((_, bi, p)) = best else {
            self.set_status("Click near a corner of the body (the end of an edge)", true);
            return;
        };
        let n = self.analysis_force_value();
        if n == 0.0 {
            self.set_status("Give the force", true);
            return;
        }
        let at = [f64::from(p.x), f64::from(p.y), f64::from(p.z)];
        let normal = self.analysis_face_at(bi + 1, at).map_or(Vec3::Z, |x| x.1);
        let Some(dir) = self.analysis_new_direction(normal) else {
            self.set_status("The direction of the force has length zero", true);
            return;
        };
        let width = self
            .analysis
            .width
            .replace(',', ".")
            .trim()
            .parse::<f64>()
            .unwrap_or(0.0)
            .max(0.0);
        let label = format!(
            "{} {} ({:.1}, {:.1}, {:.1})",
            self.doc.bodies()[bi].name,
            tr("corner"),
            at[0],
            at[1],
            at[2]
        );
        self.analysis.saved.loads.push(LoadSpec::Near {
            body: bi + 1,
            curve: vec![at],
            newtons: n,
            dir,
            width,
            label,
        });
        self.analysis.pick_point = false;
        self.layers_changed = true;
        self.set_status("The force is at the corner", false);
    }

    /// The direction of the next force: an axis, square to the face, or by a vector or two angles.
    fn analysis_direction_ui(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(tr("Direction"));
            let text = match self.analysis.dir_mode {
                DirMode::Axis(i) => DIRECTIONS[i].0.to_string(),
                DirMode::NormalIn => tr("Square to the faces, in"),
                DirMode::NormalOut => tr("Square to the faces, out"),
                DirMode::Vector => tr("vector"),
            };
            let r = egui::ComboBox::from_id_salt("analysis_dir")
                .width(150.0)
                .selected_text(text)
                .show_ui(ui, |ui| {
                    for (i, d) in DIRECTIONS.iter().enumerate() {
                        let r = ui.selectable_value(&mut self.analysis.dir_mode, DirMode::Axis(i), d.0);
                        self.probe_widget(&format!("analysis_dir_{i}"), r.rect);
                    }
                    let r = ui.selectable_value(
                        &mut self.analysis.dir_mode,
                        DirMode::NormalOut,
                        tr("Square to the faces, out"),
                    );
                    self.probe_widget("analysis_dir_normal_out", r.rect);
                    let r = ui.selectable_value(
                        &mut self.analysis.dir_mode,
                        DirMode::NormalIn,
                        tr("Square to the faces, in"),
                    );
                    self.probe_widget("analysis_dir_normal", r.rect);
                    let r = ui.selectable_value(&mut self.analysis.dir_mode, DirMode::Vector, tr("vector"));
                    self.probe_widget("analysis_dir_vector", r.rect);
                });
            self.probe_widget("analysis_dir", r.response.rect);
        });
        if self.analysis.dir_mode == DirMode::Vector {
            ui.horizontal(|ui| {
                let mut changed = false;
                for (i, n) in ["x", "y", "z"].iter().enumerate() {
                    ui.label(*n);
                    let r = ui.add(crate::numfield::drag(&mut self.analysis.vector[i]).speed(0.02));
                    self.probe_widget(&format!("analysis_vec_{n}"), r.rect);
                    changed |= r.changed();
                }
                if changed {
                    let v = self.analysis.vector;
                    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
                    if l > 1e-9 {
                        self.analysis.angles =
                            [v[1].atan2(v[0]).to_degrees(), (v[2] / l).asin().to_degrees()];
                    }
                }
            });
            ui.horizontal(|ui| {
                let mut changed = false;
                ui.label(tr("angle"));
                let r1 = ui.add(
                    crate::numfield::drag(&mut self.analysis.angles[0])
                        .speed(1.0)
                        .suffix(" deg"),
                );
                ui.label(tr("elevation"));
                let r2 = ui.add(
                    crate::numfield::drag(&mut self.analysis.angles[1])
                        .speed(1.0)
                        .range(-90.0..=90.0)
                        .suffix(" deg"),
                );
                self.probe_widget("analysis_angle", r1.rect);
                self.probe_widget("analysis_elevation", r2.rect);
                changed |= r1.changed() || r2.changed();
                if changed {
                    let (az, el) = (
                        self.analysis.angles[0].to_radians(),
                        self.analysis.angles[1].to_radians(),
                    );
                    self.analysis.vector = [el.cos() * az.cos(), el.cos() * az.sin(), el.sin()];
                }
            });
        }
    }

    /// The direction of the next force for a point of application with the outward normal `n` (None: a vector of length zero).
    fn analysis_new_direction(&self, n: Vec3) -> Option<[f64; 3]> {
        let d = match self.analysis.dir_mode {
            DirMode::Axis(i) => DIRECTIONS[i].1,
            DirMode::NormalIn => [-f64::from(n.x), -f64::from(n.y), -f64::from(n.z)],
            DirMode::NormalOut => [f64::from(n.x), f64::from(n.y), f64::from(n.z)],
            DirMode::Vector => self.analysis.vector,
        };
        let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        (l > 1e-9).then(|| [d[0] / l, d[1] / l, d[2] / l])
    }

    /// The area vector of a face (the sum of the normals of its triangles times their areas): the mean normal of several faces weighted by their areas is the sum of these, turned to length 1.
    fn analysis_area_vector(&self, index: usize, face: u32) -> Vec3 {
        let Some(e) = self.analysis_entry(index) else {
            return Vec3::ZERO;
        };
        let m = &e.mesh;
        let mut sum = Vec3::ZERO;
        for (t, tri) in m.indices.as_chunks::<3>().0.iter().enumerate() {
            if m.tri_face[t] == face {
                let (a, b, c) = (
                    m.positions[tri[0] as usize],
                    m.positions[tri[1] as usize],
                    m.positions[tri[2] as usize],
                );
                sum += (b - a).cross(c - a) * 0.5;
            }
        }
        sum
    }

    /// Puts the force that is set in the fields on the marked faces or on the marked edge (the whole edge, its start, its end or its middle).
    fn analysis_add_force(&mut self, place: Place) {
        let n = self.analysis_force_value();
        if n == 0.0 {
            self.set_status("Give the force", true);
            return;
        }
        if place == Place::Faces {
            let mut faces = self.analysis_selected_faces();
            if faces.is_empty() {
                self.set_status("Mark a face and give the force", true);
                return;
            }
            // a face that is held and loaded: ask whether to leave it out (the force then does not take part of the faces that hold the part)
            let is_held = |app: &App, f: &FaceSpec| {
                app.analysis
                    .saved
                    .fixed
                    .iter()
                    .any(|h| h.body == f.body && h.point == f.point)
            };
            let held: Vec<String> = faces
                .iter()
                .filter(|f| is_held(self, f))
                .map(|f| f.label.clone())
                .collect();
            if !held.is_empty() {
                match self.analysis.held_answer.take() {
                    None => {
                        self.analysis.held_question = Some(held);
                        self.set_status(
                            "Some of the marked faces are held: leave them out of the force?",
                            true,
                        );
                        return;
                    }
                    Some(true) => {
                        let keep: Vec<FaceSpec> =
                            faces.iter().filter(|f| !is_held(self, f)).cloned().collect();
                        faces = keep;
                    }
                    Some(false) => {}
                }
                self.analysis.held_question = None;
                if faces.is_empty() {
                    self.set_status(
                        "No face is left for the force: all the marked faces are held",
                        true,
                    );
                    return;
                }
            }
            // ONE force on all the marked faces (the total, shared by the areas, or `each` in full on every one); "square to the faces" is one direction, the mean of the normals weighted by the areas
            let normal_mode = matches!(self.analysis.dir_mode, DirMode::NormalIn | DirMode::NormalOut);
            let dir = if normal_mode {
                let mut sum = Vec3::ZERO;
                for f in &faces {
                    if let Some((fid, _)) = self.analysis_face_at(f.body, f.point) {
                        sum += self.analysis_area_vector(f.body, fid);
                    }
                }
                let n = sum.normalize_or_zero();
                match self.analysis_new_direction(n) {
                    Some(d) if n != Vec3::ZERO => d,
                    _ => {
                        self.set_status(
                            "The marked faces have no mean normal (they cancel each other)",
                            true,
                        );
                        return;
                    }
                }
            } else {
                let first = faces[0].clone();
                let normal = self
                    .analysis_face_at(first.body, first.point)
                    .map_or(Vec3::Z, |x| x.1);
                match self.analysis_new_direction(normal) {
                    Some(d) => d,
                    None => {
                        self.set_status("The direction of the force has length zero", true);
                        return;
                    }
                }
            };
            let count = faces.len();
            self.analysis.saved.loads.push(LoadSpec::Force {
                faces,
                newtons: n,
                dir,
                each: count == 1 || self.analysis.force_each,
            });
            self.analysis.held_question = None;
            self.clear_selection();
            self.set_status(
                trf(
                    "Force of {} added on {} faces, direction {}",
                    &[
                        rolidium_cli::verdict::force_text(n),
                        count.to_string(),
                        dir_text(&dir),
                    ],
                ),
                false,
            );
            return;
        }
        let Some(&(body, edge)) = self.edge_sel.first() else {
            self.set_status("Mark an edge of the body in the view first", true);
            return;
        };
        let Some(index) = self.doc.bodies().iter().position(|b| b.id == body) else {
            return;
        };
        let Some(poly) = self
            .entry(body)
            .and_then(|e| e.mesh.edges.iter().find(|p| p.edge.0 == edge))
            .map(|p| p.points.clone())
        else {
            self.set_status("The edge has no line to put the force on", true);
            return;
        };
        if poly.len() < 2 {
            return;
        }
        let pts: Vec<[f64; 3]> = match place {
            Place::EdgeStart => vec![[f64::from(poly[0].x), f64::from(poly[0].y), f64::from(poly[0].z)]],
            Place::EdgeEnd => {
                let p = poly[poly.len() - 1];
                vec![[f64::from(p.x), f64::from(p.y), f64::from(p.z)]]
            }
            Place::EdgeMiddle => {
                let p = poly[poly.len() / 2];
                vec![[f64::from(p.x), f64::from(p.y), f64::from(p.z)]]
            }
            _ => poly
                .iter()
                .map(|p| [f64::from(p.x), f64::from(p.y), f64::from(p.z)])
                .collect(),
        };
        let mid = pts[pts.len() / 2];
        let normal = self.analysis_face_at(index + 1, mid).map_or(Vec3::Z, |x| x.1);
        let Some(dir) = self.analysis_new_direction(normal) else {
            self.set_status("The direction of the force has length zero", true);
            return;
        };
        let width = self
            .analysis
            .width
            .replace(',', ".")
            .trim()
            .parse::<f64>()
            .unwrap_or(0.0)
            .max(0.0);
        let label = format!(
            "{} {} #{}",
            self.doc.bodies()[index].name,
            if pts.len() == 1 { tr("point") } else { tr("edge") },
            edge
        );
        self.analysis.saved.loads.push(LoadSpec::Near {
            body: index + 1,
            curve: pts,
            newtons: n,
            dir,
            width,
            label,
        });
        self.clear_selection();
        self.set_status("The force is on the edge", false);
    }

    /// What the probe of the window tests says about the analysis.
    pub(super) fn analysis_probe(&self) -> serde_json::Value {
        let a = &self.analysis;
        let result = a.shown.as_ref().and_then(|s| s.settled.levels.last());
        json!({
            "running": a.job.is_some(),
            "progress": a.job.as_ref().and_then(|j| j.progress.lock().ok().map(|p| p.clone())),
            "backup": format!("{:?}", a.backup),
            "error_note": a.error_note,
            "material": a.saved.material,
            "lost_faces": a.saved.fixed.iter().chain(a.saved.loads.iter().flat_map(|l| match l {
                LoadSpec::Force { faces, .. } | LoadSpec::Pressure { faces, .. } | LoadSpec::Span { faces, .. } => faces.iter(),
                LoadSpec::Near { .. } => [].iter(),
            })).filter(|f| !self.analysis_face_valid(f)).count(),
            "held_question": a.held_question.is_some(),
            "fixed": a.saved.fixed.len(),
            "loads": a.saved.loads.len(),
            "error": a.error,
            "levels": a.shown.as_ref().map_or(0, |s| s.settled.levels.len()),
            "settled": a.shown.as_ref().and_then(|s| s.settled.settled),
            "verdict": a.shown.as_ref().and_then(|s| s.settled.levels.last().map(|(_, an, setup)| {
                let v = rolidium_cli::verdict::verdict(an, setup, s.settled.settled);
                json!({"accuracy": v.accuracy, "state": v.state_line(), "yield_at": v.yield_at, "break_at": v.break_at, "load_n": v.load_n, "warning": rolidium_cli::verdict::DISCLAIMER, "ended": s.settled.ended.sentence()})
            })),
            "has_image": a.view.is_some(),
            "has_view": a.view.is_some(),
            "view_active": self.analysis_active(),
            "stale": self.analysis_stale(),
            "swing": a.swing,
            "markers": a.view.as_ref().map_or(0, |v| v.markers.len()),
            "summary": a.summary_lines,
            "panel_lines": a.panel_lines,
            "summary_rect": a.summary_rect,
            "report_note": a.report_note.as_ref().map(|(t, bad)| json!({"text": t, "error": bad})),
            "marks": a.mark_probe.iter().map(|(safety, at, screen, behind)| json!({
                "kind": if *safety { "safety" } else { "singular" },
                "at": at,
                "screen": screen,
                "behind": behind,
            })).collect::<Vec<_>>(),
            "hover_value": a.hover_value,
            "show_marks": a.show_marks,
            "refusal_parts": a.refusal.as_ref().map_or(0, |r| r.parts.len()),
            "refusal_size": a.refusal.as_ref().and_then(|r| r.suggested_size),
            "refusal_anyway": a.refusal.as_ref().is_some_and(|r| r.anyway),
            "size_field": a.saved.size,
            "show_walls": a.show_walls,
            "singular": result.map_or(0, |(_, an, _)| an.singular.len()),
            "safety_across": result.and_then(|(_, an, _)| an.safety_across_layers),
            "aim": a.aim,
            "loads_list": a.saved.loads.iter().map(|l| match l {
                LoadSpec::Force { newtons, dir, faces, each } => json!({"kind": "force", "newtons": newtons, "dir": dir, "faces": faces.len(), "each": each}),
                LoadSpec::Pressure { mpa, faces } => json!({"kind": "pressure", "mpa": mpa, "faces": faces.len()}),
                LoadSpec::Span { newtons, dir, faces, axis, shape } => json!({"kind": "span", "newtons": newtons, "dir": dir, "faces": faces.len(), "axis": axis, "shape": shape.word()}),
                LoadSpec::Near { newtons, dir, width, curve, .. } => json!({"kind": "force_near", "newtons": newtons, "dir": dir, "width": width, "points": curve.len()}),
            }).collect::<Vec<_>>(),
            "fixed_dofs": a.saved.fixed.iter().map(|f| f.dofs).collect::<Vec<_>>(),
            "cap": a.view.as_ref().is_some_and(|v| v.cap_plane.is_some()),
            "gauges": a.saved.gauges.iter().map(|g| json!({"at": g.at, "dir": g.dir})).collect::<Vec<_>>(),
            "safety_ultimate": result.map(|(_, an, _)| an.safety_ultimate),
            "gauge_readings": a.shown.as_ref().and_then(|s| s.settled.levels.last()).map_or(Vec::new(), |(_, an, setup)| {
                let list: Vec<rolidium_fea::Gauge> = a.saved.gauges.iter().map(|g| rolidium_fea::Gauge { at: g.at, dir: Some(g.dir) }).collect();
                rolidium_fea::gauge_results(an, setup, &list).iter().map(|g| json!({"microstrain": g.microstrain, "stress_along": g.stress_along, "von_mises": g.von_mises})).collect()
            }),
            "levels": result.map_or(0, |_| a.shown.as_ref().map_or(0, |s| s.settled.levels.len())),
            "settled": a.shown.as_ref().and_then(|s| s.settled.settled),
            "check_seconds": a.check_seconds,
            "peak": result.map(|(_, an, _)| if an.peak_is_singular { an.max_von_mises_away } else { an.max_von_mises }),
            "safety": result.map(|(_, an, _)| an.safety),
            "movement": result.map(|(_, an, _)| an.max_displacement),
        })
    }

    /// The header "Analysis" of the document column.
    pub(super) fn analysis_ui(&mut self, ui: &mut egui::Ui) {
        self.analysis_sync();
        self.analysis.panel_lines.clear();
        let ctx = ui.ctx().clone();
        let header = egui::CollapsingHeader::new(tr("Analysis"))
            .default_open(false)
            .show(ui, |ui| {
                let busy = self.analysis.job.is_some();
                // the summary of the result: one block, at the top, with everything that matters
                self.analysis_summary_ui(ui);
                // the material: the one of the body unless another is chosen here
                let materials = rolidium_materials::all();
                let body_material = {
                    let index = self.analysis.saved.fixed.first().map_or(1, |f| f.body);
                    self.doc
                        .bodies()
                        .get(index.saturating_sub(1))
                        .or_else(|| self.doc.bodies().first())
                        .map(|b| {
                            // the full name of the table ("steel S235", not the short name of the preset)
                            let n = b.material_or_default().name.to_string();
                            rolidium_materials::by_any_name(&n).map_or(n, |m| m.name.to_string())
                        })
                };
                if self.analysis.saved.material_follows {
                    if let Some(name) = &body_material {
                        if rolidium_materials::by_any_name(name).is_some() && self.analysis.saved.material != *name {
                            self.analysis.saved.material = name.clone();
                        }
                    }
                }
                ui.horizontal(|ui| {
                    ui.label(tr("Material"));
                    let current = if self.analysis.saved.material_follows {
                        format!("{} ({})", self.analysis.saved.material, tr("of the body"))
                    } else {
                        self.analysis.saved.material.clone()
                    };
                    let r = egui::ComboBox::from_id_salt("analysis_material")
                        .selected_text(current.clone())
                        .show_ui(ui, |ui| {
                            if let Some(name) = &body_material {
                                let it = ui.selectable_label(
                                    self.analysis.saved.material_follows,
                                    format!("{name} ({})", tr("of the body")),
                                );
                                self.probe_widget("analysis_material_body", it.rect);
                                if it.clicked() {
                                    self.analysis.saved.material_follows = true;
                                    self.analysis.saved.material = name.clone();
                                }
                            }
                            for m in &materials {
                                let on = !self.analysis.saved.material_follows && self.analysis.saved.material == m.name;
                                if ui.selectable_label(on, m.name.to_string()).clicked() {
                                    self.analysis.saved.material_follows = false;
                                    self.analysis.saved.material = m.name.to_string();
                                }
                            }
                        });
                    self.probe_widget("analysis_material", r.response.rect);
                });
                let printed =
                    rolidium_materials::by_any_name(&self.analysis.saved.material).is_some_and(|m| m.printed);
                if printed {
                    ui.horizontal(|ui| {
                        ui.label(tr("Printed upwards in"));
                        let names = ["X", "Y", "Z"];
                        egui::ComboBox::from_id_salt("analysis_print_axis")
                            .selected_text(names[self.analysis.saved.print_axis.min(2)])
                            .show_ui(ui, |ui| {
                                for (i, n) in names.iter().enumerate() {
                                    ui.selectable_value(&mut self.analysis.saved.print_axis, i, *n);
                                }
                            });
                        ui.label(tr("Strength across the layers"));
                        ui.add(
                            crate::numfield::drag(&mut self.analysis.saved.print_percent)
                                .range(5.0..=100.0)
                                .suffix(" %"),
                        );
                    });
                }
                // the faces that are held
                self.face_rows(ui, "fixed");
                ui.horizontal(|ui| {
                    let r = ui
                        .add_enabled(!busy, egui::Button::new(tr("Hold the marked faces")))
                        .on_hover_text(tr("The faces that are marked in the view will not move; held in all three directions the face does not move at all, held in fewer it slides in the others (a plane of symmetry, a guide)"));
                    self.probe_widget("analysis_hold", r.rect);
                    for (i, n) in ["X", "Y", "Z"].iter().enumerate() {
                        let c = ui.checkbox(&mut self.analysis.hold_dofs[i], *n);
                        self.probe_widget(&format!("analysis_hold_{}", n.to_lowercase()), c.rect);
                    }
                    if r.clicked() {
                        let faces = self.analysis_selected_faces();
                        if faces.is_empty() {
                            self.set_status("Mark a face of the body in the view first", true);
                        } else if !self.analysis.hold_dofs.iter().any(|d| *d) {
                            self.set_status("Hold the face in at least one direction", true);
                        }
                        let mut added = 0;
                        for mut f in faces {
                            f.dofs = self.analysis.hold_dofs;
                            if self.analysis.hold_dofs.iter().any(|d| *d) && !self.analysis.saved.fixed.contains(&f) {
                                self.analysis.saved.fixed.push(f);
                                added += 1;
                            }
                        }
                        if added > 0 {
                            self.clear_selection();
                            self.set_status(trf("{} faces are held", &[added.to_string()]), false);
                        }
                    }
                });
                ui.horizontal(|ui| {
                    let r = ui
                        .button(tr("Select similar faces"))
                        .on_hover_text(tr("Adds to the marked faces all the faces that are like them: the same kind and lie (the same plane normal, the same axis and radius of a hole)"));
                    self.probe_widget("analysis_similar", r.rect);
                    if r.clicked() {
                        self.analysis_select_similar();
                    }
                    let r = ui
                        .button(tr("Select connected faces"))
                        .on_hover_text(tr("From the marked face selects all the faces that join it smoothly, up to the sharp edges (a wing made of many strips with one click)"));
                    self.probe_widget("analysis_connected", r.rect);
                    if r.clicked() {
                        self.analysis_select_connected();
                    }
                });
                ui.horizontal(|ui| {
                    let side = ui
                        .checkbox(&mut self.analysis.same_side, tr("Same side only"))
                        .on_hover_text(tr("Only the faces that face the same way as the marked one (the normal turns away by less than 90 degrees): the upper surface of a wing is taken, the lower one is not"));
                    self.probe_widget("analysis_same_side", side.rect);
                    let c = ui
                        .checkbox(&mut self.analysis.face_box, tr("Rectangle takes faces"))
                        .on_hover_text(tr("A rectangle dragged in the view with the Select tool marks the faces in it (from left to right: inside; from right to left: also those it crosses; Ctrl adds)"));
                    self.probe_widget("analysis_face_box", c.rect);
                });
                // the loads
                self.face_rows(ui, "loads");
                self.analysis_edit_ui(ui);
                self.analysis_direction_ui(ui);
                self.analysis_held_question_ui(ui);
                // the fields below make a NEW load each time (the loads above are changed in their rows)
                ui.label(
                    egui::RichText::new(if self.analysis.saved.loads.is_empty() {
                        tr("Add a load:")
                    } else {
                        tr("Add another load (the loads above are changed in their rows):")
                    })
                    .strong(),
                );
                ui.horizontal(|ui| {
                    let f = ui.add(egui::TextEdit::singleline(&mut self.analysis.force_newtons).desired_width(84.0));
                    self.probe_widget("analysis_new_force", f.rect);
                    egui::ComboBox::from_id_salt("force_unit")
                        .width(48.0)
                        .selected_text(FORCE_UNITS[self.analysis.force_unit.min(2)])
                        .show_ui(ui, |ui| {
                            for (i, u) in FORCE_UNITS.iter().enumerate() {
                                ui.selectable_value(&mut self.analysis.force_unit, i, *u);
                            }
                        });
                    let r = ui
                        .add_enabled(!busy, egui::Button::new(tr("Force on the marked faces")))
                        .on_hover_text(tr(
                            "The force is spread over the marked faces, in the direction that is set above",
                        ));
                    self.probe_widget("analysis_force", r.rect);
                    let e = ui
                        .checkbox(&mut self.analysis.force_each, tr("on each"))
                        .on_hover_text(tr("On several faces the force is the total, shared among them by their areas; with this it acts in full on every face"));
                    self.probe_widget("analysis_each", e.rect);
                    let c = ui
                        .selectable_label(self.analysis.pick_point, tr("At a corner"))
                        .on_hover_text(tr("Then click a corner of the body (the end of an edge) in the view: the force that is set acts there (give a width, or the place is not believed)"));
                    self.probe_widget("analysis_corner", c.rect);
                    if c.clicked() {
                        self.analysis.pick_point = !self.analysis.pick_point;
                        if self.analysis.pick_point {
                            self.tool = Tool::Select;
                            self.set_status("Click a corner of the body (the end of an edge) in the view", false);
                        }
                    }
                    if r.clicked() {
                        self.analysis_add_force(Place::Faces);
                    }
                });
                ui.horizontal(|ui| {
                    let r = ui
                        .add_enabled(!busy, egui::Button::new(tr("Force on the marked edge")))
                        .on_hover_text(tr(
                            "A force on a line is infinite in the theory: give the width of the contact, or the place is left out of the stress that is believed",
                        ));
                    self.probe_widget("analysis_force_edge", r.rect);
                    egui::ComboBox::from_id_salt("analysis_place")
                        .width(70.0)
                        .selected_text(match self.analysis.place {
                            Place::EdgeStart => tr("start"),
                            Place::EdgeEnd => tr("end"),
                            Place::EdgeMiddle => tr("middle"),
                            _ => tr("whole edge"),
                        })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.analysis.place, Place::Edges, tr("whole edge"));
                            ui.selectable_value(&mut self.analysis.place, Place::EdgeStart, tr("start"));
                            ui.selectable_value(&mut self.analysis.place, Place::EdgeEnd, tr("end"));
                            ui.selectable_value(&mut self.analysis.place, Place::EdgeMiddle, tr("middle"));
                        });
                    ui.label(tr("width"));
                    let w = ui.add(
                        egui::TextEdit::singleline(&mut self.analysis.width)
                            .desired_width(34.0)
                            .hint_text("-"),
                    );
                    self.probe_widget("analysis_width", w.rect);
                    ui.label("mm");
                    if r.clicked() {
                        let place = if self.analysis.place == Place::Faces {
                            Place::Edges
                        } else {
                            self.analysis.place
                        };
                        self.analysis_add_force(place);
                    }
                });
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.analysis.pressure_mpa).desired_width(84.0));
                    egui::ComboBox::from_id_salt("pressure_unit")
                        .width(52.0)
                        .selected_text(PRESSURE_UNITS[self.analysis.pressure_unit.min(2)])
                        .show_ui(ui, |ui| {
                            for (i, u) in PRESSURE_UNITS.iter().enumerate() {
                                ui.selectable_value(&mut self.analysis.pressure_unit, i, *u);
                            }
                        });
                    let r = ui
                        .add_enabled(!busy, egui::Button::new(tr("Pressure on the marked faces")))
                        .on_hover_text(tr(
                            "The pressure presses on the marked faces (a negative number pulls)",
                        ));
                    self.probe_widget("analysis_pressure", r.rect);
                    if r.clicked() {
                        let faces = self.analysis_selected_faces();
                        let p = self
                            .analysis
                            .pressure_mpa
                            .replace(',', ".")
                            .trim()
                            .parse::<f64>()
                            .unwrap_or(0.0)
                            * PRESSURE_MPA[self.analysis.pressure_unit.min(2)];
                        if faces.is_empty() || p == 0.0 {
                            self.set_status("Mark a face and give the pressure", true);
                        }
                        if !faces.is_empty() && p != 0.0 {
                            let n = faces.len();
                            self.analysis
                                .saved
                                .loads
                                .push(LoadSpec::Pressure { faces, mpa: p });
                            self.clear_selection();
                            self.set_status(trf("Pressure of {} added on {} faces", &[pressure_text(p), n.to_string()]), false);
                        }
                    }
                });
                // the load of a wing or a beam along the span: the total force, spread by a shape
                ui.horizontal(|ui| {
                    ui.label(tr("Along the span"));
                    let axes = [tr("auto"), "X".to_string(), "Y".to_string(), "Z".to_string()];
                    let r = egui::ComboBox::from_id_salt("span_axis")
                        .width(56.0)
                        .selected_text(axes[self.analysis.span_axis.min(3)].clone())
                        .show_ui(ui, |ui| {
                            for (i, n) in axes.iter().enumerate() {
                                let it = ui.selectable_value(&mut self.analysis.span_axis, i, n.clone());
                                self.probe_widget(&format!("analysis_span_axis_{i}"), it.rect);
                            }
                        });
                    self.probe_widget("analysis_span_axis", r.response.rect);
                    let names = [tr("uniform"), tr("linear"), tr("elliptic"), tr("table")];
                    let r = egui::ComboBox::from_id_salt("span_shape")
                        .width(80.0)
                        .selected_text(names[self.analysis.span_shape.min(3)].clone())
                        .show_ui(ui, |ui| {
                            for (i, n) in names.iter().enumerate() {
                                ui.selectable_value(&mut self.analysis.span_shape, i, n.clone());
                            }
                        });
                    self.probe_widget("analysis_span_shape", r.response.rect);
                    match self.analysis.span_shape {
                        1 => {
                            ui.add(egui::TextEdit::singleline(&mut self.analysis.span_tip).desired_width(36.0))
                                .on_hover_text(tr("The intensity at the tip over the intensity at the root"));
                        }
                        3 => {
                            ui.add(
                                egui::TextEdit::singleline(&mut self.analysis.span_table)
                                    .desired_width(150.0)
                                    .hint_text("0:1,300:0.6,600:0.1"),
                            )
                            .on_hover_text(tr("Pairs position:intensity along the axis, in mm and relative, joined by straight lines"));
                        }
                        _ => {}
                    }
                });
                ui.horizontal(|ui| {
                    let r = ui
                        .add_enabled(!busy, egui::Button::new(tr("Total force along the span on the marked faces")))
                        .on_hover_text(tr("The force in newtons that is set above is the TOTAL on the marked faces (the skin of a wing); it is spread along the span by the shape and its sum is exactly the total"));
                    self.probe_widget("analysis_span", r.rect);
                    if r.clicked() {
                        self.analysis_add_span();
                    }
                    let g = ui
                        .selectable_label(self.analysis.pick_gauge, tr("Strain gauge"))
                        .on_hover_text(tr("Then click a place on the part: a virtual strain gauge is glued there, reading along the direction that is set above (the reading is told with the result)"));
                    self.probe_widget("analysis_gauge", g.rect);
                    if g.clicked() {
                        self.analysis.pick_gauge = !self.analysis.pick_gauge;
                        if self.analysis.pick_gauge {
                            self.tool = Tool::Select;
                            self.analysis.pick_point = false;
                            self.set_status("Click a place on the part for the strain gauge", false);
                        }
                    }
                });
                let mut drop_gauge: Option<usize> = None;
                for (i, g) in self.analysis.saved.gauges.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(format!(
                            "{} {} {} {}",
                            tr("Gauge"),
                            i + 1,
                            crate::i18n::point(g.at, 1),
                            dir_text(&g.dir)
                        ));
                        if ui.small_button("x").clicked() {
                            drop_gauge = Some(i);
                        }
                    });
                }
                if let Some(i) = drop_gauge {
                    self.analysis.saved.gauges.remove(i);
                }
                ui.horizontal(|ui| {
                    ui.label(tr("Size of the elements"));
                    let r = ui.add(
                        egui::TextEdit::singleline(&mut self.analysis.saved.size)
                            .desired_width(52.0)
                            .hint_text(tr("auto")),
                    );
                    self.probe_widget("analysis_size", r.rect);
                    ui.label("mm");
                });
                self.analysis_forecast_ui(ui);
                ui.horizontal(|ui| {
                    ui.label(tr("Time for the check"));
                    let r = ui
                        .add(
                            egui::TextEdit::singleline(&mut self.analysis.check_seconds)
                                .desired_width(46.0)
                                .hint_text(tr("auto")),
                        )
                        .on_hover_text(tr("How long the check of the settling may take: empty, the program gives it five times what the first mesh took (at least two minutes)"));
                    self.probe_widget("analysis_check_time", r.rect);
                    ui.label("s");
                });
                // the calculation
                ui.horizontal(|ui| {
                    let r = ui.add_enabled(!busy, egui::Button::new(tr("Calculate")));
                    self.probe_widget("analysis_run", r.rect);
                    if r.clicked() {
                        self.analysis_start();
                    }
                    if let Some(job) = &self.analysis.job {
                        ui.spinner();
                        let what = job.progress.lock().map(|g| g.clone()).unwrap_or_default();
                        let what = rolidium_cli::analyze::progress_text(&what, &trf);
                        ui.label(format!("{} {}", tr("Calculating"), what));
                        let c = ui.small_button(tr("Cancel"));
                        self.probe_widget("analysis_cancel", c.rect);
                        if c.clicked() {
                            job.cancel.store(true, Ordering::Relaxed);
                        }
                    }
                });
                if let Some(e) = &self.analysis.error_note {
                    ui.colored_label(crate::theme::rgb(240, 120, 110), e);
                }
                if let Some(e) = self.analysis.error.clone() {
                    ui.colored_label(crate::theme::rgb(240, 120, 110), tr(&e));
                    let anyway = self.analysis.refusal.as_ref().is_some_and(|r| r.anyway);
                    ui.horizontal_wrapped(|ui| {
                        if let Some(size) = self.analysis.refusal.as_ref().and_then(|r| r.suggested_size) {
                            let b = ui.button(trf("Use elements of {} mm", &[rolidium_fea::mm(size)]));
                            self.probe_widget("analysis_use_size", b.rect);
                            if b.clicked() {
                                self.analysis.saved.size = rolidium_fea::mm(size);
                                self.analysis.error = None;
                                self.analysis.refusal = None;
                            }
                        }
                        // D181: what does not fit in the free memory but fits in the machine can be calculated anyway, with the warning
                        if anyway {
                            let b = ui.add_enabled(!busy, egui::Button::new(tr("Calculate anyway")));
                            self.probe_widget("analysis_anyway", b.rect);
                            if b.on_hover_text(tr(rolidium_fea::refusal::ANYWAY_WARNING)).clicked() {
                                self.analysis_start_anyway();
                            }
                        }
                    });
                    if anyway {
                        ui.colored_label(crate::theme::rgb(255, 190, 70), tr(rolidium_fea::refusal::ANYWAY_WARNING));
                    }
                    // the check of the body before the analysis found a fault: the repair is one click
                    if let Some(body) = self.analysis.repair_offer {
                        let r = ui.button(tr("Repair the body"));
                        self.probe_widget("analysis_repair_body", r.rect);
                        if r.clicked() {
                            self.analysis.error = None;
                            self.analysis.repair_offer = None;
                            self.run_doc_command(Command::RepairBody { body }, "The body was repaired");
                        }
                    }
                }
                self.analysis_image(&ctx);
                self.analysis_result(ui);
                if std::mem::take(&mut self.analysis.recalc) {
                    self.analysis_start();
                }
                if std::mem::take(&mut self.analysis.refine_more) {
                    let prev = self.analysis.shown.as_ref().map(|s| s.settled.clone());
                    self.analysis_start_with(prev.filter(|p| !p.levels.is_empty()), false);
                }
            });
        self.analysis.panel_open = header.body_response.is_some();
        self.probe_widget("analysis_header", header.header_response.rect);
        // the memory the analysis needs, from measurements and the estimate of the memory by the nodes (D179: `machine::memory_for_nodes_mb`), and the rule of D181 (`machine::fits_in_memory`)
        header.header_response.on_hover_text(tr("The strength analysis needs memory by the nodes of its mesh: measured about 0.5 GB for 28,000 nodes, 3.3 GB for 130,000 and 5.6 GB for 220,000; estimated about 10 GB for 330,000 and 32 GB for 750,000. A calculation starts when its need with 15 % added and 1 GB left to the system fits in the free memory (the swap is not counted): 16 GB free are enough for about 390,000 nodes, 32 GB for about 660,000. Otherwise the size of the elements that fits is offered, and a calculation below the physical memory of the machine can be started anyway"));
    }

    /// The summary of the result: one framed block at the top of the part Analysis with everything that matters, always in the same order (the verdict in large letters and its
    /// colour, the safety against yield, the largest stress that is believed and its place, the largest movement, the accuracy with its estimate, the load at yield and at break,
    /// the material), then the notes and the warning, and the buttons that copy the summary and export the report.
    fn analysis_summary_ui(&mut self, ui: &mut egui::Ui) {
        use rolidium_cli::summary::{self, Tone};
        let sum = {
            let Some(s) = &self.analysis.shown else {
                self.analysis.summary_lines.clear();
                self.analysis.summary_rect = None;
                return;
            };
            let Some((_, a, setup)) = s.settled.levels.last() else {
                self.analysis.summary_lines.clear();
                self.analysis.summary_rect = None;
                return;
            };
            let body_material = self
                .doc
                .bodies()
                .iter()
                .find(|b| b.name == s.body_name)
                .map(|b| b.material_or_default().name.to_string());
            summary::summary(
                a,
                setup,
                s.settled.settled,
                summary::last_change(&s.settled.levels),
                body_material.as_deref(),
            )
        };
        let say: summary::Say = &trf;
        let plain = ui.visuals().text_color();
        // an out-of-date result (the body, what is held, the loads or the material changed after it): its numbers are grey, and the notice is the first thing in the block
        let stale = self.analysis_stale();
        let grey = ui.visuals().weak_text_color();
        let color = |t: Tone| {
            if stale {
                return grey;
            }
            match t {
                Tone::Good => crate::theme::rgb(120, 220, 130),
                Tone::Warn => crate::theme::rgb(240, 200, 110),
                Tone::Bad => crate::theme::rgb(255, 120, 90),
                Tone::Plain => plain,
            }
        };
        let lines = sum.lines(say);
        let (mut copy, mut export, mut export_field) = (None, None, None);
        let mut recalc: Option<(Rect, bool)> = None;
        let mut show_walls: Option<(Rect, bool)> = None;
        let note = self.analysis.report_note.clone();
        let frame = egui::Frame::group(ui.style())
            .stroke(Stroke::new(
                1.5,
                if stale {
                    crate::theme::rgb(240, 200, 110)
                } else {
                    color(sum.tone)
                },
            ))
            .inner_margin(egui::Margin::same(8))
            .show(ui, |ui| {
                let width = ui.available_width();
                ui.set_width(width);
                if stale {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(tr(STALE_NOTICE))
                                .strong()
                                .color(crate::theme::rgb(240, 200, 110)),
                        )
                        .wrap(),
                    );
                    let r = ui.button(tr("Recalculate")).on_hover_text(tr(
                        "Calculates again with the same setup (the faces are found again on the changed body)",
                    ));
                    recalc = Some((r.rect, r.clicked()));
                    ui.add_space(3.0);
                }
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(sum.headline.say(say))
                            .size(21.0)
                            .strong()
                            .color(color(sum.tone)),
                    )
                    .wrap(),
                );
                ui.add(egui::Label::new(sum.state_line.say(say)).wrap());
                ui.add_space(3.0);
                let label_w = (width * 0.38).clamp(110.0, 190.0);
                for r in &sum.rows {
                    ui.horizontal_top(|ui| {
                        ui.allocate_ui_with_layout(
                            egui::vec2(label_w, 0.0),
                            egui::Layout::top_down(egui::Align::LEFT),
                            |ui| {
                                ui.set_width(label_w);
                                ui.add(egui::Label::new(egui::RichText::new(r.label.say(say)).weak()).wrap());
                            },
                        );
                        ui.vertical(|ui| {
                            ui.set_max_width((width - label_w - 10.0).max(80.0));
                            let mut text = egui::RichText::new(r.value.say(say)).color(if stale { grey } else { color(r.tone) });
                            if r.key == "safety" {
                                text = text.strong();
                            }
                            ui.add(egui::Label::new(text).wrap());
                            // the elements through the walls: the layer of the view that shows them on the body
                            if r.key == "wall" && !stale {
                                let b = ui.small_button(tr("Show")).on_hover_text(tr(
                                    "Colours the body by the number of elements that lie through its wall at each place (the layer Mesh through the walls)",
                                ));
                                show_walls = Some((b.rect, b.clicked()));
                            }
                        });
                    });
                }
                if !sum.notes.is_empty() {
                    ui.add_space(3.0);
                    for n in &sum.notes {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(format!("\u{2022} {}", n.say(say)))
                                    .small()
                                    .color(if stale { grey } else { crate::theme::rgb(240, 200, 110) }),
                            )
                            .wrap(),
                        );
                    }
                }
                ui.add_space(2.0);
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(tr(rolidium_cli::verdict::DISCLAIMER))
                            .small()
                            .weak(),
                    )
                    .wrap(),
                );
                ui.add_space(2.0);
                ui.horizontal_wrapped(|ui| {
                    let c = ui
                        .button(tr("Copy summary"))
                        .on_hover_text(tr("Puts the summary into the clipboard as text"));
                    if c.clicked() {
                        ui.ctx().copy_text(lines.join("\n"));
                    }
                    copy = Some((c.rect, c.clicked()));
                    let e = ui
                        .add_enabled(!stale, egui::Button::new(tr("Export report (PDF)")))
                        .on_disabled_hover_text(tr(STALE_NO_REPORT))
                        .on_hover_text(tr("Writes the report of this result as a PDF on A4 pages (a name that ends with .md gives Markdown): the pictures, the setup, this summary, the meshes and the places that are left out"));
                    export = Some((e.rect, e.clicked()));
                    let f = ui
                        .add_enabled(!stale, egui::Button::new(tr("Export results (CSV, VTK)")))
                        .on_disabled_hover_text(tr(STALE_NO_REPORT))
                        .on_hover_text(tr("Writes the whole field of this result as a file: .csv has a row for every node (its place, its movement, the stress), .vtk an unstructured grid of the elements with the same, for a program that draws fields"));
                    export_field = Some((f.rect, f.clicked()));
                });
                if !rolidium_cli::report::language_fits(say) {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(tr("The PDF report will be in English: its font does not have the letters of this language (a name that ends with .md gives the report in this language)"))
                                .small()
                                .weak(),
                        )
                        .wrap(),
                    );
                }
                if let Some((text, bad)) = &note {
                    ui.add(
                        egui::Label::new(egui::RichText::new(text).small().color(if *bad {
                            crate::theme::rgb(240, 120, 110)
                        } else {
                            crate::theme::rgb(120, 220, 130)
                        }))
                        .wrap(),
                    );
                }
            });
        // the result has just arrived: the panel shows its summary
        if std::mem::take(&mut self.analysis.summary_scroll) {
            ui.scroll_to_rect(frame.response.rect, Some(egui::Align::TOP));
        }
        self.probe_widget("analysis_summary", frame.response.rect);
        let r = frame.response.rect;
        self.analysis.summary_rect = Some([r.min.x, r.min.y, r.max.x, r.max.y]);
        self.analysis.summary_lines = lines;
        if let Some((rect, clicked)) = show_walls {
            self.probe_widget("analysis_show_walls_row", rect);
            if clicked {
                self.analysis.show_result = true;
                self.analysis.show_walls = true;
                self.analysis_set_layer();
            }
        }
        if let Some((rect, clicked)) = recalc {
            self.probe_widget("analysis_recalc", rect);
            if clicked {
                self.analysis.recalc = true;
            }
        }
        if let Some((rect, clicked)) = copy {
            self.probe_widget("analysis_copy_summary", rect);
            if clicked {
                self.set_status("The summary is in the clipboard", false);
            }
        }
        if let Some((rect, clicked)) = export_field {
            self.probe_widget("analysis_export_field", rect);
            if clicked {
                let name = match &self.file_path {
                    Some(p) => format!(
                        "{}-results.vtk",
                        p.file_stem()
                            .map(|s| s.to_string_lossy().to_string())
                            .unwrap_or_default()
                    ),
                    None => "results.vtk".to_string(),
                };
                self.file_dialog = Some(self.new_file_dialog(crate::filedialog::Purpose::ExportField, &name));
            }
        }
        if let Some((rect, clicked)) = export {
            self.probe_widget("analysis_export_report", rect);
            if clicked {
                let name = match &self.file_path {
                    Some(p) => format!(
                        "{}-report.pdf",
                        p.file_stem()
                            .map(|s| s.to_string_lossy().to_string())
                            .unwrap_or_default()
                    ),
                    None => "report.pdf".to_string(),
                };
                self.file_dialog =
                    Some(self.new_file_dialog(crate::filedialog::Purpose::ExportReport, &name));
            }
        }
    }

    /// Writes the whole field of the result that is shown to `path` (CSV or an unstructured grid, by the end of the name).
    pub(super) fn analysis_export_field(&mut self, path: std::path::PathBuf) {
        let stale = self.analysis_stale();
        let result = (|| -> Result<String, String> {
            if stale {
                return Err(STALE_NO_REPORT.to_string());
            }
            let s = self
                .analysis
                .shown
                .as_ref()
                .ok_or("There is no result to export")?;
            let (_, a, _) = s.settled.levels.last().ok_or("There is no result to export")?;
            rolidium_cli::field_export::write(
                a,
                &path,
                &format!(
                    "Rolidium {}: {}",
                    rolidium_cli::report::program_version(),
                    s.body_name
                ),
            )
        })();
        match result {
            Ok(line) => {
                crate::logging::log(&format!("analysis: {line}"));
                self.set_status(
                    trf("The results are written: {}", &[path.display().to_string()]),
                    false,
                );
            }
            Err(e) => self.set_status(crate::i18n::tr_joined(&e), true),
        }
    }

    /// Shows the stress on the body, or the number of elements through its walls (`show_walls`).
    pub(super) fn analysis_set_layer(&mut self) {
        let walls = self.analysis.show_walls;
        let made = self
            .analysis
            .shown
            .as_ref()
            .and_then(|s| s.settled.levels.last())
            .and_then(|(_, a, _)| {
                if walls {
                    rolidium_cli::analyze::wall_surface(a)
                } else {
                    Some(rolidium_cli::analyze::result_surface(a))
                }
            })
            .map(std::sync::Arc::new);
        match made {
            Some(base) => {
                self.analysis.next_serial += 1;
                let serial = self.analysis.next_serial;
                if let Some(v) = self.analysis.view.as_mut() {
                    v.surface = base.clone();
                    v.base = base;
                    v.cap_plane = None;
                    v.serial = serial;
                }
            }
            None => {
                self.analysis.show_walls = false;
                self.set_status(
                    "The walls of this result were not measured: calculate again",
                    true,
                );
            }
        }
        self.layers_changed = true;
    }

    /// Writes the report of the result that is shown to `path` (a PDF, or Markdown when the name ends with `.md`), in the language of the program.
    pub(super) fn analysis_export_report(&mut self, path: std::path::PathBuf) {
        // a PDF in a language whose letters its font does not have is written in English (the panel says so before)
        // (the report is a document with tables of numbers: it keeps the decimal point, R3-1)
        let (say, in_english) = rolidium_cli::report::say_for(&path, &crate::i18n::trf);
        let stale = self.analysis_stale();
        let result = (|| -> Result<Vec<std::path::PathBuf>, String> {
            if stale {
                return Err(STALE_NO_REPORT.to_string());
            }
            let s = self
                .analysis
                .shown
                .as_ref()
                .ok_or("There is no result to report")?;
            let (_, a, _) = s.settled.levels.last().ok_or("There is no result to report")?;
            let mut pictures = rolidium_cli::report::standard_pictures(a, say);
            let file = self
                .file_path
                .as_ref()
                .and_then(|p| p.file_name())
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            let body_material = self
                .doc
                .bodies()
                .iter()
                .find(|b| b.name == s.body_name)
                .map(|b| b.material_or_default().name.to_string());
            let gauges: Vec<rolidium_fea::Gauge> = self
                .analysis
                .saved
                .gauges
                .iter()
                .map(|g| rolidium_fea::Gauge {
                    at: g.at,
                    dir: Some(g.dir),
                })
                .collect();
            Ok((
                rolidium_cli::report::Source {
                    file: &file,
                    body: &s.body_name,
                    program: &crate::version_string(),
                    levels: &s.settled.levels,
                    settled: s.settled.settled,
                    settling: rolidium_cli::report::settling_line(&s.settled.text),
                    automatic_size: self.analysis.saved.size.trim().is_empty(),
                    body_material: body_material.as_deref(),
                    gauges: &gauges,
                    pictures: std::mem::take(&mut pictures),
                    time: rolidium_cli::report::now(),
                },
                (),
            ))
            .and_then(|(src, ())| rolidium_cli::report::build(src, say))
            .and_then(|mut report| {
                // the section, when it is on: the view of the window as it is, with the cut coloured by the stress inside the body
                if self.view_clip().is_some() && self.analysis_active() {
                    if let Ok(png) = self.live_snapshot(1100, 780) {
                        if let Ok(p) = rolidium_cli::report::picture_from_png(
                            &say(rolidium_cli::report::PICTURE_SECTION, &[]),
                            &png,
                        ) {
                            report.pictures.push(p);
                        }
                    }
                }
                rolidium_cli::report::write(&report, &path, say)
            })
        })();
        match result {
            Ok(files) => {
                let mut text = trf(
                    "The report was written: {}",
                    &[files.first().map(|p| p.display().to_string()).unwrap_or_default()],
                );
                if in_english {
                    text = format!("{text}. {}", tr(rolidium_cli::report::IN_ENGLISH));
                }
                self.analysis.report_note = Some((text.clone(), false));
                self.set_status(text, false);
            }
            Err(e) => {
                self.analysis.report_note = Some((tr(&e), true));
                self.set_status(tr(&e), true);
            }
        }
    }

    fn analysis_result(&mut self, ui: &mut egui::Ui) {
        let gauges_now = self.analysis.saved.gauges.clone();
        let Some(s) = &mut self.analysis.shown else { return };
        let Some((_, a, _)) = s.settled.levels.last() else {
            return;
        };
        let gauge_readings: Vec<rolidium_fea::GaugeResult> = match s.settled.levels.last() {
            Some((_, an, setup)) => {
                let list: Vec<rolidium_fea::Gauge> = gauges_now
                    .iter()
                    .map(|g| rolidium_fea::Gauge {
                        at: g.at,
                        dir: Some(g.dir),
                    })
                    .collect();
                rolidium_fea::gauge_results(an, setup, &list)
            }
            None => Vec::new(),
        };
        let mut slider: Option<Rect> = None;
        ui.horizontal(|ui| {
            ui.label(tr("Deformation"));
            let r = ui.add(crate::numfield::slider(&mut s.exaggeration, 0.0..=3.0).show_value(false));
            slider = Some(r.rect);
        });
        // not settled: the check can go on from the meshes that are there (it has the time again)
        let more_rect = if s.settled.settled != Some(true) && !s.settled.levels.is_empty() {
            let r = ui
                .button(tr("Refine further"))
                .on_hover_text(tr("Goes on with the check of the settling from the meshes that are there: more rounds of finer elements where the error of the stress is large"));
            if r.clicked() {
                self.analysis.refine_more = true;
            }
            Some(r.rect)
        } else {
            None
        };
        let singular_list = a.singular.clone();
        // the rounds of the meshes, the times and the long texts: for the one who wants them
        let details = egui::CollapsingHeader::new(tr("Details"))
            .id_salt("analysis_details")
            .default_open(false)
            .show(ui, |ui| {
                let q = if a.peak_is_singular {
                    a.max_von_mises_away_at
                } else {
                    a.max_von_mises_at
                };
                let place = [
                    format!("{:.1}", q[0]),
                    format!("{:.1}", q[1]),
                    format!("{:.1}", q[2]),
                ];
                match a.safety_across_layers {
                    None => {
                        ui.label(trf(
                            "Smallest safety factor {} at ({}, {}, {}) mm",
                            &[
                                format!("{:.2}", a.safety),
                                place[0].clone(),
                                place[1].clone(),
                                place[2].clone(),
                            ],
                        ));
                    }
                    Some(across) => {
                        let c = a.safety_across_at;
                        let (word, color) = if across < a.safety {
                            (
                                tr("The strength across the layers decides"),
                                crate::theme::rgb(240, 200, 110),
                            )
                        } else {
                            (
                                tr("The strength along the layers decides"),
                                crate::theme::rgb(220, 220, 220),
                            )
                        };
                        ui.label(trf(
                            "Safety along the layers {} at ({}, {}, {}) mm",
                            &[
                                format!("{:.2}", a.safety),
                                place[0].clone(),
                                place[1].clone(),
                                place[2].clone(),
                            ],
                        ));
                        ui.label(trf(
                            "Safety across the layers {} at ({}, {}, {}) mm",
                            &[
                                format!("{across:.2}"),
                                format!("{:.1}", c[0]),
                                format!("{:.1}", c[1]),
                                format!("{:.1}", c[2]),
                            ],
                        ));
                        ui.colored_label(color, word);
                    }
                }
                if a.peak_is_singular {
                    // both numbers: without the places where the stress is not believed (the safety above) and with them
                    ui.label(trf(
                        "Without the singular places: {} MPa, safety {}; with them: {} MPa, safety {}",
                        &[
                            format!("{:.1}", a.max_von_mises_away),
                            format!("{:.2}", a.safety),
                            format!("{:.1}", a.max_von_mises),
                            format!("{:.2}", a.safety_with_singular),
                        ],
                    ));
                    let more = (a.max_von_mises / a.max_von_mises_away.max(1e-12) - 1.0) * 100.0;
                    if more > 20.0 {
                        ui.colored_label(
                            crate::theme::rgb(255, 190, 70),
                            trf(
                                "The two differ by {} %: at the yellow marks the real part may be stressed more than the safety above says. Round the edge, or spread the support or the force over more of the face, and calculate again",
                                &[format!("{more:.0}")],
                            ),
                        );
                    }
                }
                // the static test: the yield at the limit load, the ultimate load 1.5 times the limit load
                {
                    // D181: by the safety that decides (across the layers of a printed part when the joints are weaker)
                    let d = rolidium_cli::verdict::deciding(a);
                    let ok = d.safety >= 1.0 && d.reserve >= 1.0;
                    ui.colored_label(
                        if ok { crate::theme::rgb(120, 220, 130) } else { crate::theme::rgb(240, 200, 110) },
                        trf(
                            if d.decides == rolidium_cli::verdict::Decides::Across {
                                "Limit load: safety across the layers {}; ultimate load ({} times): reserve factor across the layers {}"
                            } else {
                                "Limit load: yield safety {}; ultimate load ({} times): reserve factor {}"
                            },
                            &[format!("{:.2}", d.safety), format!("{:.1}", a.ultimate_factor), format!("{:.2}", d.reserve)],
                        ),
                    )
                    .on_hover_text(tr("The loads that are set are the limit loads: at them nothing may yield (the yield strength over the stress, 1 or more). At 1.5 times them, the ultimate load, the part must not break (the ultimate strength over 1.5 times the stress, 1 or more). The calculation is linear: above the yield the real stress is lower than the one counted"));
                }
                if !gauge_readings.is_empty() {
                    for (i, g) in gauge_readings.iter().enumerate() {
                        ui.label(format!(
                            "{} {}: {}{} MPa, {} mm",
                            tr("Gauge"),
                            i + 1,
                            g.microstrain
                                .map_or(String::new(), |m| format!("{m:.0} \u{b5}\u{3b5}, ")),
                            crate::i18n::num(g.stress_along.unwrap_or(g.von_mises), 1),
                            crate::i18n::num(
                                (g.displacement[0].powi(2) + g.displacement[1].powi(2) + g.displacement[2].powi(2))
                                    .sqrt(),
                                4
                            )
                        ));
                    }
                }
                let levels: Vec<String> = s
                    .settled
                    .levels
                    .iter()
                    .map(|(sz, an, setup)| {
                        let stress = format!(
                            "{:.1}",
                            if an.peak_is_singular {
                                an.max_von_mises_away
                            } else {
                                an.max_von_mises
                            }
                        );
                        // R3-1: a finer mesh says at how many places it is finer (the size of the elements is the same in every round)
                        if setup.refine.is_empty() {
                            trf(
                                "{} mm: {} elements, {} MPa",
                                &[format!("{sz:.2}"), an.stats.elements.to_string(), stress],
                            )
                        } else {
                            trf(
                                "{} mm, finer at {} places: {} elements, {} MPa",
                                &[format!("{sz:.2}"), setup.refine.len().to_string(), an.stats.elements.to_string(), stress],
                            )
                        }
                    })
                    .collect();
                let verdict = s
                    .settled
                    .text
                    .lines()
                    .find(|l| l.starts_with("SETTLING:"))
                    .unwrap_or("")
                    .to_string();
                ui.label(tr("Meshes calculated:"))
                    .on_hover_text(format!("{}\n{verdict}", levels.join("\n")));
                // the meshes of every round, in the panel (not only in the hint): the size, the number of elements, the stress and the time
                // R3-1: a finer mesh says at how many places it is finer (every round has the same size of the elements, so the list did not show that the mesh changed)
                for (i, (sz, an, setup)) in s.settled.levels.iter().enumerate() {
                    let st = &an.stats;
                    let mut values = vec![(i + 1).to_string(), format!("{sz:.2}")];
                    if !setup.refine.is_empty() {
                        values.push(setup.refine.len().to_string());
                    }
                    values.extend([
                        st.elements.to_string(),
                        format!("{:.1}", an.settle_stress.max(0.0)),
                        format!("{:.0}", st.mesh_s + st.assemble_s + st.solve_s + st.recover_s),
                    ]);
                    let line = trf(
                        if setup.refine.is_empty() {
                            rolidium_cli::analyze::MESH_ROW
                        } else {
                            rolidium_cli::analyze::MESH_ROW_FINER
                        },
                        &values,
                    );
                    self.analysis.panel_lines.push(line.clone());
                    ui.weak(line);
                }
                // why the rounds ended, and where the time went (a finer mesh that failed is not in the list above)
                ui.weak(trf(s.settled.ended.text(), &s.settled.ended.values()));
                {
                    let listed: f64 = s
                        .settled
                        .levels
                        .iter()
                        .map(|l| l.1.stats.mesh_s + l.1.stats.assemble_s + l.1.stats.solve_s + l.1.stats.recover_s)
                        .sum();
                    let total = if s.settled.total_s > 0.0 {
                        s.settled.total_s
                    } else {
                        s.seconds
                    };
                    let rest = (total - listed - s.settled.wasted_s).max(0.0);
                    if s.settled.wasted_s > 0.5 {
                        ui.weak(trf(
                            "Time: {} s in all, the meshes {} s, a finer mesh that did not give a result {} s, the rest {} s",
                            &[format!("{total:.0}"), format!("{listed:.0}"), format!("{:.0}", s.settled.wasted_s), format!("{rest:.0}")],
                        ));
                    } else {
                        ui.weak(trf(
                            "Time: {} s in all, the meshes {} s, the rest {} s",
                            &[
                                format!("{total:.0}"),
                                format!("{listed:.0}"),
                                format!("{rest:.0}"),
                            ],
                        ));
                    }
                }
                let mut singular_rect: Option<Rect> = None;
                if !singular_list.is_empty() {
                    let r = ui.collapsing(tr("Places where the stress is not believed"), |ui| {
                        for p in &singular_list {
                            ui.label(format!(
                                "! {} {} mm: {} {:.0} MPa",
                                tr(p.kind.name()),
                                crate::i18n::point(p.at, 1),
                                tr("the calculation gives"),
                                p.stress
                            ));
                            ui.weak(tr(p.kind.advice()));
                        }
                    });
                    singular_rect = Some(r.header_response.rect);
                }
                if let Some((size, a, setup)) = s.settled.levels.last().map(|l| (&l.0, &l.1, &l.2)) {
                    if a.peak_is_singular {
                        let (kind, at) = a
                            .singular
                            .first()
                            .map_or(("", [0.0; 3]), |p| (p.kind.name(), p.at));
                        ui.weak(trf(
                            "The largest stress is at {} near ({}, {}, {}) mm (the yellow mark in the view). It grows with every smaller element because in the theory it is infinite there; in the real part it is set by the rounding. It is not counted. Round the corner or spread the support or the load over a larger face",
                            &[tr(kind), format!("{:.0}", at[0]), format!("{:.0}", at[1]), format!("{:.0}", at[2])],
                        ));
                    }
                    for w in &a.warnings {
                        if w.contains("thinner than two elements") {
                            ui.weak(tr(w));
                        }
                    }
                    if setup.material.printed {
                        ui.colored_label(
                            crate::theme::rgb(240, 200, 110),
                            tr("A printed part is weaker than the solid material: the numbers are an estimate, test a print"),
                        );
                    }
                    ui.weak(trf(
                        "Body {}, element {} mm, {} s",
                        &[
                            s.body_name.clone(),
                            format!("{size:.2}"),
                            format!("{:.0}", s.seconds),
                        ],
                    ));
                }
                singular_rect
            });
        if let Some(r) = slider {
            self.probe_widget("analysis_slider", r);
        }
        if let Some(r) = more_rect {
            self.probe_widget("analysis_refine_more", r);
        }
        self.probe_widget("analysis_details", details.header_response.rect);
        if let Some(r) = details.body_returned.flatten() {
            self.probe_widget("analysis_singular", r);
        }
    }
}

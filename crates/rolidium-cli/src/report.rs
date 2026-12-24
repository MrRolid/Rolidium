// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The report of a strength analysis as a file: a PDF on A4 pages, or Markdown with the same content. The head (the file, the date, the version of the program), the warning about
//! the experimental feature, the pictures of the model with the map of the stress and its scale, the setup (the material with its values, what is held, the loads with their units
//! and directions, the size of the elements), the summary of the result as in the panel (`summary`), the table of the meshes, the places that are left out and the strain gauges.
//!
//! The texts go through the translation of the program (`Say`), so the report is in the language of the program. The PDF is written with `pdf-writer`; the letters are those of
//! Liberation Sans (bundled for the Text tool), and only the glyphs that the report uses are put into the file (`subsetter`), with a table that gives the characters back for
//! searching and copying.

use crate::summary::{self, Say, Summary, Tone};
use rolidium_fea::{Analysis, Load, Setup, SpanShape};

/// A picture of the report: opaque RGBA pixels.
#[derive(Debug, Clone)]
pub struct Picture {
    pub caption: String,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    /// The scale of the colours and the marks that the PDF draws over the picture (a picture of the window has them in its pixels already).
    pub overlay: Option<Overlay>,
    /// The same picture with the scale and the marks in its pixels, for a file of its own (Markdown).
    pub labelled: Option<Vec<u8>>,
}

/// The scale of the stress and the marks of a picture.
#[derive(Debug, Clone)]
pub struct Overlay {
    /// The name of the scale ("von Mises, MPa").
    pub title: String,
    /// The numbers at the top, the middle and the bottom of the scale.
    pub ticks: [String; 3],
    /// The colours of the scale from the top down.
    pub colors: Vec<[f32; 3]>,
    pub marks: Vec<Mark>,
}

/// A mark of a picture: where it is (parts of the width and of the height, from the left and from the top), whether it is the place of the smallest safety (else a place that
/// is left out), and what is written next to it.
#[derive(Debug, Clone)]
pub struct Mark {
    pub x: f32,
    pub y: f32,
    pub safety: bool,
    pub text: Option<String>,
}

pub const SCALE_TITLE: &str = "von Mises, MPa";
pub const MARK_SAFETY: &str = "Smallest safety {} ({} MPa)";
/// The mark when the strength across the layers of printing decides (D181).
pub const MARK_SAFETY_ACROSS: &str = "Smallest safety {} across the layers ({} MPa across them)";

/// What a report says, in the words of the language of the program.
#[derive(Debug, Clone)]
pub struct Report {
    pub title: String,
    /// The lines under the title: the file, the body, the date, the program.
    pub head: Vec<(String, String)>,
    pub disclaimer: String,
    pub pictures: Vec<Picture>,
    pub setup_title: String,
    pub setup: Vec<(String, String)>,
    pub result_title: String,
    pub headline: String,
    pub state_line: String,
    pub tone: Tone,
    /// The rows of the summary: the name, the value and how it reads.
    pub rows: Vec<(String, String, Tone)>,
    pub notes_title: String,
    pub notes: Vec<String>,
    pub meshes_title: String,
    pub mesh_head: Vec<String>,
    pub meshes: Vec<Vec<String>>,
    pub settling: String,
    pub left_out_title: String,
    pub left_out: Vec<String>,
    pub gauges_title: String,
    pub gauges: Vec<String>,
    pub footer: String,
}

/// What the report is made of.
pub struct Source<'a> {
    /// The name of the file of the document (empty: not saved yet).
    pub file: &'a str,
    pub body: &'a str,
    /// The version of the program ("0.5.0-rc.2 1a2b3c4").
    pub program: &'a str,
    /// The meshes of the calculation, the coarsest first: the size of the elements, the result and the setup.
    pub levels: &'a [(f64, Analysis, Setup)],
    pub settled: Option<bool>,
    /// The sentence about the settling (`Settled::text`, the line that starts with `SETTLING:`), or empty.
    pub settling: &'a str,
    /// The size of the elements was chosen by the program.
    pub automatic_size: bool,
    pub body_material: Option<&'a str>,
    pub gauges: &'a [rolidium_fea::Gauge],
    pub pictures: Vec<Picture>,
    /// Seconds since 1970 (the date of the report).
    pub time: u64,
}

pub const TITLE: &str = "Strength analysis report";
pub const HEAD_FILE: &str = "File";
pub const HEAD_BODY: &str = "Body";
pub const HEAD_DATE: &str = "Date";
pub const HEAD_PROGRAM: &str = "Program";
pub const NOT_SAVED: &str = "(not saved)";
pub const SETUP: &str = "Setup";
pub const RESULT: &str = "Result";
pub const NOTES: &str = "Notes";
pub const MESHES: &str = "Meshes calculated";
pub const LEFT_OUT: &str = "Places where the stress is not believed";
pub const GAUGES: &str = "Strain gauges";
pub const SETUP_MATERIAL: &str = "Material";
pub const SETUP_MATERIAL_VALUE: &str =
    "{}: modulus E {} MPa, Poisson's ratio {}, yield strength {} MPa, ultimate strength {} MPa, density {} g/cm³";
pub const SETUP_HELD: &str = "Held";
pub const SETUP_HELD_ALL: &str = "face {}: it does not move";
pub const SETUP_HELD_SOME: &str = "face {}: it does not move along {}";
pub const SETUP_LOAD: &str = "Load";
pub const LOAD_FORCE: &str = "force {} on face {}, direction ({}, {}, {})";
pub const LOAD_FORCE_MANY: &str = "force {} in all on the faces {}, direction ({}, {}, {})";
pub const LOAD_PRESSURE: &str = "pressure {} MPa on face {}";
pub const LOAD_SPAN: &str =
    "force {} in all along the span (axis {}, {}) on the faces {}, direction ({}, {}, {})";
pub const LOAD_POINT: &str = "force {} at the point ({}, {}, {}) mm, direction ({}, {}, {})";
pub const LOAD_EDGE: &str =
    "force {} on the edge from ({}, {}, {}) to ({}, {}, {}) mm, direction ({}, {}, {})";
pub const LOAD_CIRCLE: &str =
    "force {} on the round edge with the centre ({}, {}, {}) mm and the diameter {} mm, direction ({}, {}, {})";
pub const LOAD_LOOP: &str =
    "force {} on the closed edge through ({}, {}, {}) mm, {} mm long, direction ({}, {}, {})";
pub const LOAD_WIDTH: &str = "{}, spread over a width of {} mm";
pub const LOAD_MOMENT: &str = "moment {} N·mm on face {}, about the axis ({}, {}, {})";
pub const SHAPE_UNIFORM: &str = "even";
pub const SHAPE_LINEAR: &str = "linear, {} at the tip";
pub const SHAPE_ELLIPTIC: &str = "elliptic";
pub const SHAPE_TABLE: &str = "by a table";
pub const SETUP_SIZE: &str = "Size of the elements";
pub const SIZE_GIVEN: &str = "{} mm";
pub const SIZE_AUTO: &str = "{} mm (chosen by the program)";
pub const SIZE_FINER: &str = "{}, finer at {} places in the last mesh";
pub const SETUP_PRINT: &str = "Printing";
pub const PRINT_VALUE: &str = "layers square to ({}, {}, {}); across the layers {} % of the strength";
pub const COL_MESH: &str = "Mesh";
pub const COL_SIZE: &str = "Size (mm)";
pub const COL_ELEMENTS: &str = "Elements";
pub const COL_STRESS: &str = "Stress (MPa)";
pub const COL_MOVEMENT: &str = "Movement (mm)";
pub const COL_TIME: &str = "Time (s)";
pub const LEFT_OUT_ROW: &str = "{} at ({}, {}, {}) mm: the calculation gives {} MPa there";
pub const GAUGE_ROW: &str =
    "Gauge {} at ({}, {}, {}) mm: {} µε along ({}, {}, {}), stress {} MPa, movement {} mm";
pub const GAUGE_ROW_PLAIN: &str = "Gauge {} at ({}, {}, {}) mm: von Mises stress {} MPa, movement {} mm";
pub const PICTURE_ISO: &str =
    "Von Mises stress on the deformed part, isometric view (the movement is drawn larger than it is)";
pub const PICTURE_FRONT: &str = "Von Mises stress on the deformed part, view from the front";
pub const PICTURE_SECTION: &str =
    "The section of the window: the cut is coloured by the stress inside the body";

/// A picture of the report from the bytes of a PNG file (the view of the window).
pub fn picture_from_png(caption: &str, bytes: &[u8]) -> Result<Picture, String> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
    let mut buf = vec![0; reader.output_buffer_size().ok_or("the picture is too large")?];
    let info = reader.next_frame(&mut buf).map_err(|e| e.to_string())?;
    buf.truncate(info.buffer_size());
    let rgba: Vec<u8> = match info.color_type {
        png::ColorType::Rgba => buf,
        png::ColorType::Rgb => buf
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|c| [c[0], c[1], c[2], 255])
            .collect(),
        png::ColorType::Grayscale => buf.iter().flat_map(|g| [*g, *g, *g, 255]).collect(),
        png::ColorType::GrayscaleAlpha => buf
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|c| [c[0], c[0], c[0], c[1]])
            .collect(),
        png::ColorType::Indexed => return Err("the picture has a palette".into()),
    };
    Ok(Picture {
        caption: caption.to_string(),
        width: info.width,
        height: info.height,
        rgba,
        overlay: None,
        labelled: None,
    })
}
pub const PAGE: &str = "page {} of {}";

/// The date and the time of seconds since 1970, as "2026-12-07 14:05 UTC".
pub fn date_text(seconds: u64) -> String {
    let days = (seconds / 86_400) as i64;
    let (h, m) = ((seconds % 86_400) / 3600, (seconds % 3600) / 60);
    // the civil date of a number of days since 1970-01-01 (the proleptic Gregorian calendar)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{d:02} {h:02}:{m:02} UTC")
}

/// A number without the zeros at its end ("0.5", "100", "1.25").
fn short(v: f64) -> String {
    let t = format!("{v:.3}");
    let t = t.trim_end_matches('0').trim_end_matches('.');
    if t.is_empty() || t == "-0" {
        "0".into()
    } else {
        t.to_string()
    }
}

/// A number that stands alone in a table or beside the scale of a picture, as the language of the report writes it (R4-2: the numbers inside sentences had a decimal comma in Czech
/// and those of the tables a point). `Say` writes the numbers among the values of a text.
fn local(say: Say, number: String) -> String {
    say("{}", &[number])
}

fn one(x: f64) -> String {
    let x = if x.abs() < 0.05 { 0.0 } else { x };
    format!("{x:.1}")
}

/// The numbers of faces as a list ("3, 5, 9-12").
fn face_list(faces: &[u32]) -> String {
    let mut f = faces.to_vec();
    f.sort_unstable();
    f.dedup();
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while i < f.len() {
        let mut j = i;
        while j + 1 < f.len() && f[j + 1] == f[j] + 1 {
            j += 1;
        }
        out.push(if j > i + 1 {
            format!("{}-{}", f[i], f[j])
        } else if j == i + 1 {
            format!("{}, {}", f[i], f[j])
        } else {
            f[i].to_string()
        });
        i = j + 1;
    }
    out.join(", ")
}

/// The size of a vector and its direction with three decimals at most.
fn size_and_direction(v: [f64; 3]) -> (f64, [String; 3]) {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    let d = if l > 0.0 {
        [v[0] / l, v[1] / l, v[2] / l]
    } else {
        [0.0; 3]
    };
    (l, [short(d[0]), short(d[1]), short(d[2])])
}

/// The rows of the setup: the material, what is held, the loads, the size of the elements, the printing.
/// The centre and the diameter of a closed curve that is a circle (its points within 1 % of the radius from the circle, in one plane), else
/// `None`. The circle is fitted to the points by least squares in their plane (x² + y² = 2ax + 2by + c), right for any spacing of the points.
pub fn circle_of(curve: &[[f64; 3]]) -> Option<([f64; 3], f64)> {
    use glam::{DMat3, DVec3};
    let pts: Vec<DVec3> = curve.iter().map(|p| DVec3::from_array(*p)).collect();
    let n = pts.len();
    // a round edge is drawn with many points; a closed edge of a few straight pieces (four corners on a circle) is no circle
    if n < 13 {
        return None;
    }
    let length: f64 = pts.windows(2).map(|w| w[0].distance(w[1])).sum();
    // closed: the last point is the first one
    if pts[0].distance(pts[n - 1]) > 1e-3 * length.max(1e-9) {
        return None;
    }
    let ring = &pts[..n - 1];
    // the plane: its normal (Newell) and two axes in it
    let mut normal = DVec3::ZERO;
    for (i, a) in ring.iter().enumerate() {
        normal += a.cross(ring[(i + 1) % ring.len()]);
    }
    if normal.length() < 1e-12 {
        return None;
    }
    let nz = normal.normalize();
    let ux = nz.any_orthonormal_vector();
    let uy = nz.cross(ux);
    let o = ring.iter().copied().sum::<DVec3>() / ring.len() as f64;
    let (mut m, mut rhs) = (DMat3::ZERO, DVec3::ZERO);
    for p in ring {
        let (x, y) = ((*p - o).dot(ux), (*p - o).dot(uy));
        let row = DVec3::new(2.0 * x, 2.0 * y, 1.0);
        m += DMat3::from_cols(row * row.x, row * row.y, row * row.z);
        rhs += row * (x * x + y * y);
    }
    if m.determinant().abs() < 1e-18 {
        return None;
    }
    let s = m.inverse() * rhs;
    let r = (s.z + s.x * s.x + s.y * s.y).sqrt();
    let centre = o + ux * s.x + uy * s.y;
    let flat = ring.iter().all(|p| (*p - centre).dot(nz).abs() < 0.01 * r);
    // the points on the circle, and the pieces between them no straighter than those of a polygon of as many corners
    let round = ring.iter().all(|p| (p.distance(centre) - r).abs() < 0.01 * r)
        && ring.iter().enumerate().all(|(i, a)| {
            let b = ring[(i + 1) % ring.len()];
            let half = (a.distance(b) / (2.0 * r)).clamp(0.0, 1.0).asin();
            ((*a + b) * 0.5).distance(centre) > 0.99 * r * half.cos() && half < std::f64::consts::PI / 6.0
        });
    (r.is_finite() && r > 0.0 && flat && round).then_some((centre.to_array(), 2.0 * r))
}

/// The text of a force on a curve or at a point: the two ends of an open edge, the centre and the diameter of a round closed edge, a point and the
/// length of another closed one, or the point.
pub fn edge_load_text(curve: &[[f64; 3]], force: [f64; 3], width: f64, say: Say) -> String {
    let (n, d) = size_and_direction(force);
    let mut args = vec![crate::verdict::force_text(n)];
    let p3 = |p: [f64; 3]| p.iter().map(|c| one(*c)).collect::<Vec<_>>();
    let length: f64 = curve
        .windows(2)
        .map(|w| {
            ((w[1][0] - w[0][0]).powi(2) + (w[1][1] - w[0][1]).powi(2) + (w[1][2] - w[0][2]).powi(2)).sqrt()
        })
        .sum();
    let closed = curve.len() > 2 && {
        let (a, b) = (curve[0], curve[curve.len() - 1]);
        ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
            <= 1e-3 * length.max(1e-9)
    };
    let pattern = match curve.len() {
        0 | 1 => {
            args.extend(p3(curve.first().copied().unwrap_or([0.0; 3])));
            LOAD_POINT
        }
        _ if closed => match circle_of(curve) {
            Some((c, dia)) => {
                args.extend(p3(c));
                args.push(short(dia));
                LOAD_CIRCLE
            }
            None => {
                args.extend(p3(curve[0]));
                args.push(short(length));
                LOAD_LOOP
            }
        },
        _ => {
            args.extend(p3(curve[0]));
            args.extend(p3(curve[curve.len() - 1]));
            LOAD_EDGE
        }
    };
    args.extend(d);
    let t = say(pattern, &args);
    if width > 0.0 {
        say(LOAD_WIDTH, &[t, short(width)])
    } else {
        t
    }
}

pub fn setup_rows(setup: &Setup, size: f64, automatic: bool, say: Say) -> Vec<(String, String)> {
    let m = &setup.material;
    let mut rows = vec![(
        say(SETUP_MATERIAL, &[]),
        say(
            SETUP_MATERIAL_VALUE,
            &[
                say(&m.name, &[]),
                short(m.e),
                short(m.nu),
                short(m.yield_strength),
                short(m.ultimate),
                // tonnes per cubic millimetre in the table of the program
                short(m.density * 1.0e9),
            ],
        ),
    )];
    for s in &setup.supports {
        let dirs: Vec<&str> = [(s.x, "X"), (s.y, "Y"), (s.z, "Z")]
            .iter()
            .filter(|d| d.0)
            .map(|d| d.1)
            .collect();
        rows.push((
            say(SETUP_HELD, &[]),
            if dirs.len() == 3 {
                say(SETUP_HELD_ALL, &[s.face.to_string()])
            } else {
                say(SETUP_HELD_SOME, &[s.face.to_string(), dirs.join(", ")])
            },
        ));
    }
    for l in &setup.loads {
        let text = match l {
            Load::Force { face, force } => {
                let (n, d) = size_and_direction(*force);
                say(
                    LOAD_FORCE,
                    &[
                        crate::verdict::force_text(n),
                        face.to_string(),
                        d[0].clone(),
                        d[1].clone(),
                        d[2].clone(),
                    ],
                )
            }
            Load::ForceMany { faces, force } => {
                let (n, d) = size_and_direction(*force);
                say(
                    LOAD_FORCE_MANY,
                    &[
                        crate::verdict::force_text(n),
                        face_list(faces),
                        d[0].clone(),
                        d[1].clone(),
                        d[2].clone(),
                    ],
                )
            }
            Load::Pressure { face, pressure } => say(LOAD_PRESSURE, &[short(*pressure), face.to_string()]),
            Load::Span {
                faces,
                axis,
                shape,
                force,
            } => {
                let (n, d) = size_and_direction(*force);
                let shape = match shape {
                    SpanShape::Uniform => say(SHAPE_UNIFORM, &[]),
                    SpanShape::Linear { tip } => say(SHAPE_LINEAR, &[short(*tip)]),
                    SpanShape::Elliptic => say(SHAPE_ELLIPTIC, &[]),
                    SpanShape::Table(_) => say(SHAPE_TABLE, &[]),
                };
                say(
                    LOAD_SPAN,
                    &[
                        crate::verdict::force_text(n),
                        ["X", "Y", "Z"][(*axis).min(2)].to_string(),
                        shape,
                        face_list(faces),
                        d[0].clone(),
                        d[1].clone(),
                        d[2].clone(),
                    ],
                )
            }
            Load::ForceNear { curve, force, width } => edge_load_text(curve, *force, *width, say),
            Load::Moment { face, moment } => {
                let (n, d) = size_and_direction(*moment);
                say(
                    LOAD_MOMENT,
                    &[
                        short(n),
                        face.to_string(),
                        d[0].clone(),
                        d[1].clone(),
                        d[2].clone(),
                    ],
                )
            }
        };
        rows.push((say(SETUP_LOAD, &[]), text));
    }
    let mut size_text = say(
        if automatic { SIZE_AUTO } else { SIZE_GIVEN },
        &[rolidium_fea::mm(size)],
    );
    if !setup.refine.is_empty() {
        size_text = say(SIZE_FINER, &[size_text, setup.refine.len().to_string()]);
    }
    rows.push((say(SETUP_SIZE, &[]), size_text));
    if let Some(p) = &setup.print {
        let (_, d) = size_and_direction(p.axis);
        rows.push((
            say(SETUP_PRINT, &[]),
            say(
                PRINT_VALUE,
                &[d[0].clone(), d[1].clone(), d[2].clone(), short(p.factor * 100.0)],
            ),
        ));
    }
    rows
}

/// The two pictures of a result that the program draws without a window: the isometric view and the view from the front.
pub fn standard_pictures(a: &Analysis, say: Say) -> Vec<Picture> {
    use crate::picture_text::Note;
    let (w, h) = (880u32, 620u32);
    [("iso", PICTURE_ISO), ("front", PICTURE_FRONT)]
        .iter()
        .map(|(view, caption)| {
            let (rgba, notes, top) = crate::analyze::stress_image_parts(a, view, w, h, 1.0);
            let place = |x: i32, y: i32| (x as f32 / w as f32, y as f32 / h as f32);
            let marks = notes
                .iter()
                .map(|n| match n {
                    Note::MinSafety { x, y, .. } => {
                        let (x, y) = place(*x, *y);
                        Mark {
                            x,
                            y,
                            safety: true,
                            text: Some({
                                let (pattern, values) = crate::verdict::mark(a);
                                say(pattern, &values)
                            }),
                        }
                    }
                    Note::Singular { x, y, text } => {
                        let (x, y) = place(*x, *y);
                        Mark {
                            x,
                            y,
                            safety: false,
                            // the first of them says what the yellow marks are
                            text: text
                                .as_ref()
                                .and_then(|_| a.singular.first())
                                .map(|p| say(p.kind.name(), &[])),
                        }
                    }
                })
                .collect();
            Picture {
                caption: say(caption, &[]),
                width: w,
                height: h,
                rgba,
                overlay: Some(Overlay {
                    title: say(SCALE_TITLE, &[]),
                    ticks: [
                        local(
                            say,
                            format!("{top:.1}{}", if a.peak_is_singular { "+" } else { "" }),
                        ),
                        local(say, format!("{:.1}", top / 2.0)),
                        "0".to_string(),
                    ],
                    colors: crate::analyze::scale_colors(),
                    marks,
                }),
                labelled: Some(crate::analyze::stress_image(a, view, w, h)),
            }
        })
        .collect()
}

/// The version of the program for the head of a report.
pub fn program_version() -> String {
    format!(
        "{} {}",
        env!("ROLIDIUM_VERSION_LABEL"),
        env!("ROLIDIUM_BUILD_HASH")
    )
}

/// Seconds since 1970, now.
pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// The sentence about the settling in the text of the rounds (the line `SETTLING: ...`), without its first word.
pub fn settling_line(text: &str) -> &str {
    text.lines()
        .find_map(|l| l.strip_prefix("SETTLING: "))
        .unwrap_or("")
}

/// The report of a result in the language of `say`.
pub fn build(src: Source, say: Say) -> Result<Report, String> {
    let (size, a, setup) = src.levels.last().ok_or("There is no result to report")?;
    let sum: Summary = summary::summary(
        a,
        setup,
        src.settled,
        summary::last_change(src.levels),
        src.body_material,
    );
    let mut rows: Vec<(String, String, Tone)> = sum
        .rows
        .iter()
        .map(|r| (r.label.say(say), r.value.say(say), r.tone))
        .collect();
    // (the name of the material is a text of the program too)
    if let Some(r) = sum.row("material") {
        let mut args = r.value.args.clone();
        if let Some(n) = args.first_mut() {
            *n = say(n, &[]);
        }
        if let Some(row) = rows.iter_mut().find(|x| x.0 == r.label.say(say)) {
            row.1 = say(&r.value.pattern, &args);
        }
    }
    let meshes = src
        .levels
        .iter()
        .enumerate()
        .map(|(i, (sz, an, st))| {
            let s = &an.stats;
            vec![
                (i + 1).to_string(),
                if st.refine.is_empty() {
                    rolidium_fea::mm(*sz)
                } else {
                    format!("{} +{}", rolidium_fea::mm(*sz), st.refine.len())
                },
                s.elements.to_string(),
                summary::stress_text(an.settle_stress.max(0.0)),
                summary::movement_text(an.max_displacement),
                format!("{:.1}", s.mesh_s + s.assemble_s + s.solve_s + s.recover_s),
            ]
            .into_iter()
            .map(|cell| local(say, cell))
            .collect::<Vec<_>>()
        })
        .collect();
    let left_out = a
        .singular
        .iter()
        .map(|p| {
            say(
                LEFT_OUT_ROW,
                &[
                    say(p.kind.name(), &[]),
                    one(p.at[0]),
                    one(p.at[1]),
                    one(p.at[2]),
                    summary::stress_text(p.stress),
                ],
            )
        })
        .collect();
    let gauges = rolidium_fea::gauge_results(a, setup, src.gauges)
        .iter()
        .enumerate()
        .map(|(i, g)| {
            let moved =
                (g.displacement[0].powi(2) + g.displacement[1].powi(2) + g.displacement[2].powi(2)).sqrt();
            let at = [one(g.at[0]), one(g.at[1]), one(g.at[2])];
            match (g.microstrain, g.dir) {
                (Some(m), Some(d)) => say(
                    GAUGE_ROW,
                    &[
                        (i + 1).to_string(),
                        at[0].clone(),
                        at[1].clone(),
                        at[2].clone(),
                        format!("{m:.0}"),
                        short(d[0]),
                        short(d[1]),
                        short(d[2]),
                        summary::stress_text(g.stress_along.unwrap_or(g.von_mises)),
                        summary::movement_text(moved),
                    ],
                ),
                _ => say(
                    GAUGE_ROW_PLAIN,
                    &[
                        (i + 1).to_string(),
                        at[0].clone(),
                        at[1].clone(),
                        at[2].clone(),
                        summary::stress_text(g.von_mises),
                        summary::movement_text(moved),
                    ],
                ),
            }
        })
        .collect();
    let file = if src.file.is_empty() {
        say(NOT_SAVED, &[])
    } else {
        src.file.to_string()
    };
    Ok(Report {
        title: say(TITLE, &[]),
        head: vec![
            (say(HEAD_FILE, &[]), file.clone()),
            (say(HEAD_BODY, &[]), src.body.to_string()),
            (say(HEAD_DATE, &[]), date_text(src.time)),
            (say(HEAD_PROGRAM, &[]), format!("Rolidium {}", src.program)),
        ],
        disclaimer: say(crate::verdict::DISCLAIMER, &[]),
        pictures: src.pictures,
        setup_title: say(SETUP, &[]),
        setup: setup_rows(setup, *size, src.automatic_size, say),
        result_title: say(RESULT, &[]),
        headline: sum.headline.say(say),
        state_line: sum.state_line.say(say),
        tone: sum.tone,
        rows,
        notes_title: say(NOTES, &[]),
        notes: sum.notes.iter().map(|n| n.say(say)).collect(),
        meshes_title: say(MESHES, &[]),
        mesh_head: [
            COL_MESH,
            COL_SIZE,
            COL_ELEMENTS,
            COL_STRESS,
            COL_MOVEMENT,
            COL_TIME,
        ]
        .iter()
        .map(|c| say(c, &[]))
        .collect(),
        meshes,
        settling: if src.settling.is_empty() {
            String::new()
        } else {
            say(src.settling, &[])
        },
        left_out_title: say(LEFT_OUT, &[]),
        left_out,
        gauges_title: say(GAUGES, &[]),
        gauges,
        footer: format!("Rolidium {} · {}", src.program, file),
    })
}

/// Writes the report to `path`: a PDF, or Markdown when the name ends with `.md` (its pictures as PNG files next to it, `<name>-1.png`, ...). Returns the files written.
pub fn write(report: &Report, path: &std::path::Path, say: Say) -> Result<Vec<std::path::PathBuf>, String> {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let fail = |e: std::io::Error| format!("cannot write {}: {e}", path.display());
    match ext.as_str() {
        "pdf" => {
            std::fs::write(path, pdf(report, say)?).map_err(fail)?;
            Ok(vec![path.to_path_buf()])
        }
        "md" => {
            let stem = path
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "report".into());
            let mut written = vec![path.to_path_buf()];
            let mut names = Vec::new();
            for (i, p) in report.pictures.iter().enumerate() {
                let name = format!("{stem}-{}.png", i + 1);
                let file = path.with_file_name(&name);
                let pixels = p.labelled.as_ref().unwrap_or(&p.rgba);
                let png =
                    rolidium_render::encode_png(pixels, p.width, p.height).map_err(|e| e.to_string())?;
                std::fs::write(&file, png).map_err(|e| format!("cannot write {}: {e}", file.display()))?;
                written.push(file);
                names.push(name);
            }
            std::fs::write(path, markdown(report, &names)).map_err(fail)?;
            Ok(written)
        }
        _ => Err("The report is a PDF (a name that ends with .pdf) or Markdown (.md)".into()),
    }
}

/// The note of a report that is written in English because the font of the report (Liberation Sans, embedded in the PDF) does not have the letters of the language of the program.
pub const IN_ENGLISH: &str =
    "The report is in English: its font does not have the letters of the language of the program";

/// Whether the font of the PDF has every letter of `text` (a letter that it does not have would be an empty box or a question mark on the page).
pub fn font_covers(text: &str) -> bool {
    use skrifa::MetadataProvider;
    let Ok(data) = rolidium_text::family("sans").map(|f| f.face(false)) else {
        return false;
    };
    let Ok(font) = skrifa::FontRef::new(data) else {
        return false;
    };
    let map = font.charmap();
    text.chars().all(|c| c.is_control() || map.map(c).is_some())
}

/// Whether the texts of a report in the language of `say` can be written with the font of the PDF: the headings and the labels of the report and of the summary are tried.
pub fn language_fits(say: Say) -> bool {
    [
        TITLE,
        HEAD_FILE,
        HEAD_BODY,
        HEAD_DATE,
        SETUP,
        RESULT,
        NOTES,
        MESHES,
        LEFT_OUT,
        SETUP_MATERIAL,
        SETUP_HELD,
        SETUP_LOAD,
        SETUP_SIZE,
        COL_ELEMENTS,
        PICTURE_FRONT,
        crate::summary::LABEL_SAFETY,
        crate::summary::LABEL_STRESS,
        crate::summary::LABEL_MOVEMENT,
        crate::verdict::DISCLAIMER,
    ]
    .iter()
    .all(|k| font_covers(&say(k, &[])))
}

/// The language that the report at `path` is written in: the language of `say`, or English for a PDF whose font does not have the letters of that language (Japanese): a page of empty boxes helps nobody.
/// The second value is true when English was taken instead.
pub fn say_for<'a>(path: &std::path::Path, say: Say<'a>) -> (Say<'a>, bool) {
    let pdf = path
        .extension()
        .is_some_and(|e| e.to_string_lossy().eq_ignore_ascii_case("pdf"));
    if pdf && !language_fits(say) {
        (&crate::summary::english, true)
    } else {
        (say, false)
    }
}

/// The report as Markdown; `pictures` are the names of the files of its pictures.
pub fn markdown(r: &Report, pictures: &[String]) -> String {
    use std::fmt::Write;
    let cell = |t: &str| t.replace('|', "\\|");
    let mut t = String::new();
    let _ = writeln!(t, "# {}\n", r.title);
    for (k, v) in &r.head {
        let _ = writeln!(t, "- {k}: {v}");
    }
    let _ = writeln!(t, "\n> {}\n", r.disclaimer);
    for (p, name) in r.pictures.iter().zip(pictures) {
        let _ = writeln!(
            t,
            "![{}]({})\n\n*{}*\n",
            p.caption,
            name.replace(' ', "%20"),
            p.caption
        );
    }
    let _ = writeln!(t, "## {}\n\n| | |\n| --- | --- |", r.setup_title);
    for (k, v) in &r.setup {
        let _ = writeln!(t, "| {} | {} |", cell(k), cell(v));
    }
    let _ = writeln!(
        t,
        "\n## {}\n\n**{}.** {}\n\n| | |\n| --- | --- |",
        r.result_title, r.headline, r.state_line
    );
    for (k, v, _) in &r.rows {
        let _ = writeln!(t, "| {} | {} |", cell(k), cell(v));
    }
    if !r.notes.is_empty() {
        let _ = writeln!(t, "\n### {}\n", r.notes_title);
        for n in &r.notes {
            let _ = writeln!(t, "- {n}");
        }
    }
    let _ = writeln!(t, "\n## {}\n", r.meshes_title);
    let _ = writeln!(
        t,
        "| {} |",
        r.mesh_head
            .iter()
            .map(|c| cell(c))
            .collect::<Vec<_>>()
            .join(" | ")
    );
    let _ = writeln!(t, "|{}", " ---: |".repeat(r.mesh_head.len()));
    for row in &r.meshes {
        let _ = writeln!(t, "| {} |", row.join(" | "));
    }
    if !r.settling.is_empty() {
        let _ = writeln!(t, "\n{}", r.settling);
    }
    if !r.left_out.is_empty() {
        let _ = writeln!(t, "\n## {}\n", r.left_out_title);
        for n in &r.left_out {
            let _ = writeln!(t, "- {n}");
        }
    }
    if !r.gauges.is_empty() {
        let _ = writeln!(t, "\n## {}\n", r.gauges_title);
        for n in &r.gauges {
            let _ = writeln!(t, "- {n}");
        }
    }
    let _ = writeln!(t, "\n---\n{}", r.footer);
    t
}

// ---- the PDF ----

const PAGE_W: f32 = 595.28;
const PAGE_H: f32 = 841.89;
const LEFT: f32 = 44.0;
const RIGHT: f32 = 44.0;
const TOP: f32 = 44.0;
const BOTTOM: f32 = 48.0;

/// A face of the font of the report: its file, and what a line of text needs of it.
struct FontFace {
    data: &'static [u8],
    name: &'static str,
    bold: bool,
    /// The numbers of the font in thousandths of the size of the letters: the ascent, the descent, the height of the capitals and the box of all the glyphs.
    ascent: f32,
    descent: f32,
    cap_height: f32,
    bbox: [f32; 4],
    /// The glyph and its width (in thousandths of the size) of the characters that were asked for.
    seen: std::cell::RefCell<std::collections::HashMap<char, (u16, f32)>>,
}

impl FontFace {
    fn new(bold: bool) -> Result<FontFace, String> {
        use skrifa::instance::{LocationRef, Size};
        use skrifa::MetadataProvider;
        let data = rolidium_text::family("sans")
            .map_err(|e| e.to_string())?
            .face(bold);
        let font = skrifa::FontRef::new(data).map_err(|e| format!("the font of the report: {e}"))?;
        let m = font.metrics(Size::unscaled(), LocationRef::default());
        let scale = 1000.0 / f32::from(m.units_per_em.max(1));
        let b = m.bounds.unwrap_or_default();
        Ok(FontFace {
            data,
            name: if bold {
                "LiberationSans-Bold"
            } else {
                "LiberationSans"
            },
            bold,
            ascent: m.ascent * scale,
            descent: m.descent * scale,
            cap_height: m.cap_height.unwrap_or(m.ascent) * scale,
            bbox: [b.x_min * scale, b.y_min * scale, b.x_max * scale, b.y_max * scale],
            seen: Default::default(),
        })
    }

    /// The glyph of a character and its width in thousandths of the size of the letters. A character that the font does not have is drawn as a question mark.
    fn glyph_and_width(&self, c: char) -> (u16, f32) {
        use skrifa::instance::{LocationRef, Size};
        use skrifa::MetadataProvider;
        if let Some(v) = self.seen.borrow().get(&c) {
            return *v;
        }
        let v = skrifa::FontRef::new(self.data).map_or((0, 0.0), |font| {
            let map = font.charmap();
            let gid = map.map(c).or_else(|| map.map('?')).unwrap_or_default();
            let metrics = font.glyph_metrics(Size::unscaled(), LocationRef::default());
            let upem = f32::from(
                font.metrics(Size::unscaled(), LocationRef::default())
                    .units_per_em
                    .max(1),
            );
            (
                gid.to_u32() as u16,
                metrics.advance_width(gid).unwrap_or(0.0) * 1000.0 / upem,
            )
        });
        self.seen.borrow_mut().insert(c, v);
        v
    }

    fn glyph(&self, c: char) -> u16 {
        self.glyph_and_width(c).0
    }

    fn width(&self, text: &str, size: f32) -> f32 {
        text.chars().map(|c| self.glyph_and_width(c).1).sum::<f32>() * size / 1000.0
    }
}

#[derive(Clone)]
enum Op {
    Text {
        x: f32,
        y: f32,
        size: f32,
        bold: bool,
        color: [f32; 3],
        text: String,
    },
    Rect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        fill: Option<[f32; 3]>,
        stroke: Option<[f32; 3]>,
    },
    Line {
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        color: [f32; 3],
    },
    Image {
        index: usize,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
    },
    /// A ring: a circle that is only stroked.
    Ring {
        cx: f32,
        cy: f32,
        r: f32,
        color: [f32; 3],
        width: f32,
    },
    /// The yellow mark of a place that is left out: a triangle that stands on its base, `size` high.
    Warning { cx: f32, cy: f32, size: f32 },
}

const BLACK: [f32; 3] = [0.1, 0.1, 0.12];
const GREY: [f32; 3] = [0.42, 0.42, 0.46];
const RULE: [f32; 3] = [0.8, 0.8, 0.83];

fn tone_color(t: Tone) -> [f32; 3] {
    match t {
        Tone::Good => [0.10, 0.50, 0.18],
        Tone::Warn => [0.72, 0.43, 0.0],
        Tone::Bad => [0.78, 0.13, 0.10],
        Tone::Plain => BLACK,
    }
}

/// The pages of the report as they are being laid out: the cursor goes down the page, and a block that does not fit starts a new one.
struct Layout<'a> {
    fonts: &'a [FontFace; 2],
    pages: Vec<Vec<Op>>,
    /// The distance of the cursor from the top of the page.
    y: f32,
}

impl Layout<'_> {
    fn font(&self, bold: bool) -> &FontFace {
        &self.fonts[usize::from(bold)]
    }

    fn page(&mut self) -> &mut Vec<Op> {
        self.pages.last_mut().expect("a page")
    }

    fn new_page(&mut self) {
        self.pages.push(Vec::new());
        self.y = TOP;
    }

    /// Room for a block of this height (on the next page when it does not fit here).
    fn need(&mut self, h: f32) {
        if self.y + h > PAGE_H - BOTTOM {
            self.new_page();
        }
    }

    fn gap(&mut self, h: f32) {
        self.y += h;
    }

    /// The lines of `text` in a column of the width `w`.
    fn wrap(&self, text: &str, size: f32, bold: bool, w: f32) -> Vec<String> {
        let f = self.font(bold);
        let mut lines = Vec::new();
        for paragraph in text.split('\n') {
            let mut line = String::new();
            for word in paragraph.split_whitespace() {
                let candidate = if line.is_empty() {
                    word.to_string()
                } else {
                    format!("{line} {word}")
                };
                if f.width(&candidate, size) <= w || line.is_empty() {
                    line = candidate;
                } else {
                    lines.push(std::mem::take(&mut line));
                    line = word.to_string();
                }
                // a word that is wider than the column is cut
                while f.width(&line, size) > w && line.chars().count() > 1 {
                    let mut cut = String::new();
                    for c in line.chars() {
                        if f.width(&format!("{cut}{c}"), size) > w && !cut.is_empty() {
                            break;
                        }
                        cut.push(c);
                    }
                    let rest: String = line.chars().skip(cut.chars().count()).collect();
                    lines.push(cut);
                    line = rest;
                }
            }
            lines.push(line);
        }
        lines
    }

    /// A line of text with its baseline `size` below the cursor at `x` (the cursor does not move).
    fn put(&mut self, x: f32, text: &str, size: f32, bold: bool, color: [f32; 3]) {
        let y = PAGE_H - self.y - size;
        self.page().push(Op::Text {
            x,
            y,
            size,
            bold,
            color,
            text: text.to_string(),
        });
    }

    /// A paragraph in a column from `x` of the width `w`; the cursor goes below it.
    fn paragraph(&mut self, x: f32, w: f32, text: &str, size: f32, bold: bool, color: [f32; 3]) {
        let lead = size * 1.32;
        for line in self.wrap(text, size, bold, w) {
            self.need(lead);
            self.put(x, &line, size, bold, color);
            self.y += lead;
        }
    }

    /// The height of a paragraph (see `paragraph`).
    fn paragraph_height(&self, w: f32, text: &str, size: f32) -> f32 {
        self.wrap(text, size, false, w).len() as f32 * size * 1.32
    }

    /// The height of a list (see `bullets`).
    fn bullets_height(&self, items: &[String]) -> f32 {
        let size = 9.4;
        items
            .iter()
            .map(|it| {
                self.wrap(it, size, false, PAGE_W - LEFT - RIGHT - 12.0).len() as f32 * size * 1.32 + 2.0
            })
            .sum()
    }

    /// A heading whose section (`body` high) is kept on one page with it: when the two do not fit in the rest of this page they go to the next one together (a section
    /// longer than a page starts where it is). No page ends with a heading, and no page holds only the last lines of a section.
    fn heading_with(&mut self, text: &str, body: f32) {
        const HEAD: f32 = 33.0;
        if HEAD + body <= PAGE_H - BOTTOM - TOP {
            self.need(HEAD + body);
        }
        self.heading(text);
    }

    fn heading(&mut self, text: &str) {
        self.need(44.0);
        self.gap(10.0);
        self.put(LEFT, text, 12.5, true, BLACK);
        self.y += 17.0;
        let y = PAGE_H - self.y;
        self.page().push(Op::Line {
            x0: LEFT,
            y0: y,
            x1: PAGE_W - RIGHT,
            y1: y,
            color: RULE,
        });
        self.gap(6.0);
    }

    /// Rows of a name and its value: the names in a column of the width `label_w`, the values wrapped next to them.
    fn pairs(&mut self, rows: &[(String, String, Tone)], label_w: f32, strong: usize) {
        let size = 9.6;
        let lead = size * 1.32;
        let w = PAGE_W - LEFT - RIGHT - label_w;
        for (i, (k, v, tone)) in rows.iter().enumerate() {
            let bold = i < strong;
            let lines = self.wrap(v, size, bold, w);
            let labels = self.wrap(k, size, false, label_w - 8.0);
            self.need(lead * lines.len().max(labels.len()) as f32 + 2.0);
            let y0 = self.y;
            for (n, l) in labels.iter().enumerate() {
                self.y = y0 + lead * n as f32;
                self.put(LEFT, l, size, false, GREY);
            }
            for (n, l) in lines.iter().enumerate() {
                self.y = y0 + lead * n as f32;
                self.put(LEFT + label_w, l, size, bold, tone_color(*tone));
            }
            self.y = y0 + lead * lines.len().max(labels.len()) as f32 + 2.0;
        }
    }

    fn bullets(&mut self, items: &[String]) {
        let size = 9.4;
        let lead = size * 1.32;
        for it in items {
            let lines = self.wrap(it, size, false, PAGE_W - LEFT - RIGHT - 12.0);
            self.need(lead * lines.len() as f32 + 2.0);
            self.put(LEFT, "\u{2022}", size, false, GREY);
            for l in lines {
                self.put(LEFT + 12.0, &l, size, false, BLACK);
                self.y += lead;
            }
            self.y += 2.0;
        }
    }
}

/// The scale of the colours and the marks over a picture that lies at (`x`, `y`) with the size `w` x `h` (the corner at the bottom left, as the PDF counts).
fn picture_overlay(lay: &mut Layout, o: &Overlay, x: f32, y: f32, w: f32, h: f32) {
    let size = 6.6;
    let ink = [0.12, 0.12, 0.14];
    // the scale: a bar of the colours at the right edge, its numbers on its left, its name above it
    let (bar_w, bar_h) = (8.0, h * 0.52);
    let bx = x + w - bar_w - 8.0;
    let by = y + (h - bar_h) / 2.0 - 4.0;
    let n = o.colors.len().max(1);
    let step = bar_h / n as f32;
    for (i, c) in o.colors.iter().enumerate() {
        lay.page().push(Op::Rect {
            x: bx,
            y: by + bar_h - step * (i as f32 + 1.0),
            w: bar_w,
            // (a little more than a step: no white lines between the steps)
            h: step + 0.4,
            fill: Some(*c),
            stroke: None,
        });
    }
    lay.page().push(Op::Rect {
        x: bx,
        y: by,
        w: bar_w,
        h: bar_h,
        fill: None,
        stroke: Some(ink),
    });
    let text_at = |lay: &mut Layout, right: f32, base: f32, text: &str, bold: bool, color: [f32; 3]| {
        let tw = lay.font(bold).width(text, size);
        lay.page().push(Op::Text {
            x: right - tw,
            y: base,
            size,
            bold,
            color,
            text: text.to_string(),
        });
    };
    for (k, t) in o.ticks.iter().enumerate() {
        let base = by + bar_h * (1.0 - k as f32 / 2.0) - size * 0.36;
        text_at(lay, bx - 3.0, base, t, false, ink);
    }
    text_at(lay, x + w - 8.0, by + bar_h + 5.0, &o.title, true, ink);
    // the marks: a white ring where the safety is smallest, yellow triangles at the places that are left out; a text in a dark box next to the ring and to the first triangle
    let mut boxes: Vec<[f32; 4]> = Vec::new();
    for m in &o.marks {
        let (cx, cy) = (x + m.x.clamp(0.0, 1.0) * w, y + (1.0 - m.y.clamp(0.0, 1.0)) * h);
        if m.safety {
            lay.page().push(Op::Ring {
                cx,
                cy,
                r: 4.4,
                color: ink,
                width: 2.4,
            });
            lay.page().push(Op::Ring {
                cx,
                cy,
                r: 4.4,
                color: [1.0, 1.0, 1.0],
                width: 1.2,
            });
        } else {
            lay.page().push(Op::Warning { cx, cy, size: 8.0 });
        }
        let Some(text) = &m.text else { continue };
        let tw = lay.font(false).width(text, size);
        let (bw, bh) = (tw + 6.0, size + 4.0);
        // on the right of the mark; on its left when it would leave the picture or reach the scale; lower when another text is there
        let mut tx = cx + 8.0;
        let mut ty = cy - bh / 2.0 + if m.safety { 0.0 } else { -bh - 3.0 };
        if tx + bw > bx - 26.0 {
            tx = cx - 8.0 - bw;
            if tx < x + 2.0 {
                // no room on either side: above the mark (below it for a yellow one), so that the mark itself stays seen
                tx = (cx - bw / 2.0).clamp(x + 2.0, (bx - 28.0 - bw).max(x + 2.0));
                ty = if m.safety { cy + 8.0 } else { cy - 8.0 - bh };
            }
        }
        ty = ty.clamp(y + 2.0, y + h - bh - 2.0);
        for _ in 0..6 {
            let hit = boxes
                .iter()
                .any(|b| tx < b[0] + b[2] && b[0] < tx + bw && ty < b[1] + b[3] && b[1] < ty + bh);
            if !hit {
                break;
            }
            ty = (ty - bh - 1.5).max(y + 2.0);
        }
        boxes.push([tx, ty, bw, bh]);
        lay.page().push(Op::Rect {
            x: tx,
            y: ty,
            w: bw,
            h: bh,
            fill: Some([0.13, 0.13, 0.16]),
            stroke: None,
        });
        lay.page().push(Op::Text {
            x: tx + 3.0,
            y: ty + 2.0 + size * 0.2,
            size,
            bold: false,
            color: if m.safety {
                [1.0, 1.0, 1.0]
            } else {
                [1.0, 0.88, 0.45]
            },
            text: text.clone(),
        });
    }
}

/// The report as the bytes of a PDF file.
/// The pages of the report, the pictures `scale` times their full size (1: the width of the page).
fn lay_out<'a>(r: &Report, fonts: &'a [FontFace; 2], scale: f32) -> Layout<'a> {
    let mut lay = Layout {
        fonts,
        pages: Vec::new(),
        y: TOP,
    };
    lay.new_page();
    let usable = PAGE_W - LEFT - RIGHT;

    // the head
    lay.put(LEFT, &r.title, 19.0, true, BLACK);
    lay.y += 27.0;
    let head: Vec<String> = r.head.iter().map(|(k, v)| format!("{k}: {v}")).collect();
    lay.paragraph(LEFT, usable, &head.join("   \u{b7}   "), 9.0, false, GREY);
    lay.gap(6.0);
    // the warning, in a frame
    {
        let size = 9.0;
        let lines = lay.wrap(&r.disclaimer, size, false, usable - 16.0);
        let h = lines.len() as f32 * size * 1.32 + 10.0;
        let top = lay.y;
        let y = PAGE_H - top - h;
        lay.page().push(Op::Rect {
            x: LEFT,
            y,
            w: usable,
            h,
            fill: Some([1.0, 0.965, 0.86]),
            stroke: Some([0.85, 0.62, 0.1]),
        });
        lay.y = top + 5.0;
        for l in lines {
            lay.put(LEFT + 8.0, &l, size, false, [0.36, 0.25, 0.0]);
            lay.y += size * 1.32;
        }
        lay.y = top + h + 8.0;
    }
    // the pictures, in one row (three at most; more go to the next row)
    for (row, chunk) in r.pictures.chunks(3).enumerate() {
        let n = chunk.len() as f32;
        let gap = 10.0;
        let w = (usable - gap * (n - 1.0)) / n * scale;
        let size = 7.8;
        let heights: Vec<f32> = chunk
            .iter()
            .map(|p| w * p.height as f32 / p.width.max(1) as f32)
            .collect();
        let captions: Vec<Vec<String>> = chunk
            .iter()
            .map(|p| lay.wrap(&p.caption, size, false, w))
            .collect();
        let h = heights.iter().cloned().fold(0.0f32, f32::max);
        let cap_h = captions.iter().map(Vec::len).max().unwrap_or(0) as f32 * size * 1.3;
        lay.need(h + cap_h + 8.0);
        let top = lay.y;
        // (smaller pictures stand in the middle)
        let off = (usable - (w * n + gap * (n - 1.0))) / 2.0;
        for (k, p) in chunk.iter().enumerate() {
            let x = LEFT + off + (w + gap) * k as f32;
            let ph = heights[k];
            let y = PAGE_H - top - ph;
            lay.page().push(Op::Image {
                index: row * 3 + k,
                x,
                y,
                w,
                h: ph,
            });
            if let Some(o) = &p.overlay {
                picture_overlay(&mut lay, o, x, y, w, ph);
            }
            lay.page().push(Op::Rect {
                x,
                y,
                w,
                h: ph,
                fill: None,
                stroke: Some(RULE),
            });
            lay.y = top + h + 3.0;
            for l in &captions[k] {
                lay.put(x, l, size, false, GREY);
                lay.y += size * 1.3;
            }
        }
        lay.y = top + h + cap_h + 8.0;
    }
    // the setup
    lay.heading(&r.setup_title);
    let setup: Vec<(String, String, Tone)> = r
        .setup
        .iter()
        .map(|(k, v)| (k.clone(), v.clone(), Tone::Plain))
        .collect();
    lay.pairs(&setup, 118.0, 0);
    // the result: the verdict large and coloured, the rows, the notes
    lay.heading(&r.result_title);
    lay.need(40.0);
    lay.put(LEFT, &r.headline, 16.0, true, tone_color(r.tone));
    lay.y += 21.0;
    lay.paragraph(LEFT, usable, &r.state_line, 9.6, false, BLACK);
    lay.gap(5.0);
    lay.pairs(&r.rows, 178.0, 1);
    if !r.notes.is_empty() {
        lay.gap(4.0);
        // the notes stay together with their title when they fit on a page
        let h = 15.0 + lay.bullets_height(&r.notes);
        lay.need(if h <= PAGE_H - TOP - BOTTOM { h } else { 30.0 });
        lay.put(LEFT, &r.notes_title, 10.2, true, BLACK);
        lay.y += 15.0;
        lay.bullets(&r.notes);
    }
    // the meshes (the table and the line about the settling kept together with their heading)
    {
        let lead = 9.2 * 1.45;
        let mut h = lead * (1 + r.meshes.len()) as f32 + 2.0;
        if !r.settling.is_empty() {
            h += 4.0 + lay.paragraph_height(usable, &r.settling, 9.2);
        }
        lay.heading_with(&r.meshes_title, h);
    }
    {
        let cols = r.mesh_head.len().max(1);
        let w = usable / cols as f32;
        let size = 9.2;
        let lead = size * 1.45;
        let row = |lay: &mut Layout, cells: &[String], bold: bool| {
            lay.need(lead);
            for (k, c) in cells.iter().enumerate() {
                // numbers end at the right edge of their column
                let x = LEFT + w * (k as f32 + 1.0) - 8.0 - lay.font(bold).width(c, size);
                lay.put(x, c, size, bold, if bold { GREY } else { BLACK });
            }
            lay.y += lead;
        };
        row(&mut lay, &r.mesh_head, true);
        let y = PAGE_H - lay.y + 2.0;
        lay.page().push(Op::Line {
            x0: LEFT,
            y0: y,
            x1: PAGE_W - RIGHT,
            y1: y,
            color: RULE,
        });
        lay.gap(2.0);
        for m in &r.meshes {
            row(&mut lay, m, false);
        }
    }
    if !r.settling.is_empty() {
        lay.gap(4.0);
        lay.paragraph(LEFT, usable, &r.settling, 9.2, false, GREY);
    }
    if !r.left_out.is_empty() {
        let h = lay.bullets_height(&r.left_out);
        lay.heading_with(&r.left_out_title, h);
        lay.bullets(&r.left_out);
    }
    if !r.gauges.is_empty() {
        let h = lay.bullets_height(&r.gauges);
        lay.heading_with(&r.gauges_title, h);
        lay.bullets(&r.gauges);
    }
    lay
}

/// The pages of the report. A last page with only a few lines is not made: the pictures get as much smaller as it takes to bring those lines back to
/// the page before (at most to two thirds of their size).
fn layout<'a>(r: &Report, fonts: &'a [FontFace; 2]) -> Layout<'a> {
    let lay = lay_out(r, fonts, 1.0);
    if r.pictures.is_empty() || lay.pages.len() < 2 || lay.y - TOP >= 0.2 * (PAGE_H - TOP - BOTTOM) {
        return lay;
    }
    // the largest size of the pictures that saves the last page (found by halving)
    let pages = lay.pages.len();
    let smallest = lay_out(r, fonts, 0.66);
    if smallest.pages.len() >= pages {
        return lay;
    }
    let (mut lo, mut hi, mut best) = (0.66f32, 1.0f32, smallest);
    for _ in 0..10 {
        let mid = 0.5 * (lo + hi);
        let t = lay_out(r, fonts, mid);
        if t.pages.len() < pages {
            lo = mid;
            best = t;
        } else {
            hi = mid;
        }
    }
    best
}

pub fn pdf(r: &Report, say: Say) -> Result<Vec<u8>, String> {
    use pdf_writer::types::{CidFontType, FontFlags, SystemInfo, UnicodeCmap};
    use pdf_writer::{Content, Filter, Finish, Name, Pdf, Rect, Ref, Str, TextStr};
    let fonts = [FontFace::new(false)?, FontFace::new(true)?];
    let mut lay = layout(r, &fonts);
    // the foot of every page
    let pages = lay.pages.len();
    for (i, page) in lay.pages.iter_mut().enumerate() {
        let text = format!(
            "{}   \u{b7}   {}",
            r.footer,
            say(PAGE, &[(i + 1).to_string(), pages.to_string()])
        );
        page.push(Op::Line {
            x0: LEFT,
            y0: BOTTOM - 12.0,
            x1: PAGE_W - RIGHT,
            y1: BOTTOM - 12.0,
            color: RULE,
        });
        page.push(Op::Text {
            x: LEFT,
            y: BOTTOM - 24.0,
            size: 7.8,
            bold: false,
            color: GREY,
            text,
        });
    }
    let pages_ops = lay.pages;

    // the glyphs that are used, with new numbers from zero (what the file of the font in the PDF holds)
    let mut remap = [subsetter::GlyphRemapper::new(), subsetter::GlyphRemapper::new()];
    let mut chars: [std::collections::BTreeMap<u16, char>; 2] = Default::default();
    for page in &pages_ops {
        for op in page {
            if let Op::Text { bold, text, .. } = op {
                let k = usize::from(*bold);
                for c in text.chars() {
                    let g = fonts[k].glyph(c);
                    let new = remap[k].remap(g);
                    chars[k].entry(new).or_insert(c);
                }
            }
        }
    }

    let mut next = 1;
    let mut id = || {
        let r = Ref::new(next);
        next += 1;
        r
    };
    let deflate = |data: &[u8]| -> Vec<u8> {
        use std::io::Write;
        let mut e = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        let _ = e.write_all(data);
        e.finish().unwrap_or_default()
    };
    let mut pdf = Pdf::new();
    let (catalog, tree, info) = (id(), id(), id());
    let page_ids: Vec<Ref> = pages_ops.iter().map(|_| id()).collect();
    let content_ids: Vec<Ref> = pages_ops.iter().map(|_| id()).collect();
    let font_ids = [id(), id()];
    let image_ids: Vec<Ref> = r.pictures.iter().map(|_| id()).collect();
    pdf.catalog(catalog).pages(tree);
    pdf.pages(tree)
        .kids(page_ids.iter().copied())
        .count(page_ids.len() as i32);
    pdf.document_info(info)
        .title(TextStr(&r.title))
        .creator(TextStr("Rolidium"))
        .producer(TextStr("Rolidium"));

    // the fonts
    for k in 0..2 {
        let f = &fonts[k];
        let (cid, descriptor, file, cmap_id) = (id(), id(), id(), id());
        let data =
            subsetter::subset(f.data, 0, &remap[k]).map_err(|e| format!("the font of the report: {e}"))?;
        // (six letters that tell this part of the font from the whole one)
        let tag: String = {
            let mut h = 0xcbf2_9ce4_8422_2325u64;
            for b in &data {
                h = (h ^ u64::from(*b)).wrapping_mul(0x0000_0100_0000_01b3);
            }
            (0..6)
                .map(|i| (b'A' + ((h >> (i * 5)) % 26) as u8) as char)
                .collect()
        };
        let base = format!("{tag}+{}", f.name);
        pdf.type0_font(font_ids[k])
            .base_font(Name(base.as_bytes()))
            .encoding_predefined(Name(b"Identity-H"))
            .descendant_font(cid)
            .to_unicode(cmap_id);
        let system = SystemInfo {
            registry: Str(b"Adobe"),
            ordering: Str(b"Identity"),
            supplement: 0,
        };
        // the widths of the glyphs of the part of the font, in their new order
        let by_glyph: std::collections::HashMap<u16, f32> = f.seen.borrow().values().copied().collect();
        let widths: Vec<f32> = remap[k]
            .remapped_gids()
            .map(|old| by_glyph.get(&old).copied().unwrap_or(0.0))
            .collect();
        let mut c = pdf.cid_font(cid);
        c.subtype(CidFontType::Type2)
            .base_font(Name(base.as_bytes()))
            .system_info(system)
            .font_descriptor(descriptor)
            .default_width(0.0)
            .cid_to_gid_map_predefined(Name(b"Identity"));
        c.widths().consecutive(0, widths.iter().copied());
        c.finish();
        pdf.font_descriptor(descriptor)
            .name(Name(base.as_bytes()))
            .flags(FontFlags::NON_SYMBOLIC)
            .bbox(Rect::new(f.bbox[0], f.bbox[1], f.bbox[2], f.bbox[3]))
            .italic_angle(0.0)
            .ascent(f.ascent)
            .descent(f.descent)
            .cap_height(f.cap_height)
            .stem_v(if f.bold { 140.0 } else { 88.0 })
            .font_file2(file);
        let packed = deflate(&data);
        pdf.stream(file, &packed).filter(Filter::FlateDecode);
        // the characters of the glyphs (for searching and copying the text of the report)
        let mut cmap = UnicodeCmap::new(Name(b"Custom"), system);
        for (g, ch) in &chars[k] {
            cmap.pair(*g, *ch);
        }
        pdf.cmap(cmap_id, cmap.finish().as_slice());
    }
    // the pictures: the colours without the alpha, packed
    for (p, image_id) in r.pictures.iter().zip(&image_ids) {
        let rgb: Vec<u8> = p
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|c| [c[0], c[1], c[2]])
            .collect();
        if rgb.len() != (p.width * p.height * 3) as usize {
            return Err("a picture of the report has the wrong size".into());
        }
        let packed = deflate(&rgb);
        let mut image = pdf.image_xobject(*image_id, &packed);
        image.filter(Filter::FlateDecode);
        image.width(p.width as i32);
        image.height(p.height as i32);
        image.color_space().device_rgb();
        image.bits_per_component(8);
        image.finish();
    }
    // the pages
    for (n, ops) in pages_ops.iter().enumerate() {
        let mut page = pdf.page(page_ids[n]);
        page.media_box(Rect::new(0.0, 0.0, PAGE_W, PAGE_H));
        page.parent(tree);
        page.contents(content_ids[n]);
        {
            let mut res = page.resources();
            let mut f = res.fonts();
            f.pair(Name(b"F1"), font_ids[0]);
            f.pair(Name(b"F2"), font_ids[1]);
            f.finish();
            let mut x = res.x_objects();
            for (k, image_id) in image_ids.iter().enumerate() {
                x.pair(Name(format!("Im{k}").as_bytes()), *image_id);
            }
        }
        page.finish();
        let mut c = Content::new();
        for op in ops {
            match op {
                Op::Text {
                    x,
                    y,
                    size,
                    bold,
                    color,
                    text,
                } => {
                    let k = usize::from(*bold);
                    let mut bytes = Vec::with_capacity(text.len() * 2);
                    for ch in text.chars() {
                        let g = remap[k].get(fonts[k].glyph(ch)).unwrap_or(0);
                        bytes.extend(g.to_be_bytes());
                    }
                    c.set_fill_rgb(color[0], color[1], color[2]);
                    c.begin_text();
                    c.set_font(if *bold { Name(b"F2") } else { Name(b"F1") }, *size);
                    c.next_line(*x, *y);
                    c.show(Str(&bytes));
                    c.end_text();
                }
                Op::Rect {
                    x,
                    y,
                    w,
                    h,
                    fill,
                    stroke,
                } => {
                    if let Some(f) = fill {
                        c.set_fill_rgb(f[0], f[1], f[2]);
                        c.rect(*x, *y, *w, *h);
                        c.fill_nonzero();
                    }
                    if let Some(s) = stroke {
                        c.set_stroke_rgb(s[0], s[1], s[2]);
                        c.set_line_width(0.7);
                        c.rect(*x, *y, *w, *h);
                        c.stroke();
                    }
                }
                Op::Line {
                    x0,
                    y0,
                    x1,
                    y1,
                    color,
                } => {
                    c.set_stroke_rgb(color[0], color[1], color[2]);
                    c.set_line_width(0.6);
                    c.move_to(*x0, *y0);
                    c.line_to(*x1, *y1);
                    c.stroke();
                }
                Op::Image { index, x, y, w, h } => {
                    c.save_state();
                    c.transform([*w, 0.0, 0.0, *h, *x, *y]);
                    c.x_object(Name(format!("Im{index}").as_bytes()));
                    c.restore_state();
                }
                Op::Ring {
                    cx,
                    cy,
                    r,
                    color,
                    width,
                } => {
                    // a circle of four curves (the control points at 0.5523 of the radius)
                    let k = 0.552_284_8 * r;
                    c.set_stroke_rgb(color[0], color[1], color[2]);
                    c.set_line_width(*width);
                    c.move_to(cx + r, *cy);
                    c.cubic_to(cx + r, cy + k, cx + k, cy + r, *cx, cy + r);
                    c.cubic_to(cx - k, cy + r, cx - r, cy + k, cx - r, *cy);
                    c.cubic_to(cx - r, cy - k, cx - k, cy - r, *cx, cy - r);
                    c.cubic_to(cx + k, cy - r, cx + r, cy - k, cx + r, *cy);
                    c.close_and_stroke();
                }
                Op::Warning { cx, cy, size } => {
                    let half = size * 0.58;
                    c.set_fill_rgb(1.0, 0.84, 0.16);
                    c.set_stroke_rgb(0.16, 0.12, 0.0);
                    c.set_line_width(0.7);
                    c.move_to(*cx, cy + size * 0.62);
                    c.line_to(cx + half, cy - size * 0.38);
                    c.line_to(cx - half, cy - size * 0.38);
                    c.close_path();
                    c.fill_nonzero_and_stroke();
                }
            }
        }
        let packed = deflate(c.finish().as_slice());
        pdf.stream(content_ids[n], &packed).filter(Filter::FlateDecode);
    }
    Ok(pdf.finish())
}

#[cfg(test)]
mod edge_tests {
    use super::*;

    #[test]
    fn a_force_on_a_round_closed_edge_is_told_by_its_centre_and_diameter() {
        let say: Say = &crate::summary::english;
        // a circle of diameter 20 about (10, 0, 200) in the plane z = 200, points unevenly spaced, closed
        let mut curve: Vec<[f64; 3]> = (0..=40)
            .map(|k| {
                let t = std::f64::consts::TAU * (k as f64 / 40.0).powf(1.3);
                [10.0 + 10.0 * t.cos(), 10.0 * t.sin(), 200.0]
            })
            .collect();
        *curve.last_mut().unwrap() = curve[0];
        let t = edge_load_text(&curve, [0.0, 0.0, -100.0], 0.0, say);
        assert_eq!(t, "force 100 N on the round edge with the centre (10.0, 0.0, 200.0) mm and the diameter 20 mm, direction (0, 0, -1)", "{t}");
        assert!(!t.contains("from (10.0, 0.0, 200.0) to (10.0, 0.0, 200.0)"));
        // a closed edge that is not round: a point of it and its length
        let square = [
            [0.0, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            [10.0, 10.0, 0.0],
            [0.0, 10.0, 0.0],
            [0.0, 0.0, 0.0],
        ];
        let t = edge_load_text(&square, [0.0, 0.0, -100.0], 2.0, say);
        assert!(
            t.starts_with("force 100 N on the closed edge through (0.0, 0.0, 0.0) mm, 40 mm long"),
            "{t}"
        );
        assert!(t.ends_with("spread over a width of 2 mm"), "{t}");
        // an open edge: its two ends, as before
        let t = edge_load_text(
            &[[0.0, 0.0, 0.0], [5.0, 0.0, 0.0], [10.0, 0.0, 0.0]],
            [0.0, 0.0, -100.0],
            0.0,
            say,
        );
        assert!(
            t.contains("on the edge from (0.0, 0.0, 0.0) to (10.0, 0.0, 0.0) mm"),
            "{t}"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(places: usize, height: u32) -> Report {
        let picture = || Picture {
            caption: "a picture".into(),
            width: 400,
            height,
            rgba: vec![200; 400 * height as usize * 4],
            overlay: None,
            labelled: None,
        };
        let rows = |n: usize, what: &str| {
            (0..n)
                .map(|k| (format!("{what} {k}"), format!("the value of {what} {k}")))
                .collect::<Vec<_>>()
        };
        Report {
            title: "Strength analysis".into(),
            head: rows(4, "head"),
            disclaimer: "Experimental feature.".into(),
            // one picture the width of the page (it can give room to a few lines)
            pictures: vec![picture()],
            setup_title: "Setup".into(),
            setup: rows(8, "setup"),
            result_title: "Result".into(),
            headline: "The part holds".into(),
            state_line: "Nothing yields.".into(),
            tone: Tone::Good,
            rows: rows(8, "row")
                .into_iter()
                .map(|(a, b)| (a, b, Tone::Plain))
                .collect(),
            notes_title: "Notes".into(),
            notes: (0..3)
                .map(|k| format!("note {k} with some words to fill a line or two of the page of the report"))
                .collect(),
            meshes_title: "Meshes".into(),
            mesh_head: vec!["mesh".into(), "elements".into()],
            meshes: (0..3).map(|k| vec![k.to_string(), "1000".into()]).collect(),
            settling: "The last two meshes differ by 1 %.".into(),
            left_out_title: "Places where the stress is not believed".into(),
            left_out: (0..places)
                .map(|k| format!("place-{k} at (1, 2, 3) mm"))
                .collect(),
            gauges_title: "Strain gauges".into(),
            gauges: Vec::new(),
            footer: "Rolidium".into(),
        }
    }

    /// The page of the first text that starts with `start`.
    fn page_of(lay: &Layout, start: &str) -> Option<usize> {
        lay.pages.iter().position(|p| {
            p.iter()
                .any(|op| matches!(op, Op::Text { text, .. } if text.starts_with(start)))
        })
    }

    #[test]
    fn the_last_section_stays_together_and_no_page_holds_only_a_few_lines() {
        let fonts = [FontFace::new(false).unwrap(), FontFace::new(true).unwrap()];
        let mut shrunk = 0;
        for height in (60..=300).step_by(16) {
            for places in 0..12 {
                let r = sample(places, height);
                let full = lay_out(&r, &fonts, 1.0);
                let lay = layout(&r, &fonts);
                assert!(lay.pages.len() <= full.pages.len());
                if places > 0 {
                    // the heading of the last section and every place of it on one page
                    let head = page_of(&lay, "Places where").unwrap();
                    for k in 0..places {
                        assert_eq!(
                            page_of(&lay, &format!("place-{k} ")),
                            Some(head),
                            "{places} places: place {k} is not on the page of the heading"
                        );
                    }
                }
                if full.pages.len() > lay.pages.len() {
                    shrunk += 1;
                }
                // a last page of a few lines is left only when the picture would have to get smaller than two thirds
                let tiny = lay.pages.len() >= 2 && lay.y - TOP < 0.2 * (PAGE_H - TOP - BOTTOM);
                if tiny {
                    assert!(
                        lay_out(&r, &fonts, 0.66).pages.len() >= lay.pages.len(),
                        "picture {height}, {places} places: a last page of {:.0} pt",
                        lay.y - TOP
                    );
                }
            }
        }
        assert!(shrunk > 0, "some reports were brought back to one page");
        let bytes = pdf(&sample(12, 200), &crate::summary::english).unwrap();
        assert!(bytes.starts_with(b"%PDF"));
    }

    #[test]
    fn dates_and_lists_read_well() {
        assert_eq!(date_text(0), "1970-01-01 00:00 UTC");
        assert_eq!(date_text(1_796_649_900), "2026-12-07 13:25 UTC");
        assert_eq!(date_text(951_782_400), "2000-02-29 00:00 UTC");
        assert_eq!(face_list(&[5, 3, 9, 10, 11, 12, 1, 2]), "1-3, 5, 9-12");
        assert_eq!(short(100.0), "100");
        assert_eq!(short(0.330), "0.33");
        assert_eq!(short(-0.0), "0");
    }
}

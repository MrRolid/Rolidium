// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The MCP (Model Context Protocol) server behind `rolidium-mcp`: lets an AI client build and inspect a model without a
//! window. It speaks JSON-RPC 2.0 over standard input and output, one message per line, in both the revision with the
//! `initialize` handshake (2025-11-25 and older) and the one with `server/discover` and per-request `_meta`
//! (2026-07-28). The tools come from the table in [`crate::spec`], the same table that defines the script language, and
//! a tool call is carried out by the very same [`Runner::run_line`] that runs scripts.
//!
//! Safety: files are read and written only under the directory given with `--root`; there is no network access and no
//! command is ever run; every call has a time limit that uses the cancellable calculation of the kernel.

use crate::spec::{self, Cmd, Exec};
use crate::{describe, soft, Runner};
use glam::Vec3;
use rolidium_render::{Camera, StandardView};
use serde_json::{json, Map, Value};
use std::io::{BufRead, Write};
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

/// Revisions of the protocol this server answers, newest first.
pub const SUPPORTED_VERSIONS: &[&str] = &[
    "2026-07-28",
    "2025-11-25",
    "2025-06-18",
    "2025-03-26",
    "2024-11-05",
];
const META_VERSION: &str = "io.modelcontextprotocol/protocolVersion";
/// The longest message line accepted.
pub const MAX_LINE: usize = 8 * 1024 * 1024;
/// The biggest file the server opens or imports.
const MAX_FILE_BYTES: u64 = 200 * 1024 * 1024;

const INSTRUCTIONS: &str = "Rolidium is a direct-modelling CAD program. Units are millimetres and degrees; Z is up. \
Typical flow: start_sketch on a plane (xy, xz, yz) or a face, draw closed shapes (sketch_rectangle, sketch_circle, sketch_line, sketch_arc), \
pull_region to give them thickness (mode cut makes holes and pockets), then round_edges / chamfer_edges / combine_bodies, \
and save_document / export_stl. Body numbers (from 1) do not change when another body is deleted; every call that changes the model answers with the bodies it made, changed or deleted, so call describe_model only when you need numbers \
(it is short; with body=N it lists the faces and edges, ids from 0, of that body) and select_geometry to find faces or edges by a query. Many things go in one call: bodies=[...] for move, colour and visibility, \
renames, numbers for delete, faces for the colour of faces and for a pull, regions for a pull of several regions of a sketch, add_hole for holes at many points, sketch_spline for a smooth curve, check_collisions to find overlaps. \
render_view looks at the result (it returns a picture). A failing call leaves the model unchanged and explains what to try instead.";

/// What a tool call returns.
pub struct ToolOutput {
    pub text: String,
    /// A PNG picture, if the tool made one.
    pub image: Option<Vec<u8>>,
    pub is_error: bool,
}

/// How many changed bodies an answer lists at most.
const MAX_CHANGE_ROWS: usize = 12;

/// The bodies of the document at one moment, to tell afterwards what a call changed.
pub struct Snapshot {
    bodies: Vec<SnapBody>,
}

struct SnapBody {
    id: u64,
    name: String,
    color: [f32; 3],
    visible: bool,
    solid: rolidium_kernel::Solid,
    faces: Vec<(u32, [f32; 3])>,
}

/// What the window shows besides the model (the live window gives it to the thread that draws `render_view`, so that the picture has the same section and X-ray).
#[derive(Clone, Default, Debug)]
pub struct ViewState {
    /// The section plane (`n . p + d`, the side where this is negative is cut away).
    pub section: Option<[f32; 4]>,
    pub xray: bool,
    pub xray_bodies: Vec<rolidium_doc::BodyId>,
    /// 0 solid .. 1 invisible.
    pub xray_transparency: f32,
}

pub struct Server {
    pub runner: Runner,
    root: Option<PathBuf>,
    timeout: Duration,
    /// The live window that does the work (`rolidium mcp --live`): every tool call goes there and the document is the one in the window.
    pub live: Option<crate::live::LiveClient>,
    /// `--live` was given: the connection is made at the first tool call (so that the client gets the answer to its first messages at once, also while the window starts).
    pub live_wanted: bool,
    /// The connection that is being made (the window starts, or the person has not yet answered the question "may the agent connect?"): the answer arrives here. While it is
    /// pending no call is carried out: the agent gets "waiting for the permission" at once, so a series of calls is never done in part.
    /// The section and X-ray of the live window (empty without a window).
    pub view: ViewState,
    live_connecting: Option<std::sync::mpsc::Receiver<Result<crate::live::LiveClient, String>>>,
    /// The job that runs in the background (the work of this server is on a thread of its own meanwhile; `job_status` asks, and at its end the server is given back).
    bg: Option<BgJob>,
    /// The answer of the last job that is done and was not asked for yet.
    bg_done: Option<(String, f64, ToolOutput)>,
    /// The time a job in the background may take without reporting a step (an hour; the tests make it short).
    pub job_limit: Duration,
}

/// A tool call that runs in the background (D125).
struct BgJob {
    tool: String,
    started: std::time::Instant,
    rx: std::sync::mpsc::Receiver<(Server, ToolOutput)>,
    /// Which document the job started from (its lineage and its count of changes): a result made from another state than the one that is here at the end is not taken.
    base: (u64, u64),
    /// The time limit of a call in the foreground, given back to the server at the end of the job.
    call_limit: Duration,
}

/// What the kernel says about the operation that runs: how far it is and, from that and the time it took so far, how long it still needs (empty when the operation does not report).
pub fn progress_and_rest(elapsed_s: f64) -> String {
    let f = rolidium_kernel::progress_fraction();
    if !(0.02..=0.999).contains(&f) {
        return String::new();
    }
    let rest = elapsed_s * (1.0 - f) / f;
    format!("; {:.0} % done, about {} left", f * 100.0, human_time(rest))
}

fn human_time(s: f64) -> String {
    if s < 90.0 {
        format!("{s:.0} s")
    } else {
        format!("{:.0} min", s / 60.0)
    }
}

/// The bytes of a base64 text (`None` when it is not one).
pub fn base64_decode(s: &str) -> Option<Vec<u8>> {
    let val = |c: u8| -> Option<u32> {
        match c {
            b'A'..=b'Z' => Some((c - b'A') as u32),
            b'a'..=b'z' => Some((c - b'a') as u32 + 26),
            b'0'..=b'9' => Some((c - b'0') as u32 + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    };
    let bytes: Vec<u8> = s
        .bytes()
        .filter(|c| *c != b'=' && !c.is_ascii_whitespace())
        .collect();
    let mut out = Vec::with_capacity(bytes.len() * 3 / 4);
    for chunk in bytes.chunks(4) {
        let mut n = 0u32;
        for (i, c) in chunk.iter().enumerate() {
            n |= val(*c)? << (18 - 6 * i);
        }
        out.push((n >> 16) as u8);
        if chunk.len() > 2 {
            out.push((n >> 8) as u8);
        }
        if chunk.len() > 3 {
            out.push(n as u8);
        }
    }
    Some(out)
}

pub fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 {
            T[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if c.len() > 2 {
            T[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

fn rpc_error(id: &Value, code: i64, message: &str, data: Option<Value>) -> Value {
    let mut e = json!({"code": code, "message": message});
    if let Some(d) = data {
        e["data"] = d;
    }
    json!({"jsonrpc": "2.0", "id": id, "error": e})
}

/// What to try instead, for the common failures.
pub fn advice(err: &str) -> Option<&'static str> {
    let e = err.to_lowercase();
    let table: &[(&str, &str)] = &[
        ("choose a plane first", "Call start_sketch first (for example on 'xy'), then draw the shapes."),
        ("no current sketch", "Draw a closed shape first: start_sketch, then sketch_rectangle, sketch_circle, sketch_line or sketch_arc."),
        ("no body yet", "Make a body first: pull_region on a closed sketch region, or add_box."),
        ("could not be made cleanly", "A round or chamfer of this size does not fit that edge. Try a smaller value (for example half of it), or select the whole loop of edges."),
        ("radius too large", "That radius does not fit the edge. Try a smaller value."),
        ("does not fit these edges", "A radius or chamfer of this size does not fit those edges. Try a smaller value (for example half of it)."),
        ("do not touch or overlap", "Check the bounding boxes with describe_model and move one body with move_body so that they overlap, then try again."),
        ("do not overlap", "Check the bounding boxes with describe_model and move one body with move_body so that they overlap, then try again."),
        ("unknown face selector", "Use top, bottom, front, back, left, right or #N with a face id from describe_model or select_geometry."),
        ("no planar face facing", "No flat face looks that way. Use describe_model or select_geometry and pass #N with the id of a face."),
        ("there is no body", "Body numbers do not change when another body is deleted and a deleted number is not used again; the message lists the bodies there are (describe_model gives more)."),
        ("there is no curve", "Curve numbers start at 1; add one with add_3d_line or add_helix, and call describe_model to see them."),
        ("there is no sketch", "Sketch numbers start at 1; call describe_model to see them."),
        ("cuts through itself", "Make the profile smaller than the pitch or the bends, or change the path, then try again."),
        ("no such region", "Call list_regions to see the regions of the current sketch; the first one is 0."),
        ("not a number", "Numbers must be plain numbers in mm or degrees."),
        ("unknown command", "Use the tools listed by tools/list."),
        ("not a closed", "The shape must be a closed loop: lines must meet end to end, or use a rectangle or circle."),
    ];
    table.iter().find(|(k, _)| e.contains(k)).map(|(_, v)| *v)
}

impl Server {
    /// `root`: the only directory files are read from and written to (`None`: no file access).
    pub fn new(root: Option<&Path>, timeout: Duration) -> Result<Self, String> {
        let root = match root {
            Some(r) => Some(
                r.canonicalize()
                    .map_err(|e| format!("the root directory {}: {e}", r.display()))?,
            ),
            None => None,
        };
        let mut runner = Runner::new();
        runner.stable_regions = true;
        runner.quiet = true;
        Ok(Server {
            runner,
            root,
            timeout,
            bg: None,
            bg_done: None,
            job_limit: Duration::from_secs(3600),
            live: None,
            live_wanted: false,
            view: ViewState {
                xray_transparency: 0.8,
                ..Default::default()
            },
            live_connecting: None,
        })
    }

    /// The root as text, for the hello of the live channel.
    pub fn root_text(&self) -> Option<String> {
        self.root.as_ref().map(|r| r.to_string_lossy().to_string())
    }

    /// Connects to the window (starting it when it is not running); from now on the window does the work.
    pub fn connect_live(&mut self, wait: Duration) -> Result<(), String> {
        let c = crate::live::LiveClient::connect_or_start(self.root_text().as_deref(), wait)?;
        self.live = Some(c);
        Ok(())
    }

    /// A path from a tool call, checked to lie under the root. Symbolic links are resolved first.
    pub fn resolve_path(&self, p: &str, exts: &[&str]) -> Result<String, String> {
        let root = self
            .root
            .as_ref()
            .ok_or("File access is disabled: start the server with --root <directory>.")?;
        if p.is_empty() || p.contains('\0') || p.contains('"') {
            return Err("the path is not valid".into());
        }
        let given = Path::new(p);
        let joined = if given.is_absolute() {
            given.to_path_buf()
        } else {
            root.join(given)
        };
        let mut norm = PathBuf::new();
        for c in joined.components() {
            match c {
                Component::ParentDir => {
                    if !norm.pop() {
                        return Err(format!("the path '{p}' is outside the root directory"));
                    }
                }
                Component::CurDir => {}
                c => norm.push(c),
            }
        }
        // resolve links through the deepest part that exists
        let mut existing = norm.clone();
        let mut tail: Vec<std::ffi::OsString> = Vec::new();
        while !existing.exists() {
            match existing.file_name() {
                Some(n) => tail.push(n.to_os_string()),
                None => break,
            }
            if !existing.pop() {
                break;
            }
        }
        let mut full = existing
            .canonicalize()
            .map_err(|e| format!("the path '{p}' cannot be used: {e}"))?;
        for t in tail.iter().rev() {
            full.push(t);
        }
        if !full.starts_with(root) {
            return Err(format!(
                "the path '{p}' is outside the root directory ({}); files can only be read and written under it",
                root.display()
            ));
        }
        let ext_ok = full
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| exts.iter().any(|x| x.eq_ignore_ascii_case(e)));
        if !exts.is_empty() && !ext_ok {
            return Err(format!(
                "the file name must end with {}",
                exts.iter()
                    .map(|e| format!(".{e}"))
                    .collect::<Vec<_>>()
                    .join(" or ")
            ));
        }
        Ok(full.to_string_lossy().into_owned())
    }

    fn extensions(cmd: &Cmd) -> &'static [&'static str] {
        match cmd.name {
            "open" | "save" => &["rolidium"],
            "export-stl" => &["stl"],
            "export-step" | "import-step" => &["step", "stp"],
            "render" => &["png"],
            _ => &[],
        }
    }

    /// What the document is now, to compare with after a call.
    pub fn snapshot(&self) -> Snapshot {
        let d = &self.runner.doc;
        Snapshot {
            bodies: d
                .bodies()
                .iter()
                .map(|b| SnapBody {
                    id: b.id,
                    name: b.name.clone(),
                    color: b.color,
                    visible: b.visible,
                    solid: b.solid.clone(),
                    faces: d.face_colors_of(b.id),
                })
                .collect(),
        }
    }

    /// The answer to a call that changed the model (D100): only the bodies that are new, changed or gone (with their stable numbers) and the totals, not the whole list.
    pub fn change_summary(&self, before: &Snapshot) -> String {
        let d = &self.runner.doc;
        let mut rows: Vec<String> = Vec::new();
        let describe = |b: &rolidium_doc::Body, what: &str, geometry: bool| -> String {
            let n = self.runner.body_label(b.id);
            if !geometry {
                return format!("body {n} '{}' {what}", b.name);
            }
            match b.solid.props() {
                Ok(p) => format!(
                    "body {n} '{}' {what} (volume {:.2} mm3, {} faces, box {:.2} {:.2} {:.2} .. {:.2} {:.2} {:.2})",
                    b.name,
                    p.volume,
                    b.solid.face_count(),
                    p.min.x,
                    p.min.y,
                    p.min.z,
                    p.max.x,
                    p.max.y,
                    p.max.z
                ),
                Err(_) => format!("body {n} '{}' {what} (invalid)", b.name),
            }
        };
        for b in d.bodies() {
            match before.bodies.iter().find(|o| o.id == b.id) {
                None => rows.push(describe(b, "new", true)),
                Some(o) => {
                    let geometry = o.solid.shape_id() != b.solid.shape_id();
                    let mut what: Vec<&str> = Vec::new();
                    if geometry {
                        what.push("changed");
                    }
                    if o.name != b.name {
                        what.push("renamed");
                    }
                    if o.color != b.color || o.faces != d.face_colors_of(b.id) {
                        what.push("recoloured");
                    }
                    if o.visible != b.visible {
                        what.push(if b.visible { "shown" } else { "hidden" });
                    }
                    if !what.is_empty() {
                        rows.push(describe(b, &what.join(", "), geometry));
                    }
                }
            }
        }
        let gone: Vec<String> = before
            .bodies
            .iter()
            .filter(|o| !d.bodies().iter().any(|b| b.id == o.id))
            .map(|o| {
                self.runner
                    .numbers_label_or(o.id)
                    .map_or(format!("'{}'", o.name), |n| format!("{n} '{}'", o.name))
            })
            .collect();
        let total = rows.len();
        if total > MAX_CHANGE_ROWS {
            rows.truncate(MAX_CHANGE_ROWS);
            rows.push(format!(
                "and {} more (describe_model lists them)",
                total - MAX_CHANGE_ROWS
            ));
        }
        let mut out = String::new();
        if rows.is_empty() && gone.is_empty() {
            out.push_str("No body changed.");
        } else {
            if !rows.is_empty() {
                out.push_str(&format!("Changed: {}.", rows.join("; ")));
            }
            if !gone.is_empty() {
                if !out.is_empty() {
                    out.push(' ');
                }
                out.push_str(&format!("Deleted: body {}.", gone.join(", ")));
            }
        }
        out.push_str(&format!(
            " Now {} bodies, {} sketches, {} curves.",
            d.bodies().len(),
            d.sketches().len(),
            d.curves().len()
        ));
        out
    }

    /// When the job in the background is done, the server comes back from its thread (with the document as the job left it) and the answer is kept for `job_status`.
    /// The server that stood in meanwhile holds the document as it was at the start (in the live window: the document of the window, which the person may have changed). A job that
    /// changed nothing, failed or was cancelled leaves that document; the result of a job is taken only when the document here is still the one the job started from.
    fn bg_poll(&mut self) {
        let done = match &self.bg {
            Some(job) => match job.rx.try_recv() {
                Ok(mut r) => {
                    r.0.timeout = job.call_limit;
                    Some((
                        job.tool.clone(),
                        job.started.elapsed().as_secs_f64(),
                        job.base,
                        Some(r),
                    ))
                }
                // the thread of the job is gone without an answer (a fault inside it): the document that stood in stays
                Err(std::sync::mpsc::TryRecvError::Disconnected) => Some((
                    job.tool.clone(),
                    job.started.elapsed().as_secs_f64(),
                    job.base,
                    None,
                )),
                Err(std::sync::mpsc::TryRecvError::Empty) => None,
            },
            None => None,
        };
        let Some((tool, secs, base, answer)) = done else {
            return;
        };
        let Some((mut server, mut out)) = answer else {
            self.bg = None;
            self.bg_done = Some((
                tool,
                secs,
                ToolOutput {
                    text: "Internal error while carrying out the job; the model is unchanged.".into(),
                    image: None,
                    is_error: true,
                },
            ));
            return;
        };
        let stamp = |d: &rolidium_doc::Document| (d.lineage(), d.revision());
        let here = stamp(&self.runner.doc);
        let job_changed = stamp(&server.runner.doc) != base;
        if out.is_error || !job_changed || here != base {
            if job_changed && !out.is_error {
                out = ToolOutput {
                    text: "The model was changed while the job ran in the background, so the result of the job was not taken: the model is as it was changed, without the work of the job. Start the job again.".into(),
                    image: None,
                    is_error: true,
                };
            }
            server.runner.doc = self.runner.doc.clone();
            if here != base {
                server.runner.numbers = self.runner.numbers.clone();
            }
        }
        server.view = self.view.clone();
        *self = server;
        self.bg = None;
        self.bg_done = Some((tool, secs, out));
    }

    fn job_status(&mut self) -> ToolOutput {
        if let Some(job) = &self.bg {
            let progress = crate::analyze::progress_now();
            let secs = job.started.elapsed().as_secs_f64();
            return ToolOutput {
                text: format!(
                    "running: '{}' for {:.0} s{}{}",
                    job.tool,
                    secs,
                    if progress.is_empty() {
                        String::new()
                    } else {
                        format!("; {progress}")
                    },
                    progress_and_rest(secs)
                ),
                image: None,
                is_error: false,
            };
        }
        match self.bg_done.take() {
            Some((tool, secs, mut out)) => {
                out.text = format!("done: '{tool}' took {secs:.0} s\n{}", out.text);
                out
            }
            None => ToolOutput {
                text: "no job".into(),
                image: None,
                is_error: false,
            },
        }
    }

    /// Runs `f` with a time limit: after it, the calculation is cancelled through the kernel (the model stays unchanged). A calculation that does not stop within
    /// a moment after the cancel is given up in the kernel (D177): the native call it is in runs to its end, every call after it fails at once.
    fn with_limit<R>(&mut self, f: impl FnOnce(&mut Runner) -> R) -> (R, bool) {
        let timeout = self.timeout;
        self.with_limit_of(timeout, f)
    }

    fn with_limit_of<R>(&mut self, timeout: Duration, f: impl FnOnce(&mut Runner) -> R) -> (R, bool) {
        rolidium_kernel::reset_cancel();
        rolidium_kernel::job_begin();
        let (tx, rx) = std::sync::mpsc::channel::<()>();
        let fired = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let fired2 = fired.clone();
        let watchdog = std::thread::spawn(move || {
            // the limit counts from the last step that a long operation reported (rolidium_kernel::report_progress)
            let mut seen = rolidium_kernel::progress_count();
            while let Err(std::sync::mpsc::RecvTimeoutError::Timeout) = rx.recv_timeout(timeout) {
                let now = rolidium_kernel::progress_count();
                if now != seen {
                    seen = now;
                    continue;
                }
                fired2.store(true, std::sync::atomic::Ordering::SeqCst);
                rolidium_kernel::request_cancel();
                // the kernel stops at its checks within milliseconds; one that is still running a second later is in a calculation that does not look at the flag
                if let Err(std::sync::mpsc::RecvTimeoutError::Timeout) =
                    rx.recv_timeout(Duration::from_millis(1000))
                {
                    rolidium_kernel::abandon_running();
                }
                break;
            }
        });
        let r = f(&mut self.runner);
        let _ = tx.send(());
        let _ = watchdog.join();
        let timed_out = fired.load(std::sync::atomic::Ordering::SeqCst);
        rolidium_kernel::reset_cancel();
        (r, timed_out)
    }

    fn error_text(&self, msg: &str) -> String {
        // a body made by a link: say which tool does the way out and with which number
        if let Some(i) = msg.find("is made by the link '") {
            let rest = &msg[i + "is made by the link '".len()..];
            if let Some(end) = rest.find('\'') {
                let name = &rest[..end];
                if let Some(n) = self.runner.doc.state().links.iter().position(|l| l.name == name) {
                    return format!(
                        "{msg}\nTo go on: call the tool unlink with link={} (the bodies stay as they are, only the link goes), then repeat this step. Adding or removing material (combine_bodies, pull_region, revolve_region) and move_body or rotate_body work on such a body without this.",
                        n + 1
                    );
                }
            }
        }
        match advice(msg) {
            Some(a) if !msg.contains(a) => format!("{msg}\nWhat to try: {a}"),
            _ => msg.to_string(),
        }
    }

    /// Carries out one tool call.
    pub fn call_tool(&mut self, tool: &str, args: &Value) -> Result<ToolOutput, String> {
        // every call is a job of its own for the kernel (D177): a call before it that was given up after the time limit does not make this one fail
        rolidium_kernel::job_begin();
        let cmd = spec::find_by_tool(tool).ok_or_else(|| format!("Unknown tool: {tool}"))?;
        if self.live_wanted {
            return Ok(self.call_live(tool, args));
        }
        // a job that is done gives the server back
        self.bg_poll();
        let note = |m: String, is_error: bool| ToolOutput {
            text: m,
            image: None,
            is_error,
        };
        // for the tests of the queue: `mass` takes this long and cannot be stopped (an operation of the kernel that does not look at the cancel flag)
        if tool == "mass" {
            if let Some(ms) = std::env::var("ROLIDIUM_TEST_SLOW_MASS_MS")
                .ok()
                .and_then(|v| v.parse::<u64>().ok())
            {
                std::thread::sleep(Duration::from_millis(ms));
            }
        }
        match tool {
            "batch" => return Ok(self.batch_tool(args)),
            // the queue is kept by the loop that reads the calls (`serve`); a call that gets here found nothing running and nothing waiting
            "queue_status" => return Ok(note("nothing is running and no call is waiting".into(), false)),
            "job_status" => return Ok(self.job_status()),
            "job_cancel" => {
                return Ok(if self.bg.is_some() {
                    rolidium_kernel::request_cancel();
                    crate::analyze::request_analysis_cancel();
                    note("Cancel asked: call job_status in a moment".into(), false)
                } else {
                    note("no job".into(), false)
                })
            }
            _ => {}
        }
        if let Some(job) = &self.bg {
            return Ok(note(
                format!(
                    "The job '{}' runs in the background (for {:.0} s): no other tool is carried out meanwhile. Call job_status to see how far it is, or job_cancel.",
                    job.tool,
                    job.started.elapsed().as_secs_f64()
                ),
                true,
            ));
        }
        // `background`: the work goes to a thread of its own and the answer is at once
        if args.get("background").and_then(Value::as_bool).unwrap_or(false) {
            let mut clean = args.clone();
            if let Some(o) = clean.as_object_mut() {
                o.remove("background");
            }
            // the server that stands in while the job runs keeps the document (a copy is cheap: the states are shared), so that the live window, which takes the document of its
            // server after every call, keeps its model, and so that a job that fails has something to come back to
            let stand_in_doc = self.runner.doc.clone();
            let numbers = self.runner.numbers.clone();
            let stable = self.runner.stable_regions;
            let view = self.view.clone();
            let base = (stand_in_doc.lineage(), stand_in_doc.revision());
            let fresh = Server::new(self.root.as_deref(), self.timeout)?;
            let mut inner = std::mem::replace(self, fresh);
            self.runner.doc = stand_in_doc;
            self.runner.numbers = numbers;
            self.runner.stable_regions = stable;
            self.view = view;
            // a job may take long: the limit of a call that is cancelled counts from the last step that it reported, and a job has an hour
            let call_limit = inner.timeout;
            inner.timeout = if inner.job_limit >= Duration::from_secs(3600) {
                inner.job_limit.max(call_limit)
            } else {
                inner.job_limit
            };
            crate::analyze::clear_progress();
            let (tx, rx) = std::sync::mpsc::channel();
            let name = tool.to_string();
            let name2 = name.clone();
            std::thread::Builder::new()
                .name("rolidium-job".into())
                .stack_size(256 << 20)
                .spawn(move || {
                    let before = inner.runner.doc.clone();
                    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        inner.call_tool(&name2, &clean)
                    }));
                    let out = match r {
                        Ok(Ok(o)) => o,
                        Ok(Err(e)) => ToolOutput {
                            text: e,
                            image: None,
                            is_error: true,
                        },
                        Err(_) => ToolOutput {
                            text: "Internal error while carrying out the job; the model is unchanged.".into(),
                            image: None,
                            is_error: true,
                        },
                    };
                    if out.is_error {
                        inner.runner.doc = before;
                    }
                    let _ = tx.send((inner, out));
                })
                .map_err(|e| e.to_string())?;
            self.bg = Some(BgJob {
                tool: name.clone(),
                started: std::time::Instant::now(),
                rx,
                base,
                call_limit,
            });
            return Ok(note(
                format!("Started '{name}' in the background. Call job_status to see how far it is and to get the answer; job_cancel stops it. No other tool is carried out while it runs."),
                false,
            ));
        }
        if cmd.exec == Exec::Special {
            if cmd.name == "analyze" {
                return Ok(self.analyze_tool(args));
            }
            return Ok(self.render_tool(cmd, args));
        }
        let mut path_error: Option<String> = None;
        let exts = Self::extensions(cmd);
        let line = {
            let this = &*self;
            let mut resolve = |p: &str| match this.resolve_path(p, exts) {
                Ok(r) => Ok(r),
                Err(e) => {
                    path_error = Some(e.clone());
                    Err(e)
                }
            };
            spec::to_line(cmd, args, &mut resolve)
        };
        let line = match line {
            Ok(l) => l,
            Err(e) => {
                return Ok(ToolOutput {
                    text: format!("{e}\nUsage: {}", spec::usage(cmd)),
                    image: None,
                    is_error: true,
                })
            }
        };
        if cmd.name == "open" || cmd.name == "import-step" {
            if let Some(p) = args.get("path").and_then(Value::as_str) {
                if let Ok(full) = self.resolve_path(p, exts) {
                    match std::fs::metadata(&full) {
                        Ok(m) if m.len() > MAX_FILE_BYTES => {
                            return Ok(ToolOutput {
                                text: format!(
                                    "The file is larger than {} MB and is not opened.",
                                    MAX_FILE_BYTES / 1024 / 1024
                                ),
                                image: None,
                                is_error: true,
                            })
                        }
                        Err(e) => {
                            return Ok(ToolOutput {
                                text: format!("Cannot read the file: {e}"),
                                image: None,
                                is_error: true,
                            })
                        }
                        _ => {}
                    }
                }
            }
        }
        let before = self.runner.log.len();
        let snap = self.snapshot();
        // a call that fails, is cancelled or runs out of time leaves the document exactly as it was (a command of several steps may have done some of them)
        let doc_before = self.runner.doc.clone();
        let started = std::time::Instant::now();
        let (result, timed_out) = self.with_limit(|r| r.run_line(&line));
        let took = started.elapsed().as_secs_f64();
        if result.is_err() {
            self.runner.doc = doc_before;
        }
        let new_lines: Vec<String> = self.runner.log[before.min(self.runner.log.len())..].to_vec();
        match result {
            Ok(()) => {
                let mut text = new_lines.join("\n");
                if cmd.changes {
                    let summary = self.change_summary(&snap);
                    // a tool that makes a body starts its answer with that body: "body 3 'Box' new (...)", so that the number is the first thing an agent reads
                    let makes = summary.strip_prefix("Changed: ").filter(|r| {
                        r.starts_with("body ") && r.split(';').next().is_some_and(|f| f.contains("' new"))
                    });
                    match makes {
                        Some(rest) if cmd.name != "open" => {
                            let mut out = rest.to_string();
                            if !text.is_empty() {
                                out.push('\n');
                                out.push_str(&text);
                            }
                            text = out;
                        }
                        _ => {
                            if !text.is_empty() {
                                text.push('\n');
                            }
                            text.push_str(&summary);
                        }
                    }
                }
                Ok(ToolOutput {
                    text,
                    image: None,
                    is_error: false,
                })
            }
            Err(e) => {
                let msg = if !timed_out && e.to_lowercase().contains("cancelled") {
                    // stopped by the person or by job_cancel, not by the time limit
                    "The operation was cancelled; the model is unchanged.".to_string()
                } else if timed_out {
                    format!(
                        "The operation was cancelled after {took:.1} s: it took longer than the time limit of {:.0} s; the model is unchanged. \
Try a smaller or simpler operation (fewer turns, a coarser shape) or start the server with a longer --timeout.",
                        self.timeout.as_secs_f64()
                    )
                } else {
                    self.error_text(&e)
                };
                Ok(ToolOutput {
                    text: msg,
                    image: None,
                    is_error: true,
                })
            }
        }
    }

    /// How long a call waits for the connection (the window starts, the person answers) before it tells the agent to wait: `ROLIDIUM_LIVE_PATIENCE_MS`, 2.5 s by default.
    fn live_patience() -> Duration {
        let ms = std::env::var("ROLIDIUM_LIVE_PATIENCE_MS")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(2500);
        Duration::from_millis(ms)
    }

    /// The connection of the first call: made in a thread, so that the call is answered at once when the person has to allow it. `Err` is the answer to give to the agent.
    fn live_connect_step(&mut self) -> Result<(), ToolOutput> {
        let fail = |text: String| ToolOutput {
            text,
            image: None,
            is_error: true,
        };
        if self.live_connecting.is_none() {
            let (tx, rx) = std::sync::mpsc::channel();
            let root = self.root_text();
            std::thread::spawn(move || {
                let _ = tx.send(crate::live::LiveClient::connect_or_start(
                    root.as_deref(),
                    Duration::from_secs(90),
                ));
            });
            self.live_connecting = Some(rx);
        }
        let rx = self.live_connecting.as_ref().expect("set above");
        match rx.recv_timeout(Self::live_patience()) {
            Ok(Ok(c)) => {
                self.live_connecting = None;
                self.live = Some(c);
                Ok(())
            }
            Ok(Err(e)) => {
                self.live_connecting = None;
                Err(fail(format!(
                    "{e} No command was carried out. Every call made while waiting was dropped; make the whole series again when the connection is allowed."
                )))
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => Err(fail(
                "Waiting for the permission in the Rolidium window: the person has to allow the connection of the agent there (or the window is still starting). No command was carried out and none is kept; \
                 call again in a few seconds, and start the series again from its first call."
                    .to_string(),
            )),
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                self.live_connecting = None;
                Err(fail(
                    "The connection to the Rolidium window could not be made. No command was carried out.".to_string(),
                ))
            }
        }
    }

    /// A tool call handed to the window. When the channel is gone (the window was closed, the person pressed Disconnect) the connection is made again once.
    fn call_live(&mut self, tool: &str, args: &Value) -> ToolOutput {
        if self.live.is_none() {
            if let Err(out) = self.live_connect_step() {
                return out;
            }
        }
        for attempt in 0..2 {
            let Some(live) = self.live.as_mut() else { break };
            match live.call(tool, args) {
                Ok(a) => {
                    return ToolOutput {
                        text: a.text,
                        image: a.image,
                        is_error: a.is_error,
                    }
                }
                Err(e) => {
                    self.live = None;
                    if attempt == 1 || self.connect_live(Duration::from_secs(20)).is_err() {
                        return ToolOutput {
                            text: format!("{e}. The live window is gone: start Rolidium and switch the Live MCP on (the button Live MCP), then call the tool again."),
                            image: None,
                            is_error: true,
                        };
                    }
                }
            }
        }
        ToolOutput {
            text: "The live window is not connected.".into(),
            image: None,
            is_error: true,
        }
    }

    /// The tool `batch`: several calls in one, all or nothing, one step of Undo.
    fn batch_tool(&mut self, args: &Value) -> ToolOutput {
        let fail = |text: String| ToolOutput {
            text,
            image: None,
            is_error: true,
        };
        let Some(calls) = args
            .get("calls")
            .and_then(Value::as_array)
            .filter(|c| !c.is_empty())
        else {
            return fail("batch needs `calls`: a list of {\"tool\": name, \"args\": {...}}".into());
        };
        if calls.len() > 500 {
            return fail(format!(
                "A batch takes at most 500 calls ({} were given)",
                calls.len()
            ));
        }
        let before = self.runner.doc.clone();
        let numbers = self.runner.numbers.clone();
        let view = self.view.clone();
        let depth0 = before.undo_depth();
        let t0 = std::time::Instant::now();
        let mut rows = Vec::new();
        for (i, c) in calls.iter().enumerate() {
            let tool = c.get("tool").and_then(Value::as_str).unwrap_or("");
            let step_args = c.get("args").cloned().unwrap_or_else(|| json!({}));
            let refused = matches!(tool, "batch" | "job_status" | "job_cancel" | "queue_status")
                || step_args
                    .get("background")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
            let out = if refused {
                Err(format!(
                    "'{tool}' (or `background`) cannot be used inside a batch"
                ))
            } else {
                self.call_tool(tool, &step_args)
                    .and_then(|o| if o.is_error { Err(o.text) } else { Ok(o) })
            };
            match out {
                Ok(o) => rows.push(format!(
                    "{}. {tool}: {}",
                    i + 1,
                    o.text
                        .lines()
                        .next()
                        .unwrap_or("")
                        .chars()
                        .take(160)
                        .collect::<String>()
                )),
                Err(e) => {
                    // all or nothing: the model, the numbers of its bodies and the view are as they were before the batch
                    self.runner.doc = before;
                    self.runner.numbers = numbers;
                    self.view = view;
                    return fail(format!(
                        "Step {} of {} ('{tool}') failed: {e}\nNothing of the batch was kept: the model is as it was before it ({} steps had worked).",
                        i + 1,
                        calls.len(),
                        i
                    ));
                }
            }
        }
        // the whole batch is one step of Undo
        let grown = self.runner.doc.undo_depth().saturating_sub(depth0);
        if grown >= 2 {
            self.runner.doc.merge_undo_steps(grown);
        }
        let d = &self.runner.doc;
        ToolOutput {
            text: format!(
                "batch: {} steps done in {:.1} s (one step of Undo)\n{}\nNow {} bodies, {} sketches, {} curves.",
                calls.len(),
                t0.elapsed().as_secs_f64(),
                rows.join("\n"),
                d.bodies().len(),
                d.sketches().len(),
                d.curves().len()
            ),
            image: None,
            is_error: false,
        }
    }

    /// The tool `analyze`: the strength analysis of one body of the document (the document is not changed).
    fn analyze_tool(&mut self, args: &Value) -> ToolOutput {
        let empty = Map::new();
        let obj = args.as_object().unwrap_or(&empty);
        self.runner.sync_numbers();
        // the report as a file: only under the root directory, a PDF or Markdown
        let mut obj = obj.clone();
        if let Some(p) = obj.get("report").and_then(Value::as_str).map(str::to_string) {
            match self.resolve_path(&p, &["pdf", "md"]) {
                Ok(full) => {
                    obj.insert("report_file".into(), Value::String(full));
                }
                Err(e) => {
                    return ToolOutput {
                        text: format!("report: {e}"),
                        image: None,
                        is_error: true,
                    }
                }
            }
        }
        if let Some(p) = obj.get("export").and_then(Value::as_str).map(str::to_string) {
            match self.resolve_path(&p, &crate::field_export::EXTENSIONS) {
                Ok(full) => {
                    obj.insert("export_file".into(), Value::String(full));
                }
                Err(e) => {
                    return ToolOutput {
                        text: format!("export: {e}"),
                        image: None,
                        is_error: true,
                    }
                }
            }
        }
        if let Some(f) = self.runner.file.as_ref().and_then(|f| f.file_name()) {
            obj.insert(
                "document_file".into(),
                Value::String(f.to_string_lossy().to_string()),
            );
        }
        let obj = &obj;
        let (result, timed_out) = {
            let obj = obj.clone();
            // an analysis meshes and solves for minutes without steps of the kernel: its limit is at least two minutes
            let limit = self.timeout.max(Duration::from_secs(120));
            self.with_limit_of(limit, move |r| crate::analyze::mcp_analyze(&*r, &obj))
        };
        match result {
            Ok((text, png)) => ToolOutput {
                text,
                image: png,
                is_error: false,
            },
            Err(e) => ToolOutput {
                text: if !timed_out && e.to_lowercase().contains("cancelled") {
                    // stopped by the person or by job_cancel, not by the time limit
                    "The analysis was cancelled; nothing was changed.".to_string()
                } else if timed_out || e.to_lowercase().contains("cancelled") {
                    format!(
                        "The analysis took longer than the time limit ({:.0} s) and was cancelled. Make the elements larger (`size`) or use `quick`.",
                        self.timeout.max(Duration::from_secs(120)).as_secs_f64()
                    )
                } else {
                    e
                },
                image: None,
                is_error: true,
            },
        }
    }

    fn render_tool(&mut self, cmd: &Cmd, args: &Value) -> ToolOutput {
        let fail = |m: String| ToolOutput {
            text: m,
            image: None,
            is_error: true,
        };
        let empty = Map::new();
        let obj = args.as_object().unwrap_or(&empty);
        for k in obj.keys() {
            if !cmd.params.iter().any(|p| p.name == k) {
                return fail(format!("unknown argument '{k}' for render_view"));
            }
        }
        let num = |k: &str| obj.get(k).and_then(Value::as_f64);
        let (dw, dh) = if cmd.name == "snapshot" {
            (960.0, 540.0)
        } else {
            (800.0, 600.0)
        };
        let (w, h) = (num("width").unwrap_or(dw), num("height").unwrap_or(dh));
        if !(64.0..=2048.0).contains(&w) || !(64.0..=2048.0).contains(&h) {
            return fail("width and height must be between 64 and 2048 pixels".into());
        }
        let ids = |k: &str| -> Vec<u32> {
            obj.get(k)
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(|v| v.as_u64()).map(|v| v as u32).collect())
                .unwrap_or_default()
        };
        let (hf, he) = (ids("highlight_faces"), ids("highlight_edges"));
        // the map of the stress of the last analysis, drawn by the software renderer (no window, no graphics card)
        if obj.get("result").and_then(Value::as_bool).unwrap_or(false) {
            let Some(a) = crate::analyze::last_analysis() else {
                return fail("There is no result to draw: call analyze first".into());
            };
            let (w, h) = (w as u32, h as u32);
            let name = obj.get("view").and_then(Value::as_str).unwrap_or("iso");
            let rgba = crate::analyze::stress_image_with(&a, name, w, h, 1.0);
            return match rolidium_render::encode_png(&rgba, w, h) {
                Ok(png) => ToolOutput {
                    text: format!(
                        "The map of the stress of the last analysis: von Mises up to {:.1} MPa, smallest safety {}",
                        crate::analyze::believed_stress(&a),
                        match (crate::verdict::deciding(&a), crate::verdict::both_safeties(&a)) {
                            (d, _) if d.decides == crate::verdict::Decides::Across => format!("{:.2} across the layers of printing", d.safety),
                            (_, Some((without, with))) => format!("{with:.2} with the places that are left out, {without:.2} without them (the stress rises towards them)"),
                            (_, None) => format!("{:.2}", a.safety),
                        }
                    ),
                    image: Some(png),
                    is_error: false,
                },
                Err(e) => fail(format!("The picture could not be made: {e}")),
            };
        }
        // the section and the X-ray: the ones of the window, or those asked for in this call
        let mut clip = self.view.section;
        if let Some(axis) = obj.get("section_axis").and_then(Value::as_str) {
            let n = match axis {
                "x" => Vec3::X,
                "y" => Vec3::Y,
                _ => Vec3::Z,
            };
            let s = if obj.get("section_flip").and_then(Value::as_bool).unwrap_or(false) {
                -1.0
            } else {
                1.0
            };
            let pos = match num("section_position") {
                Some(p) => p as f32,
                None => {
                    // the middle of the model along the axis
                    let (mut a, mut b) = (f32::MAX, f32::MIN);
                    for bd in self.runner.doc.bodies().iter().filter(|b| b.visible) {
                        if let Ok((lo, hi)) = bd.solid.bounding_box() {
                            let k = match axis {
                                "x" => 0,
                                "y" => 1,
                                _ => 2,
                            };
                            a = a.min(lo[k] as f32);
                            b = b.max(hi[k] as f32);
                        }
                    }
                    if a <= b {
                        (a + b) / 2.0
                    } else {
                        0.0
                    }
                }
            };
            clip = Some([n.x * s, n.y * s, n.z * s, -pos * s]);
        }
        let xray_all = obj.get("xray").and_then(Value::as_bool).unwrap_or(self.view.xray);
        let body_n = num("body").map_or(1, |n| n as usize);
        let view = obj.get("view").and_then(Value::as_str).unwrap_or("iso");
        let doc = &self.runner.doc;
        let mut meshes = Vec::new();
        for b in doc.bodies().iter().filter(|b| b.visible) {
            // The window stops a finer mesh that it is making for the zoom with the cancel flag of the kernel before it hands a step to this thread, and the flag stays up until a job
            // clears it: the first native call of this picture then ended with "Cancelled" (the "Cancelled" of render_view in 0.4.1). The flag is cleared and the mesh is made again;
            // a cancel that is real (the time limit, the person) is not asked for again by anything here, so it is not met twice.
            let mut tries = 0;
            let made = loop {
                match b.solid.display_mesh() {
                    Err(rolidium_kernel::KernelError::Cancelled) if tries < 3 => {
                        tries += 1;
                        std::thread::sleep(std::time::Duration::from_millis(150));
                        rolidium_kernel::reset_cancel();
                    }
                    other => break other,
                }
            };
            match made {
                Ok(m) => meshes.push((m, b.color, doc.face_colors_of(b.id))),
                Err(e) => return fail(format!("cannot draw body '{}': {e}", b.name)),
            }
        }
        let visible_numbers: Vec<usize> = doc
            .bodies()
            .iter()
            .enumerate()
            .filter(|(_, b)| b.visible)
            .map(|(i, _)| i + 1)
            .collect();
        let mut scene = soft::SoftScene {
            clip,
            xray: xray_all,
            xray_alpha: (1.0 - self.view.xray_transparency).clamp(0.05, 1.0),
            ..Default::default()
        };
        let mut lo = Vec3::splat(f32::MAX);
        let mut hi = Vec3::splat(f32::MIN);
        for (m, ..) in &meshes {
            for p in &m.positions {
                lo = lo.min(*p);
                hi = hi.max(*p);
            }
        }
        for s in doc.sketches().iter().filter(|s| s.visible) {
            let l = rolidium_render::sketch_lines(&s.plane, &s.sketch);
            for pair in l.as_chunks::<2>().0 {
                lo = lo.min(pair[0]).min(pair[1]);
                hi = hi.max(pair[0]).max(pair[1]);
                scene.lines.push((vec![pair[0], pair[1]], [0.95, 0.75, 0.1]));
            }
        }
        for c in doc.curves().iter().filter(|c| c.visible) {
            if let Ok(path) = c.def.path() {
                if let Ok(pts) = path.polyline(0.2) {
                    let pts: Vec<Vec3> = pts.iter().map(|p| p.as_vec3()).collect();
                    for p in &pts {
                        lo = lo.min(*p);
                        hi = hi.max(*p);
                    }
                    scene.lines.push((pts, [0.55, 0.25, 0.85]));
                }
            }
        }
        if lo.x > hi.x {
            lo = Vec3::splat(-50.0);
            hi = Vec3::splat(50.0);
        }
        let mut camera = Camera::default();
        let mut section_view = false;
        let from = obj.get("from").and_then(Value::as_str);
        if let Some(side) = from {
            let Some(sv) = StandardView::from_side(side) else {
                return fail(format!(
                    "from must be one of +x, -x, +y, -y, +z, -z (not '{side}')"
                ));
            };
            camera.set_view(sv);
            camera.turn_deg(
                true,
                num("azimuth").map(|a| a as f32),
                num("elevation").map(|e| e as f32),
            );
        } else if view == "custom" {
            camera.turn_deg(
                false,
                Some(num("azimuth").unwrap_or(30.0) as f32),
                Some(num("elevation").unwrap_or(25.0) as f32),
            );
        } else if let (Some(plane), None) = (clip, obj.get("view")) {
            // a picture of a section with no view asked for: the view that shows the whole cut (the observer on the side that was cut away)
            camera.look_at_section(plane, lo, hi);
            camera.turn_deg(
                true,
                num("azimuth").map(|a| a as f32),
                num("elevation").map(|e| e as f32),
            );
            section_view = true;
        } else {
            camera.set_view(match view {
                "top" => StandardView::Top,
                "bottom" => StandardView::Bottom,
                "front" => StandardView::Front,
                "back" => StandardView::Back,
                "left" => StandardView::Left,
                "right" => StandardView::Right,
                _ => StandardView::Isometric,
            });
            camera.turn_deg(
                true,
                num("azimuth").map(|a| a as f32),
                num("elevation").map(|e| e as f32),
            );
        }
        if !section_view {
            camera.fit(lo, hi);
        }
        let mut notes = Vec::new();
        if section_view {
            notes.push("The view was chosen to show the whole cut of the section (give `view` or `from` for another one).".to_string());
        }
        let mut labels_f: Vec<(u32, glam::DVec3)> = Vec::new();
        let mut labels_e: Vec<(u32, glam::DVec3)> = Vec::new();
        if !hf.is_empty() || !he.is_empty() {
            match doc.bodies().get(body_n.wrapping_sub(1)) {
                Some(b) => match describe::label_points(&b.solid, &hf, &he) {
                    Ok((f, e)) => {
                        labels_f = f;
                        labels_e = e;
                    }
                    Err(e) => return fail(e),
                },
                None => return fail(format!("there is no body {body_n} to highlight in")),
            }
        }
        for (id, p) in &labels_f {
            scene.labels.push((p.as_vec3(), format!("F{id}")));
        }
        for (id, p) in &labels_e {
            scene.labels.push((p.as_vec3(), format!("E{id}")));
        }
        let (found_f, found_e) = (labels_f.len(), labels_e.len());
        if found_f < hf.len() || found_e < he.len() {
            notes.push("Some of the ids to highlight do not exist in that body.".to_string());
        }
        let mut meshes_iter = meshes.iter();
        for n in &visible_numbers {
            let (m, color, face_colors) = meshes_iter.next().unwrap();
            let on = *n == body_n;
            scene.bodies.push(soft::SoftBody {
                xray: self.view.xray_bodies.contains(&doc.bodies()[*n - 1].id),
                mesh: m,
                color: *color,
                face_colors: face_colors.clone(),
                highlight_faces: if on {
                    hf.iter().copied().collect()
                } else {
                    Default::default()
                },
                highlight_edges: if on {
                    he.iter().copied().collect()
                } else {
                    Default::default()
                },
            });
        }
        let rgba = soft::render(&scene, &camera, w as usize, h as usize);
        let png = match rolidium_render::encode_png(&rgba, w as u32, h as u32) {
            Ok(p) => p,
            Err(e) => return fail(format!("cannot encode the picture: {e}")),
        };
        if let Some(path) = obj.get("path").and_then(Value::as_str) {
            match self.resolve_path(path, &["png"]) {
                Ok(full) => {
                    if let Err(e) = std::fs::write(&full, &png) {
                        return fail(format!("cannot write the picture: {e}"));
                    }
                    notes.push(format!("Saved to {full}."));
                }
                Err(e) => return fail(e),
            }
        }
        let eye = camera.eye() - camera.target;
        let mut text = format!(
            "{} view, {w}x{h}, {} bodies, {} sketch shapes drawn. The observer stands at azimuth {:.0}, elevation {:.0} degrees ({}). Axes: X red, Y green, Z blue.{}{}",
            from.unwrap_or(view),
            scene.bodies.len(),
            scene.lines.len(),
            (eye.y.atan2(eye.x).to_degrees() + 270.0) % 360.0 - 180.0,
            camera.pitch.to_degrees(),
            {
                let s = [("+x", eye.x), ("-x", -eye.x), ("+y", eye.y), ("-y", -eye.y), ("+z", eye.z), ("-z", -eye.z)]
                    .into_iter()
                    .max_by(|a, b| a.1.total_cmp(&b.1))
                    .map_or("", |a| a.0);
                format!("mostly on the {s} side")
            },
            if scene.clip.is_some() { " Section on." } else { "" },
            if scene.xray || scene.bodies.iter().any(|b| b.xray) { " X-ray on." } else { "" },
        );
        for n in notes {
            text.push(' ');
            text.push_str(&n);
        }
        ToolOutput {
            text,
            image: Some(png),
            is_error: false,
        }
    }

    fn tool_list(&self) -> Value {
        let tools: Vec<Value> = spec::COMMANDS
            .iter()
            .map(|c| {
                json!({
                    "name": c.tool,
                    "title": c.tool.replace('_', " "),
                    "description": format!("{} (script command: {})", c.summary, spec::usage(c)),
                    "inputSchema": spec::input_schema(c),
                    "annotations": {
                        "title": c.tool.replace('_', " "),
                        "readOnlyHint": !c.changes && !c.files,
                        "destructiveHint": c.changes,
                        "idempotentHint": false,
                        "openWorldHint": false
                    }
                })
            })
            .collect();
        json!({"tools": tools})
    }

    /// Answers one message line. `None`: nothing to send (a notification).
    pub fn handle(&mut self, line: &str) -> Option<String> {
        let v: Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(e) => {
                return Some(rpc_error(&Value::Null, -32700, &format!("Parse error: {e}"), None).to_string())
            }
        };
        if v.is_array() {
            return Some(
                rpc_error(
                    &Value::Null,
                    -32600,
                    "Batches are not supported; send one message per line",
                    None,
                )
                .to_string(),
            );
        }
        let id = v.get("id").cloned();
        let method = match v.get("method").and_then(Value::as_str) {
            Some(m) => m,
            // a response from the client or garbage: nothing to answer
            None => {
                return id.map(|id| rpc_error(&id, -32600, "Invalid request: no method", None).to_string());
            }
        };
        let params = v.get("params").cloned().unwrap_or(Value::Null);
        let Some(id) = id else {
            // notifications (initialized, cancelled, ...) need no answer
            return None;
        };
        // 2026 revision: the version is carried by every request
        let requested = params
            .get("_meta")
            .and_then(|m| m.get(META_VERSION))
            .and_then(Value::as_str)
            .map(String::from);
        if let Some(r) = &requested {
            if !SUPPORTED_VERSIONS.contains(&r.as_str()) {
                return Some(
                    rpc_error(
                        &id,
                        -32022,
                        "Unsupported protocol version",
                        Some(json!({"supported": SUPPORTED_VERSIONS, "requested": r})),
                    )
                    .to_string(),
                );
            }
        }
        let modern = requested.as_deref() == Some("2026-07-28");
        let result: Result<Value, Value> = match method {
            "initialize" => {
                let asked = params
                    .get("protocolVersion")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let version = if SUPPORTED_VERSIONS.contains(&asked) {
                    asked
                } else {
                    "2025-11-25"
                };
                Ok(json!({
                    "protocolVersion": version,
                    "capabilities": {"tools": {"listChanged": false}},
                    "serverInfo": {"name": "rolidium-mcp", "title": "Rolidium", "version": env!("CARGO_PKG_VERSION")},
                    "instructions": INSTRUCTIONS
                }))
            }
            "server/discover" => Ok(json!({
                "supportedVersions": SUPPORTED_VERSIONS,
                "capabilities": {"tools": {}},
                "_meta": {"io.modelcontextprotocol/serverInfo": {"name": "rolidium-mcp", "version": env!("CARGO_PKG_VERSION")}},
                "instructions": INSTRUCTIONS,
                "ttlMs": 3600000,
                "cacheScope": "public"
            })),
            "ping" => Ok(json!({})),
            "tools/list" => Ok(self.tool_list()),
            "tools/call" => {
                let name = params.get("name").and_then(Value::as_str).unwrap_or("");
                let args = params.get("arguments").cloned().unwrap_or(Value::Null);
                match self.call_tool(name, &args) {
                    Err(m) => Err(rpc_error(&id, -32602, &m, None)),
                    Ok(out) => {
                        let mut content = vec![json!({"type": "text", "text": out.text})];
                        if let Some(png) = out.image {
                            content.push(
                                json!({"type": "image", "data": base64(&png), "mimeType": "image/png"}),
                            );
                        }
                        let mut r = json!({"content": content});
                        if out.is_error {
                            r["isError"] = json!(true);
                        }
                        Ok(r)
                    }
                }
            }
            other => Err(rpc_error(
                &id,
                -32601,
                &format!("Method not found: {other}"),
                None,
            )),
        };
        Some(
            match result {
                Ok(mut r) => {
                    if modern {
                        r["resultType"] = json!("complete");
                    }
                    json!({"jsonrpc": "2.0", "id": id, "result": r})
                }
                Err(e) => e,
            }
            .to_string(),
        )
    }

    /// Reads messages until the input ends and writes the answers. The calls are carried out one at a time, in the order they came; while one runs the others wait in a queue, and the
    /// reading goes on on a thread of its own, so that:
    /// * a call that the client cancels while it waits (`notifications/cancelled`) is taken out of the queue and never carried out; a cancel of the call that runs asks it to stop;
    /// * `queue_status` is answered at once, also while a long call runs;
    /// * a call that runs longer than the time limit of a call (and a little more, for the operation to stop) is answered with the number of a job, and goes on: `job_status` gives its
    ///   answer when it is done, `job_cancel` stops it. A call never runs on without the client knowing.
    pub fn serve<R: BufRead + Send, W: Write + Send>(&mut self, input: R, output: W) -> std::io::Result<()> {
        use std::sync::{Arc, Condvar, Mutex};
        let shared = Arc::new((Mutex::new(Queue::default()), Condvar::new()));
        let out = Arc::new(Mutex::new(output));
        let write = |out: &Mutex<W>, text: &str| -> std::io::Result<()> {
            let mut o = out.lock().unwrap_or_else(|e| e.into_inner());
            writeln!(o, "{text}")?;
            o.flush()
        };
        let limit = self.timeout + Self::grace();
        let live = self.live_wanted;
        std::thread::scope(|scope| -> std::io::Result<()> {
            // the reader
            {
                let (shared, out) = (shared.clone(), out.clone());
                scope.spawn(move || {
                    let mut input = input;
                    let mut line = String::new();
                    loop {
                        line.clear();
                        let n = std::io::Read::take(&mut input, MAX_LINE as u64 + 1)
                            .read_line(&mut line)
                            .unwrap_or_default();
                        if n == 0 {
                            break;
                        }
                        if line.len() > MAX_LINE {
                            let _ = write(
                                &out,
                                &rpc_error(&Value::Null, -32600, "The message is too large", None)
                                    .to_string(),
                            );
                            loop {
                                let mut rest = String::new();
                                let k = std::io::Read::take(&mut input, 1 << 20)
                                    .read_line(&mut rest)
                                    .unwrap_or(0);
                                if k == 0 || rest.ends_with('\n') {
                                    break;
                                }
                            }
                            continue;
                        }
                        let text = line.trim();
                        if text.is_empty() {
                            continue;
                        }
                        let v: Value = serde_json::from_str(text).unwrap_or(Value::Null);
                        let method = v.get("method").and_then(Value::as_str).unwrap_or("");
                        let (lock, wake) = &*shared;
                        let mut q = lock.lock().unwrap_or_else(|e| e.into_inner());
                        if method == "notifications/cancelled" {
                            if let Some(id) = v.get("params").and_then(|p| p.get("requestId")) {
                                let before = q.waiting.len();
                                q.waiting.retain(|w| w.id.as_ref() != Some(id));
                                q.dropped += (before - q.waiting.len()) as u64;
                                if q.running.as_ref().is_some_and(|r| r.id.as_ref() == Some(id)) {
                                    q.cancel_running();
                                }
                                q.tell_window();
                            }
                            continue;
                        }
                        let tool = if method == "tools/call" {
                            v.get("params")
                                .and_then(|p| p.get("name"))
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_string()
                        } else {
                            String::new()
                        };
                        // what is answered here, at once: the queue, and the job that a call became when it ran over its limit
                        let own_job =
                            q.running.as_ref().is_some_and(|r| r.job.is_some()) || q.finished.is_some();
                        let direct = match tool.as_str() {
                            "queue_status" => Some(q.status_text(live)),
                            "job_status" if own_job => Some(q.job_status_text()),
                            "job_cancel" if q.running.as_ref().is_some_and(|r| r.job.is_some()) => {
                                q.cancel_running();
                                Some(("Cancel asked: call job_status in a moment".to_string(), false))
                            }
                            _ => None,
                        };
                        if let (Some((text, is_error)), Some(id)) = (direct, v.get("id")) {
                            drop(q);
                            let mut r = json!({"content": [{"type": "text", "text": text}]});
                            if is_error {
                                r["isError"] = json!(true);
                            }
                            let _ = write(
                                &out,
                                &json!({"jsonrpc": "2.0", "id": id, "result": r}).to_string(),
                            );
                            continue;
                        }
                        q.waiting.push_back(Waiting {
                            id: v.get("id").cloned(),
                            tool,
                            since: std::time::Instant::now(),
                            line: text.to_string(),
                        });
                        q.tell_window();
                        wake.notify_all();
                    }
                    let (lock, wake) = &*shared;
                    lock.lock().unwrap_or_else(|e| e.into_inner()).eof = true;
                    wake.notify_all();
                });
            }
            // the watch: a call that runs over its limit is answered with the number of a job
            {
                let (shared, out) = (shared.clone(), out.clone());
                scope.spawn(move || loop {
                    std::thread::sleep(Duration::from_millis(100));
                    let (lock, _) = &*shared;
                    let mut q = lock.lock().unwrap_or_else(|e| e.into_inner());
                    if q.done {
                        break;
                    }
                    let jobs = q.jobs;
                    let Some(r) = q.running.as_mut() else { continue };
                    // a call that answers at once by itself (a job in the background, the tools of the jobs) is never over the limit
                    if r.job.is_some() || r.tool.is_empty() || r.since.elapsed() < limit {
                        continue;
                    }
                    let n = jobs + 1;
                    r.job = Some(n);
                    let text = format!(
                        "'{}' runs longer than the time limit of a call ({:.0} s) and goes on as job {n}. Call job_status for its answer (it is kept until asked for) or job_cancel to stop it. Calls made meanwhile wait in the queue behind it; queue_status lists them.",
                        r.tool,
                        limit.as_secs_f64()
                    );
                    let id = r.id.clone().unwrap_or(Value::Null);
                    q.jobs = n;
                    drop(q);
                    let _ = write(
                        &out,
                        &json!({"jsonrpc": "2.0", "id": id, "result": {"content": [{"type": "text", "text": text}]}}).to_string(),
                    );
                });
            }
            // the calls, one at a time
            let result = loop {
                let next = {
                    let (lock, wake) = &*shared;
                    let mut q = lock.lock().unwrap_or_else(|e| e.into_inner());
                    loop {
                        if let Some(w) = q.waiting.pop_front() {
                            q.running = Some(Running {
                                id: w.id.clone(),
                                tool: w.tool.clone(),
                                since: std::time::Instant::now(),
                                job: None,
                                live_cancel: self.live.as_ref().map(|l| l.canceller()),
                                cancel_asked: false,
                            });
                            break Some(w);
                        }
                        if q.eof {
                            break None;
                        }
                        q = wake.wait(q).unwrap_or_else(|e| e.into_inner());
                    }
                };
                let Some(w) = next else { break Ok(()) };
                // the window shows what waits behind the call that it is given
                if let Some(l) = self.live.as_mut() {
                    let names: Vec<String> = {
                        let (lock, _) = &*shared;
                        lock.lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .waiting
                            .iter()
                            .map(|x| x.tool.clone())
                            .filter(|t| !t.is_empty())
                            .collect()
                    };
                    l.note_queue(&names);
                }
                // a cancel that came when the call before was just done was meant for that call (one that came for this call in the moment since it was taken from the
                // queue is asked again)
                rolidium_kernel::reset_cancel();
                crate::analyze::clear_analysis_cancel();
                {
                    let (lock, _) = &*shared;
                    let mut q = lock.lock().unwrap_or_else(|e| e.into_inner());
                    if q.running.as_ref().is_some_and(|r| r.cancel_asked) {
                        q.cancel_running();
                    }
                }
                let answer = self.handle(&w.line);
                let job = {
                    let (lock, _) = &*shared;
                    let mut q = lock.lock().unwrap_or_else(|e| e.into_inner());
                    let r = q.running.take();
                    let job = r.as_ref().and_then(|r| r.job);
                    if let (Some(n), Some(r)) = (job, r) {
                        // the client has the number of the job already: the answer waits for job_status
                        q.finished = Some((
                            n,
                            r.tool,
                            r.since.elapsed().as_secs_f64(),
                            answer.clone().unwrap_or_default(),
                        ));
                    }
                    job
                };
                if job.is_none() {
                    if let Some(a) = answer {
                        if let Err(e) = write(&out, &a) {
                            break Err(e);
                        }
                    }
                }
            };
            let (lock, wake) = &*shared;
            lock.lock().unwrap_or_else(|e| e.into_inner()).done = true;
            wake.notify_all();
            result
        })
    }

    /// How long after the time limit of a call the call is given to stop before it is answered as a job (`ROLIDIUM_MCP_GRACE_MS`, 10 s by default).
    fn grace() -> Duration {
        Duration::from_millis(
            std::env::var("ROLIDIUM_MCP_GRACE_MS")
                .ok()
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(10_000),
        )
    }
}

/// A message that waits to be carried out.
struct Waiting {
    id: Option<Value>,
    /// The tool of a `tools/call` (empty for the other messages).
    tool: String,
    since: std::time::Instant,
    line: String,
}

/// The call that is being carried out.
struct Running {
    id: Option<Value>,
    tool: String,
    since: std::time::Instant,
    /// The call ran over its limit and was answered with this number of a job.
    job: Option<u64>,
    /// In the live mode: the way to tell the window to stop the call.
    live_cancel: Option<crate::live::Canceller>,
    /// The client asked to stop this call.
    cancel_asked: bool,
}

/// What the loop of `serve` shares between its threads.
#[derive(Default)]
struct Queue {
    waiting: std::collections::VecDeque<Waiting>,
    running: Option<Running>,
    /// The job that is done and was not asked for yet: its number, its tool, how long it took and its answer (the JSON-RPC message).
    finished: Option<(u64, String, f64, String)>,
    jobs: u64,
    /// How many waiting calls the client cancelled (they were never carried out).
    dropped: u64,
    eof: bool,
    done: bool,
}

impl Queue {
    /// In the live mode: the window is told which calls wait behind the one it is carrying out.
    fn tell_window(&self) {
        if let Some(c) = self.running.as_ref().and_then(|r| r.live_cancel.as_ref()) {
            let tools: Vec<String> = self
                .waiting
                .iter()
                .map(|w| w.tool.clone())
                .filter(|t| !t.is_empty())
                .collect();
            c.note_queue(&tools);
        }
    }

    fn cancel_running(&mut self) {
        if let Some(r) = self.running.as_mut() {
            r.cancel_asked = true;
        }
        rolidium_kernel::request_cancel();
        crate::analyze::request_analysis_cancel();
        if let Some(c) = self.running.as_ref().and_then(|r| r.live_cancel.as_ref()) {
            c.cancel();
        }
    }

    fn status_text(&self, live: bool) -> (String, bool) {
        let mut t = String::new();
        match &self.running {
            Some(r) if !r.tool.is_empty() => {
                let secs = r.since.elapsed().as_secs_f64();
                t.push_str(&format!(
                    "running: '{}' for {:.0} s{}{}\n",
                    r.tool,
                    secs,
                    r.job.map_or(String::new(), |n| format!(" (job {n})")),
                    if live {
                        String::new()
                    } else {
                        progress_and_rest(secs)
                    }
                ));
            }
            _ => t.push_str("running: nothing\n"),
        }
        let waiting: Vec<&Waiting> = self.waiting.iter().filter(|w| !w.tool.is_empty()).collect();
        if waiting.is_empty() {
            t.push_str("waiting: nothing");
        } else {
            t.push_str(&format!("waiting: {} call(s)", waiting.len()));
            for (i, w) in waiting.iter().enumerate() {
                t.push_str(&format!(
                    "\n{}. '{}' for {:.0} s",
                    i + 1,
                    w.tool,
                    w.since.elapsed().as_secs_f64()
                ));
            }
        }
        if self.dropped > 0 {
            t.push_str(&format!(
                "\ncancelled by the client while they waited (never carried out): {}",
                self.dropped
            ));
        }
        (t, false)
    }

    fn job_status_text(&mut self) -> (String, bool) {
        if let Some(r) = self.running.as_ref().filter(|r| r.job.is_some()) {
            let secs = r.since.elapsed().as_secs_f64();
            return (
                format!(
                    "running: job {} '{}' for {:.0} s{}; {} call(s) wait behind it",
                    r.job.unwrap_or(0),
                    r.tool,
                    secs,
                    progress_and_rest(secs),
                    self.waiting.iter().filter(|w| !w.tool.is_empty()).count()
                ),
                false,
            );
        }
        match self.finished.take() {
            Some((n, tool, secs, answer)) => {
                // the answer of the call, as it would have been given
                let v: Value = serde_json::from_str(&answer).unwrap_or(Value::Null);
                let r = v.get("result");
                let text = r
                    .and_then(|r| r.get("content"))
                    .and_then(|c| c.get(0))
                    .and_then(|c| c.get("text"))
                    .and_then(Value::as_str)
                    .map(String::from)
                    .or_else(|| {
                        v.get("error")
                            .and_then(|e| e.get("message"))
                            .and_then(Value::as_str)
                            .map(String::from)
                    })
                    .unwrap_or_default();
                let is_error = r
                    .and_then(|r| r.get("isError"))
                    .and_then(Value::as_bool)
                    .unwrap_or(false)
                    || v.get("error").is_some();
                (
                    format!("done: job {n} '{tool}' took {secs:.0} s\n{text}"),
                    is_error,
                )
            }
            None => ("no job".to_string(), false),
        }
    }
}

// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The live MCP in the window. An AI agent (Claude Code, Claude Desktop) starts `rolidium mcp --live`, which connects to this window through a local channel
//! (`livehost.rs`) and hands over every tool call. The calls wait in a queue; one at a time is carried out on a thread of its own (the window stays free: the person can turn
//! the camera), on a copy of the document as it is at that moment, and the result replaces the document when the person has not changed it meanwhile (otherwise the call is
//! made again on the new state). Every call that changes the model is one or more normal steps of Undo. What changed is shown: a new or changed body is outlined for a moment,
//! a failed step is shown with a red frame and its message, and a caption and a counter name the step.

#![allow(deprecated)]

use super::history::HistKind;
use super::*;
use crate::i18n::{tr, trf};
use crate::livehost::{Answer, Host, HostEvent};
use rolidium_cli::mcp::Server;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Duration;

/// What the camera does between the steps of the agent.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CamMode {
    /// Moves to what was just changed and then back to the whole model.
    Follow,
    /// Slowly circles the model.
    Orbit,
    /// Stays where it is.
    Fixed,
}

impl CamMode {
    pub fn word(self) -> &'static str {
        match self {
            CamMode::Follow => "follow",
            CamMode::Orbit => "orbit",
            CamMode::Fixed => "fixed",
        }
    }
}

/// The state of the connection, as the window shows it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LiveStatus {
    /// Live MCP is not switched on and nobody is connected.
    Off,
    /// Switched on, no agent yet.
    Waiting,
    Connected,
    /// An agent was connected and is gone.
    Disconnected,
}

struct Ask {
    conn: u64,
    #[allow(dead_code)]
    client: String,
    root: Option<String>,
    reply: Sender<bool>,
    closed: Arc<AtomicBool>,
}

struct ExecIn {
    doc: Document,
    tool: String,
    args: serde_json::Value,
    base_rev: u64,
    /// The section and the X-ray of the window, for `render_view`.
    view: rolidium_cli::mcp::ViewState,
}

struct ExecOut {
    answer: Answer,
    after: Document,
    base_rev: u64,
    /// The bodies that are new or changed, with their boxes (min and max corner).
    changed: Vec<(BodyId, [f32; 6])>,
    /// The document has changed (also by a step that was counted and failed halfway: it is not, a failing call leaves the model as it was).
    modified: bool,
    /// The stable numbers of the bodies after the step (the camera tool `focus` and the X-ray of single bodies use them).
    numbers: rolidium_cli::numbers::Numbers,
    /// The result of an `analyze` of this step: the window shows the map of the stress on the body.
    analysis: Option<rolidium_cli::analyze::LastResult>,
}

struct Conn {
    id: u64,
    root: Option<String>,
    closed: Arc<AtomicBool>,
    to_exec: Sender<ExecIn>,
    from_exec: Receiver<ExecOut>,
}

struct Call {
    #[allow(dead_code)]
    conn: u64,
    tool: String,
    args: serde_json::Value,
    reply: Sender<Answer>,
    retries: u8,
}

struct Running {
    call: Call,
    since: Instant,
}

/// A body that was just made or changed: outlined for a moment.
pub struct Flash {
    #[allow(dead_code)]
    pub body: BodyId,
    pub lo: Vec3,
    pub hi: Vec3,
    pub start: Instant,
}

/// The caption of the step.
pub struct Caption {
    pub text: String,
    /// It came from the agent (it stays until the agent changes it); else it is the name of the operation.
    pub from_agent: bool,
    pub error: bool,
    #[allow(dead_code)]
    pub since: Instant,
}

pub struct LiveUi {
    host: Option<Host>,
    pub host_error: Option<String>,
    /// The button is on: an agent may connect without asking.
    pub enabled: bool,
    pub panel_open: bool,
    conn: Option<Conn>,
    asking: Option<Ask>,
    queue: VecDeque<Call>,
    /// The calls that wait in the bridge behind the one that the window has (their tools, in order), as the bridge last said.
    waiting: Vec<String>,
    running: Option<Running>,
    last_done: Option<Instant>,
    /// The shortest time between two steps (s).
    pub pace: f32,
    pub cam: CamMode,
    pub caption: Option<Caption>,
    pub steps: u32,
    pub flashes: Vec<Flash>,
    pub error_since: Option<Instant>,
    had_conn: bool,
    /// The person turned the camera: the automatic camera waits until then.
    user_cam_until: Option<Instant>,
    /// When the camera that followed a step returns to the whole model.
    return_at: Option<Instant>,
    /// Since when a snapshot waits for the end of a camera move (or a step still being drawn); after 15 s it is taken anyway.
    snap_wait: Option<Instant>,
    pub client_name: String,
    copied: Option<(&'static str, Instant)>,
    saved: Option<String>,
    next_try: Option<Instant>,
    last_tick: Option<Instant>,
    /// The stable numbers of the bodies as the last step of the agent left them.
    pub(super) numbers: rolidium_cli::numbers::Numbers,
}

impl Default for LiveUi {
    fn default() -> Self {
        LiveUi {
            host: None,
            host_error: None,
            enabled: false,
            panel_open: false,
            conn: None,
            asking: None,
            queue: VecDeque::new(),
            waiting: Vec::new(),
            running: None,
            last_done: None,
            pace: 1.0,
            cam: CamMode::Follow,
            caption: None,
            steps: 0,
            flashes: Vec::new(),
            error_since: None,
            had_conn: false,
            user_cam_until: None,
            return_at: None,
            snap_wait: None,
            client_name: String::new(),
            copied: None,
            saved: None,
            next_try: None,
            last_tick: None,
            numbers: Default::default(),
        }
    }
}

impl LiveUi {
    pub fn status(&self) -> LiveStatus {
        if self.conn.is_some() {
            LiveStatus::Connected
        } else if self.enabled {
            LiveStatus::Waiting
        } else if self.had_conn {
            LiveStatus::Disconnected
        } else {
            LiveStatus::Off
        }
    }

    pub fn connected(&self) -> bool {
        self.conn.is_some()
    }
}

/// The thread that carries out the calls of one connection on its own copy of the document.
/// `limit_secs`: the time limit of one call, the limit of Settings (D177; 0: none).
fn spawn_exec(root: Option<String>, limit_secs: u32) -> (Sender<ExecIn>, Receiver<ExecOut>) {
    let limit = if limit_secs == 0 {
        Duration::from_secs(86_400)
    } else {
        Duration::from_secs(u64::from(limit_secs))
    };
    let (tx_in, rx_in) = channel::<ExecIn>();
    let (tx_out, rx_out) = channel::<ExecOut>();
    let _ = std::thread::Builder::new()
        .name("rolidium-live-exec".into())
        .stack_size(256 << 20)
        .spawn(move || {
            let root_path = root.as_deref().map(std::path::Path::new);
            let mut server = Server::new(root_path, limit)
                .or_else(|_| Server::new(None, limit))
                .expect("a server without a root cannot fail");
            while let Ok(job) = rx_in.recv() {
                let before = job.doc.clone();
                let depth0 = job.doc.undo_depth();
                server.runner.doc = job.doc;
                server.view = job.view;
                let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    server.call_tool(&job.tool, &job.args)
                }));
                // one call of a tool is one step of Undo, however many commands it was made of (a body and its name)
                let grown = server.runner.doc.undo_depth().saturating_sub(depth0);
                if grown >= 2 {
                    server.runner.doc.merge_undo_steps(grown);
                }
                let answer = match r {
                    Ok(Ok(o)) => Answer {
                        text: o.text,
                        is_error: o.is_error,
                        image: o.image,
                    },
                    Ok(Err(e)) => Answer {
                        text: e,
                        is_error: true,
                        image: None,
                    },
                    Err(_) => Answer {
                        text: "Internal error while carrying out the tool; the model is unchanged.".into(),
                        is_error: true,
                        image: None,
                    },
                };
                let after = if answer.is_error {
                    before.clone()
                } else {
                    server.runner.doc.clone()
                };
                if answer.is_error {
                    // a failing call leaves the model as it was (the runner may have done part of a step)
                    server.runner.doc = before.clone();
                }
                // a new document and an opened file start their count of changes at zero, like the empty document before them: which document it is counts too
                let modified = after.revision() != before.revision() || after.lineage() != before.lineage();
                let mut changed = Vec::new();
                if modified {
                    for b in after.bodies() {
                        let old = before.bodies().iter().find(|o| o.id == b.id);
                        let same = old.is_some_and(|o| {
                            o.solid.shape_id() == b.solid.shape_id()
                                && o.color == b.color
                                && o.visible == b.visible
                                && before.face_colors_of(b.id) == after.face_colors_of(b.id)
                        });
                        if !same && b.visible {
                            if let Ok((lo, hi)) = b.solid.bounding_box() {
                                changed.push((
                                    b.id,
                                    [
                                        lo.x as f32,
                                        lo.y as f32,
                                        lo.z as f32,
                                        hi.x as f32,
                                        hi.y as f32,
                                        hi.z as f32,
                                    ],
                                ));
                            }
                        }
                    }
                }
                let _ = tx_out.send(ExecOut {
                    answer,
                    after,
                    base_rev: job.base_rev,
                    changed,
                    modified,
                    numbers: server.runner.numbers.clone(),
                    analysis: rolidium_cli::analyze::take_last_result(),
                });
            }
        });
    (tx_in, rx_out)
}

const VIEW_TOOLS: &[&str] = &[
    "camera",
    "camera_mode",
    "set_caption",
    "set_pace",
    "set_xray",
    "set_section",
    "snapshot_view",
    "save_document",
];

impl App {
    /// The body with this stable number (as the agent's last step numbered them).
    fn live_body(&self, n: usize) -> Option<BodyId> {
        self.live.numbers.body_id(&self.doc, n)
    }

    /// Starts to listen for agents (once, when the window starts). Without success (another window listens, no channel) the Live MCP simply is not there.
    pub(super) fn live_start(&mut self, ctx: &egui::Context) {
        if self.live.host.is_some() || self.selftest.is_some() || self.bench.is_some() {
            return;
        }
        // another window listens: look again every two seconds (when it is closed or killed this window takes its place over)
        if self.live.next_try.is_some_and(|t| t > Instant::now()) {
            ctx.request_repaint_after(Duration::from_secs(2));
            return;
        }
        if crate::livehost::START_RECORD.swap(false, Ordering::SeqCst) && !self.record.on {
            self.record_toggle(ctx);
        }
        let c = ctx.clone();
        match Host::start(Arc::new(move || c.request_repaint())) {
            Ok(h) => {
                self.live.host = Some(h);
                self.live.host_error = None;
                self.live.next_try = None;
            }
            Err(e) => {
                self.live.host_error = Some(e);
                self.live.next_try = Some(Instant::now() + Duration::from_secs(2));
            }
        }
        // `rolidium --live` (started by the agent, or by hand): on from the start
        if crate::livehost::START_LIVE.swap(false, Ordering::SeqCst) {
            self.live.enabled = true;
            self.live.panel_open = true;
        }
    }

    /// The button Live MCP in the View block: the first click switches it on and shows the panel (the window then lets an agent in without asking, and tells how to
    /// connect one); later clicks show and hide the panel (it is switched off in the panel).
    pub(super) fn live_button_clicked(&mut self) {
        if !self.live.enabled && !self.live.connected() {
            self.live.enabled = true;
            self.live.panel_open = true;
        } else {
            self.live.panel_open = !self.live.panel_open;
        }
    }

    /// Cuts the connection (the button Disconnect). What is queued is answered with an error.
    pub(super) fn live_disconnect(&mut self) {
        if let Some(c) = self.live.conn.take() {
            c.closed.store(true, Ordering::SeqCst);
        }
        for c in self.live.queue.drain(..) {
            let _ = c.reply.send(Answer {
                text: "The person disconnected the agent in the Rolidium window.".into(),
                is_error: true,
                image: None,
            });
        }
        if self.live.running.take().is_some() && self.busy == Busy::Command {
            self.busy = Busy::No;
        }
        self.live.had_conn = true;
    }

    /// Once a frame: takes what the channel brought, starts the next step, finishes the one that is done, moves the camera.
    pub(super) fn live_tick(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        let dt = self
            .live
            .last_tick
            .map_or(0.0, |t| (now - t).as_secs_f32())
            .min(0.2);
        self.live.last_tick = Some(now);
        // events of the channel
        let mut events = Vec::new();
        if let Some(h) = &self.live.host {
            while let Ok(e) = h.events.try_recv() {
                events.push(e);
            }
        }
        for e in events {
            match e {
                HostEvent::Hello {
                    conn,
                    client,
                    root,
                    reply,
                    closed,
                } => {
                    let ask = Ask {
                        conn,
                        client,
                        root,
                        reply,
                        closed,
                    };
                    if self.live.enabled {
                        self.live_accept(ask);
                    } else if self.live.asking.is_some() {
                        let _ = ask.reply.send(false);
                    } else {
                        self.live.asking = Some(ask);
                    }
                }
                HostEvent::Call {
                    conn,
                    tool,
                    args,
                    reply,
                } => {
                    if self.live.conn.as_ref().is_some_and(|c| c.id == conn) {
                        self.live.queue.push_back(Call {
                            conn,
                            tool,
                            args,
                            reply,
                            retries: 0,
                        });
                    } else {
                        let _ = reply.send(Answer {
                            text: "This connection is not (any more) allowed in the Rolidium window.".into(),
                            is_error: true,
                            image: None,
                        });
                    }
                }
                HostEvent::Queue { conn, tools } => {
                    if self.live.conn.as_ref().is_some_and(|c| c.id == conn) {
                        self.live.waiting = tools;
                    }
                }
                HostEvent::Gone { conn } => {
                    if self.live.conn.as_ref().is_some_and(|c| c.id == conn) {
                        self.live.conn = None;
                        self.live.waiting.clear();
                        if self.live.running.take().is_some() && self.busy == Busy::Command {
                            self.busy = Busy::No;
                        }
                        self.live.queue.clear();
                        self.live.had_conn = true;
                        self.set_status("The agent disconnected from the live MCP", false);
                    }
                    if self.live.asking.as_ref().is_some_and(|a| a.conn == conn) {
                        self.live.asking = None;
                    }
                }
            }
        }
        // the answer of the step that runs
        let mut done = None;
        if let (Some(_), Some(c)) = (&self.live.running, &self.live.conn) {
            if let Ok(out) = c.from_exec.try_recv() {
                done = Some(out);
            }
        }
        if let Some(out) = done {
            self.live_finish(out, ctx);
        }
        // the next call
        self.live_next(ctx);
        // the camera
        self.live_camera(ctx, dt);
        // what is shown for a moment goes
        self.live
            .flashes
            .retain(|f| f.start.elapsed().as_secs_f32() < 2.2);
        if self
            .live
            .error_since
            .is_some_and(|t| t.elapsed().as_secs_f32() > 6.0)
        {
            self.live.error_since = None;
        }
        if !self.live.flashes.is_empty()
            || self.live.error_since.is_some()
            || self.live.cam == CamMode::Orbit && self.live.conn.is_some()
        {
            ctx.request_repaint();
        }
    }

    fn live_accept(&mut self, ask: Ask) {
        // a new agent takes the place of the one that was there
        if let Some(old) = self.live.conn.take() {
            old.closed.store(true, Ordering::SeqCst);
        }
        let (to_exec, from_exec) = spawn_exec(ask.root.clone(), self.settings.op_limit_secs);
        let _ = ask.reply.send(true);
        self.live.client_name = ask.client.clone();
        self.live.conn = Some(Conn {
            id: ask.conn,
            root: ask.root,
            closed: ask.closed,
            to_exec,
            from_exec,
        });
        self.live.steps = 0;
        self.live.had_conn = true;
        self.live.caption = None;
        // the panel with the commands is not needed once an agent is there (it would cover the view); the indicator and the button stay
        self.live.panel_open = false;
        // what the person had begun by hand ends, as with Esc: no tool, no sketch mode, no fields at the cursor
        self.live_end_manual();
        self.set_status("An agent is connected to the live MCP", false);
    }

    /// Ends the tool and the sketch mode of the person (as Esc does), so that the steps of the agent show a window in the state Select. Called when an agent connects, before each step
    /// and after it: a step of the agent never starts, changes or leaves a tool of the person.
    pub(super) fn live_end_manual(&mut self) {
        if self.sk.is_some() {
            self.leave_sketch();
        }
        self.cancel_quick_sketch();
        self.plane_pick = false;
        self.trim.on = false;
        self.entity_sel = None;
        self.entity_multi.clear();
        self.cancel_pull();
        self.clear_selection();
        self.end_tools();
        self.tool = Tool::Select;
    }

    /// Starts the next call of the queue when the window is free and the pace allows it. A call of the view (camera, caption...) is done at once.
    fn live_next(&mut self, ctx: &egui::Context) {
        if self.live.running.is_some() || self.live.conn.is_none() {
            return;
        }
        while let Some(front) = self.live.queue.front() {
            let is_view = VIEW_TOOLS.contains(&front.tool.as_str());
            if is_view {
                // a picture is taken when the camera has arrived and the last step is drawn (not from the view as it was before the move)
                if front.tool == "snapshot_view" && (self.view_anim.is_some() || !self.idle()) {
                    let since = *self.live.snap_wait.get_or_insert_with(Instant::now);
                    if since.elapsed() < Duration::from_secs(15) {
                        ctx.request_repaint_after(Duration::from_millis(30));
                        return;
                    }
                }
                self.live.snap_wait = None;
                let call = self.live.queue.pop_front().unwrap();
                crate::logging::log(&format!("live: view tool {}", call.tool));
                let answer = self.live_view_tool(&call.tool, &call.args, ctx);
                let _ = call.reply.send(answer);
                continue;
            }
            // the document must be at rest, and the pace kept
            if !self.idle() || self.pull.is_some() {
                ctx.request_repaint_after(Duration::from_millis(100));
                return;
            }
            if let Some(t) = self.live.last_done {
                let wait = Duration::from_secs_f32(self.live.pace.max(0.0));
                if t.elapsed() < wait {
                    ctx.request_repaint_after(wait - t.elapsed());
                    return;
                }
            }
            let call = self.live.queue.pop_front().unwrap();
            // a cancel belongs to the call that was running when it came: every new call starts clean (R3-1: the flags of the kernel and of the analysis stayed set after a
            // cancelled analysis of the agent, and every later analysis of the live window was cancelled at its first mesh; the document is at rest here)
            self.new_job_begins();
            rolidium_kernel::reset_cancel();
            rolidium_cli::analyze::clear_analysis_cancel();
            // a finer mesh for the zoom that is being made would hold the kernel and keep the step waiting
            self.cancel_remesh();
            self.live_end_manual();
            let base_rev = self.doc.revision();
            let job = ExecIn {
                doc: self.doc.clone(),
                tool: call.tool.clone(),
                args: call.args.clone(),
                base_rev,
                view: rolidium_cli::mcp::ViewState {
                    section: self.view_clip(),
                    xray: self.xray,
                    xray_bodies: self.xray_bodies.iter().copied().collect(),
                    xray_transparency: self.xray_transparency,
                },
            };
            if let Some(c) = &self.live.conn {
                if c.to_exec.send(job).is_err() {
                    let _ = call.reply.send(Answer {
                        text: "The thread of the live MCP has stopped; reconnect the agent.".into(),
                        is_error: true,
                        image: None,
                    });
                    return;
                }
            }
            crate::logging::log(&format!("live: starts {} {}", call.tool, call.args));
            // the window is "computing" while the step of the agent runs: no stale display meshes, no finer mesh for the zoom in the way, and the Cancel button and Esc work
            self.busy = Busy::Command;
            self.live.running = Some(Running {
                call,
                since: Instant::now(),
            });
            self.set_status(
                trf(
                    "Agent: {}",
                    &[call_label(&self.live.running.as_ref().unwrap().call)],
                ),
                false,
            );
            ctx.request_repaint();
            return;
        }
    }

    /// The step is done: the document of the thread replaces ours when ours was not changed meanwhile.
    fn live_finish(&mut self, mut out: ExecOut, ctx: &egui::Context) {
        let Some(running) = self.live.running.take() else {
            return;
        };
        if self.busy == Busy::Command {
            self.busy = Busy::No;
        }
        let mut call = running.call;
        self.live.numbers = out.numbers.clone();
        crate::logging::log(&format!(
            "live: done {} error {} modified {}",
            call.tool, out.answer.is_error, out.modified
        ));
        if out.modified && out.base_rev != self.doc.revision() {
            // the person changed the model while the agent's step was calculated: the step is made again on the new state
            if call.retries < 3 {
                call.retries += 1;
                self.live.queue.push_front(call);
                self.set_status(
                    "You changed the model while the agent worked: its step is made again on your version",
                    false,
                );
                return;
            }
            let _ = call.reply.send(Answer {
                text: "The model was changed in the window while this step was calculated, three times; the step was not made. Call it again.".into(),
                is_error: true,
                image: None,
            });
            return;
        }
        self.live.last_done = Some(Instant::now());
        self.live.steps += 1;
        let label = call_label(&call);
        if out.answer.is_error {
            // a failed step is shown, with its message, and stays visible
            self.live.error_since = Some(Instant::now());
            let first = out.answer.text.lines().next().unwrap_or("").to_string();
            self.live.caption = Some(Caption {
                text: format!("{label}: {first}"),
                from_agent: false,
                error: true,
                since: Instant::now(),
            });
            self.set_status(format!("Agent step failed: {first}"), true);
            // (the history keeps the name of the tool: the caption is made in the language of the window when it is shown)
            self.live_record_event(true, &call.tool, &first);
        } else if out.modified {
            let lo_hi: Vec<(BodyId, Vec3, Vec3)> = out
                .changed
                .iter()
                .map(|(id, b)| (*id, Vec3::new(b[0], b[1], b[2]), Vec3::new(b[3], b[4], b[5])))
                .collect();
            self.doc = out.after;
            self.after_history_jump("Agent step");
            // a sketch that the step used is closed; the window stays in the state Select
            self.live_end_manual();
            let name = self.doc.undo_label().unwrap_or("").to_string();
            if self.live.caption.as_ref().is_none_or(|c| !c.from_agent) {
                self.live.caption = Some(Caption {
                    // what the agent called, not the last small command inside it (a name given to a new body is a Rename)
                    text: if name.is_empty() || call.tool.starts_with("add_") || call.tool == "pull_region" {
                        label.clone()
                    } else {
                        tr(&name)
                    },
                    from_agent: false,
                    error: false,
                    since: Instant::now(),
                });
            }
            let now = Instant::now();
            for (id, lo, hi) in &lo_hi {
                self.live.flashes.push(Flash {
                    body: *id,
                    lo: *lo,
                    hi: *hi,
                    start: now,
                });
            }
            if self.live.flashes.len() > 40 {
                let n = self.live.flashes.len() - 40;
                self.live.flashes.drain(..n);
            }
            self.live_follow(&lo_hi);
            match call.tool.as_str() {
                "undo" => self.history_push(HistKind::Undo, "", ""),
                "redo" => self.history_push(HistKind::Redo, "", ""),
                _ => self.live_record_event(false, &label, ""),
            }
        }
        // the map of the stress that the agent calculated is shown on the body (after the document of the step is the one of the window)
        if !out.answer.is_error {
            if let Some(r) = out.analysis.take() {
                self.analysis_from_agent(r);
            }
        }
        let _ = call.reply.send(out.answer);
        ctx.request_repaint();
    }

    /// The camera goes to what was changed (Follow mode) and returns to the whole model after a while.
    fn live_follow(&mut self, changed: &[(BodyId, Vec3, Vec3)]) {
        if self.live.cam != CamMode::Follow || changed.is_empty() {
            return;
        }
        if self.live.user_cam_until.is_some_and(|t| t > Instant::now()) {
            return;
        }
        let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        for (_, a, b) in changed {
            lo = lo.min(*a);
            hi = hi.max(*b);
        }
        let mut to = self.camera;
        to.target = (lo + hi) * 0.5;
        let radius = ((hi - lo).length() * 0.5).max(5.0);
        let close = radius / (to.fov_y * 0.5).sin() * 1.6;
        // not closer than what shows the whole model's neighbourhood sensibly, not farther than the whole model
        let (mut slo, mut shi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        scene_bounds(&self.meshes, &mut slo, &mut shi);
        let whole = if slo.x <= shi.x {
            ((shi - slo).length() * 0.5).max(1.0) / (to.fov_y * 0.5).sin() * 1.1
        } else {
            close
        };
        to.distance = close.min(whole).max(whole * 0.25);
        self.animate_to(to);
        self.live.return_at = Some(
            Instant::now() + Duration::from_millis(1800) + Duration::from_secs_f32(self.live.pace.min(2.0)),
        );
    }

    fn live_camera(&mut self, ctx: &egui::Context, dt: f32) {
        // the mouse of the person always wins
        let touched = ctx.input(|i| {
            i.pointer.any_pressed()
                || i.pointer.is_decidedly_dragging()
                || i.smooth_scroll_delta != Vec2::ZERO
        });
        if touched && self.live.conn.is_some() {
            self.live.user_cam_until = Some(Instant::now() + Duration::from_secs(8));
            self.live.return_at = None;
        }
        if self.live.conn.is_none() {
            return;
        }
        let free = self.live.user_cam_until.is_none_or(|t| t <= Instant::now());
        if self.live.cam == CamMode::Orbit && free && self.view_anim.is_none() {
            self.camera.yaw += dt * 0.18;
            self.layers_changed = true;
        }
        if let Some(t) = self.live.return_at {
            if Instant::now() >= t {
                self.live.return_at = None;
                if free && self.live.cam == CamMode::Follow && self.live.queue.is_empty()
                    || free && self.live.cam == CamMode::Follow && self.live.running.is_none()
                {
                    self.fit_all();
                }
            }
        }
    }

    /// The commands of the view that the agent gives: camera, caption, pace, X-ray, snapshot.
    fn live_view_tool(&mut self, tool: &str, args: &serde_json::Value, ctx: &egui::Context) -> Answer {
        ctx.request_repaint();
        let ok = |t: &str| Answer {
            text: t.to_string(),
            is_error: false,
            image: None,
        };
        let bad = |t: String| Answer {
            text: t,
            is_error: true,
            image: None,
        };
        let num = |k: &str| args.get(k).and_then(|v| v.as_f64());
        match tool {
            "set_caption" => {
                let text = args
                    .get("text")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string();
                if text.chars().count() > 100 {
                    return bad("The caption is at most 100 characters.".into());
                }
                self.live.caption = if text.is_empty() {
                    None
                } else {
                    Some(Caption {
                        text,
                        from_agent: true,
                        error: false,
                        since: Instant::now(),
                    })
                };
                ok("caption set")
            }
            "set_pace" => {
                let Some(s) = num("seconds").filter(|s| (0.0..=5.0).contains(s)) else {
                    return bad("seconds must be a number between 0 and 5".into());
                };
                self.live.pace = s as f32;
                ok(&format!("the shortest time between steps is {s} s"))
            }
            "camera_mode" => {
                let m = match args.get("mode").and_then(|v| v.as_str()) {
                    Some("follow") => CamMode::Follow,
                    Some("orbit") => CamMode::Orbit,
                    Some("fixed") => CamMode::Fixed,
                    _ => return bad("mode must be follow, orbit or fixed".into()),
                };
                self.live.cam = m;
                ok(&format!("camera mode {}", m.word()))
            }
            "set_xray" => {
                let on = match args.get("state").and_then(|v| v.as_str()) {
                    Some("on") => true,
                    Some("off") => false,
                    _ => return bad("state must be on or off".into()),
                };
                if let Some(t) = num("transparency") {
                    self.xray_transparency = t.clamp(0.0, 0.95) as f32;
                    self.layers_changed = true;
                }
                // `bodies`: only these bodies are half transparent (the others stay solid); without it the whole view
                if let Some(list) = args.get("bodies").and_then(|v| v.as_array()) {
                    let mut ids = Vec::new();
                    for n in list.iter().filter_map(|v| v.as_u64()) {
                        match self.live_body(n as usize) {
                            Some(id) => ids.push(id),
                            None => return bad(format!("there is no body {n}")),
                        }
                    }
                    for id in &ids {
                        if on {
                            self.xray_bodies.insert(*id);
                        } else {
                            self.xray_bodies.remove(id);
                        }
                    }
                    self.layers_changed = true;
                    return ok(&format!(
                        "X-ray {} for {} body(ies)",
                        if on { "on" } else { "off" },
                        ids.len()
                    ));
                }
                if self.xray != on {
                    self.toggle_xray();
                }
                if !on {
                    self.xray_bodies.clear();
                    self.layers_changed = true;
                }
                ok(if on { "X-ray on" } else { "X-ray off" })
            }
            "set_section" => {
                // a section of the picture: a plane across the model, the cut is coloured (the model is not changed)
                match args.get("state").and_then(|v| v.as_str()) {
                    Some("off") => {
                        if self.section.on {
                            self.toggle_section();
                        }
                        return ok("section off");
                    }
                    Some("on") => {}
                    _ => return bad("state must be on or off".into()),
                }
                let axis = match args.get("axis").and_then(|v| v.as_str()) {
                    Some("x") => 0,
                    Some("y") => 1,
                    Some("z") => 2,
                    _ => return bad("axis must be x, y or z".into()),
                };
                if !self.section.on {
                    self.toggle_section();
                }
                self.section.axis = axis;
                self.section_range_pub();
                self.section.pos = match num("position") {
                    Some(p) => p,
                    None => (self.section.lo + self.section.hi) / 2.0,
                };
                self.section.flip = args.get("flip").and_then(|v| v.as_bool()).unwrap_or(false);
                self.pick_dirty = true;
                self.layers_changed = true;
                ok(&format!(
                    "section across {} at {:.3} mm (the model spans {:.3} to {:.3} along it)",
                    ["x", "y", "z"][axis],
                    self.section.pos,
                    self.section.lo,
                    self.section.hi
                ))
            }
            "camera" => {
                // the camera is the agent's now: the mode that moves it by itself (follow, orbit) would take the view away again
                let mode_note = if self.live.cam != CamMode::Fixed {
                    self.live.cam = CamMode::Fixed;
                    " The camera mode is now fixed (a manual camera call ends follow and orbit; camera_mode sets it again)."
                } else {
                    ""
                };
                // an animation that runs is finished first, so that the turn goes from where the view is going
                let mut to = self.view_anim.map_or(self.camera, |a| a.to);
                let view = args.get("view").and_then(|v| v.as_str());
                let from = args.get("from").and_then(|v| v.as_str());
                if view.is_some() && from.is_some() {
                    return bad("give `view` or `from`, not both".into());
                }
                let mut relative = false;
                let mut named = String::new();
                if let Some(side) = from {
                    let Some(sv) = StandardView::from_side(side) else {
                        return bad(format!(
                            "from must be one of +x, -x, +y, -y, +z, -z (not '{side}')"
                        ));
                    };
                    to.set_view(sv);
                    relative = true;
                    named = format!("view from {side}");
                }
                if let Some(v) = view {
                    match v {
                        "iso" | "top" | "bottom" | "front" | "back" | "left" | "right" => {
                            let sv = match v {
                                "top" => StandardView::Top,
                                "bottom" => StandardView::Bottom,
                                "front" => StandardView::Front,
                                "back" => StandardView::Back,
                                "left" => StandardView::Left,
                                "right" => StandardView::Right,
                                _ => StandardView::Isometric,
                            };
                            to.set_view(sv);
                            named = format!("view {v}: the observer stands on {}", sv.observer());
                        }
                        "overview" => {
                            let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
                            scene_bounds(&self.meshes, &mut lo, &mut hi);
                            if lo.x <= hi.x {
                                to.fit(lo, hi);
                            }
                            named = "view overview (the whole model, the direction as it was)".into();
                        }
                        other => return bad(format!("unknown view '{other}'")),
                    }
                    relative = true;
                }
                // with a view the angles turn it (azimuth 90 from `front` is the view from +x), without a view they are the place of the observer (azimuth 0 = from -y)
                if num("azimuth").is_some() || num("elevation").is_some() {
                    to.turn_deg(
                        relative,
                        num("azimuth").map(|a| a as f32),
                        num("elevation").map(|e| e as f32),
                    );
                    if named.is_empty() {
                        named = "view by angles".into();
                    } else {
                        named.push_str(", turned by the angles");
                    }
                }
                if let Some(n) = num("focus") {
                    let Some(b) = self
                        .live_body(n as usize)
                        .and_then(|id| self.doc.bodies().iter().find(|b| b.id == id))
                    else {
                        return bad(format!("there is no body {n}"));
                    };
                    if let Some(m) = self.meshes.iter().find(|m| m.id == b.id) {
                        let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
                        for p in &m.mesh.positions {
                            lo = lo.min(*p);
                            hi = hi.max(*p);
                        }
                        let keep = to;
                        to.fit(lo, hi);
                        to.yaw = keep.yaw;
                        to.pitch = keep.pitch;
                    }
                }
                self.live.return_at = None;
                self.animate_to(to);
                let eye = to.eye() - to.target;
                ok(&format!(
                    "camera moved ({}{}). The observer is at azimuth {:.0}, elevation {:.0} degrees. snapshot_view waits for the move to end.{mode_note}",
                    if named.is_empty() { "same direction" } else { &named },
                    if num("focus").is_some() { ", focus on a body" } else { "" },
                    (eye.y.atan2(eye.x).to_degrees() + 90.0 + 540.0) % 360.0 - 180.0,
                    to.pitch.to_degrees()
                ))
            }
            "save_document" => self.live_save(args),
            "snapshot_view" => {
                let w = num("width").unwrap_or(960.0).clamp(64.0, 2048.0) as u32;
                let h = num("height").unwrap_or(540.0).clamp(64.0, 2048.0) as u32;
                // with the section on the picture shows the whole cut (the camera of the picture is turned and fitted; the view of the window is not touched)
                let section = self.view_clip().is_some();
                self.snapshot_section_view = section;
                let made = self.live_snapshot(w, h);
                self.snapshot_section_view = false;
                match made {
                    Ok(png) => Answer {
                        text: format!(
                            "a picture of the live view, {w} x {h} pixels{}",
                            if section {
                                "; the section is on: the picture is taken from where the whole cut is seen"
                            } else {
                                ""
                            }
                        ),
                        is_error: false,
                        image: Some(png),
                    },
                    Err(e) => bad(e),
                }
            }
            _ => bad(format!("unknown tool {tool}")),
        }
    }

    /// `save_document` of the agent: the window saves its document (with the history of the build and a picture of the view) in a file under the folder of the agent.
    fn live_save(&mut self, args: &serde_json::Value) -> Answer {
        let bad = |t: String| Answer {
            text: t,
            is_error: true,
            image: None,
        };
        let Some(root) = self.live.conn.as_ref().and_then(|c| c.root.clone()) else {
            return bad("File access is disabled: start the server with --root <directory>.".into());
        };
        let rel = match args.get("path").and_then(|v| v.as_str()) {
            Some(p) => p.to_string(),
            None => match &self.file_path {
                Some(p) => p
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default(),
                None => return bad(
                    "save_document needs a path (for example part.rolidium): the document has no file yet."
                        .into(),
                ),
            },
        };
        let rel_path = std::path::Path::new(&rel);
        if rel_path.is_absolute()
            || rel_path
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir))
        {
            return bad("The path must lie inside the folder of the agent (no absolute path, no ..).".into());
        }
        let mut name = rel.clone();
        if !name.to_lowercase().ends_with(".rolidium") {
            name.push_str(".rolidium");
        }
        let root_dir = std::path::PathBuf::from(&root);
        let full = root_dir.join(&name);
        let parent = full.parent().unwrap_or(&root_dir).to_path_buf();
        let ok_parent = std::fs::create_dir_all(&parent).is_ok()
            && parent
                .canonicalize()
                .ok()
                .zip(root_dir.canonicalize().ok())
                .is_some_and(|(p, r)| p.starts_with(r));
        if !ok_parent {
            return bad("The path leaves the folder of the agent.".into());
        }
        // `bodies`: only these bodies are written (the document and its file name stay as they are)
        let part = if let Some(list) = args.get("bodies").and_then(|v| v.as_array()) {
            let mut keep = Vec::new();
            for n in list.iter().filter_map(|v| v.as_u64()) {
                match self.live_body(n as usize) {
                    Some(id) => keep.push(id),
                    None => return bad(format!("there is no body {n}")),
                }
            }
            match rolidium_cli::document_with_only(&self.doc, &keep) {
                Ok(d) => Some((d, keep.len())),
                Err(e) => return bad(e),
            }
        } else {
            None
        };
        let mut doc = part.as_ref().map_or_else(|| self.doc.clone(), |p| p.0.clone());
        if part.is_none() {
            self.put_history_in(&mut doc);
        }
        let png = self.live_snapshot(320, 240).ok();
        match rolidium_doc::file::save_to_bytes(&doc, png.as_deref(), env!("CARGO_PKG_VERSION"))
            .map_err(|e| e.to_string())
            .and_then(|b| {
                rolidium_doc::file::save_atomic(&full, &b)
                    .map_err(|e| e.to_string())
                    .map(|_| b.len())
            }) {
            Ok(n) if part.is_some() => Answer {
                text: format!(
                    "saved {} with {} of {} bodies ({} bytes; the document in the window is not changed)",
                    name,
                    part.as_ref().map_or(0, |p| p.1),
                    self.doc.bodies().len(),
                    n
                ),
                is_error: false,
                image: None,
            },
            Ok(n) => {
                self.doc.mark_saved_state(self.doc.state().clone());
                self.file_path = Some(full.clone());
                Answer {
                    text: format!(
                        "saved {} ({} bytes, with the history of {} steps)",
                        name,
                        n,
                        self.history.len()
                    ),
                    is_error: false,
                    image: None,
                }
            }
            Err(e) => bad(format!("The file could not be written: {e}")),
        }
    }

    /// A picture of the view as the window shows it now.
    pub(super) fn live_snapshot(&mut self, w: u32, h: u32) -> Result<Vec<u8>, String> {
        let gpu = self.gpu_handle().ok_or("no graphics device")?;
        let meshes: Vec<MeshEntry> = self
            .meshes
            .iter()
            .filter(|m| m.id != meshops::PREVIEW_ID)
            .cloned()
            .collect();
        if meshes.is_empty() {
            return Err("There is nothing to draw yet: the document has no body.".into());
        }
        let mut cam = self.camera;
        // a section that the camera of the window does not look at (the observer stands on the kept side, where the cut is hidden), or only at a part of it: the picture is taken from
        // where the whole cut is seen. The view of the window stays as the person has it.
        if let (Some(plane), Some((lo, hi))) = (self.view_clip(), self.model_box_pub()) {
            let n = glam::Vec3::new(plane[0], plane[1], plane[2]);
            let hidden = n.dot(cam.eye() - cam.target) > 0.0;
            if hidden || self.snapshot_section_view {
                cam.look_at_section(plane, lo.as_vec3(), hi.as_vec3());
            }
        }
        // the window's own camera is for the shape of the viewport; the picture has the shape that was asked for
        if self.viewport_rect.width() > 1.0
            && (self.viewport_rect.width() / self.viewport_rect.height() - w as f32 / h as f32).abs() > 0.05
        {
            cam.distance *= 1.0;
        }
        crate::worker::render_png(
            &gpu,
            &meshes,
            Some(cam),
            [w, h],
            &crate::worker::PictureView {
                xray: self.xray,
                xray_bodies: self.xray_bodies.iter().copied().collect(),
                clip: self.view_clip(),
                xray_alpha: 1.0 - self.xray_transparency,
                result: if self.analysis_active() {
                    self.analysis
                        .view
                        .as_ref()
                        .map(|v| (v.surface.clone(), self.analysis_scale(&self.egui_ctx)))
                } else {
                    None
                },
                hidden: self.analysis_hidden(),
                layers: self.analysis_layers(),
                notes: self.analysis_notes(),
            },
        )
        .ok_or_else(|| "the picture could not be drawn".to_string())
    }

    /// What the live MCP draws over the view: the connection indicator, the outlines of what changed, the red frame of a failed step, the caption and the counter.
    pub(super) fn live_overlay(&mut self, ctx: &egui::Context, vr: Rect) {
        self.live_panel(ctx);
        self.live_ask_window(ctx);
        if self.live.conn.is_none() && self.live.flashes.is_empty() && self.live.caption.is_none() {
            return;
        }
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("live_overlay"),
        ));
        let dark = ctx.global_style().visuals.dark_mode;
        // outlines of what was just made or changed
        for f in &self.live.flashes {
            let t = f.start.elapsed().as_secs_f32();
            let alpha = (1.0 - (t / 2.2)).clamp(0.0, 1.0);
            // grows from the middle during the first 0.35 s, then pulses once
            let grow = (t / 0.35).min(1.0);
            let c = (f.lo + f.hi) * 0.5;
            let (lo, hi) = (c + (f.lo - c) * grow, c + (f.hi - c) * grow);
            let corners = [
                Vec3::new(lo.x, lo.y, lo.z),
                Vec3::new(hi.x, lo.y, lo.z),
                Vec3::new(hi.x, hi.y, lo.z),
                Vec3::new(lo.x, hi.y, lo.z),
                Vec3::new(lo.x, lo.y, hi.z),
                Vec3::new(hi.x, lo.y, hi.z),
                Vec3::new(hi.x, hi.y, hi.z),
                Vec3::new(lo.x, hi.y, hi.z),
            ];
            let pts: Vec<Option<Pos2>> = corners.iter().map(|p| self.project(*p, vr)).collect();
            let col = Color32::from_rgba_unmultiplied(255, 170, 40, (255.0 * alpha) as u8);
            let w = 2.0 + 2.0 * (1.0 - alpha);
            for (a, b) in [
                (0, 1),
                (1, 2),
                (2, 3),
                (3, 0),
                (4, 5),
                (5, 6),
                (6, 7),
                (7, 4),
                (0, 4),
                (1, 5),
                (2, 6),
                (3, 7),
            ] {
                if let (Some(p), Some(q)) = (pts[a], pts[b]) {
                    painter.line_segment([p, q], Stroke::new(w, col));
                }
            }
        }
        // a failed step: a red frame round the view
        if let Some(t) = self.live.error_since {
            let a = (1.0 - t.elapsed().as_secs_f32() / 6.0).clamp(0.0, 1.0);
            let col = Color32::from_rgba_unmultiplied(230, 40, 40, (230.0 * a.sqrt()) as u8);
            painter.rect_stroke(
                vr.shrink(3.0),
                0.0,
                Stroke::new(6.0, col),
                egui::StrokeKind::Inside,
            );
        }
        // the caption, bottom left, and the counter, top right
        if let Some(cap) = &self.live.caption {
            let font = egui::FontId::proportional(20.0);
            let galley = painter.layout(
                cap.text.clone(),
                font,
                Color32::WHITE,
                (vr.width() * 0.7).max(200.0),
            );
            let pad = Vec2::new(12.0, 8.0);
            let size = galley.size() + pad * 2.0;
            let pos = Pos2::new(vr.min.x + 16.0, vr.max.y - 16.0 - size.y);
            let bg = if cap.error {
                Color32::from_rgba_unmultiplied(170, 25, 25, 235)
            } else if dark {
                Color32::from_rgba_unmultiplied(15, 18, 24, 215)
            } else {
                Color32::from_rgba_unmultiplied(25, 30, 40, 215)
            };
            painter.rect_filled(Rect::from_min_size(pos, size), 8.0, bg);
            painter.galley(pos + pad, galley, Color32::WHITE);
        }
        if self.live.conn.is_some() {
            let mut text = trf("Step {}", &[self.live.steps.to_string()]);
            // what the agent runs now and what waits behind it in its queue
            if let Some(r) = &self.live.running {
                text.push_str(&format!(
                    "\n{}",
                    trf(
                        "Running: {} ({} s)",
                        &[
                            r.call.tool.clone(),
                            format!("{:.0}", r.since.elapsed().as_secs_f64())
                        ],
                    )
                ));
            }
            if !self.live.waiting.is_empty() {
                let shown: Vec<&str> = self.live.waiting.iter().take(5).map(|t| t.as_str()).collect();
                text.push_str(&format!(
                    "\n{}",
                    trf(
                        "Waiting: {} ({})",
                        &[
                            self.live.waiting.len().to_string(),
                            format!(
                                "{}{}",
                                shown.join(", "),
                                if self.live.waiting.len() > shown.len() {
                                    ", ..."
                                } else {
                                    ""
                                }
                            ),
                        ],
                    )
                ));
            }
            let font = egui::FontId::proportional(16.0);
            let galley = painter.layout_no_wrap(text, font, Color32::WHITE);
            let size = galley.size() + Vec2::new(20.0, 10.0);
            let pos = Pos2::new(vr.max.x - 16.0 - size.x, vr.min.y + 16.0 + 30.0);
            painter.rect_filled(
                Rect::from_min_size(pos, size),
                8.0,
                Color32::from_rgba_unmultiplied(15, 18, 24, 215),
            );
            painter.galley(pos + Vec2::new(10.0, 5.0), galley, Color32::WHITE);
        }
    }

    /// The prominent indicator that an agent is connected, with the button Disconnect (top of the view).
    pub(super) fn live_indicator(&mut self, ctx: &egui::Context, vr: Rect) {
        if self.live.conn.is_none() || self.record.on {
            return;
        }
        let mut cut = false;
        egui::Area::new(egui::Id::new("live_indicator"))
            .fixed_pos(Pos2::new(vr.max.x - 260.0, vr.min.y + 10.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(Color32::from_rgb(190, 40, 40))
                    .corner_radius(8.0)
                    .inner_margin(egui::Margin::symmetric(10, 5))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(format!("● {}", tr("AGENT CONNECTED")))
                                    .color(Color32::WHITE)
                                    .strong(),
                            );
                            let r = ui.button(tr("Disconnect"));
                            self.probe_widget("live_disconnect", r.rect);
                            if r.clicked() {
                                cut = true;
                            }
                        });
                    });
            });
        if cut {
            self.live_disconnect();
            self.set_status("The agent was disconnected", false);
        }
    }

    fn live_ask_window(&mut self, ctx: &egui::Context) {
        let Some(ask) = &self.live.asking else { return };
        let client = ask.client.clone();
        let root = ask.root.clone();
        let (mut allow, mut refuse) = (false, false);
        egui::Window::new(tr("An agent wants to connect"))
            .collapsible(false)
            .resizable(false)
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_TOP, [0.0, 90.0])
            .show(ctx, |ui| {
                ui.set_max_width(430.0);
                ui.label(trf("An AI agent ({}) asks to work in this window: it would add and change bodies, and you would watch it. It can read and write files only in the folder {}.", &[client, root.unwrap_or_else(|| tr("(none: no files)"))]));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let r = ui.button(tr("Allow"));
                    self.probe_widget("live_allow", r.rect);
                    if r.clicked() {
                        allow = true;
                    }
                    let r = ui.button(tr("Refuse"));
                    self.probe_widget("live_refuse", r.rect);
                    if r.clicked() {
                        refuse = true;
                    }
                });
            });
        if allow {
            if let Some(a) = self.live.asking.take() {
                self.live_accept(a);
            }
        } else if refuse {
            if let Some(a) = self.live.asking.take() {
                let _ = a.reply.send(false);
            }
        }
    }

    /// The window of the Live MCP: the state, how to connect an agent (commands with Copy), the pace, the camera.
    fn live_panel(&mut self, ctx: &egui::Context) {
        if !self.live.panel_open || self.record.on {
            return;
        }
        let mut open = true;
        let root = self.live_root_text();
        let (code, json) = rolidium_cli::live::registration(&root);
        egui::Window::new(tr("Live MCP"))
            .open(&mut open)
            .collapsible(false)
            .default_width(520.0)
            .anchor(egui::Align2::RIGHT_TOP, [-20.0, 60.0])
            .show(ctx, |ui| {
                let status = self.live.status();
                let (text, color) = match status {
                    LiveStatus::Waiting if self.live.host.is_none() => (tr("Not listening"), Color32::from_rgb(230, 120, 60)),
                    LiveStatus::Off => (tr("Off"), Color32::GRAY),
                    LiveStatus::Waiting => (tr("Waiting for an agent"), Color32::from_rgb(230, 170, 40)),
                    LiveStatus::Connected => (
                        trf("Connected: {}", std::slice::from_ref(&self.live.client_name)),
                        Color32::from_rgb(60, 190, 90),
                    ),
                    LiveStatus::Disconnected => (tr("The agent disconnected"), Color32::from_rgb(220, 90, 90)),
                };
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("●").color(color));
                    ui.label(egui::RichText::new(text).strong());
                    let mut on = self.live.enabled;
                    let r = ui.checkbox(&mut on, tr("Switched on"));
                    self.probe_widget("live_switch", r.rect);
                    if r.changed() {
                        self.live.enabled = on;
                        if !on {
                            self.live_disconnect();
                        }
                    }
                    if self.live.conn.is_some() {
                        let r = ui.button(tr("Disconnect"));
                        if r.clicked() {
                            self.live_disconnect();
                        }
                    }
                });
                // what the agent is doing now and what waits behind it
                if let Some(r) = &self.live.running {
                    ui.label(trf(
                        "Running: {} ({} s)",
                        &[r.call.tool.clone(), format!("{:.0}", r.since.elapsed().as_secs_f64())],
                    ));
                    ctx.request_repaint_after(std::time::Duration::from_millis(500));
                }
                if !self.live.waiting.is_empty() {
                    let shown: Vec<&str> = self.live.waiting.iter().take(6).map(|t| t.as_str()).collect();
                    ui.label(trf(
                        "Waiting: {} ({})",
                        &[
                            self.live.waiting.len().to_string(),
                            format!("{}{}", shown.join(", "), if self.live.waiting.len() > shown.len() { ", ..." } else { "" }),
                        ],
                    ));
                }
                if let Some(e) = self.live.host_error.clone() {
                    ui.colored_label(Color32::from_rgb(230, 120, 60), trf("The Live MCP cannot listen: {}", std::slice::from_ref(&e)));
                    ui.label(tr("Another Rolidium window already listens for agents on this computer. Close that window: this one takes its place over by itself after a moment (or press Try again). Or start this window with its own channel: ROLIDIUM_LIVE_CHANNEL=<a file name> (and give the same variable to the agent's command)."));
                    let r = ui.button(tr("Try again"));
                    self.probe_widget("live_retry", r.rect);
                    if r.clicked() {
                        self.live_retry_listen(ctx);
                    }
                }
                ui.separator();
                ui.label(tr("An AI agent (Claude Code or Claude Desktop) can build a model in this window while you watch. It talks to this window through a channel on this computer only: no network, no port. Connect the agent once with the command below, then ask it to build something."));
                ui.add_space(4.0);
                ui.label(egui::RichText::new(tr("1. Claude Code: paste this in a terminal (once)")).strong());
                let mut shown = code.clone();
                ui.add(egui::TextEdit::multiline(&mut shown).desired_rows(2).desired_width(f32::INFINITY).font(egui::TextStyle::Monospace));
                self.live_copy_row(ui, "code", &code);
                ui.add_space(4.0);
                ui.label(egui::RichText::new(tr("2. Claude Desktop: add this to claude_desktop_config.json")).strong());
                let mut shown = json.clone();
                ui.add(egui::TextEdit::multiline(&mut shown).desired_rows(7).desired_width(f32::INFINITY).font(egui::TextStyle::Monospace));
                self.live_copy_row(ui, "json", &json);
                // a backup for a computer where the clipboard does not work: the same text in a file in the home folder
                ui.horizontal(|ui| {
                    let r = ui.button(tr("Save to a file"));
                    self.probe_widget("live_save_file", r.rect);
                    if r.clicked() {
                        self.live.saved = Some(match Self::live_save_commands(&code, &json) {
                            Ok(p) => trf("Saved: {}", &[p]),
                            Err(e) => trf("Could not save: {}", &[e]),
                        });
                    }
                    if let Some(t) = &self.live.saved {
                        ui.label(t.clone());
                    }
                });
                ui.label(egui::RichText::new(tr("The same commands are printed by: rolidium mcp-config")).weak());
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label(tr("Shortest time between steps (s)"));
                    let r = ui.add(crate::numfield::slider(&mut self.live.pace, 0.0..=5.0).step_by(0.1));
                    self.probe_widget("live_pace", r.rect);
                });
                ui.horizontal(|ui| {
                    ui.label(tr("Camera"));
                    ui.selectable_value(&mut self.live.cam, CamMode::Follow, tr("Follow the build"));
                    ui.selectable_value(&mut self.live.cam, CamMode::Orbit, tr("Orbit"));
                    ui.selectable_value(&mut self.live.cam, CamMode::Fixed, tr("Fixed"));
                });
                ui.label(egui::RichText::new(tr("Your mouse always wins: when you turn the view, the automatic camera waits.")).weak());
            });
        if !open {
            self.live.panel_open = false;
        }
    }

    /// A button Copy; "Copied" stands beside the one that was pressed for 3 s. In a line of its own it moved what is below it, and a click there missed (t88).
    fn live_copy_row(&mut self, ui: &mut egui::Ui, which: &'static str, text: &str) {
        const SHOWN: std::time::Duration = std::time::Duration::from_secs(3);
        let (button, note) = match which {
            "code" => ("live_copy_code", "live_copied_code"),
            _ => ("live_copy_json", "live_copied_json"),
        };
        ui.horizontal(|ui| {
            let r = ui.button(tr("Copy"));
            self.probe_widget(button, r.rect);
            if r.clicked() {
                ui.ctx().copy_text(text.to_string());
                self.live.copied = Some((which, Instant::now()));
            }
            let left = match self.live.copied {
                Some((w, t)) if w == which => SHOWN.saturating_sub(t.elapsed()),
                _ => return,
            };
            if !left.is_zero() {
                let r = ui.label(egui::RichText::new(tr("Copied")).color(Color32::from_rgb(60, 190, 90)));
                self.probe_widget(note, r.rect);
                ui.ctx().request_repaint_after(left);
            }
        });
    }

    /// Writes the commands to `rolidium-live-mcp.txt` in the home folder; the path comes back.
    fn live_save_commands(code: &str, json: &str) -> Result<String, String> {
        let home = std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(std::path::PathBuf::from)
            .ok_or_else(|| "no home folder".to_string())?;
        let path = home.join("rolidium-live-mcp.txt");
        let text = format!(
            "Claude Code (once, in a terminal):\n{code}\n\nClaude Desktop (claude_desktop_config.json):\n{json}\n"
        );
        std::fs::write(&path, text).map_err(|e| e.to_string())?;
        Ok(path.display().to_string())
    }

    /// The button Try again: listen for agents in this window (the other window may have been closed meanwhile).
    fn live_retry_listen(&mut self, ctx: &egui::Context) {
        let c = ctx.clone();
        match Host::start(Arc::new(move || c.request_repaint())) {
            Ok(h) => {
                self.live.host = Some(h);
                self.live.host_error = None;
                self.live.next_try = None;
            }
            Err(e) => self.live.host_error = Some(e),
        }
    }

    fn live_root_text(&self) -> String {
        let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"));
        home.map(|h| {
            std::path::PathBuf::from(h)
                .join("rolidium-models")
                .display()
                .to_string()
        })
        .unwrap_or_else(|| "rolidium-models".into())
    }

    /// For the probe of the tests: the state of the live MCP.
    pub(super) fn live_probe(&self) -> serde_json::Value {
        serde_json::json!({
            "status": format!("{:?}", self.live.status()),
            "listening": self.live.host.is_some(),
            "host_error": self.live.host_error,
            "asking": self.live.asking.is_some(),
            "steps": self.live.steps,
            "queued": self.live.queue.len(),
            "waiting": self.live.waiting,
            "running_tool": self.live.running.as_ref().map(|r| r.call.tool.clone()),
            "running": self.live.running.is_some(),
            "flashes": self.live.flashes.len(),
            "caption": self.live.caption.as_ref().map(|c| c.text.clone()),
            "caption_error": self.live.caption.as_ref().is_some_and(|c| c.error),
            "error_frame": self.live.error_since.is_some(),
            "cam": self.live.cam.word(),
            "pace": self.live.pace,
            "panel": self.live.panel_open,
            "enabled": self.live.enabled,
        })
    }
}

/// The name of a step for the caption, the status line and the history: what the agent called, in the language of the window.
fn call_label(c: &Call) -> String {
    step_title(&c.tool)
}

/// A title for the tools an agent uses most; the others show the name of the tool with spaces.
pub(super) fn step_title(tool: &str) -> String {
    match tool {
        "add_box" => tr("Add box"),
        "add_cylinder" => tr("Add cylinder"),
        "add_cone" => tr("Add cone"),
        "add_helix" => tr("Add helix"),
        "add_text" => tr("Add text"),
        "rename_body" => tr("Rename body"),
        "start_sketch" => tr("Start sketch"),
        "sketch_line" => tr("Sketch line"),
        "sketch_rectangle" => tr("Sketch rectangle"),
        "sketch_circle" => tr("Sketch circle"),
        "sketch_arc" => tr("Sketch arc"),
        "sketch_axis" => tr("Sketch axis"),
        "pull_region" => tr("Pull region"),
        "pull_face" => tr("Pull face"),
        "round_edges" => tr("Round edges"),
        "chamfer_edges" => tr("Chamfer edges"),
        "combine_bodies" => tr("Combine bodies"),
        "move_body" => tr("Move body"),
        "rotate_body" => tr("Rotate body"),
        "delete_item" => tr("Delete item"),
        "sweep_along_path" => tr("Sweep along a path"),
        "loft_profiles" => tr("Loft profiles"),
        "revolve_region" => tr("Revolve region"),
        "linear_pattern" => tr("Linear pattern"),
        "circular_pattern" => tr("Circular pattern"),
        "mirror_body" => tr("Mirror body"),
        "shell_body" => tr("Shell body"),
        "set_color" => tr("Set colour"),
        "set_face_color" => tr("Set face colour"),
        "set_visible" => tr("Show or hide"),
        "edit_link" => tr("Edit link"),
        "unlink" => tr("Remove link"),
        "delete_link" => tr("Delete link"),
        "group_bodies" => tr("Group bodies"),
        "set_material" => tr("Set material"),
        "undo" => tr("Undo"),
        "redo" => tr("Redo"),
        other => other.replace('_', " "),
    }
}

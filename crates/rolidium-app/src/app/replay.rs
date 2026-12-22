// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Replay of a build: the history of the document (`history.rs`) is played from the empty scene to the end, one step after another, with the pace and the camera of the live
//! MCP. "With the mistakes and the corrections" also shows what failed (red frame and the message) and what was taken back (Undo) and brought again (Redo), as it went; "Only the
//! finished build" leaves those out. The model of the window is not touched while it plays (editing waits); at the end, or when it is closed, the view shows the document again.
//! The history is saved in the file (`history/index.json` and the BREPs it refers to; older programs keep them without looking at them) and read back when a file is opened.

use super::history::{HistEvent, HistKind};
use super::*;
use rolidium_doc::{Body, State};
use std::collections::BTreeMap;
use std::time::Duration;

pub struct ReplayUi {
    pub open: bool,
    pub playing: bool,
    /// Show the failed steps, Undo and Redo too.
    pub with_mistakes: bool,
    /// The steps that are played (indexes into the history), and the one that is shown (None: not started).
    plan: Vec<usize>,
    pub at: Option<usize>,
    next_at: Option<Instant>,
    /// The state that is on the screen now (the one of the step; the first step is shown after the empty scene).
    shown: Option<Arc<State>>,
    previous: Option<Arc<State>>,
    pub pace: f32,
    /// A step whose state was sent to be drawn: its caption, outlines and counter appear when the drawing is on the screen, not before (the caption belongs to what is seen).
    waiting: Option<Pending>,
}

struct Pending {
    caption: super::live::Caption,
    changed: Vec<(BodyId, Vec3, Vec3)>,
    steps: Option<u32>,
    pace: f32,
}

impl ReplayUi {
    /// The state that is on the screen.
    pub fn shown_state(&self) -> Option<Arc<State>> {
        self.shown.clone()
    }
}

impl Default for ReplayUi {
    fn default() -> Self {
        ReplayUi {
            open: false,
            playing: false,
            with_mistakes: true,
            plan: Vec::new(),
            at: None,
            next_at: None,
            shown: None,
            previous: None,
            waiting: None,
            pace: 1.0,
        }
    }
}

/// The steps of a replay: with the mistakes, every event in order; without, only the steps that are still there at the end (a step that was taken back and not brought again is left out).
pub fn plan_of(events: &[HistEvent], with_mistakes: bool) -> Vec<usize> {
    if with_mistakes {
        return (0..events.len()).collect();
    }
    let mut stack: Vec<usize> = Vec::new();
    let mut redo: Vec<usize> = Vec::new();
    for (i, e) in events.iter().enumerate() {
        match e.kind {
            HistKind::Step => {
                stack.push(i);
                redo.clear();
            }
            HistKind::Undo => {
                if let Some(s) = stack.pop() {
                    redo.push(s);
                }
            }
            HistKind::Redo => {
                if let Some(s) = redo.pop() {
                    stack.push(s);
                }
            }
            HistKind::Error => {}
        }
    }
    stack
}

/// A hash of the bytes of a shape, for the name of its entry in the file (equal shapes are saved once).
fn fnv(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

/// The entries of the file that hold the history: `history/index.json` and `history/<hash>.brep`.
pub fn history_entries(events: &[HistEvent]) -> Option<BTreeMap<String, Vec<u8>>> {
    use serde_json::json;
    if events.is_empty() {
        return None;
    }
    let mut entries: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut by_ptr: std::collections::HashMap<usize, String> = std::collections::HashMap::new();
    let mut total = 0usize;
    let mut list = Vec::new();
    for e in events {
        let mut bodies = Vec::new();
        for b in &e.state.bodies {
            let ptr = b.solid.shape_id();
            let name = match by_ptr.get(&ptr) {
                Some(n) => n.clone(),
                None => {
                    let brep = b.solid.write_brep().ok()?;
                    let n = format!("history/{:016x}.brep", fnv(&brep));
                    if !entries.contains_key(&n) {
                        total += brep.len();
                        if total > 96 << 20 {
                            return None;
                        }
                        entries.insert(n.clone(), brep.to_vec());
                    }
                    by_ptr.insert(ptr, n.clone());
                    n
                }
            };
            bodies.push(
                json!({"id": b.id, "name": b.name, "color": b.color, "visible": b.visible, "brep": name}),
            );
        }
        let face_colors: Vec<serde_json::Value> = e
            .state
            .face_colors
            .iter()
            .map(
                |(b, a, c)| json!({"body": b, "anchor": rolidium_doc::file::face_anchor_json(a), "color": c}),
            )
            .collect();
        list.push(json!({
            "face_colors": face_colors,
            "kind": match e.kind { HistKind::Step => "step", HistKind::Error => "error", HistKind::Undo => "undo", HistKind::Redo => "redo" },
            "label": e.label, "message": e.message, "caption": e.caption, "secs": (e.secs * 100.0).round() / 100.0,
            "bodies": bodies,
        }));
    }
    let index = json!({"version": 1, "events": list});
    entries.insert("history/index.json".into(), serde_json::to_vec(&index).ok()?);
    Some(entries)
}

/// Reads the history out of the entries of a file (what `history_entries` wrote). Entries that are not there or do not read are left out.
pub fn read_history(entries: &BTreeMap<String, Vec<u8>>) -> Vec<HistEvent> {
    let Some(raw) = entries.get("history/index.json") else {
        return Vec::new();
    };
    let Ok(v) = serde_json::from_slice::<serde_json::Value>(raw) else {
        return Vec::new();
    };
    let mut solids: std::collections::HashMap<String, rolidium_kernel::Solid> =
        std::collections::HashMap::new();
    let mut out = Vec::new();
    for e in v
        .get("events")
        .and_then(|e| e.as_array())
        .cloned()
        .unwrap_or_default()
    {
        let mut state = State::default();
        for b in e
            .get("bodies")
            .and_then(|b| b.as_array())
            .cloned()
            .unwrap_or_default()
        {
            let Some(path) = b.get("brep").and_then(|p| p.as_str()) else {
                continue;
            };
            if !solids.contains_key(path) {
                if let Some(data) = entries.get(path) {
                    if let Ok(s) = rolidium_kernel::Solid::read_brep(data) {
                        solids.insert(path.to_string(), s);
                    }
                }
            }
            let Some(solid) = solids.get(path).cloned() else {
                continue;
            };
            let color = b
                .get("color")
                .and_then(|c| c.as_array())
                .map(|c| [0, 1, 2].map(|i| c.get(i).and_then(|x| x.as_f64()).unwrap_or(0.7) as f32))
                .unwrap_or([0.7; 3]);
            state.bodies.push(Body {
                id: b.get("id").and_then(|i| i.as_u64()).unwrap_or(0),
                name: b.get("name").and_then(|n| n.as_str()).unwrap_or("").to_string(),
                solid,
                color,
                visible: b.get("visible").and_then(|x| x.as_bool()).unwrap_or(true),
                features: Vec::new(),
                material: None,
            });
        }
        for f in e
            .get("face_colors")
            .and_then(|b| b.as_array())
            .cloned()
            .unwrap_or_default()
        {
            let c = f
                .get("color")
                .and_then(|c| c.as_array())
                .filter(|a| a.len() == 3)
                .map(|a| [0, 1, 2].map(|i| a[i].as_f64().unwrap_or(0.7) as f32));
            if let (Some(body), Some(c), Ok(a)) = (
                f.get("body").and_then(|b| b.as_u64()),
                c,
                rolidium_doc::file::face_anchor_from_json(
                    f.get("anchor").unwrap_or(&serde_json::Value::Null),
                ),
            ) {
                state.face_colors.push((body, a, c));
            }
        }
        out.push(HistEvent {
            kind: match e.get("kind").and_then(|k| k.as_str()) {
                Some("error") => HistKind::Error,
                Some("undo") => HistKind::Undo,
                Some("redo") => HistKind::Redo,
                _ => HistKind::Step,
            },
            label: e.get("label").and_then(|x| x.as_str()).unwrap_or("").to_string(),
            message: e
                .get("message")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string(),
            caption: e.get("caption").and_then(|x| x.as_str()).map(String::from),
            state: Arc::new(state),
            secs: e.get("secs").and_then(|x| x.as_f64()).unwrap_or(0.0),
        });
    }
    out
}

impl App {
    /// The entries of the history for the file that is being saved.
    pub(super) fn put_history_in(&self, doc: &mut Document) {
        doc.extras.entries.retain(|k, _| !k.starts_with("history/"));
        if let Some(e) = history_entries(&self.history) {
            doc.extras.entries.extend(e);
        }
    }

    /// The history of a file that was opened replaces the one of the session.
    pub(super) fn take_history_from(&mut self, doc: &Document) {
        self.history = read_history(&doc.extras.entries);
        self.history_start = Instant::now();
    }

    pub(super) fn replay_open(&mut self) {
        self.replay.open = true;
        self.replay_restart();
    }

    fn replay_restart(&mut self) {
        self.replay.plan = plan_of(&self.history, self.replay.with_mistakes);
        self.replay.at = None;
        self.replay.shown = None;
        self.replay.previous = None;
        self.replay.waiting = None;
        self.replay.playing = false;
        self.replay.next_at = None;
        self.replay_show(Arc::new(State::default()));
    }

    /// Ends the replay: the view shows the document again.
    pub(super) fn replay_close(&mut self) {
        if !self.replay.open {
            return;
        }
        self.replay.open = false;
        self.replay.playing = false;
        self.replay.waiting = None;
        self.replay.at = None;
        self.live.caption = None;
        self.live.error_since = None;
        self.request_meshes();
    }

    /// Puts the bodies of a state on the screen (the document of the window is not changed).
    fn replay_show(&mut self, state: Arc<State>) {
        let bodies: Vec<_> = state
            .bodies
            .iter()
            .filter(|b| b.visible)
            .map(|b| (b.id, b.name.clone(), b.solid.clone(), b.color))
            .collect();
        self.meshes_epoch += 1;
        if self.worker.send(Work::Meshes {
            bodies,
            meshes: Vec::new(),
        }) {
            self.meshes_requests.push_back(self.meshes_epoch);
        }
        self.replay.shown = Some(state);
    }

    /// Once a frame: plays the next step when it is time.
    pub(super) fn replay_tick(&mut self, ctx: &egui::Context) {
        if !self.replay.open {
            return;
        }
        // a step that was sent to be drawn is announced when it is on the screen: the caption of a colour step must not run while the old colours are still there
        if self.replay.waiting.is_some() {
            if !self.meshes_requests.is_empty() || self.busy == Busy::Meshes {
                ctx.request_repaint_after(Duration::from_millis(30));
                return;
            }
            let p = self.replay.waiting.take().unwrap();
            self.replay_announce(p, ctx);
            return;
        }
        if !self.replay.playing {
            return;
        }
        let now = Instant::now();
        if self.replay.next_at.is_some_and(|t| t > now) {
            ctx.request_repaint_after(self.replay.next_at.unwrap() - now);
            return;
        }
        let i = self.replay.at.map_or(0, |a| a + 1);
        if i >= self.replay.plan.len() {
            self.replay.playing = false;
            self.live.caption = Some(super::live::Caption {
                text: tr("The build is complete"),
                from_agent: false,
                error: false,
                since: Instant::now(),
            });
            return;
        }
        self.replay.at = Some(i);
        let ev = self.history[self.replay.plan[i]].clone();
        let mut pace = self.replay.pace;
        let caption = |text: String, from_agent: bool, error: bool| super::live::Caption {
            text,
            from_agent,
            error,
            since: Instant::now(),
        };
        match ev.kind {
            HistKind::Error => {
                self.live.error_since = Some(Instant::now());
                self.live.caption = Some(caption(
                    format!(
                        "{}: {}",
                        if ev.label.is_empty() {
                            tr("Step failed")
                        } else {
                            super::live::step_title(&ev.label)
                        },
                        ev.message.lines().next().unwrap_or("")
                    ),
                    false,
                    true,
                ));
                // what failed is looked at a little longer
                pace *= 1.6;
                self.replay.next_at = Some(Instant::now() + Duration::from_secs_f32(pace.max(0.05)));
            }
            HistKind::Undo | HistKind::Redo => {
                let text = tr(if ev.kind == HistKind::Undo {
                    "Undo: the step is taken back"
                } else {
                    "Redo: the step is brought again"
                });
                self.replay_show(ev.state.clone());
                self.replay.waiting = Some(Pending {
                    caption: caption(text, false, false),
                    changed: Vec::new(),
                    steps: None,
                    pace,
                });
            }
            HistKind::Step => {
                let changed = self.replay_changed(&ev.state);
                let text = ev.caption.clone().unwrap_or_else(|| {
                    if ev.label.is_empty() {
                        tr("Step")
                    } else {
                        tr(&ev.label)
                    }
                });
                self.replay_show(ev.state.clone());
                self.replay.waiting = Some(Pending {
                    caption: caption(text, ev.caption.is_some(), false),
                    changed,
                    steps: Some((i + 1) as u32),
                    pace,
                });
            }
        }
        self.replay.previous = Some(ev.state.clone());
        ctx.request_repaint();
    }

    /// The step is on the screen: its caption, the outlines of what changed, the counter and the camera.
    fn replay_announce(&mut self, p: Pending, ctx: &egui::Context) {
        self.live.caption = Some(p.caption);
        let now = Instant::now();
        for (id, lo, hi) in &p.changed {
            self.live.flashes.push(super::live::Flash {
                body: *id,
                lo: *lo,
                hi: *hi,
                start: now,
            });
        }
        if let Some(n) = p.steps {
            self.live.steps = n;
        }
        self.replay_follow(&p.changed);
        self.replay.next_at = Some(Instant::now() + Duration::from_secs_f32(p.pace.max(0.05)));
        ctx.request_repaint();
    }

    /// The bodies of `state` that are new or different from the ones on the screen, with their boxes.
    fn replay_changed(&self, state: &State) -> Vec<(BodyId, Vec3, Vec3)> {
        let prev = self.replay.previous.clone();
        let mut out = Vec::new();
        for b in &state.bodies {
            if !b.visible {
                continue;
            }
            let same = prev.as_ref().is_some_and(|p| {
                p.bodies.iter().any(|o| {
                    o.id == b.id
                        && o.solid.shape_id() == b.solid.shape_id()
                        && o.color == b.color
                        && o.visible == b.visible
                        && rolidium_doc::face_colors_in(p, b.id) == rolidium_doc::face_colors_in(state, b.id)
                })
            });
            if !same {
                if let Ok((lo, hi)) = b.solid.bounding_box() {
                    out.push((b.id, lo.as_vec3(), hi.as_vec3()));
                }
            }
        }
        out
    }

    fn replay_follow(&mut self, changed: &[(BodyId, Vec3, Vec3)]) {
        if self.live.cam == super::live::CamMode::Fixed || changed.is_empty() {
            return;
        }
        let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        for (_, a, b) in changed {
            lo = lo.min(*a);
            hi = hi.max(*b);
        }
        // the whole scene as it is in this step
        let (mut all_lo, mut all_hi) = (lo, hi);
        if let Some(s) = &self.replay.shown {
            for b in s.bodies.iter().filter(|b| b.visible) {
                if let Ok((a, c)) = b.solid.bounding_box() {
                    all_lo = all_lo.min(a.as_vec3());
                    all_hi = all_hi.max(c.as_vec3());
                }
            }
        }
        let mut to = self.camera;
        to.fit(all_lo, all_hi);
        self.animate_to(to);
    }

    /// The window of the replay: play, pause, restart, the choice of mistakes, the pace.
    pub(super) fn replay_panel(&mut self, ctx: &egui::Context) {
        if !self.replay.open || self.record.on {
            return;
        }
        let mut close = false;
        let mut restart = false;
        egui::Window::new(tr("Replay the build"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::RIGHT_TOP, [-20.0, 115.0])
            .show(ctx, |ui| {
                ui.label(trf("{} events in the history", &[self.history.len().to_string()]));
                let before = self.replay.with_mistakes;
                let r1 = ui.radio_value(
                    &mut self.replay.with_mistakes,
                    true,
                    tr("With the mistakes and the corrections"),
                );
                self.probe_widget("replay_with_mistakes", r1.rect);
                let r2 = ui.radio_value(
                    &mut self.replay.with_mistakes,
                    false,
                    tr("Only the finished build"),
                );
                self.probe_widget("replay_only_result", r2.rect);
                if before != self.replay.with_mistakes {
                    restart = true;
                }
                ui.horizontal(|ui| {
                    ui.label(tr("Seconds per step"));
                    ui.add(crate::numfield::slider(&mut self.replay.pace, 0.1..=5.0).step_by(0.1));
                });
                ui.horizontal(|ui| {
                    let label = if self.replay.playing {
                        tr("Pause")
                    } else {
                        tr("Play")
                    };
                    let r = ui.button(label);
                    self.probe_widget("replay_play", r.rect);
                    if r.clicked() {
                        if !self.replay.playing
                            && self.replay.at.is_some_and(|a| a + 1 >= self.replay.plan.len())
                        {
                            restart = true;
                        }
                        self.replay.playing = !self.replay.playing;
                        if self.replay.playing {
                            self.replay.next_at = None;
                        }
                    }
                    if ui.button(tr("From the start")).clicked() {
                        restart = true;
                        self.replay.playing = true;
                    }
                    let r = ui.button(tr("Close"));
                    self.probe_widget("replay_close", r.rect);
                    if r.clicked() {
                        close = true;
                    }
                });
                let (i, n) = (self.replay.at.map_or(0, |a| a + 1), self.replay.plan.len());
                ui.add(
                    egui::ProgressBar::new(if n == 0 { 0.0 } else { i as f32 / n as f32 })
                        .text(trf("Step {} of {}", &[i.to_string(), n.to_string()])),
                );
            });
        if restart {
            let playing = self.replay.playing;
            self.replay_restart();
            self.replay.playing = playing;
        }
        if close {
            self.replay_close();
        }
    }

    pub(super) fn replay_probe(&self) -> serde_json::Value {
        serde_json::json!({
            "events": self.history.len(),
            "open": self.replay.open,
            "playing": self.replay.playing,
            "at": self.replay.at,
            "plan": self.replay.plan.len(),
            "with_mistakes": self.replay.with_mistakes,
            "shown_bodies": self.replay.shown.as_ref().map(|s| s.bodies.len()),
            "shown_face_colors": self.replay.shown.as_ref().map(|s| s.face_colors.len()),
            "waiting": self.replay.waiting.is_some(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(kind: HistKind) -> HistEvent {
        HistEvent {
            kind,
            label: String::new(),
            message: String::new(),
            caption: None,
            state: Arc::new(State::default()),
            secs: 0.0,
        }
    }

    #[test]
    fn the_plan_with_the_mistakes_is_everything_and_without_them_the_steps_that_are_left() {
        use HistKind::*;
        // step, step, a failure, a step that is taken back, a step, a step that is taken back and brought again
        let events: Vec<HistEvent> = [Step, Step, Error, Step, Undo, Step, Step, Undo, Redo]
            .into_iter()
            .map(ev)
            .collect();
        assert_eq!(plan_of(&events, true), (0..9).collect::<Vec<_>>());
        // left at the end: the steps 0 and 1, the step 5 (the step 3 was taken back, and a new step ends the way back), the step 6 (taken back and brought again)
        assert_eq!(plan_of(&events, false), vec![0, 1, 5, 6]);
    }

    #[test]
    fn the_history_is_written_into_a_file_and_read_back() {
        use rolidium_kernel::{DVec3, Solid};
        let solid = Solid::cuboid(DVec3::ZERO, DVec3::new(10.0, 10.0, 10.0)).unwrap();
        let mut state = State::default();
        state.bodies.push(Body {
            id: 1,
            name: "Plate".into(),
            solid,
            color: [0.1, 0.2, 0.3],
            visible: true,
            features: Vec::new(),
            material: None,
        });
        let state = Arc::new(state);
        let events = vec![
            HistEvent {
                kind: HistKind::Step,
                label: "Box".into(),
                message: String::new(),
                caption: Some("A plate".into()),
                state: state.clone(),
                secs: 1.5,
            },
            HistEvent {
                kind: HistKind::Error,
                label: String::new(),
                message: "no face #9".into(),
                caption: None,
                state,
                secs: 2.0,
            },
        ];
        let entries = history_entries(&events).unwrap();
        // equal shapes are written once
        assert_eq!(entries.keys().filter(|k| k.ends_with(".brep")).count(), 1);
        let back = read_history(&entries);
        assert_eq!(back.len(), 2);
        assert_eq!(back[0].caption.as_deref(), Some("A plate"));
        assert_eq!(back[1].kind, HistKind::Error);
        assert_eq!(back[1].message, "no face #9");
        assert_eq!(back[0].state.bodies[0].name, "Plate");
        assert!((back[0].state.bodies[0].solid.volume().unwrap() - 1000.0).abs() < 1e-6);
        assert!(history_entries(&[]).is_none());
    }
}

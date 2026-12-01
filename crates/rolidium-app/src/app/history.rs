// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The history of the session: not only the steps that are left (what Undo knows) but everything that was tried, in order: a step, a step that failed with its message, a step
//! taken back (Undo) and brought again (Redo). The replay of a build (`replay.rs`) shows it, and it is saved in the file (`docs/FILE-FORMAT.md`, "History").

use super::*;
use rolidium_doc::State;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HistKind {
    Step,
    Error,
    Undo,
    Redo,
}

#[derive(Clone)]
pub struct HistEvent {
    pub kind: HistKind,
    /// The name of the operation.
    pub label: String,
    /// The message of an error.
    pub message: String,
    /// The caption the agent gave this step, if any.
    pub caption: Option<String>,
    /// The document after the event.
    pub state: Arc<State>,
    /// Seconds since the history began.
    pub secs: f64,
}

/// Most events kept.
pub const MAX_EVENTS: usize = 3000;

impl App {
    pub(super) fn history_push(&mut self, kind: HistKind, label: &str, message: &str) {
        if self.history.is_empty() {
            self.history_start = Instant::now();
            // the state before the first event is the start: the replay begins with an empty scene when it was empty
        }
        let caption = self
            .live
            .caption
            .as_ref()
            .filter(|c| c.from_agent)
            .map(|c| c.text.clone());
        self.history.push(HistEvent {
            kind,
            label: label.to_string(),
            message: message.to_string(),
            caption,
            state: self.doc.state().clone(),
            secs: self.history_start.elapsed().as_secs_f64(),
        });
        if self.history.len() > MAX_EVENTS {
            let n = self.history.len() - MAX_EVENTS;
            self.history.drain(..n);
        }
    }

    pub(super) fn live_record_event(&mut self, error: bool, label: &str, message: &str) {
        if error {
            self.history_push(HistKind::Error, label, message);
        } else {
            let name = self.doc.undo_label().unwrap_or(label).to_string();
            self.history_push(HistKind::Step, &name, "");
        }
    }
}

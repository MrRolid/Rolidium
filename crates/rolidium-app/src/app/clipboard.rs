// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Copies of bodies: Ctrl+C takes the marked bodies (several, a whole group) into the clipboard of the program, Ctrl+V puts copies of them into the document, Ctrl+D and "Duplicate" of the menu of a body
//! do both in one step. The clipboard belongs to the program, not to the document: it is still there after another file was opened, so a body is carried from one file to another. A copy is a body of
//! its own (the material, the colours and the visibility of the original, a numbered name); after it is made it is marked and the Move tool is on, so it is dragged away or moved by a number at once.

use super::*;
use rolidium_doc::BodyCopy;

/// How the line starts that Ctrl+C of bodies puts into the clipboard of the system (the paste key of the system brings an event only when there is text to paste; the bodies themselves are in the
/// clipboard of the program).
pub(super) const CLIP_TEXT: &str = "Rolidium: ";

/// What Ctrl+C took: bodies, or shapes of a sketch (one clipboard for both: Ctrl+V puts in what was copied last, D168).
#[derive(Clone)]
pub(super) struct Clip {
    pub copies: Vec<BodyCopy>,
    /// The bodies were a whole group: its name (the copies form a group of their own).
    pub group: Option<String>,
    pub shapes: Option<ShapeClip>,
}

/// Shapes of a sketch in the clipboard, with the plane they came from.
#[derive(Clone)]
pub(super) struct ShapeClip {
    pub shapes: Vec<rolidium_doc::rolidium_sketch::ShapeCopy>,
    pub plane: PlaneDef,
    pub body: Option<BodyId>,
    /// A whole sketch was copied: its name.
    pub sketch_name: Option<String>,
}

impl App {
    /// The group whose bodies are exactly `ids`, if there is one.
    fn whole_group(&self, ids: &[BodyId]) -> Option<String> {
        self.doc
            .state()
            .groups
            .iter()
            .find(|g| {
                !g.bodies.is_empty()
                    && g.bodies.len() == ids.len()
                    && g.bodies.iter().all(|b| ids.contains(b))
            })
            .map(|g| g.name.clone())
    }

    fn clip_of(&self, ids: &[BodyId]) -> Option<Clip> {
        let copies = self.doc.copies_of(ids);
        (!copies.is_empty()).then(|| Clip {
            copies,
            group: self.whole_group(ids),
            shapes: None,
        })
    }

    /// Ctrl+C: the marked bodies go into the clipboard of the program.
    pub(super) fn copy_marked(&mut self, ctx: &egui::Context) {
        // selected shapes of a sketch (or a sketch chosen in the tree) go first
        if self.copy_shapes_marked(ctx) {
            return;
        }
        let ids = self.marked_bodies();
        let Some(clip) = self.clip_of(&ids) else {
            self.set_status("Select the bodies to copy first", true);
            return;
        };
        let n = clip.copies.len();
        // a line of text for the clipboard of the system too: the paste key of the system brings an event only when there is text to paste, and the line says that what was copied last
        // is bodies of the program. It is put there in the next frame: a field of the sizes that has the keyboard copies its own number in this one, after this
        ctx.request_repaint();
        self.clip_text = Some(format!("{CLIP_TEXT}{n}"));
        self.clip = Some(clip);
        self.set_status(
            crate::i18n::trn(
                "{} bodies copied (Ctrl+V puts copies into the document)",
                "{} body copied (Ctrl+V puts a copy into the document)",
                n,
            ),
            false,
        );
    }

    /// Ctrl+V: copies of what is in the clipboard of the program, marked, with the Move tool on.
    pub(super) fn paste_clip(&mut self) {
        let Some(clip) = self.clip.clone() else {
            self.set_status(
                "There is nothing copied to paste (Ctrl+C on marked bodies or shapes first)",
                true,
            );
            return;
        };
        if let Some(sc) = clip.shapes {
            return self.paste_shape_clip(sc);
        }
        self.add_copies(clip);
    }

    /// Ctrl+D, "Duplicate": copies of the marked bodies (or of `only`) in one step.
    pub(super) fn duplicate(&mut self, only: Option<BodyId>) {
        if only.is_none() && self.duplicate_shapes() {
            return;
        }
        let marked = self.marked_bodies();
        let ids = match only {
            // the body under the menu, with the others that are marked when it is one of them
            Some(b) if !marked.contains(&b) => vec![b],
            _ => marked,
        };
        let Some(clip) = self.clip_of(&ids) else {
            self.set_status("Select the bodies to duplicate first", true);
            return;
        };
        self.add_copies(clip);
    }

    fn add_copies(&mut self, clip: Clip) {
        if !self.idle() {
            return;
        }
        // the copies are the bodies that are not there now: marked when the step is done
        self.select_copies = Some(
            self.doc
                .bodies()
                .iter()
                .map(|b| b.id)
                .chain(self.doc.meshes().iter().map(|m| m.id))
                .collect(),
        );
        self.submit(Command::AddCopies {
            copies: clip.copies,
            group: clip.group,
        });
        self.set_status(tr("Copying…"), false);
    }

    /// After the step of the copies: they are marked and the Move tool is on.
    pub(super) fn copies_made(&mut self, before: Vec<BodyId>) {
        let new: Vec<BodyId> = self
            .doc
            .bodies()
            .iter()
            .map(|b| b.id)
            .chain(self.doc.meshes().iter().map(|m| m.id))
            .filter(|id| !before.contains(id))
            .collect();
        if new.is_empty() {
            return;
        }
        self.selection.clear();
        self.body_sel = None;
        self.move_sel = new.clone();
        self.tool = Tool::Move;
        self.set_status(
            crate::i18n::trn(
                "{} copies made: drag them away, or type the distance (Ctrl+Z takes them back)",
                "{} copy made: drag it away, or type the distance (Ctrl+Z takes it back)",
                new.len(),
            ),
            false,
        );
    }
}

/// Ctrl+Insert copies and Shift+Insert pastes wherever Ctrl+C and Ctrl+V do (bodies, shapes of a sketch, text fields). The window library makes the copy and
/// paste events of these keys only on Windows; elsewhere the keys become those events here, before anything reads the input.
pub(super) fn insert_keys(raw: &mut egui::RawInput) {
    if cfg!(target_os = "windows") {
        return;
    }
    for e in raw.events.iter_mut() {
        let egui::Event::Key {
            key: egui::Key::Insert,
            pressed: true,
            modifiers,
            ..
        } = e
        else {
            continue;
        };
        if modifiers.ctrl && !modifiers.shift && !modifiers.alt {
            *e = egui::Event::Copy;
        } else if modifiers.shift && !modifiers.ctrl && !modifiers.alt {
            if let Some(text) = clipboard_text() {
                *e = egui::Event::Paste(text);
            }
        }
    }
}

#[cfg(target_os = "linux")]
fn clipboard_text() -> Option<String> {
    arboard::Clipboard::new()
        .ok()?
        .get_text()
        .ok()
        .filter(|t| !t.is_empty())
}

#[cfg(not(target_os = "linux"))]
fn clipboard_text() -> Option<String> {
    None
}

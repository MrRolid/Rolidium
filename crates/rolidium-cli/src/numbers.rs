// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Stable numbers of bodies and links (D99). Until 0.4.2 a body was "the n-th body of the document", so deleting body 3 changed the numbers of all the later ones, and an
//! agent that had listed the bodies and then deleted one used the wrong numbers afterwards. Now a number is given to a body (a link) when it is first seen and stays with it
//! until the document is closed; a number that was handed out is never given to another body. The numbers of a document that was just created or opened are 1, 2, 3 ... in the
//! order of the document, so scripts and examples that count from 1 work as before.
//!
//! The numbers are bound to the identity of the document (`Document::lineage`), not to its content: Undo and Redo keep them, a new or an opened document starts afresh.
//! They are not saved in the file; a file that is opened again is numbered 1, 2, 3 ... in its order.

use rolidium_doc::Document;
use std::collections::HashMap;

#[derive(Debug, Default, Clone)]
pub struct Numbers {
    lineage: u64,
    bodies: HashMap<u64, usize>,
    next_body: usize,
    links: HashMap<u64, usize>,
    next_link: usize,
}

impl Numbers {
    /// Gives numbers to the bodies and links that have none (in the order of the document); forgets everything when the document is another one.
    pub fn sync(&mut self, doc: &Document) {
        if self.lineage != doc.lineage() {
            *self = Numbers {
                lineage: doc.lineage(),
                ..Default::default()
            };
        }
        for b in doc.bodies() {
            if !self.bodies.contains_key(&b.id) {
                self.next_body += 1;
                self.bodies.insert(b.id, self.next_body);
            }
        }
        for l in &doc.state().links {
            if !self.links.contains_key(&l.id) {
                self.next_link += 1;
                self.links.insert(l.id, self.next_link);
            }
        }
    }

    pub fn body_number(&self, id: u64) -> Option<usize> {
        self.bodies.get(&id).copied()
    }

    pub fn link_number(&self, id: u64) -> Option<usize> {
        self.links.get(&id).copied()
    }

    /// The body of the document that has this number.
    pub fn body_id(&self, doc: &Document, n: usize) -> Option<u64> {
        doc.bodies()
            .iter()
            .map(|b| b.id)
            .find(|id| self.bodies.get(id) == Some(&n))
    }

    pub fn link_id(&self, doc: &Document, n: usize) -> Option<u64> {
        doc.state()
            .links
            .iter()
            .map(|l| l.id)
            .find(|id| self.links.get(id) == Some(&n))
    }
}

// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Stable numbers of bodies and links (D99). Until 0.4.2 a body was "the n-th body of the document", so deleting body 3 changed the numbers of all the later ones, and an
//! agent that had listed the bodies and then deleted one used the wrong numbers afterwards. Now a number is given to a body (a link) when it is first seen and stays with it
//! until the document is closed; a number that was handed out is never given to another body. The numbers of a document that was just created or opened are 1, 2, 3 ... in the
//! order of the document, so scripts and examples that count from 1 work as before.
//!
//! The numbers are bound to the identity of the document (`Document::lineage`), not to its content: Undo and Redo keep them, a new or an opened document starts afresh.
//! They are saved in the file (0.4.2: `numbers` in `manifest.json`, see docs/FILE-FORMAT.md), so a body keeps its number after the file is saved and opened again; a file without them (made before
//! 0.4.2) is numbered 1, 2, 3 ... in its order when it is opened.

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
    /// The numbers as the file keeps them: `{"version": 1, "bodies": {"<id>": n}, "next_body": n, "links": {"<id>": n}, "next_link": n}`.
    pub fn to_json(&self) -> serde_json::Value {
        let map = |m: &HashMap<u64, usize>| {
            let mut v: Vec<(&u64, &usize)> = m.iter().collect();
            v.sort();
            serde_json::Value::Object(
                v.into_iter()
                    .map(|(k, n)| (k.to_string(), serde_json::json!(n)))
                    .collect(),
            )
        };
        serde_json::json!({"version": 1, "bodies": map(&self.bodies), "next_body": self.next_body, "links": map(&self.links), "next_link": self.next_link})
    }

    /// The numbers kept in the document (read from its file), for the bodies and links that are still there.
    fn adopt(&mut self, doc: &Document) {
        let Some(saved) = doc.extras.manifest.get("numbers") else {
            return;
        };
        let read = |key: &str, ids: Vec<u64>| -> HashMap<u64, usize> {
            let mut out = HashMap::new();
            if let Some(obj) = saved.get(key).and_then(|v| v.as_object()) {
                for id in ids {
                    if let Some(n) = obj.get(&id.to_string()).and_then(|v| v.as_u64()) {
                        // a number is given once: a damaged file with two bodies of one number keeps the first
                        if n >= 1 && !out.values().any(|m| *m == n as usize) {
                            out.insert(id, n as usize);
                        }
                    }
                }
            }
            out
        };
        self.bodies = read("bodies", doc.bodies().iter().map(|b| b.id).collect());
        self.links = read("links", doc.state().links.iter().map(|l| l.id).collect());
        let top = |key: &str, m: &HashMap<u64, usize>| {
            saved
                .get(key)
                .and_then(|v| v.as_u64())
                .unwrap_or(0)
                .max(m.values().copied().max().unwrap_or(0) as u64) as usize
        };
        self.next_body = top("next_body", &self.bodies);
        self.next_link = top("next_link", &self.links);
    }

    /// Gives numbers to the bodies and links that have none (in the order of the document) and keeps them in the document, so that the file saves them; forgets everything when the document
    /// is another one.
    pub fn sync(&mut self, doc: &mut Document) {
        self.sync_ref(doc);
        doc.extras.manifest.insert("numbers".to_string(), self.to_json());
    }

    /// The same without keeping the numbers in the document (the window reads the numbers that the document has).
    pub fn sync_ref(&mut self, doc: &Document) {
        if self.lineage != doc.lineage() {
            *self = Numbers {
                lineage: doc.lineage(),
                ..Default::default()
            };
            self.adopt(doc);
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

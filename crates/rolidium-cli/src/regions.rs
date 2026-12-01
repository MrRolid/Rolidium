// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Stable labels of the regions of a sketch (D90). The index of a region in the sketch changes whenever another region is used up (its shapes go) or a shape is
//! added, so an agent that listed the regions and then used one would find the numbers of the others changed. A label is given to a region when it is first listed
//! and stays with it: it is found again by where it lies and how big it is. A label that was handed out is never given to another region.

use rolidium_doc::rolidium_sketch::Region;
use rolidium_doc::SketchId;
use std::collections::HashMap;

/// Where a region lies and how big it is: the centre of its area, the area and the size of its box.
#[derive(Debug, Clone, Copy)]
struct Sig {
    cx: f64,
    cy: f64,
    area: f64,
    w: f64,
    h: f64,
}

fn sig_of(r: &Region) -> Sig {
    let (mut sx, mut sy, mut sa) = (0.0, 0.0, 0.0);
    let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
    for t in r.triangulate(0.15) {
        let a = ((t[1] - t[0]).perp_dot(t[2] - t[0]) * 0.5).abs();
        let c = (t[0] + t[1] + t[2]) / 3.0;
        sx += c.x * a;
        sy += c.y * a;
        sa += a;
        for p in t {
            lo = [lo[0].min(p.x), lo[1].min(p.y)];
            hi = [hi[0].max(p.x), hi[1].max(p.y)];
        }
    }
    let k = if sa > 1e-12 { 1.0 / sa } else { 0.0 };
    Sig {
        cx: sx * k,
        cy: sy * k,
        area: r.area().abs(),
        w: (hi[0] - lo[0]).max(0.0),
        h: (hi[1] - lo[1]).max(0.0),
    }
}

fn near(a: &Sig, b: &Sig) -> bool {
    let tol = 0.02 + 1e-3 * a.w.max(a.h);
    (a.cx - b.cx).abs() < tol
        && (a.cy - b.cy).abs() < tol
        && (a.w - b.w).abs() < 2.0 * tol
        && (a.h - b.h).abs() < 2.0 * tol
        && (a.area - b.area).abs() <= 1e-3 * a.area.max(b.area) + 1e-6
}

/// One region of a sketch as the agent sees it.
#[derive(Debug, Clone)]
pub struct Listed {
    pub label: usize,
    /// The index in the sketch now (what the document commands take).
    pub index: usize,
    pub area: f64,
    pub holes: usize,
    pub centre: [f64; 2],
    pub size: [f64; 2],
}

#[derive(Debug, Default, Clone)]
struct Tags {
    known: Vec<(usize, Sig)>,
    next: usize,
}

/// The labels of all the sketches of a document.
#[derive(Debug, Default, Clone)]
pub struct RegionLabels {
    sketches: HashMap<SketchId, Tags>,
}

impl RegionLabels {
    /// The regions of the sketch with their labels: the ones that were there before keep theirs, new ones get the next numbers (from 0).
    pub fn sync(&mut self, sketch: SketchId, regions: &[Region]) -> Vec<Listed> {
        let tags = self.sketches.entry(sketch).or_default();
        let now: Vec<Sig> = regions.iter().map(sig_of).collect();
        let mut taken = vec![false; tags.known.len()];
        let mut labels: Vec<Option<usize>> = vec![None; now.len()];
        // the closest one that is near enough
        for (i, s) in now.iter().enumerate() {
            let mut best: Option<(f64, usize)> = None;
            for (k, (_, old)) in tags.known.iter().enumerate() {
                if taken[k] || !near(old, s) {
                    continue;
                }
                let d = (old.cx - s.cx).hypot(old.cy - s.cy);
                if best.is_none_or(|(bd, _)| d < bd) {
                    best = Some((d, k));
                }
            }
            if let Some((_, k)) = best {
                taken[k] = true;
                labels[i] = Some(tags.known[k].0);
            }
        }
        for l in labels.iter_mut() {
            if l.is_none() {
                *l = Some(tags.next);
                tags.next += 1;
            }
        }
        let labels: Vec<usize> = labels.into_iter().flatten().collect();
        tags.next = tags.next.max(labels.iter().map(|l| l + 1).max().unwrap_or(0));
        tags.known = labels.iter().copied().zip(now.iter().copied()).collect();
        regions
            .iter()
            .enumerate()
            .map(|(i, r)| Listed {
                label: labels[i],
                index: i,
                area: r.area(),
                holes: r.holes.len(),
                centre: [now[i].cx, now[i].cy],
                size: [now[i].w, now[i].h],
            })
            .collect()
    }
}

/// The list as text, one region per line.
pub fn describe_list(list: &[Listed]) -> Vec<String> {
    list.iter()
        .map(|l| {
            format!(
                "region {}: area {:.3} mm2, centre ({:.2}, {:.2}), size {:.2} x {:.2}, {} hole(s)",
                l.label, l.area, l.centre[0], l.centre[1], l.size[0], l.size[1], l.holes
            )
        })
        .collect()
}

// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! How much volume two solids share, estimated without the booleans (R3-8, R4-1): evenly spread points are asked whether they lie in the triangles of both. A slow boolean is
//! compared with it, so what it says must be right within a known error, or it must say that it does not know.
//!
//! * The error of the triangles is measured, not assumed: the kernel knows the exact volume of a body, so the volume its triangles miss (or have too much) is known. It lies along
//!   the curved faces, so the part of it that can matter is the part of the curved surface that lies in the other body. A body whose triangles are too coarse for the question is
//!   meshed more finely, that body only and a fixed number of times.
//! * The error of the counting falls with the number of points: more of them are asked, up to a fixed number.
//! * The whole error must stay under a fixed part of the volume in question ([`BAND`]). When it cannot, the answer is [`Verdict::Unknown`] and the caller calculates in another way: a wide
//!   error never confirms anything.
//!
//! Nothing here looks at the clock and the points are counted in whole blocks, so the answer is the same in every run and for every number of threads.

use crate::meshdist::MeshTree;
use crate::{nat as native, par, DVec3, KernelError, Result, Solid};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, Weak};
use std::time::Duration;

/// The most the estimate may be off, as a part of the volume it is compared with: the wrong cuts found in R3-8 were off by an eighth and more.
pub(crate) const BAND: f64 = 0.08;
/// The same for a very small volume, as a part of the box that the two bodies have in common.
const SMALL: f64 = 1e-4;
/// The numbers of points after which the answer is looked at.
const STEPS: [usize; 5] = [1 << 16, 1 << 18, 1 << 20, 1 << 21, 1 << 22];
/// The points that one thread takes at a time.
const BLOCK: usize = 4096;
/// The points of the surface that tell which part of it lies in the other body.
const SURFACE_POINTS: usize = 4096;
/// The meshes that may be tried for a body: the largest distance as a part of that of the first mesh of the display, the angle at the edges and inside of the faces (radians).
const LEVELS: [(f64, f64); 4] = [
    (1.0, crate::VIEW_ANGLE),
    (0.25, 0.25),
    (0.06, 0.12),
    (0.015, 0.06),
];

/// A mesh of more triangles than this is not made finer: the next one would have about four times as many (150 bytes each).
const MOST_TO_REFINE: usize = 500_000;

/// What the estimate says about a volume.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Verdict {
    Agrees,
    Differs,
    /// The estimate could not be made exact enough to say.
    Unknown,
}

/// The triangles of a body.
struct Raw {
    positions: Vec<glam::Vec3>,
    indices: Vec<u32>,
    tri_face: Vec<u32>,
}

/// A body as triangles that can be asked about points.
pub(crate) struct Sampled {
    tree: MeshTree,
    /// The volume of the triangles.
    volume: f64,
    lo: DVec3,
    hi: DVec3,
    /// The direction in which the triangles are counted: along the shortest side, a little off it (no wall of a common body lies along it).
    ray: DVec3,
    /// The triangles of the curved faces, and the sum of their areas up to each.
    curved: Vec<[DVec3; 3]>,
    area: Vec<f64>,
}

/// The even sequence of the plastic number in space, and its like in the plane.
const IN_SPACE: DVec3 = DVec3::new(
    0.819_172_513_396_164_4,
    0.671_043_606_703_789_3,
    0.549_700_477_901_970_4,
);
const IN_PLANE: [f64; 3] = [
    0.754_877_666_246_692_7,
    0.569_840_290_998_053_3,
    0.618_033_988_749_894_9,
];

/// The deflection of the first mesh of a body: that of its display, so that the mesh the display has made can be used.
fn first_deflection(s: &Solid) -> Result<f64> {
    let (lo, hi) = s.bounding_box()?;
    Ok(((hi - lo).length() * crate::FIRST_DISPLAY_FRACTION).clamp(0.005, 0.5))
}

// ---- the meshes that are there already ----

/// A mesh that is kept: the body it belongs to (its volume cell, which every copy of the same body shares), the deflection and the angle.
struct Kept {
    of: Weak<std::sync::OnceLock<f64>>,
    linear: f64,
    angular: f64,
    raw: Arc<Raw>,
}
static KEPT: Mutex<Vec<Kept>> = Mutex::new(Vec::new());
/// The most triangles kept in all (about 40 bytes each), and the fewest worth it (a smaller mesh is made in no time).
const KEPT_TRIANGLES: usize = 1_000_000;
const WORTH_KEEPING: usize = 2_000;

fn keep(s: &Solid, linear: f64, angular: f64, raw: &Arc<Raw>) {
    let size = raw.tri_face.len();
    if !(WORTH_KEEPING..=KEPT_TRIANGLES / 2).contains(&size) {
        return;
    }
    let Ok(mut k) = KEPT.lock() else { return };
    k.retain(|e| {
        e.of.strong_count() > 0 && !(same_body(&e.of, s) && e.linear == linear && e.angular == angular)
    });
    k.push(Kept {
        of: Arc::downgrade(&s.volume),
        linear,
        angular,
        raw: raw.clone(),
    });
    while k.iter().map(|e| e.raw.tri_face.len()).sum::<usize>() > KEPT_TRIANGLES {
        k.remove(0);
    }
}

fn same_body(of: &Weak<std::sync::OnceLock<f64>>, s: &Solid) -> bool {
    std::ptr::eq(of.as_ptr(), Arc::as_ptr(&s.volume))
}

fn kept(s: &Solid, linear: f64, angular: f64) -> Option<Arc<Raw>> {
    let k = KEPT.lock().ok()?;
    k.iter()
        .find(|e| same_body(&e.of, s) && e.linear == linear && e.angular == angular)
        .map(|e| e.raw.clone())
}

/// The display has made a mesh of the whole body: it is kept for the estimate, which would make the same one.
pub(crate) fn note_display(s: &Solid, linear: f64, angular: f64, m: &crate::Mesh) {
    if (WORTH_KEEPING..=KEPT_TRIANGLES / 2).contains(&m.tri_face.len()) {
        let raw = Raw {
            positions: m.positions.clone(),
            indices: m.indices.clone(),
            tri_face: m.tri_face.clone(),
        };
        keep(s, linear, angular, &Arc::new(raw));
    }
}

// ---- a body as triangles ----

impl Sampled {
    fn new(raw: &Raw, curved_faces: &[u8]) -> Sampled {
        let at = |i: u32| raw.positions[i as usize].as_dvec3();
        let (lo, hi) = raw
            .positions
            .iter()
            .fold((DVec3::MAX, DVec3::MIN), |(lo, hi), p| {
                (lo.min(p.as_dvec3()), hi.max(p.as_dvec3()))
            });
        // about the middle of the body, so that a gap in the triangles changes the volume by little
        let mid = (lo + hi) * 0.5;
        let side = hi - lo;
        let along = if side.x <= side.y && side.x <= side.z {
            DVec3::X
        } else if side.y <= side.z {
            DVec3::Y
        } else {
            DVec3::Z
        };
        let ray = (along + DVec3::new(0.017_32, 0.023_61, 0.014_14)).normalize();
        let (mut volume, mut sum) = (0.0, 0.0);
        let (mut curved, mut area) = (Vec::new(), Vec::new());
        for (t, f) in raw.indices.as_chunks::<3>().0.iter().zip(&raw.tri_face) {
            let p = [at(t[0]), at(t[1]), at(t[2])];
            volume += (p[0] - mid).dot((p[1] - mid).cross(p[2] - mid)) / 6.0;
            if curved_faces.get(*f as usize) != Some(&0) {
                sum += 0.5 * (p[1] - p[0]).cross(p[2] - p[0]).length();
                curved.push(p);
                area.push(sum);
            }
        }
        Sampled {
            tree: MeshTree::of_triangles(
                raw.indices
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .map(|t| [at(t[0]), at(t[1]), at(t[2])])
                    .collect(),
            ),
            volume,
            lo,
            hi,
            ray,
            curved,
            area,
        }
    }

    /// The part of the curved surface that lies in the other body (with the error of the counting): the part of what the triangles miss that the shared volume can miss.
    fn surface_in(&self, other: &Sampled) -> f64 {
        let Some(whole) = self.area.last().copied().filter(|a| *a > 0.0) else {
            return 1.0;
        };
        let hits = (1..=SURFACE_POINTS)
            .filter(|i| {
                let [a, b, c] = IN_PLANE.map(|s| (0.5 + s * *i as f64).fract());
                let t = self
                    .area
                    .partition_point(|x| *x < a * whole)
                    .min(self.area.len() - 1);
                let (u, v) = if b + c > 1.0 { (1.0 - b, 1.0 - c) } else { (b, c) };
                let p = &self.curved[t];
                other.contains(p[0] + (p[1] - p[0]) * u + (p[2] - p[0]) * v)
            })
            .count() as f64;
        let n = SURFACE_POINTS as f64;
        let share = hits / n;
        (share + 2.0 * (share.max(1.0 / n) * (1.0 - share) / n).sqrt()).min(1.0)
    }

    fn contains(&self, p: DVec3) -> bool {
        p.cmpge(self.lo).all() && p.cmple(self.hi).all() && self.tree.contains_along(p, self.ray)
    }
}

/// The body as triangles of the given level (`first`: the deflection of the first one). `stop` ends it early (then the answer is `Cancelled`).
fn sampled(s: &Solid, first: f64, level: usize, stop: &AtomicBool) -> Result<Arc<Sampled>> {
    let (part, angular) = LEVELS[level];
    let linear = first * part;
    let raw = match kept(s, linear, angular) {
        Some(r) => r,
        None => {
            let address = stop as *const AtomicBool as usize;
            let m = native::mesh_points(s.raw(), linear, angular, address)?;
            let vertices = m.positions.as_chunks::<3>().0;
            let raw = Arc::new(Raw {
                positions: vertices.iter().map(|p| glam::Vec3::from_array(*p)).collect(),
                indices: m.indices,
                tri_face: m.tri_face,
            });
            keep(s, linear, angular, &raw);
            raw
        }
    };
    ended(stop)?;
    let r = Sampled::new(&raw, &native::curved_faces(s.raw())?);
    ended(stop)?;
    Ok(Arc::new(r))
}

fn ended(stop: &AtomicBool) -> Result<()> {
    if stop.load(Ordering::SeqCst) || crate::cancel_requested() {
        return Err(KernelError::Cancelled);
    }
    Ok(())
}

// ---- the estimate while the boolean still runs ----

/// The estimate of a boolean that turned out to be slow, made on a thread beside it: it is ready (or nearly) when the boolean ends. What it is does not depend on when it is made.
pub(crate) struct Ahead {
    solids: [Solid; 2],
    /// The deflections of the first meshes.
    first: [f64; 2],
    state: Arc<(Mutex<bool>, Condvar)>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<Option<Result<Estimate>>>>,
}

/// The first meshes of both bodies.
fn first_pair([a, b]: &[Solid; 2], first: [f64; 2], stop: &AtomicBool) -> Result<[Arc<Sampled>; 2]> {
    if par::threads() <= 1 {
        return Ok([sampled(a, first[0], 0, stop)?, sampled(b, first[1], 0, stop)?]);
    }
    std::thread::scope(|s| {
        let other = s.spawn(|| sampled(b, first[1], 0, stop));
        let one = sampled(a, first[0], 0, stop);
        let second = other.join().unwrap_or_else(|e| std::panic::resume_unwind(e));
        Ok([one?, second?])
    })
}

/// The estimate as exact as a result that agrees with it will need.
fn first_estimate(solids: &[Solid; 2], first: [f64; 2], stop: &Arc<AtomicBool>) -> Result<Estimate> {
    let mut e = Estimate::new(solids, first, stop)?;
    let floor = SMALL * e.whole();
    e.sharpen(|x| (BAND * x).max(floor))?;
    Ok(e)
}

impl Ahead {
    /// Starts when `after` is over, unless it is dropped before. With one thread nothing is made ahead. (What asks the kernel under its
    /// lock is asked here, before the boolean, which holds the lock: the volumes of the bodies must be known, and their boxes, which give the deflections, are taken now.)
    pub(crate) fn start(a: &Solid, b: &Solid, after: Duration) -> Result<Ahead> {
        let solids = [a.clone(), b.clone()];
        // (a body without a box is for the boolean to refuse, not for the estimate)
        let first = |s: &Solid| match first_deflection(s) {
            Err(KernelError::Cancelled) => Err(KernelError::Cancelled),
            r => Ok(r.unwrap_or(0.1)),
        };
        let first = [first(a)?, first(b)?];
        let state = Arc::new((Mutex::new(false), Condvar::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let thread = (par::threads() > 1).then(|| {
            let (solids, state, stop) = (solids.clone(), state.clone(), stop.clone());
            std::thread::spawn(move || {
                let end = std::time::Instant::now() + after;
                let mut now = state.0.lock().ok()?;
                while !*now {
                    let left = end.saturating_duration_since(std::time::Instant::now());
                    if left.is_zero() {
                        break;
                    }
                    now = state.1.wait_timeout(now, left).ok()?.0;
                }
                drop(now);
                (!stop.load(Ordering::SeqCst)).then(|| first_estimate(&solids, first, &stop))
            })
        });
        Ok(Ahead {
            solids,
            first,
            state,
            stop,
            thread,
        })
    }

    fn wake(&self) {
        if let Ok(mut now) = self.state.0.lock() {
            *now = true;
        }
        self.state.1.notify_all();
    }

    /// The estimate: waits for the thread, or makes it here when there is none.
    fn take(&mut self) -> Result<Estimate> {
        self.wake();
        if let Some(t) = self.thread.take() {
            if let Ok(Some(r)) = t.join() {
                return r;
            }
        }
        first_estimate(&self.solids, self.first, &self.stop)
    }
}

impl Drop for Ahead {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        self.wake();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

// ---- the estimate ----

struct Estimate {
    solids: [Solid; 2],
    first: [f64; 2],
    volumes: [f64; 2],
    meshes: [Arc<Sampled>; 2],
    levels: [usize; 2],
    /// The volume by which the meshes can change the shared volume.
    off: [f64; 2],
    lo: DVec3,
    size: DVec3,
    hits: usize,
    asked: usize,
    stop: Arc<AtomicBool>,
}

impl Estimate {
    fn new(solids: &[Solid; 2], first: [f64; 2], stop: &Arc<AtomicBool>) -> Result<Estimate> {
        let [a, b] = solids;
        let mut e = Estimate {
            solids: solids.clone(),
            first,
            volumes: [a.volume()?, b.volume()?],
            meshes: first_pair(solids, first, stop)?,
            levels: [0, 0],
            off: [0.0; 2],
            lo: DVec3::ZERO,
            size: DVec3::ZERO,
            hits: 0,
            asked: 0,
            stop: stop.clone(),
        };
        e.measure();
        Ok(e)
    }

    /// The box in common and the errors of the meshes, after a mesh is new.
    fn measure(&mut self) {
        let [a, b] = &self.meshes;
        self.lo = a.lo.max(b.lo);
        self.size = a.hi.min(b.hi) - self.lo;
        (self.hits, self.asked) = (0, 0);
        if self.apart() {
            return;
        }
        for i in 0..2 {
            let (me, other) = (&self.meshes[i], &self.meshes[1 - i]);
            let missing = (me.volume - self.volumes[i]).abs();
            self.off[i] = missing * me.surface_in(other);
        }
    }

    fn apart(&self) -> bool {
        self.size.min_element() <= 0.0
    }

    fn whole(&self) -> f64 {
        if self.apart() {
            0.0
        } else {
            self.size.x * self.size.y * self.size.z
        }
    }

    /// Asks the points up to the number `n`.
    fn ask(&mut self, n: usize) -> Result<()> {
        self.ask_on(n, par::threads())
    }

    fn ask_on(&mut self, n: usize, threads: usize) -> Result<()> {
        let from = self.asked;
        if n <= from || self.apart() {
            return Ok(());
        }
        let blocks = (n - from).div_ceil(BLOCK);
        let (next, hits) = (AtomicUsize::new(0), AtomicUsize::new(0));
        let me = &*self;
        let slow = std::env::var("ROLIDIUM_TEST_SLOW_ESTIMATE_MS")
            .ok()
            .and_then(|v| v.parse().ok())
            .map_or(Duration::ZERO, Duration::from_millis);
        let work = || {
            // the smaller mesh first: most points are not in both
            let [a, b] = &me.meshes;
            let (a, b) = if a.tree.len() <= b.tree.len() {
                (a, b)
            } else {
                (b, a)
            };
            loop {
                let k = next.fetch_add(1, Ordering::Relaxed);
                if k >= blocks {
                    return;
                }
                // for the tests: a slow count, to cancel it in the middle
                let t = std::time::Instant::now();
                while t.elapsed() < slow && ended(&me.stop).is_ok() {
                    std::thread::sleep(Duration::from_millis(10));
                }
                if ended(&me.stop).is_err() {
                    return;
                }
                let first = from + k * BLOCK;
                let found = (first..(first + BLOCK).min(n))
                    .filter(|i| {
                        let p = me.lo + me.size * (DVec3::splat(0.5) + IN_SPACE * (i + 1) as f64).fract();
                        a.contains(p) && b.contains(p)
                    })
                    .count();
                hits.fetch_add(found, Ordering::Relaxed);
            }
        };
        let threads = threads.min(blocks).min(32);
        std::thread::scope(|s| {
            for _ in 1..threads {
                s.spawn(work);
            }
            work();
        });
        // a block that was left out by a cancel is no answer
        ended(&self.stop)?;
        self.hits += hits.into_inner();
        self.asked = n;
        Ok(())
    }

    /// The shared volume, the error of the counting (four times the spread of random points; these are more even) and that of the meshes.
    fn now(&self) -> (f64, f64, f64) {
        let whole = self.whole();
        if whole <= 0.0 || self.asked == 0 {
            return (0.0, 0.0, 0.0);
        }
        let n = self.asked as f64;
        let share = self.hits as f64 / n;
        let spread = 4.0 * (share.max(1.0 / n) * (1.0 - share) / n).sqrt() * whole;
        (share * whole, spread, self.off[0] + self.off[1])
    }

    /// Meshes the body `i` more finely; false when there is no finer mesh.
    fn refine(&mut self, i: usize) -> Result<bool> {
        if self.levels[i] + 1 >= LEVELS.len() || self.meshes[i].tree.len() > MOST_TO_REFINE {
            return Ok(false);
        }
        self.levels[i] += 1;
        self.meshes[i] = sampled(&self.solids[i], self.first[i], self.levels[i], &self.stop)?;
        Ok(true)
    }

    /// Makes the estimate exact to `band(estimate)`: finer meshes, then more points. False when it cannot be reached.
    fn sharpen(&mut self, band: impl Fn(f64) -> f64) -> Result<bool> {
        loop {
            self.ask(STEPS[0].max(self.asked))?;
            let (x, _, off) = self.now();
            if off <= 0.5 * band(x) {
                break;
            }
            // the body whose mesh is further off, the other one when that has no finer mesh
            let i = usize::from(self.off[1] > self.off[0]);
            if !self.refine(i)? && !(self.off[1 - i] > 0.25 * band(x) && self.refine(1 - i)?) {
                break;
            }
            self.measure();
        }
        for n in STEPS {
            let (x, spread, off) = self.now();
            if spread + off <= band(x) {
                return Ok(true);
            }
            if off > band(x) {
                return Ok(false);
            }
            self.ask(n)?;
        }
        let (x, spread, off) = self.now();
        Ok(spread + off <= band(x))
    }
}

/// Whether the two bodies of `ahead` share the volume `value`, as far as an estimate can tell. `tol` is the error of the volumes of the kernel.
pub(crate) fn check(ahead: &mut Ahead, value: f64, tol: f64, log: bool) -> Result<Verdict> {
    let mut e = ahead.take()?;
    let report = |e: &Estimate| {
        let (x, spread, off) = e.now();
        if log {
            eprintln!(
                "boolean_checked: the estimate of the common part {x:.6} +- {spread:.6} (points {}) +- {off:.6} (meshes, levels {:?}), the result implies {value:.6}",
                e.asked, e.levels
            );
        }
        (x, spread + off + tol)
    };
    // a result that disagrees is looked at once more with finer meshes: what a mesh misses at one face and has too much at another is not seen in its volume
    for doubt in [false, true] {
        let (x, off) = report(&e);
        // far off by any reading: nothing more is asked
        if (x - value).abs() > 3.0 * off + BAND * value.max(x) {
            return Ok(Verdict::Differs);
        }
        let floor = SMALL * e.whole();
        let sharp = e.sharpen(|_| (BAND * value).max(floor))?;
        let (x, off) = report(&e);
        let agrees = (x - value).abs() <= off;
        if agrees && sharp {
            return Ok(Verdict::Agrees);
        }
        let finer = !doubt && {
            let made = [e.refine(0)?, e.refine(1)?];
            made != [false, false]
        };
        if !finer {
            return Ok(if agrees {
                Verdict::Unknown
            } else {
                Verdict::Differs
            });
        }
        e.measure();
        e.ask(STEPS[0])?;
    }
    Ok(Verdict::Unknown)
}

/// The shared volume and how far off it may be, with at least `points` points and meshes that miss at most a fortieth of it (as far as that can be reached).
pub(crate) fn estimate(a: &Solid, b: &Solid, points: usize) -> Result<(f64, f64)> {
    let mut e = Estimate::new(
        &[a.clone(), b.clone()],
        [first_deflection(a)?, first_deflection(b)?],
        &Arc::new(AtomicBool::new(false)),
    )?;
    let floor = SMALL * e.whole();
    e.sharpen(|x| (0.05 * x).max(floor))?;
    e.ask(points.max(e.asked))?;
    let (x, spread, off) = e.now();
    Ok((x, spread + off))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BooleanOp, HelixDef, LoftInput, Path, PathSource, Profile, ProfileSegment, SweepOptions};

    /// A cylinder of radius 10 and a thin coil of `turns` turns wound on it.
    fn cylinder_and_coil(turns: f64) -> [Solid; 2] {
        let (radius, pitch, wire) = (10.0, 3.0, 1.0);
        let path = Path::build(PathSource::Helix(HelixDef {
            origin: DVec3::ZERO,
            axis: DVec3::Z,
            x_dir: DVec3::X,
            radius,
            pitch,
            turns,
            right: true,
            start_deg: 0.0,
            cone_deg: 0.0,
        }))
        .unwrap();
        let profile = Profile {
            loops: vec![vec![ProfileSegment::Circle {
                center: [radius + 0.1, 0.0],
                radius: wire / 2.0,
            }]],
        };
        let input = LoftInput::Profile {
            profile: &profile,
            origin: DVec3::ZERO,
            normal: DVec3::new(0.0, -1.0, 0.0),
            x_dir: DVec3::X,
        };
        let coil = Solid::sweep(&input, &path, &SweepOptions::default())
            .unwrap()
            .solid;
        let height = pitch * turns + 6.0;
        [
            Solid::cylinder(radius, height, DVec3::new(0.0, 0.0, -3.0), DVec3::Z).unwrap(),
            coil,
        ]
    }

    /// What a turn of the wire has inside of the cylinder: a circle of radius 0.5 about 10.1, its part below 10, carried round.
    fn shared_by_coil(turns: f64) -> f64 {
        let n = 2000;
        let mut sum = 0.0;
        for i in 0..n {
            for j in 0..n {
                let (x, y) = (
                    (i as f64 + 0.5) / n as f64 - 0.5,
                    (j as f64 + 0.5) / n as f64 - 0.5,
                );
                if x * x + y * y < 0.25 && 10.1 + x < 10.0 {
                    sum += 10.1 + x;
                }
            }
        }
        std::f64::consts::TAU * turns * sum / (n * n) as f64
    }

    fn says(a: &Solid, b: &Solid, value: f64) -> Verdict {
        check(
            &mut Ahead::start(a, b, Duration::ZERO).unwrap(),
            value,
            1e-3,
            false,
        )
        .unwrap()
    }

    #[test]
    fn the_estimate_of_a_long_coil_is_right_and_only_the_coarse_mesh_is_made_finer() {
        let [cylinder, coil] = cylinder_and_coil(12.0);
        let want = shared_by_coil(12.0);
        let e = first_estimate(
            &[cylinder.clone(), coil.clone()],
            [&cylinder, &coil].map(|s| first_deflection(s).unwrap()),
            &Default::default(),
        )
        .unwrap();
        let (x, spread, off) = e.now();
        println!(
            "want {want:.3}, estimate {x:.3} +- {spread:.3} +- {off:.3}, levels {:?}",
            e.levels
        );
        assert!((x - want).abs() <= spread + off, "{x} {want}");
        assert!(spread + off <= BAND * x);
        // the cylinder needs a finer mesh (it is large), the coil does not
        assert!(e.levels[0] > 0 && e.levels[1] == 0, "{:?}", e.levels);
        assert_eq!(says(&cylinder, &coil, want), Verdict::Agrees);
        for wrong in [0.0, 0.85, 1.15, 2.0] {
            assert_eq!(says(&cylinder, &coil, want * wrong), Verdict::Differs, "{wrong}");
        }
    }

    #[test]
    fn the_count_is_the_same_for_every_number_of_threads() {
        let [cylinder, coil] = cylinder_and_coil(5.0);
        let first = [&cylinder, &coil].map(|s| first_deflection(s).unwrap());
        let mut e = Estimate::new(&[cylinder, coil], first, &Default::default()).unwrap();
        let mut seen = Vec::new();
        for threads in [1, 2, 3, 7, 32] {
            (e.hits, e.asked) = (0, 0);
            for n in [5000, STEPS[0], STEPS[1]] {
                e.ask_on(n, threads).unwrap();
                seen.push((n, e.hits));
            }
        }
        assert!(seen[2].1 > 100);
        for (i, s) in seen.iter().enumerate() {
            assert_eq!(*s, seen[i % 3]);
        }
    }

    /// Holes and bosses: what the triangles miss at the ones they have too much at the others, so the volume of the mesh is right although its walls are not.
    #[test]
    fn a_plate_with_holes_and_bosses_is_not_fooled_by_errors_that_cancel() {
        let circle = |x: f64, y: f64, radius: f64| {
            vec![ProfileSegment::Circle {
                center: [x, y],
                radius,
            }]
        };
        let extrude = |loops, z: f64, h: f64| {
            Solid::extrude_profile(&Profile { loops }, DVec3::new(0.0, 0.0, z), DVec3::Z, DVec3::X, h)
                .unwrap()
        };
        // a ring: the wall outside and the one inside are off in opposite ways
        let ring = extrude(vec![circle(0.0, 0.0, 20.0), circle(0.0, 0.0, 19.0)], 0.0, 10.0);
        // a tube that takes the outer half millimetre of the wall
        let tube = extrude(vec![circle(0.0, 0.0, 30.0), circle(0.0, 0.0, 19.5)], -1.0, 12.0);
        let want = std::f64::consts::PI * (400.0 - 19.5 * 19.5) * 10.0;
        let exact = ring
            .boolean(&tube, BooleanOp::Common)
            .unwrap()
            .solid
            .volume()
            .unwrap();
        assert!((exact - want).abs() < 1e-3 * want, "{exact} {want}");
        assert_eq!(says(&ring, &tube, want), Verdict::Agrees);
        assert_eq!(says(&ring, &tube, 1.15 * want), Verdict::Differs);
        assert_eq!(says(&ring, &tube, 0.85 * want), Verdict::Differs);
    }

    #[test]
    fn bodies_that_only_touch_share_nothing_and_a_loss_is_seen() {
        let a = Solid::cuboid(DVec3::ZERO, DVec3::splat(10.0)).unwrap();
        let b = Solid::cuboid(DVec3::new(10.0, 0.0, 0.0), DVec3::new(20.0, 10.0, 10.0)).unwrap();
        assert_eq!(says(&a, &b, 0.0), Verdict::Agrees);
        assert_eq!(says(&a, &b, 50.0), Verdict::Differs);
        let c = Solid::cuboid(DVec3::splat(9.0), DVec3::splat(19.0)).unwrap();
        assert_eq!(says(&a, &c, 1.0), Verdict::Agrees);
        assert_eq!(says(&a, &c, 0.0), Verdict::Differs);
    }

    /// The mesh that the display has made is used, and the answer is the same as without it.
    #[test]
    fn the_mesh_of_the_display_is_used_and_changes_nothing() {
        let [cylinder, _] = cylinder_and_coil(1.0);
        let mut ball = Vec::new();
        for i in 0..60 {
            ball.push(vec![ProfileSegment::Circle {
                center: [6.0 * (i % 10) as f64, 6.0 * (i / 10) as f64],
                radius: 2.9,
            }]);
        }
        let mut loops = vec![(0..4)
            .map(|k| {
                let p = [[-4.0, -4.0], [60.0, -4.0], [60.0, 36.0], [-4.0, 36.0]];
                ProfileSegment::Line {
                    a: p[k],
                    b: p[(k + 1) % 4],
                }
            })
            .collect::<Vec<_>>()];
        loops.extend(ball);
        let make = || {
            Solid::extrude_profile(
                &Profile { loops: loops.clone() },
                DVec3::ZERO,
                DVec3::Z,
                DVec3::X,
                8.0,
            )
            .unwrap()
        };
        let (fresh, shown) = (make(), make());
        let linear = first_deflection(&shown).unwrap();
        let m = shown.mesh(linear, crate::VIEW_ANGLE).unwrap();
        assert!(m.triangle_count() >= WORTH_KEEPING, "{}", m.triangle_count());
        note_display(&shown, linear, crate::VIEW_ANGLE, &m);
        assert!(kept(&shown, linear, crate::VIEW_ANGLE).is_some());
        assert!(kept(&fresh, linear, crate::VIEW_ANGLE).is_none());
        let of = |s: &Solid| {
            let e = first_estimate(
                &[s.clone(), cylinder.clone()],
                [&s, &cylinder].map(|s| first_deflection(s).unwrap()),
                &Default::default(),
            )
            .unwrap();
            (e.now(), e.hits, e.asked, e.levels)
        };
        assert_eq!(of(&fresh), of(&shown));
        // the mesh of a body that is gone is not kept for another one
        drop(shown);
        let new = make();
        assert!(kept(&new, linear, crate::VIEW_ANGLE).is_none());
    }
}

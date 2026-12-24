// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The heavy calls of the kernel in a process of their own (R3-6b).
//!
//! Some calculations of Open CASCADE never return (the trimming of extended faces was seen to run for minutes) and look at no flag, and a thread cannot be stopped from
//! outside. A process can: the calls below run in a helper process (the program itself, started with [`WORKER_ARG`]), and a cancel ends that process at once, with all its
//! threads and its memory. While the helper computes, no lock of the kernel is held in this process, so the window can go on asking the kernel about other things.
//!
//! What crosses the border is a shape in the binary format of the files (exact numbers, the order of the faces and edges is kept) and the numbers of the call; a helper keeps
//! the last shapes it saw, so a body is sent once and not at every try. The functions have the names and the parameters of the native ones and run in this process when no
//! helper is set up ([`enable`]: the window does, and the command line and the MCP server since R4-2).
//!
//! The first thing a helper sends is a greeting (a mark and the version of the program, R3-7). Until the first one came the calls run in this process; when it does not come within
//! [`HELLO_LIMIT`], cannot be read, is of another version or the process ends before it, there is no helper for the rest of this run of the program, the reason is in the log
//! ([`state`]) and everything is calculated in this process. A helper that greeted and is gone in the middle of a call is another matter: the call may be what ended it, so it is
//! not made again in this process; the operation ends with [`HELPER_LOST`] and the next one gets a new helper.

use crate::occt::ffi as native;
use crate::KernelError;
use cxx::SharedPtr;
use native::{OpResult, Shape};
use std::cell::Cell;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, Ordering::SeqCst};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// The first argument of the program when it is started as the helper process of the kernel.
pub const WORKER_ARG: &str = "--kernel-worker";

/// The most a helper may take to greet after it was started.
pub const HELLO_LIMIT: Duration = Duration::from_secs(10);
/// What an operation says whose helper process ended in the middle of it.
pub const HELPER_LOST: &str = "The calculation ended unexpectedly: its process crashed or ran out of memory. The model is unchanged; the next operation gets a new process";
/// The greeting starts with this; then the length of the version (4 bytes) and the version.
const MAGIC: &[u8; 8] = b"RLDKERN1";
const MOST_VERSION: usize = 200;

type Res<T> = std::result::Result<T, KernelError>;

/// The shapes a helper keeps.
const KEPT_SHAPES: usize = 8;
/// The helpers that wait for the next call; the others end after their call.
const KEPT_HELPERS: usize = 2;
/// The helpers that may compute at once.
const MOST_HELPERS: usize = 4;
/// A question about a shape that the helper does not have (is it valid, its volume) is worth sending the shape only for a body of this many faces.
const WORTH_SENDING: u32 = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
enum Op {
    Boolean = 1,
    Unify,
    UnifyNear,
    NearFaces,
    ThinParts,
    Fillet,
    FilletRadii,
    Chamfer,
    ChamferAsym,
    Defeature,
    Shell,
    Offset,
    Sweep,
    Loft,
    LoftAlong,
    LoftPoints,
    Volume,
    Props,
    Check,
    CheckReason,
    SelfCut,
    PairShared,
    ContactOf,
    Distance,
}

const OPS: [Op; 24] = [
    Op::Boolean,
    Op::Unify,
    Op::UnifyNear,
    Op::NearFaces,
    Op::ThinParts,
    Op::Fillet,
    Op::FilletRadii,
    Op::Chamfer,
    Op::ChamferAsym,
    Op::Defeature,
    Op::Shell,
    Op::Offset,
    Op::Sweep,
    Op::Loft,
    Op::LoftAlong,
    Op::LoftPoints,
    Op::Volume,
    Op::Props,
    Op::Check,
    Op::CheckReason,
    Op::SelfCut,
    Op::PairShared,
    Op::ContactOf,
    Op::Distance,
];

impl Op {
    /// An operation that makes a shape (else a question about shapes).
    fn makes(self) -> bool {
        (self as u32) <= Op::LoftPoints as u32
    }
}

// ---- the state of this process ----

static PROGRAM: Mutex<Option<PathBuf>> = Mutex::new(None);
static ON: AtomicBool = AtomicBool::new(false);
static ENDING: AtomicBool = AtomicBool::new(false);
static IDLE: Mutex<Vec<Helper>> = Mutex::new(Vec::new());
static LIVE: Mutex<Vec<Arc<Proc>>> = Mutex::new(Vec::new());
static BUSY: AtomicU32 = AtomicU32::new(0);
static ENDED_BY_CANCEL: AtomicU32 = AtomicU32::new(0);
/// The version of this program, which a helper has to say too.
static VERSION: Mutex<String> = Mutex::new(String::new());
/// A helper greeted since `enable`.
static GREETED: AtomicBool = AtomicBool::new(false);
/// Why there is no helper for the rest of this run (empty: there is one, or it was not asked for).
static WHY_OFF: Mutex<String> = Mutex::new(String::new());
/// A helper is being started ahead of its use.
static PREPARING: AtomicBool = AtomicBool::new(false);
/// The calls that a helper answered.
static SERVED: AtomicU32 = AtomicU32::new(0);
/// How far the helper that computes says it is (the bits of an f64).
static FRACTION: AtomicU64 = AtomicU64::new(0);
/// For the tests: the next operation never returns (1 in the helper, 2 in this process, as the calls that have no helper).
static HANG: AtomicU8 = AtomicU8::new(0);

thread_local! {
    static LIMIT: Cell<Option<Instant>> = const { Cell::new(None) };
    /// In an operation that is watched ([`watched`]): whether its helper was lost.
    static WATCHED: Cell<Option<bool>> = const { Cell::new(None) };
    /// The calls of this thread stay in this process ([`in_this_process`]).
    static HERE: Cell<bool> = const { Cell::new(false) };
}

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// A helper process; whoever holds it may end it, and its end is always collected (no "defunct" process is left).
struct Proc {
    pid: u32,
    child: Mutex<Option<Child>>,
}

impl Proc {
    fn end(&self) {
        if let Some(mut c) = locked(&self.child).take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        locked(&LIVE).retain(|p| p.pid != self.pid);
    }
}

/// What the thread that reads the helper passes on.
enum Said {
    /// The version in its greeting, or what is wrong with it.
    Hello(std::result::Result<String, String>),
    Frame(Vec<u8>),
}

struct Helper {
    proc: Arc<Proc>,
    /// To the thread that writes to the helper: a process that does not read must not keep the caller from looking at a cancel (R3-7).
    to: Sender<Vec<u8>>,
    /// The helper takes nothing any more (its input is closed).
    broken: Arc<AtomicBool>,
    from: Receiver<Said>,
    /// The numbers of the shapes the helper keeps, the oldest first.
    known: Vec<u64>,
    /// The number that the shape of the last answer got here (the helper has it without being sent it).
    last_made: u64,
}

impl Drop for Helper {
    fn drop(&mut self) {
        self.proc.end();
    }
}

/// From now on the heavy calls run in a helper process, a new process of `program` (which calls [`worker_main`] when its first argument is [`WORKER_ARG`]), as soon as the first
/// one has greeted with the same `version`.
pub fn enable(program: PathBuf, version: &str) {
    *locked(&PROGRAM) = Some(program);
    *locked(&VERSION) = version.to_string();
    locked(&WHY_OFF).clear();
    GREETED.store(false, SeqCst);
    ON.store(true, SeqCst);
    prepare();
}

/// [`enable`] with this program itself, which has to call [`worker_or_not`] first of all; nothing when `ROLIDIUM_KERNEL_PROCESS=0`. On Linux the helper is started from the image that
/// runs now: the file may be replaced by an update meanwhile, and both ends have to be the same version.
pub fn enable_this_program(version: &str) {
    if std::env::var_os("ROLIDIUM_KERNEL_PROCESS").is_some_and(|v| v == "0") {
        return;
    }
    // (for the tests: another program in the place of the helper)
    if let Some(other) = std::env::var_os("ROLIDIUM_TEST_HELPER") {
        enable(other.into(), version);
        return;
    }
    let image = PathBuf::from("/proc/self/exe");
    if cfg!(target_os = "linux") && image.exists() {
        enable(image, version);
    } else if let Ok(me) = std::env::current_exe() {
        enable(me, version);
    }
}

/// Whether the program was started as the helper process: then it does that work and gives the code to end with.
pub fn worker_or_not(args: &[String], version: &str) -> Option<i32> {
    (args.len() == 1 && args[0] == WORKER_ARG).then(|| worker_main(version))
}

/// Whether the heavy calls run in a helper process (or will, when the first one has greeted).
pub fn enabled() -> bool {
    ON.load(SeqCst)
}

/// Where the heavy calls run now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    /// In this process; no helper was asked for.
    Off,
    /// In this process until the first helper greets.
    Waiting,
    /// In a helper process.
    On,
    /// In this process for the rest of this run, because the helper did not work: why.
    Failed(String),
}

pub fn state() -> State {
    let why = locked(&WHY_OFF).clone();
    if !why.is_empty() {
        State::Failed(why)
    } else if !enabled() {
        State::Off
    } else if GREETED.load(SeqCst) {
        State::On
    } else {
        State::Waiting
    }
}

/// Waits until it is known whether the helper works (at most a little more than [`HELLO_LIMIT`]): for the tests and for the runs that are to use it from the first call on.
pub fn wait_ready() -> State {
    let end = Instant::now() + HELLO_LIMIT + Duration::from_secs(2);
    while state() == State::Waiting && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(10));
    }
    state()
}

/// The calls that a helper answered since the start.
pub fn served() -> u32 {
    SERVED.load(SeqCst)
}

/// There is no helper for the rest of this run.
fn turn_off(why: String) {
    if !ON.swap(false, SeqCst) || ENDING.load(SeqCst) {
        return;
    }
    crate::journal::note("helper", || {
        format!("there is no helper process in this run, everything is calculated in this process: {why}")
    });
    *locked(&WHY_OFF) = why;
    let all: Vec<Arc<Proc>> = locked(&LIVE).clone();
    locked(&IDLE).clear();
    for p in all {
        p.end();
    }
}

/// Runs an operation. When the helper process ends in the middle of one of its calls, the calls after it end at once as cancelled ones do (another way of the same calculation would
/// end the next helper too), and the flag is true: whatever the operation made of that, its answer is [`HELPER_LOST`].
pub fn watched<T>(f: impl FnOnce() -> T) -> (T, bool) {
    let before = WATCHED.with(|w| w.replace(Some(false)));
    struct Back(Option<bool>);
    impl Drop for Back {
        fn drop(&mut self) {
            WATCHED.with(|w| w.set(self.0));
        }
    }
    let _back = Back(before);
    let r = f();
    (r, WATCHED.with(|w| w.get()) == Some(true))
}

/// For the threads that work for one operation (`par`): what the thread that started them passes on, and what they pass back.
pub(crate) fn watched_here() -> Option<bool> {
    WATCHED.with(|w| w.get())
}
pub(crate) fn set_watched(v: Option<bool>) {
    WATCHED.with(|w| w.set(v));
}

/// The helper processes that live now (the guard of the memory counts them to the program).
pub fn pids() -> Vec<u32> {
    locked(&LIVE).iter().map(|p| p.pid).collect()
}

/// Runs `f` with its heavy calls in this process, whatever the state of the helper is (the selftest compares the two ways).
pub fn in_this_process<T>(f: impl FnOnce() -> T) -> T {
    struct Back(bool);
    impl Drop for Back {
        fn drop(&mut self) {
            HERE.with(|h| h.set(self.0));
        }
    }
    let _back = Back(HERE.with(|h| h.replace(true)));
    f()
}

/// How many helpers were ended by a cancel or by the limit of their time since the start (for the probe of the window tests).
pub fn ended_early() -> u32 {
    ENDED_BY_CANCEL.load(SeqCst)
}

/// How far the operation in a helper is, 0 to 1 (0 when none runs or it does not say).
pub(crate) fn fraction() -> f64 {
    f64::from_bits(FRACTION.load(SeqCst))
}

/// Ends every helper: the program ends. The calls that wait for one end as cancelled.
pub fn shutdown() {
    ENDING.store(true, SeqCst);
    ON.store(false, SeqCst);
    let all: Vec<Arc<Proc>> = locked(&LIVE).clone();
    for p in all {
        p.end();
    }
}

/// Only for the tests: the next operation that makes a shape never returns; it uses a processor at full load and looks at nothing. `here`: in this process, holding the lock of
/// the kernel (as a call that has no helper).
pub fn hang_next(here: bool) {
    HANG.store(if here { 2 } else { 1 }, SeqCst);
}

/// Runs `f` with a limit of the time of the heavy calls in it, all together: a call that is not done by then ends with an error. For a way that is only tried and for previews.
pub fn with_limit<T>(limit: Duration, f: impl FnOnce() -> T) -> T {
    let end = Instant::now() + limit;
    let before = LIMIT.with(|l| l.replace(Some(l.get().map_or(end, |b| b.min(end)))));
    native::set_time_limit(limit.as_secs_f64());
    struct Back(Option<Instant>);
    impl Drop for Back {
        fn drop(&mut self) {
            LIMIT.with(|l| l.set(self.0));
            native::set_time_limit(self.0.map_or(0.0, |t| {
                t.saturating_duration_since(Instant::now())
                    .as_secs_f64()
                    .max(0.001)
            }));
        }
    }
    let _back = Back(before);
    f()
}

/// A helper is started ahead, so that the next operation does not wait for it.
fn prepare() {
    if PREPARING.swap(true, SeqCst) {
        return;
    }
    let started = std::thread::Builder::new()
        .name("kernel-helper".into())
        .spawn(|| {
            if enabled() && locked(&IDLE).is_empty() {
                match start(false) {
                    Ok(h) => give_back(h),
                    Err(Start::Failed(why)) => turn_off(why),
                    Err(Start::Stopped) => {}
                }
            }
            PREPARING.store(false, SeqCst);
        });
    if started.is_err() {
        PREPARING.store(false, SeqCst);
    }
}

/// Why no helper was started.
enum Start {
    /// The call was cancelled (or the program ends).
    Stopped,
    /// It does not work: why (for the log and the selftest).
    Failed(String),
}

/// Starts a helper and waits for its greeting. `call`: for a call that waits for it (it can be cancelled).
fn start(call: bool) -> std::result::Result<Helper, Start> {
    let failed = |t: &str| Start::Failed(t.to_string());
    let program = locked(&PROGRAM)
        .clone()
        .ok_or_else(|| failed("the program is not known"))?;
    let mut command = Command::new(program);
    // the name in the lists of processes (the program may be given as /proc/self/exe)
    #[cfg(unix)]
    std::os::unix::process::CommandExt::arg0(&mut command, "rolidium");
    let mut child = command
        .arg(WORKER_ARG)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| Start::Failed(format!("the process cannot be started ({e})")))?;
    let pipes = (child.stdin.take(), child.stdout.take());
    let proc = Arc::new(Proc {
        pid: child.id(),
        child: Mutex::new(Some(child)),
    });
    locked(&LIVE).push(proc.clone());
    let (tx, from) = channel();
    let (to, calls) = channel::<Vec<u8>>();
    let broken = Arc::new(AtomicBool::new(false));
    // from here on the process is ended when this function fails
    let h = Helper {
        proc,
        to,
        broken: broken.clone(),
        from,
        known: Vec::new(),
        last_made: 0,
    };
    if ENDING.load(SeqCst) {
        return Err(Start::Stopped);
    }
    let (Some(mut to), Some(mut out)) = pipes else {
        return Err(failed("the process has no pipes"));
    };
    let reader = std::thread::Builder::new()
        .name("kernel-answers".into())
        .spawn(move || {
            let hello = read_hello(&mut out);
            let good = hello.is_ok();
            if tx.send(Said::Hello(hello)).is_err() || !good {
                return;
            }
            while let Some(frame) = read_frame(&mut out) {
                if tx.send(Said::Frame(frame)).is_err() {
                    break;
                }
            }
        });
    let writer = std::thread::Builder::new()
        .name("kernel-calls".into())
        .spawn(move || {
            for v in calls {
                if write_frame(&mut to, &v).is_err() {
                    broken.store(true, SeqCst);
                    break;
                }
            }
        });
    if reader.is_err() || writer.is_err() {
        return Err(failed("a thread cannot be started"));
    }
    let end = Instant::now() + HELLO_LIMIT;
    loop {
        if ENDING.load(SeqCst) || (call && stopped()) {
            return Err(Start::Stopped);
        }
        match h.from.recv_timeout(Duration::from_millis(10)) {
            Ok(Said::Hello(Ok(v))) => {
                let own = locked(&VERSION).clone();
                if v != own {
                    return Err(Start::Failed(format!(
                        "the process is of another version ({v:?}, this program is {own:?})"
                    )));
                }
                GREETED.store(true, SeqCst);
                return Ok(h);
            }
            Ok(Said::Hello(Err(why))) => return Err(Start::Failed(why)),
            Ok(Said::Frame(_)) => {}
            Err(RecvTimeoutError::Timeout) if Instant::now() < end => {}
            Err(RecvTimeoutError::Timeout) => {
                return Err(Start::Failed(format!(
                    "the process did not greet within {} s",
                    HELLO_LIMIT.as_secs()
                )))
            }
            Err(RecvTimeoutError::Disconnected) => {
                return Err(failed("the process ended before its greeting"))
            }
        }
    }
}

/// The greeting: a mark, the length of the version, the version. Nothing of what a wrong program may send is taken for a length before the mark is right.
fn read_hello(from: &mut impl Read) -> std::result::Result<String, String> {
    let mut head = [0u8; 12];
    from.read_exact(&mut head)
        .map_err(|_| "the process ended before its greeting".to_string())?;
    let n = u32::from_ne_bytes([head[8], head[9], head[10], head[11]]) as usize;
    if &head[..8] != MAGIC || n > MOST_VERSION {
        return Err("the greeting of the process cannot be read".into());
    }
    let mut v = vec![0u8; n];
    from.read_exact(&mut v)
        .map_err(|_| "the process ended before its greeting".to_string())?;
    String::from_utf8(v).map_err(|_| "the greeting of the process cannot be read".into())
}

fn hello(version: &str) -> Vec<u8> {
    let v = &version.as_bytes()[..version.len().min(MOST_VERSION)];
    [&MAGIC[..], &(v.len() as u32).to_ne_bytes(), v].concat()
}

fn give_back(h: Helper) {
    let mut idle = locked(&IDLE);
    if idle.len() < KEPT_HELPERS && !ENDING.load(SeqCst) {
        idle.push(h);
    } else {
        drop(idle);
        drop(h);
    }
}

fn stopped() -> bool {
    native::cancel_requested()
        || native::job_abandoned()
        || ENDING.load(SeqCst)
        || watched_here() == Some(true)
}

fn out_of_time() -> bool {
    LIMIT.with(|l| l.get()).is_some_and(|t| Instant::now() >= t)
}

fn too_long() -> KernelError {
    KernelError::Native("stopped after the time limit of this step".into())
}

struct Busy;
impl Busy {
    /// A place among the helpers that compute; waits for one, and gives up when the call is cancelled.
    fn enter() -> Res<Busy> {
        loop {
            let n = BUSY.load(SeqCst);
            if (n as usize) < MOST_HELPERS {
                if BUSY.compare_exchange(n, n + 1, SeqCst, SeqCst).is_ok() {
                    return Ok(Busy);
                }
                continue;
            }
            if stopped() {
                return Err(KernelError::Cancelled);
            }
            if out_of_time() {
                return Err(too_long());
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}
impl Drop for Busy {
    fn drop(&mut self) {
        if BUSY.fetch_sub(1, SeqCst) == 1 {
            FRACTION.store(0, SeqCst);
        }
    }
}

struct Answer {
    shape: SharedPtr<Shape>,
    u: Vec<u32>,
    f: Vec<f64>,
}

/// An idle helper that lives, the one that knows the most of the shapes.
fn idle_helper(shapes: &[&Shape]) -> Option<Helper> {
    loop {
        let h = {
            let mut idle = locked(&IDLE);
            let best = (0..idle.len()).max_by_key(|i| {
                shapes
                    .iter()
                    .filter(|s| idle[*i].has(native::shape_uid(s)))
                    .count()
            });
            best.map(|i| idle.swap_remove(i))?
        };
        if h.alive() {
            return Some(h);
        }
        // it ended while it had nothing to do (the system took its memory, somebody ended it): nothing is lost
        crate::journal::note("helper", || {
            "a waiting helper process is gone; it is replaced".to_string()
        });
    }
}

/// A helper for a call. `Ok(None)`: the call has to run in this process (none greeted yet, or it does not work).
fn helper_for(shapes: &[&Shape]) -> Res<Option<Helper>> {
    if let Some(h) = idle_helper(shapes) {
        return Ok(Some(h));
    }
    if !GREETED.load(SeqCst) {
        prepare();
        return Ok(None);
    }
    // the program has a helper that works, only it is not here now (it was cancelled a moment ago): the one that is being started is waited for
    while PREPARING.load(SeqCst) {
        if stopped() {
            return Err(KernelError::Cancelled);
        }
        if out_of_time() {
            return Err(too_long());
        }
        std::thread::sleep(Duration::from_millis(5));
        if let Some(h) = idle_helper(shapes) {
            return Ok(Some(h));
        }
    }
    if !enabled() {
        return Ok(None);
    }
    match start(true) {
        Ok(h) => Ok(Some(h)),
        Err(Start::Stopped) => Err(KernelError::Cancelled),
        Err(Start::Failed(why)) => {
            turn_off(why);
            Ok(None)
        }
    }
}

/// One call in a helper. `None`: it has to run in this process (no helper is set up, none has greeted yet, or it does not work).
fn call(op: Op, shapes: &[&Shape], u: &[u32], f: &[f64]) -> Option<Res<Answer>> {
    if op.makes() && HANG.compare_exchange(2, 0, SeqCst, SeqCst).is_ok() {
        let _ = native::provoke_fault(9);
    }
    if ENDING.load(SeqCst) || watched_here() == Some(true) {
        return Some(Err(KernelError::Cancelled));
    }
    if !enabled() || HERE.with(|h| h.get()) {
        return None;
    }
    if !op.makes() {
        // a question is answered where the shape is; a big body is worth sending
        let here = {
            let idle = locked(&IDLE);
            !idle
                .iter()
                .any(|h| shapes.iter().all(|s| h.has(native::shape_uid(s))))
        };
        if here && !shapes.iter().any(|s| native::face_count(s) >= WORTH_SENDING) {
            return None;
        }
    }
    if stopped() {
        return Some(Err(KernelError::Cancelled));
    }
    let busy = match Busy::enter() {
        Ok(b) => b,
        Err(e) => return Some(Err(e)),
    };
    let mut h = match helper_for(shapes) {
        Ok(Some(h)) => h,
        Ok(None) => return None,
        Err(e) => return Some(Err(e)),
    };
    // (a hang that a test asked for waits for a call that a helper takes)
    let hang = op.makes() && HANG.compare_exchange(1, 0, SeqCst, SeqCst).is_ok();
    let r = h.ask(op, shapes, u, f, hang);
    drop(busy);
    match r {
        Ok((answer, healthy)) => {
            SERVED.fetch_add(1, SeqCst);
            if healthy {
                give_back(h);
            } else {
                // a fault of the kernel was caught in the helper: its memory may be damaged, the next call gets a new one (this process is not touched)
                crate::journal::note("helper", || {
                    "a fault of the kernel was caught in the helper process; it is replaced".to_string()
                });
                drop(h);
                prepare();
            }
            Some(answer)
        }
        Err(e) => {
            drop(h);
            if !ENDING.load(SeqCst) {
                prepare();
            }
            Some(Err(e))
        }
    }
}

impl Helper {
    fn has(&self, uid: u64) -> bool {
        self.known.contains(&uid) || self.last_made == uid
    }

    /// Whether the process is still there (a frame that came late, how far the last call was, is thrown away).
    fn alive(&self) -> bool {
        loop {
            match self.from.try_recv() {
                Ok(_) => {}
                Err(TryRecvError::Empty) => return !self.broken.load(SeqCst),
                Err(TryRecvError::Disconnected) => return false,
            }
        }
    }

    /// The process ended in the middle of a call, or what it said cannot be read.
    fn lost(&self, how: &str) -> KernelError {
        crate::journal::note("helper", || {
            format!(
                "the helper process was lost during a call: {how}; the operation ends and is not made again"
            )
        });
        if watched_here().is_some() {
            set_watched(Some(true));
            return KernelError::Cancelled;
        }
        KernelError::Native(HELPER_LOST.into())
    }

    /// `Err`: the helper cannot be used any more (it was cancelled, ran out of its time or ended by itself). The flag of `Ok`: it can be used again.
    fn ask(
        &mut self,
        op: Op,
        shapes: &[&Shape],
        u: &[u32],
        f: &[f64],
        hang: bool,
    ) -> Res<(Res<Answer>, bool)> {
        let set = native::thread_settings().unwrap_or_default();
        let at = |i: usize| set.get(i).copied().unwrap_or(0.0);
        let mut m = Writer::default();
        m.u32(op as u32);
        m.u32(u32::from(hang));
        m.f64(at(0));
        m.u32(at(1) as u32);
        m.u32(at(2) as u32);
        m.u64(self.last_made);
        if self.last_made != 0 {
            self.known.push(self.last_made);
            self.last_made = 0;
        }
        m.u32(shapes.len() as u32);
        for s in shapes {
            let uid = native::shape_uid(s);
            m.u64(uid);
            if let Some(i) = self.known.iter().position(|k| *k == uid) {
                m.u32(0);
                let k = self.known.remove(i);
                self.known.push(k);
            } else {
                m.u32(1);
                m.bytes(&native::write_brep(s)?);
                self.known.push(uid);
            }
        }
        // the shapes that the helper may forget (never one of this call)
        let over = self.known.len().saturating_sub(KEPT_SHAPES.max(shapes.len()));
        let gone: Vec<u64> = self.known.drain(..over).collect();
        m.u32(gone.len() as u32);
        for g in gone {
            m.u64(g);
        }
        m.u32s(u);
        m.f64s(f);
        let sent = self.to.send(m.0).is_ok();
        loop {
            if stopped() {
                ENDED_BY_CANCEL.fetch_add(1, SeqCst);
                return Err(KernelError::Cancelled);
            }
            if out_of_time() {
                ENDED_BY_CANCEL.fetch_add(1, SeqCst);
                return Err(too_long());
            }
            if !sent || self.broken.load(SeqCst) {
                return Err(self.lost("it takes no calls"));
            }
            let frame = match self.from.recv_timeout(Duration::from_millis(10)) {
                Ok(Said::Frame(f)) => f,
                Ok(Said::Hello(_)) | Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => return Err(self.lost("it ended")),
            };
            let mut r = Reader(&frame);
            let bad = || self.lost("its answer cannot be read");
            match r.u32().ok_or_else(bad)? {
                0 => {
                    let p = r.f64().ok_or_else(bad)?;
                    FRACTION.store(p.to_bits(), SeqCst);
                }
                1 => {
                    let healthy = r.u32().ok_or_else(bad)? == 0;
                    let text = String::from_utf8_lossy(r.bytes().ok_or_else(bad)?).into_owned();
                    let e = if text.contains("cancelled") {
                        KernelError::Cancelled
                    } else {
                        KernelError::Native(text)
                    };
                    return Ok((Err(e), healthy));
                }
                _ => {
                    let brep = r.bytes().ok_or_else(bad)?;
                    let u = r.u32s().ok_or_else(bad)?;
                    let f = r.f64s().ok_or_else(bad)?;
                    let stages = String::from_utf8_lossy(r.bytes().ok_or_else(bad)?).into_owned();
                    for (name, ms) in stages.split(';').filter_map(|p| p.rsplit_once(':')) {
                        crate::timing::record(name, ms.parse().unwrap_or(0.0));
                    }
                    let shape = if brep.is_empty() {
                        SharedPtr::null()
                    } else {
                        let s = native::read_brep(brep).map_err(|_| bad())?;
                        if let Some(s) = s.as_ref() {
                            self.last_made = native::shape_uid(s);
                        }
                        s
                    };
                    return Ok((Ok(Answer { shape, u, f }), true));
                }
            }
        }
    }
}

// ---- the frames: a length and the bytes; the numbers in the order of the bytes of the machine (both ends are the same program) ----

#[derive(Default)]
struct Writer(Vec<u8>);

impl Writer {
    fn u32(&mut self, v: u32) {
        self.0.extend(v.to_ne_bytes());
    }
    fn u64(&mut self, v: u64) {
        self.0.extend(v.to_ne_bytes());
    }
    fn f64(&mut self, v: f64) {
        self.0.extend(v.to_ne_bytes());
    }
    fn bytes(&mut self, v: &[u8]) {
        self.u64(v.len() as u64);
        self.0.extend_from_slice(v);
    }
    fn u32s(&mut self, v: &[u32]) {
        self.u64(v.len() as u64);
        v.iter().for_each(|x| self.u32(*x));
    }
    fn f64s(&mut self, v: &[f64]) {
        self.u64(v.len() as u64);
        v.iter().for_each(|x| self.f64(*x));
    }
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        if n > self.0.len() {
            return None;
        }
        let (a, b) = self.0.split_at(n);
        self.0 = b;
        Some(a)
    }
    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_ne_bytes(self.take(4)?.try_into().ok()?))
    }
    fn u64(&mut self) -> Option<u64> {
        Some(u64::from_ne_bytes(self.take(8)?.try_into().ok()?))
    }
    fn f64(&mut self) -> Option<f64> {
        Some(f64::from_ne_bytes(self.take(8)?.try_into().ok()?))
    }
    fn len(&mut self) -> Option<usize> {
        usize::try_from(self.u64()?).ok()
    }
    fn bytes(&mut self) -> Option<&'a [u8]> {
        let n = self.len()?;
        self.take(n)
    }
    fn u32s(&mut self) -> Option<Vec<u32>> {
        let n = self.len()?;
        (0..n).map(|_| self.u32()).collect()
    }
    fn f64s(&mut self) -> Option<Vec<f64>> {
        let n = self.len()?;
        (0..n).map(|_| self.f64()).collect()
    }
}

/// No body is this large (a length above it is no length).
const MOST_FRAME: usize = 16 << 30;

fn read_frame(from: &mut impl Read) -> Option<Vec<u8>> {
    let mut n = [0u8; 8];
    from.read_exact(&mut n).ok()?;
    let n = usize::try_from(u64::from_ne_bytes(n))
        .ok()
        .filter(|n| *n <= MOST_FRAME)?;
    let mut v = Vec::new();
    from.take(n as u64).read_to_end(&mut v).ok()?;
    (v.len() == n).then_some(v)
}

fn write_frame(to: &mut impl Write, v: &[u8]) -> std::io::Result<()> {
    to.write_all(&(v.len() as u64).to_ne_bytes())?;
    to.write_all(v)?;
    to.flush()
}

// ---- the helper process ----

extern "C" {
    fn _exit(code: i32) -> !;
    #[cfg_attr(windows, link_name = "_dup2")]
    fn dup2(from: i32, to: i32) -> i32;
    #[cfg(windows)]
    #[link_name = "_open"]
    fn open_file(name: *const std::os::raw::c_char, flags: i32) -> i32;
}

/// Where the standard output of the library goes in the helper: to the standard error. A window of Windows that was started by a double click has no standard error, neither has
/// its helper, and the C library may end a process that duplicates a descriptor that is not open: the nothing device is opened then.
fn not_an_answer() -> i32 {
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle as _;
        let h = std::io::stderr().as_raw_handle();
        if h.is_null() || h as isize == -1 {
            const O_WRONLY: i32 = 1;
            // SAFETY: a name that ends with zero; the answer is a descriptor or -1
            return unsafe { open_file(c"NUL".as_ptr(), O_WRONLY) };
        }
    }
    2
}

/// The channel of the answers: a copy of the standard output, and the standard output itself goes to the standard error from now on (what the library prints there would
/// spoil the answers).
fn answers() -> Option<std::fs::File> {
    #[cfg(unix)]
    use std::os::fd::AsFd as _;
    #[cfg(windows)]
    use std::os::windows::io::AsHandle as _;
    #[cfg(unix)]
    let copy = std::io::stdout().as_fd().try_clone_to_owned();
    #[cfg(windows)]
    let copy = std::io::stdout().as_handle().try_clone_to_owned();
    let copy = copy.ok()?;
    let other = not_an_answer();
    if other >= 0 {
        // SAFETY: both are open descriptors of this process; nothing was written yet
        unsafe {
            dup2(other, 1);
        }
    }
    Some(copy.into())
}

fn end_now(code: i32) -> ! {
    // SAFETY: ends the process at once; the library may be computing on other threads, so its destructors must not run
    unsafe { _exit(code) }
}

/// The helper process: it answers the calls that come on the standard input until that is closed (the program ended, in whatever way) and then ends at once, also in the middle of a
/// calculation. Never returns while the program lives. `version` is what [`enable`] was given: it is said in the greeting.
pub fn worker_main(version: &str) -> i32 {
    let (tx, rx) = channel::<Vec<u8>>();
    std::thread::spawn(move || {
        let mut from = std::io::stdin().lock();
        while let Some(f) = read_frame(&mut from) {
            if tx.send(f).is_err() {
                break;
            }
        }
        end_now(0);
    });
    static COMPUTING: AtomicBool = AtomicBool::new(false);
    // the answers go to the standard output, one writer at a time (the progress is told by a thread of its own)
    static OUT: Mutex<Option<std::fs::File>> = Mutex::new(None);
    *locked(&OUT) = answers();
    if !locked(&OUT)
        .as_mut()
        .is_some_and(|o| o.write_all(&hello(version)).and_then(|()| o.flush()).is_ok())
    {
        end_now(1);
    }
    fn say(v: &[u8]) {
        let mut out = locked(&OUT);
        if !out.as_mut().is_some_and(|o| write_frame(o, v).is_ok()) {
            end_now(0);
        }
    }
    std::thread::spawn(|| {
        let mut told = 0.0;
        loop {
            std::thread::sleep(Duration::from_millis(250));
            let p = native::progress_fraction();
            if COMPUTING.load(SeqCst) && p != told {
                told = p;
                let mut m = Writer::default();
                m.u32(0);
                m.f64(p);
                say(&m.0);
            }
        }
    });
    let work = std::thread::Builder::new().stack_size(256 << 20).spawn(move || {
        let mut shapes: HashMap<u64, SharedPtr<Shape>> = HashMap::new();
        let mut last: SharedPtr<Shape> = SharedPtr::null();
        let mut crashes = 0;
        for frame in rx {
            COMPUTING.store(true, SeqCst);
            let r = serve(&frame, &mut shapes, &mut last);
            COMPUTING.store(false, SeqCst);
            let mut m = Writer::default();
            match r {
                Ok(a) => {
                    let brep = match a.shape.as_ref() {
                        Some(s) => native::write_brep(s).map_err(|e| e.what().to_string()),
                        None => Ok(Vec::new()),
                    };
                    match brep {
                        Ok(b) => {
                            last = a.shape;
                            m.u32(2);
                            m.bytes(&b);
                            m.u32s(&a.u);
                            m.f64s(&a.f);
                            m.bytes(native::take_stages().unwrap_or_default().as_bytes());
                        }
                        Err(e) => {
                            m.u32(1);
                            m.u32(0);
                            m.bytes(e.as_bytes());
                        }
                    }
                }
                Err(e) => {
                    let now = native::crash_count();
                    m.u32(1);
                    m.u32(u32::from(now > crashes));
                    crashes = now;
                    m.bytes(e.as_bytes());
                }
            }
            say(&m.0);
        }
    });
    if let Ok(w) = work {
        let _ = w.join();
    }
    end_now(1)
}

fn serve(
    frame: &[u8],
    shapes: &mut HashMap<u64, SharedPtr<Shape>>,
    last: &mut SharedPtr<Shape>,
) -> std::result::Result<Answer, String> {
    let bad = || "a call of the helper process cannot be read".to_string();
    let text = |e: cxx::Exception| e.what().to_string();
    let mut r = Reader(frame);
    let number = r.u32().ok_or_else(bad)?;
    let op = OPS
        .iter()
        .copied()
        .find(|o| *o as u32 == number)
        .ok_or_else(bad)?;
    let hang = r.u32().ok_or_else(bad)? != 0;
    native::set_fuzzy(r.f64().ok_or_else(bad)?);
    native::set_glue(r.u32().ok_or_else(bad)? as i32);
    native::set_threads(r.u32().ok_or_else(bad)? as i32).map_err(text)?;
    let name_of_last = r.u64().ok_or_else(bad)?;
    if name_of_last != 0 {
        shapes.insert(name_of_last, std::mem::replace(last, SharedPtr::null()));
    }
    let n = r.u32().ok_or_else(bad)?;
    let mut given: Vec<SharedPtr<Shape>> = Vec::new();
    for _ in 0..n {
        let uid = r.u64().ok_or_else(bad)?;
        if r.u32().ok_or_else(bad)? == 1 {
            shapes.insert(uid, native::read_brep(r.bytes().ok_or_else(bad)?).map_err(text)?);
        }
        given.push(shapes.get(&uid).ok_or_else(bad)?.clone());
    }
    for _ in 0..r.u32().ok_or_else(bad)? {
        shapes.remove(&r.u64().ok_or_else(bad)?);
    }
    let u = r.u32s().ok_or_else(bad)?;
    let f = r.f64s().ok_or_else(bad)?;
    if hang {
        native::provoke_fault(9).map_err(text)?;
    }
    let s = |i: usize| given.get(i).and_then(|s| s.as_ref()).ok_or_else(bad);
    let ui = |i: usize| u.get(i).copied().ok_or_else(bad);
    let fl = |i: usize| f.get(i).copied().ok_or_else(bad);
    let made = |r: std::result::Result<OpResult, cxx::Exception>| {
        r.map_err(text).map(|r| Answer {
            shape: r.shape,
            u: r.history,
            f: Vec::new(),
        })
    };
    let shape = |r: std::result::Result<SharedPtr<Shape>, cxx::Exception>| {
        r.map_err(text).map(|shape| Answer {
            shape,
            u: Vec::new(),
            f: Vec::new(),
        })
    };
    let numbers = |r: std::result::Result<Vec<f64>, cxx::Exception>| {
        r.map_err(text).map(|f| Answer {
            shape: SharedPtr::null(),
            u: Vec::new(),
            f,
        })
    };
    let half = u.len() / 2;
    match op {
        Op::Boolean => made(native::boolean_op(s(0)?, s(1)?, ui(0)?, ui(1)? != 0)),
        Op::Unify => made(native::unify_same_domain(s(0)?)),
        Op::UnifyNear => made(native::unify_near_faces(s(0)?, fl(0)?)),
        Op::NearFaces => numbers(native::near_faces(s(0)?, fl(0)?)),
        Op::ThinParts => numbers(native::thin_parts(s(0)?, fl(0)?)),
        Op::Fillet => made(native::fillet_edges(s(0)?, &u, fl(0)?)),
        Op::FilletRadii => made(native::fillet_edges_radii(s(0)?, &u, &f)),
        Op::Chamfer => made(native::chamfer_edges(s(0)?, &u, fl(0)?)),
        Op::ChamferAsym => made(native::chamfer_edges_asym(
            s(0)?,
            &u[..half],
            &u[half..],
            &f[..f.len() / 2],
            &f[f.len() / 2..],
        )),
        Op::Defeature => made(native::defeature_faces(s(0)?, &u)),
        Op::Shell => {
            let (arcs, faces) = u.split_last().ok_or_else(bad)?;
            made(native::shell_solid(s(0)?, faces, fl(0)?, *arcs != 0))
        }
        Op::Offset => shape(native::offset_solid(s(0)?, fl(0)?, ui(0)? != 0)),
        Op::Sweep => shape(native::sweep_face(
            s(0)?,
            s(1)?,
            ui(0)? != 0,
            fl(0)?,
            fl(1)?,
            fl(2)?,
            ui(1)? != 0,
        )),
        Op::Loft => {
            let mut l = native::new_loft(ui(0)? != 0).map_err(text)?;
            for i in 0..given.len() {
                native::loft_add(l.pin_mut(), s(i)?).map_err(text)?;
            }
            shape(native::loft_finish(l.pin_mut()))
        }
        Op::LoftAlong => {
            let (a, b) = (ui(0)? as usize, ui(1)? as usize);
            let (poles, rest) = f.split_at_checked(a).ok_or_else(bad)?;
            let (aux, marks) = rest.split_at_checked(b).ok_or_else(bad)?;
            shape(native::loft_along(s(0)?, s(1)?, poles, aux, marks))
        }
        Op::LoftPoints => {
            let (tips, pts) = f.split_first_chunk::<8>().ok_or_else(bad)?;
            shape(native::loft_points(pts, ui(0)? as usize, *tips))
        }
        Op::Volume => numbers(native::volume_of(s(0)?).map(|v| vec![v])),
        Op::Props => numbers(native::props(s(0)?).map(|p| {
            let mut v = vec![p.volume, p.area];
            v.extend(p.min);
            v.extend(p.max);
            v.extend(p.centroid);
            v
        })),
        Op::Check => numbers(native::check_shape(s(0)?).map(|v| vec![f64::from(u8::from(v))])),
        Op::CheckReason => numbers(native::check_reason(s(0)?).map(|v| vec![f64::from(v)])),
        Op::SelfCut => numbers(native::has_self_intersections(s(0)?).map(|v| vec![f64::from(u8::from(v))])),
        Op::PairShared => numbers(native::pair_shared(s(0)?, s(1)?).map(|v| vec![v])),
        Op::ContactOf => numbers(native::contact_of(s(0)?, s(1)?, fl(0)?)),
        Op::Distance => numbers(native::solid_distance(s(0)?, s(1)?).map(|v| vec![v])),
    }
}

// ---- the calls, with the names and the parameters of the native ones ----

fn op_result(r: Res<Answer>) -> Res<OpResult> {
    r.map(|a| OpResult {
        shape: a.shape,
        history: a.u,
    })
}

fn number(r: Res<Answer>) -> Res<f64> {
    r.and_then(|a| {
        a.f.first()
            .copied()
            .ok_or_else(|| KernelError::Native(HELPER_LOST.into()))
    })
}

pub fn boolean_op(a: &Shape, b: &Shape, op: u32, unify: bool) -> Res<OpResult> {
    match call(Op::Boolean, &[a, b], &[op, u32::from(unify)], &[]) {
        Some(r) => op_result(r),
        None => Ok(native::boolean_op(a, b, op, unify)?),
    }
}

pub fn unify_same_domain(s: &Shape) -> Res<OpResult> {
    match call(Op::Unify, &[s], &[], &[]) {
        Some(r) => op_result(r),
        None => Ok(native::unify_same_domain(s)?),
    }
}

pub fn unify_near_faces(s: &Shape, tol: f64) -> Res<OpResult> {
    match call(Op::UnifyNear, &[s], &[], &[tol]) {
        Some(r) => op_result(r),
        None => Ok(native::unify_near_faces(s, tol)?),
    }
}

pub fn near_faces(s: &Shape, tol: f64) -> Res<Vec<f64>> {
    match call(Op::NearFaces, &[s], &[], &[tol]) {
        Some(r) => r.map(|a| a.f),
        None => Ok(native::near_faces(s, tol)?),
    }
}

pub fn thin_parts(s: &Shape, tol: f64) -> Res<Vec<f64>> {
    match call(Op::ThinParts, &[s], &[], &[tol]) {
        Some(r) => r.map(|a| a.f),
        None => Ok(native::thin_parts(s, tol)?),
    }
}

pub fn fillet_edges(s: &Shape, edges: &[u32], radius: f64) -> Res<OpResult> {
    match call(Op::Fillet, &[s], edges, &[radius]) {
        Some(r) => op_result(r),
        None => Ok(native::fillet_edges(s, edges, radius)?),
    }
}

pub fn fillet_edges_radii(s: &Shape, edges: &[u32], radii: &[f64]) -> Res<OpResult> {
    match call(Op::FilletRadii, &[s], edges, radii) {
        Some(r) => op_result(r),
        None => Ok(native::fillet_edges_radii(s, edges, radii)?),
    }
}

pub fn chamfer_edges(s: &Shape, edges: &[u32], distance: f64) -> Res<OpResult> {
    match call(Op::Chamfer, &[s], edges, &[distance]) {
        Some(r) => op_result(r),
        None => Ok(native::chamfer_edges(s, edges, distance)?),
    }
}

pub fn chamfer_edges_asym(s: &Shape, edges: &[u32], faces: &[u32], d1: &[f64], d2: &[f64]) -> Res<OpResult> {
    if edges.len() == faces.len() && d1.len() == d2.len() {
        if let Some(r) = call(
            Op::ChamferAsym,
            &[s],
            &[edges, faces].concat(),
            &[d1, d2].concat(),
        ) {
            return op_result(r);
        }
    }
    Ok(native::chamfer_edges_asym(s, edges, faces, d1, d2)?)
}

pub fn defeature_faces(s: &Shape, faces: &[u32]) -> Res<OpResult> {
    match call(Op::Defeature, &[s], faces, &[]) {
        Some(r) => op_result(r),
        None => Ok(native::defeature_faces(s, faces)?),
    }
}

pub fn shell_solid(s: &Shape, faces: &[u32], thickness: f64, arcs: bool) -> Res<OpResult> {
    match call(
        Op::Shell,
        &[s],
        &[faces, &[u32::from(arcs)]].concat(),
        &[thickness],
    ) {
        Some(r) => op_result(r),
        None => Ok(native::shell_solid(s, faces, thickness, arcs)?),
    }
}

pub fn offset_solid(s: &Shape, distance: f64, arcs: bool) -> Res<SharedPtr<Shape>> {
    match call(Op::Offset, &[s], &[u32::from(arcs)], &[distance]) {
        Some(r) => r.map(|a| a.shape),
        None => Ok(native::offset_solid(s, distance, arcs)?),
    }
}

pub fn sweep_face(
    face: &Shape,
    path: &Shape,
    fixed: bool,
    axis: [f64; 3],
    rounded: bool,
) -> Res<SharedPtr<Shape>> {
    match call(
        Op::Sweep,
        &[face, path],
        &[u32::from(fixed), u32::from(rounded)],
        &axis,
    ) {
        Some(r) => r.map(|a| a.shape),
        None => Ok(native::sweep_face(
            face, path, fixed, axis[0], axis[1], axis[2], rounded,
        )?),
    }
}

/// The loft through `faces`, which were already added to `here` (the add refuses profiles that do not go together).
pub fn loft_finish(
    faces: &[&Shape],
    ruled: bool,
    here: std::pin::Pin<&mut native::Loft>,
) -> Res<SharedPtr<Shape>> {
    match call(Op::Loft, faces, &[u32::from(ruled)], &[]) {
        Some(r) => r.map(|a| a.shape),
        None => Ok(native::loft_finish(here)?),
    }
}

pub fn loft_along(a: &Shape, b: &Shape, poles: &[f64], aux: &[f64], marks: &[f64]) -> Res<SharedPtr<Shape>> {
    match call(
        Op::LoftAlong,
        &[a, b],
        &[poles.len() as u32, aux.len() as u32],
        &[poles, aux, marks].concat(),
    ) {
        Some(r) => r.map(|a| a.shape),
        None => Ok(native::loft_along(a, b, poles, aux, marks)?),
    }
}

pub fn loft_points(pts: &[f64], per: usize, tips: [f64; 8]) -> Res<SharedPtr<Shape>> {
    match call(Op::LoftPoints, &[], &[per as u32], &[&tips[..], pts].concat()) {
        Some(r) => r.map(|a| a.shape),
        None => Ok(native::loft_points(pts, per, tips)?),
    }
}

pub fn volume_of(s: &Shape) -> Res<f64> {
    match call(Op::Volume, &[s], &[], &[]) {
        Some(r) => number(r),
        None => Ok(native::volume_of(s)?),
    }
}

pub fn props(s: &Shape) -> Res<native::Props> {
    match call(Op::Props, &[s], &[], &[]) {
        Some(r) => r.and_then(|a| {
            let v: [f64; 11] = a
                .f
                .try_into()
                .map_err(|_| KernelError::Native("the answer of the helper process cannot be read".into()))?;
            Ok(native::Props {
                volume: v[0],
                area: v[1],
                min: [v[2], v[3], v[4]],
                max: [v[5], v[6], v[7]],
                centroid: [v[8], v[9], v[10]],
            })
        }),
        None => Ok(native::props(s)?),
    }
}

pub fn check_shape(s: &Shape) -> Res<bool> {
    match call(Op::Check, &[s], &[], &[]) {
        Some(r) => number(r).map(|v| v != 0.0),
        None => Ok(native::check_shape(s)?),
    }
}

pub fn check_reason(s: &Shape) -> Res<i32> {
    match call(Op::CheckReason, &[s], &[], &[]) {
        Some(r) => number(r).map(|v| v as i32),
        None => Ok(native::check_reason(s)?),
    }
}

pub fn has_self_intersections(s: &Shape) -> Res<bool> {
    match call(Op::SelfCut, &[s], &[], &[]) {
        Some(r) => number(r).map(|v| v != 0.0),
        None => Ok(native::has_self_intersections(s)?),
    }
}

pub fn pair_shared(a: &Shape, b: &Shape) -> Res<f64> {
    match call(Op::PairShared, &[a, b], &[], &[]) {
        Some(r) => number(r),
        None => Ok(native::pair_shared(a, b)?),
    }
}

pub fn contact_of(a: &Shape, b: &Shape, within: f64) -> Res<Vec<f64>> {
    match call(Op::ContactOf, &[a, b], &[], &[within]) {
        Some(r) => r.map(|a| a.f),
        None => Ok(native::contact_of(a, b, within)?),
    }
}

pub fn solid_distance(a: &Shape, b: &Shape) -> Res<f64> {
    match call(Op::Distance, &[a, b], &[], &[]) {
        Some(r) => number(r),
        None => Ok(native::solid_distance(a, b)?),
    }
}

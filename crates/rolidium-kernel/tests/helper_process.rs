// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! R3-6b: the heavy calls of the kernel in a helper process. The same operations give the same bodies as in this process (volume, faces in the same order, history), an operation
//! that never returns ends at once with a cancel or with its limit and leaves nothing running, the next one works, and the thread of the window does not wait for ever for a call
//! that holds the lock of the kernel in this process. This test has no harness: the helper process is this binary started again with the argument of the helper.
use rolidium_kernel::{
    remote, request_cancel, reset_cancel, BooleanOp, DVec3, EdgeId, FaceKind, KernelError, LoftInput,
    OpResult, Profile, Solid,
};
use std::time::{Duration, Instant};

fn p(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

/// A plate with a grid of round holes, `n` x `n`.
fn plate(n: usize) -> Solid {
    let mut s = Solid::cuboid(
        DVec3::ZERO,
        p(10.0 * n as f64 + 10.0, 10.0 * n as f64 + 10.0, 8.0),
    )
    .unwrap();
    for i in 0..n {
        for j in 0..n {
            let c = p(10.0 + 10.0 * i as f64, 10.0 + 10.0 * j as f64, -1.0);
            s = s
                .boolean(&Solid::cylinder(2.5, 10.0, c, DVec3::Z).unwrap(), BooleanOp::Cut)
                .unwrap()
                .solid;
        }
    }
    s
}

/// What a result is compared by: the volume, every face (kind, place, area) in its order and the history.
type Looks = (f64, Vec<(FaceKind, DVec3, f64)>, Vec<(u32, u32, u32)>);

fn looks(r: &OpResult) -> Looks {
    let mut h: Vec<(u32, u32, u32)> = r
        .history
        .links
        .iter()
        .map(|l| (u32::from(l.0), l.1 .0, l.2 .0))
        .collect();
    h.sort_unstable();
    let (v, f) = body(&r.solid);
    (v, f, h)
}

fn body(s: &Solid) -> (f64, Vec<(FaceKind, DVec3, f64)>) {
    let faces = s
        .faces()
        .map(|f| s.face_info(f).unwrap())
        .map(|i| (i.kind, i.origin, i.area))
        .collect();
    (s.volume().unwrap(), faces)
}

fn same(name: &str, a: &Looks, b: &Looks) {
    assert!(
        (a.0 - b.0).abs() < 1e-6 * a.0.abs().max(1.0),
        "{name}: volumes {} and {}",
        a.0,
        b.0
    );
    assert_eq!(a.1.len(), b.1.len(), "{name}: the number of faces");
    for (i, (x, y)) in a.1.iter().zip(&b.1).enumerate() {
        assert_eq!(x.0, y.0, "{name}: the kind of face {i}");
        assert!(
            (x.1 - y.1).length() < 1e-6,
            "{name}: the place of face {i}: {} and {}",
            x.1,
            y.1
        );
        assert!(
            (x.2 - y.2).abs() < 1e-6 * x.2.max(1.0),
            "{name}: the area of face {i}"
        );
    }
    assert_eq!(a.2, b.2, "{name}: the history");
}

/// The operations, each made of bodies that are given.
fn all(plate: &Solid, cube: &Solid) -> Vec<(&'static str, Looks)> {
    let ball = Solid::cylinder(6.0, 30.0, p(20.0, 20.0, -5.0), DVec3::Z).unwrap();
    let alone = |s: Solid| {
        let (v, f) = body(&s);
        (v, f, Vec::new())
    };
    let top = cube
        .faces()
        .find(|f| cube.face_info(*f).is_ok_and(|i| i.normal.z > 0.9))
        .unwrap();
    let rounded = cube.fillet(&[EdgeId(0)], 3.0).unwrap();
    let round = rounded
        .solid
        .faces()
        .find(|f| rounded.solid.face_info(*f).unwrap().kind == FaceKind::Cylinder)
        .unwrap();
    let rect = Profile::rectangle(10.0, 10.0);
    let at = |z: f64| LoftInput::Profile {
        origin: p(0.0, 0.0, z),
        normal: DVec3::Z,
        x_dir: DVec3::X,
        profile: &rect,
    };
    vec![
        ("add", looks(&plate.boolean(&ball, BooleanOp::Fuse).unwrap())),
        ("cut", looks(&plate.boolean(&ball, BooleanOp::Cut).unwrap())),
        ("common", looks(&plate.boolean(&ball, BooleanOp::Common).unwrap())),
        ("round", looks(&rounded)),
        (
            "rounds of two sizes",
            looks(&cube.fillet_radii(&[(EdgeId(0), 2.0), (EdgeId(5), 1.0)]).unwrap()),
        ),
        ("chamfer", looks(&cube.chamfer(&[EdgeId(0)], 2.0).unwrap())),
        (
            "chamfer with an angle",
            looks(&cube.chamfer_angled(&[EdgeId(0)], 2.0, 30.0, false).unwrap()),
        ),
        (
            "faces removed",
            looks(&rounded.solid.remove_faces(&[round]).unwrap()),
        ),
        ("shell", looks(&cube.shell(&[top], 1.5, true, false).unwrap())),
        ("offset", alone(cube.offset(1.0, false).unwrap())),
        (
            "loft",
            alone(Solid::loft(&[at(0.0), at(10.0), at(30.0)], false).unwrap()),
        ),
        (
            "pull",
            looks(&plate.pull_face(plate.faces().next().unwrap(), 2.0).unwrap()),
        ),
    ]
}

/// The time of the processor that the process `pid` used so far (s).
#[cfg(target_os = "linux")]
fn cpu(pid: &str) -> f64 {
    let t = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap();
    let f: Vec<&str> = t.rsplit(") ").next().unwrap().split_whitespace().collect();
    (f[11].parse::<f64>().unwrap() + f[12].parse::<f64>().unwrap()) / 100.0
}

/// The version that the helper has to say.
const VERSION: &str = "test 1";
/// What the program started as the helper does instead (R3-7), for the cases below; empty: it is the real one.
const FAKE: &str = "ROLIDIUM_TEST_FAKE_HELPER";

/// The programs that are no helper. Each is this binary, so that the test needs no other program.
fn fake(kind: &str) -> i32 {
    use std::io::{Read as _, Write as _};
    let hello = |version: &str| {
        let mut out = std::io::stdout();
        out.write_all(b"RLDKERN1").unwrap();
        out.write_all(&(version.len() as u32).to_ne_bytes()).unwrap();
        out.write_all(version.as_bytes()).unwrap();
        out.flush().unwrap();
    };
    // (it ends by itself when the test that started it was ended)
    let sleep = || std::thread::sleep(Duration::from_secs(45));
    match kind {
        "ends at once" => {}
        "is silent" => sleep(),
        // a program that writes without an end: a length must not be read out of it
        "talks nonsense" => {
            let line = [0x7fu8; 4096];
            while std::io::stdout().write_all(&line).is_ok() {}
        }
        "is of another version" => {
            hello("test 0");
            sleep();
        }
        "ends in the first call" => {
            hello(VERSION);
            let mut one = [0u8; 1];
            let _ = std::io::stdin().read_exact(&mut one);
        }
        "answers nonsense" => {
            hello(VERSION);
            let mut one = [0u8; 1];
            let _ = std::io::stdin().read_exact(&mut one);
            let mut out = std::io::stdout();
            out.write_all(&12u64.to_ne_bytes()).unwrap();
            out.write_all(&[9u8; 12]).unwrap();
            out.flush().unwrap();
            sleep();
        }
        "reads nothing" => {
            hello(VERSION);
            sleep();
        }
        other => panic!("no such helper: {other}"),
    }
    0
}

/// One case with a program that is no helper; each runs in a process of its own (what is decided about the helper holds for a run of the program).
fn case(kind: &str) {
    let (plate, cube) = (
        plate(14),
        Solid::cuboid(DVec3::ZERO, p(30.0, 20.0, 10.0)).unwrap(),
    );
    let here = looks(&cube.fillet(&[EdgeId(0)], 3.0).unwrap());
    let log = std::env::temp_dir().join(format!(
        "helper-{}-{}.log",
        kind.replace(' ', "-"),
        std::process::id()
    ));
    rolidium_kernel::journal::set_file(&log);
    std::env::set_var(FAKE, kind);
    let t = Instant::now();
    remote::enable(std::env::current_exe().unwrap(), VERSION);
    let before_greeting = matches!(
        kind,
        "ends at once" | "is silent" | "talks nonsense" | "is of another version"
    );
    if before_greeting {
        // the operation is the same as in this process, at once (it does not wait for a greeting), and after the helper was given up
        same(kind, &here, &looks(&cube.fillet(&[EdgeId(0)], 3.0).unwrap()));
        let first = t.elapsed();
        assert!(
            first < Duration::from_secs(3),
            "{kind}: the first operation took {first:.2?}"
        );
        let state = remote::wait_ready();
        let known = t.elapsed();
        let remote::State::Failed(why) = &state else {
            panic!("{kind}: {state:?}");
        };
        assert!(
            known < remote::HELLO_LIMIT + Duration::from_secs(2),
            "{kind}: known after {known:.2?}"
        );
        same(kind, &here, &looks(&cube.fillet(&[EdgeId(0)], 3.0).unwrap()));
        assert_eq!(remote::served(), 0);
        assert!(remote::pids().is_empty(), "{kind}: a process is left");
        let text = std::fs::read_to_string(&log).unwrap();
        assert!(
            text.contains("there is no helper process in this run") && text.contains(why.as_str()),
            "{text}"
        );
        println!("ok: the helper {kind}: first operation {first:.2?}, given up after {known:.2?} ({why})");
    } else {
        assert_eq!(remote::wait_ready(), remote::State::On);
        let t = Instant::now();
        if kind == "reads nothing" {
            // a body larger than what a pipe holds: the call waits in the writing, and a cancel ends it all the same
            assert!(
                plate.write_brep().unwrap().len() > 100_000,
                "the body fits into the pipe"
            );
            std::thread::spawn(|| {
                std::thread::sleep(Duration::from_millis(700));
                request_cancel();
            });
            let r = plate.shell(&[plate.faces().next().unwrap()], 1.0, true, false);
            assert!(matches!(r, Err(KernelError::Cancelled)), "{:?}", r.err());
            let took = t.elapsed();
            assert!(took < Duration::from_millis(1700), "cancelled after {took:.2?}");
            reset_cancel();
            // and so does the end of the program
            std::thread::spawn(|| {
                std::thread::sleep(Duration::from_millis(700));
                remote::shutdown();
            });
            let t = Instant::now();
            assert!(plate
                .shell(&[plate.faces().next().unwrap()], 1.0, true, false)
                .is_err());
            assert!(
                t.elapsed() < Duration::from_millis(1700),
                "ended after {:.2?}",
                t.elapsed()
            );
            println!(
                "ok: the helper {kind}: cancelled {took:.2?} after the start, 0.7 s of it before the request"
            );
        } else {
            // the operation ends with a message, it is not made in this process, and the ways of an operation that is watched end with it
            let e = cube.fillet(&[EdgeId(0)], 3.0).err().expect("the helper is gone");
            assert_eq!(e.to_string(), remote::HELPER_LOST);
            let (r, lost) = remote::watched(|| {
                let a = cube.fillet(&[EdgeId(0)], 3.0).err();
                let t = Instant::now();
                let b = rolidium_kernel::par::map(&[1, 2, 3], |_| cube.chamfer(&[EdgeId(0)], 2.0).err());
                assert!(t.elapsed() < Duration::from_millis(100), "another way was tried");
                (a, b)
            });
            assert!(lost && matches!(r.0, Some(KernelError::Cancelled)));
            assert!(r.1.iter().all(|e| matches!(e, Some(KernelError::Cancelled))));
            // a loss in a thread that works for the operation is known to it
            let ((), lost) = remote::watched(|| {
                rolidium_kernel::par::map(&[1, 2, 3], |_| cube.fillet(&[EdgeId(0)], 3.0).is_err());
            });
            assert!(lost);
            assert_eq!(
                remote::state(),
                remote::State::On,
                "it greeted: the next operation gets a new process"
            );
            std::env::remove_var(FAKE);
            // the processes started before are the wrong ones still: the operation after them passes
            let good = (0..6).any(|_| {
                cube.fillet(&[EdgeId(0)], 3.0).is_ok_and(|r| {
                    same(kind, &here, &looks(&r));
                    true
                })
            });
            assert!(
                good && remote::served() > 0,
                "no operation passes with a new process"
            );
            println!("ok: the helper {kind}: the message, and the next process works");
        }
    }
    remote::shutdown();
    let _ = std::fs::remove_file(&log);
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some(remote::WORKER_ARG) {
        std::process::exit(match std::env::var(FAKE) {
            Ok(kind) => fake(&kind),
            Err(_) => remote::worker_main(VERSION),
        });
    }
    if args.first().map(String::as_str) == Some("--case") {
        case(&args[1]);
        std::process::exit(0);
    }
    // the list of tests that some runners ask for
    if args.iter().any(|a| a == "--list") {
        println!("helper_process: test");
        return;
    }
    // the programs that are no helper, all at once: each in a process of its own
    let kinds = [
        "ends at once",
        "is silent",
        "talks nonsense",
        "is of another version",
        "ends in the first call",
        "answers nonsense",
        "reads nothing",
    ];
    let cases: Vec<_> = kinds
        .iter()
        .map(|k| {
            let c = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--case", k])
                .spawn()
                .unwrap();
            (k, c)
        })
        .collect();
    let end = Instant::now() + Duration::from_secs(60);
    for (k, mut c) in cases {
        let status = loop {
            if let Some(s) = c.try_wait().unwrap() {
                break s;
            }
            if Instant::now() > end {
                let _ = c.kill();
                let _ = c.wait();
                panic!("the case of a helper that {k} did not end");
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        assert!(status.success(), "the case of a helper that {k} failed");
    }

    let (plate, cube) = (plate(9), Solid::cuboid(DVec3::ZERO, p(30.0, 20.0, 10.0)).unwrap());
    assert!(!remote::enabled());
    let here = all(&plate, &cube);

    remote::enable(std::env::current_exe().unwrap(), VERSION);
    assert_eq!(remote::wait_ready(), remote::State::On);
    let t = Instant::now();
    let there = all(&plate, &cube);
    assert!(
        remote::served() >= 12,
        "the helper answered {} calls",
        remote::served()
    );
    println!("the operations in the helper: {:.2?}", t.elapsed());
    assert!(!remote::pids().is_empty(), "a helper runs");
    for ((name, a), (_, b)) in here.iter().zip(&there) {
        same(name, a, b);
        println!("ok: {name}");
    }
    // an error of the kernel crosses the border as it is
    let Err(e) = cube.fillet(&[EdgeId(0)], 500.0) else {
        panic!("a radius that does not fit");
    };
    assert!(!matches!(e, KernelError::Cancelled), "{e}");

    // an operation that never returns: a cancel ends it at once, and its process is gone
    remote::hang_next(false);
    let stop = std::thread::spawn(|| {
        std::thread::sleep(Duration::from_millis(700));
        request_cancel();
        Instant::now()
    });
    let r = cube.fillet(&[EdgeId(0)], 3.0);
    let ended = Instant::now();
    let asked = stop.join().unwrap();
    assert!(matches!(r, Err(KernelError::Cancelled)), "{:?}", r.err());
    let took = ended.saturating_duration_since(asked);
    println!("ok: cancelled {took:.2?} after the request");
    assert!(took < Duration::from_secs(1), "{took:?}");
    reset_cancel();
    #[cfg(target_os = "linux")]
    {
        std::thread::sleep(Duration::from_millis(1500));
        let used = |all: &[u32]| cpu("self") + all.iter().map(|p| cpu(&p.to_string())).sum::<f64>();
        let pids = remote::pids();
        let a = used(&pids);
        std::thread::sleep(Duration::from_millis(1000));
        let load = used(&pids) - a;
        println!("ok: {load:.2} s of the processor in the second after the cancel");
        assert!(load < 0.2, "something still computes: {load}");
    }
    same(
        "the round after the cancel",
        &here[3].1,
        &looks(&cube.fillet(&[EdgeId(0)], 3.0).unwrap()),
    );

    // a limit ends it too, and it is no cancel
    remote::hang_next(false);
    let t = Instant::now();
    let r = remote::with_limit(Duration::from_millis(600), || cube.chamfer(&[EdgeId(0)], 2.0));
    assert!(matches!(r, Err(KernelError::Native(_))), "{:?}", r.err());
    assert!(t.elapsed() < Duration::from_secs(5), "{:?}", t.elapsed());
    same(
        "the chamfer after the limit",
        &here[5].1,
        &looks(&cube.chamfer(&[EdgeId(0)], 2.0).unwrap()),
    );
    println!("ok: the limit");

    // a search is ended by a cancel, it does not take the cancelled tries for sizes that do not fit
    let mut tries = 0;
    let found = rolidium_kernel::largest_working_size(16.0, |_| {
        tries += 1;
        if tries == 2 {
            request_cancel();
        }
        true
    });
    assert_eq!((found, tries), (None, 2));
    reset_cancel();

    // a call that never returns in this process and holds the lock of the kernel: a question of the thread of the window is refused after a moment, the next ones at once;
    // an answer worked out meanwhile is not kept; after the call is given up everything is answered again
    let (c2, asked) = (cube.clone(), cube.chamfer(&[EdgeId(1)], 1.0).unwrap().solid);
    std::thread::spawn(move || {
        remote::hang_next(true);
        let _ = c2.chamfer(&[EdgeId(1)], 1.0);
    });
    std::thread::sleep(Duration::from_millis(300));
    let window = std::thread::spawn(move || {
        rolidium_kernel::set_ui_thread();
        let t = Instant::now();
        assert!(asked.edge_info(EdgeId(3)).is_err());
        let first = t.elapsed();
        for e in asked.edges() {
            assert!(asked.edge_info(e).is_err());
        }
        assert!(asked.blend_map().components.is_empty(), "nothing is known now");
        let all = t.elapsed();
        rolidium_kernel::abandon_running();
        assert!(asked.edge_info(EdgeId(3)).is_ok());
        assert_eq!(
            asked.blend_map().components.len(),
            1,
            "the chamfer is found, the empty answer was not kept"
        );
        (first, all)
    });
    let (first, all) = window.join().unwrap();
    println!("ok: the first question was refused after {first:.2?}, all after {all:.2?}");
    assert!(
        first < Duration::from_secs(2) && all < first + Duration::from_millis(500),
        "{first:?} {all:?}"
    );

    remote::shutdown();
    assert!(remote::pids().is_empty(), "no helper is left");
    println!("test result: ok. helper_process");
    std::process::exit(0);
}

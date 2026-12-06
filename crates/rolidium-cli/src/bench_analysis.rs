// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! `rolidium cli analyze-bench`: the speed of the strength analysis on this machine (D134). The L-bracket of the examples is calculated at the sizes of the elements asked for with 1, 2, 4, 8 and all the threads, every
//! calculation in a process of its own (so that the peak of the memory is its own), and the stages are put in a table: the mesh, the matrix, the order of the unknowns, the factorisation, the substitution, the stress.
//! The table, the cores and the load of the machine before the run go to the screen and to the file `rolidium-bench-analysis.txt`, to be sent to where the program is made.

use std::path::{Path, PathBuf};
use std::process::Command;

const USAGE: &str = "rolidium cli analyze-bench [--model <01-bracket.rolidium>] [--sizes 1.5,0.95] [--threads 1,2,4,8,all]\n\nCalculates the L-bracket of the examples (the bottom held, 100 N on the wall) at every size with every number of threads, each in a process of its own, and prints the times of the stages and the peak of the memory. The result is also written to rolidium-bench-analysis.txt in the folder where it runs; send that file.";

fn find_model() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let mut dir = exe.parent()?.to_path_buf();
    for _ in 0..5 {
        for rel in [
            "examples/models/01-bracket.rolidium",
            "examples/demos/01-bracket/01-bracket.rolidium",
        ] {
            let p = dir.join(rel);
            if p.is_file() {
                return Some(p);
            }
        }
        if !dir.pop() {
            break;
        }
    }
    let cwd = Path::new("examples/models/01-bracket.rolidium");
    cwd.is_file().then(|| cwd.to_path_buf())
}

/// One calculation (the child): `analyze-once <model> <size>`; prints one line `BENCH key=value ...`.
pub fn once(args: &[String]) -> i32 {
    let (Some(model), Some(size)) = (args.first(), args.get(1)) else {
        eprintln!("analyze-once <model> <size>");
        return 2;
    };
    let text = format!(
        "model {}\nmaterial aluminium 6061-T6\nsize {size}\nfix face 1\nforce face 8 100 0 0\n",
        model
    );
    let mut runner = crate::Runner::new();
    match crate::analyze::run_setup(&text, None, Path::new("."), &mut runner) {
        Ok((_, a)) => {
            let s = &a.stats;
            println!(
                "BENCH elements={} unknowns={} threads={} mesh={:.3} matrix={:.3} build={:.3} order={:.3} symbolic={:.3} factor={:.3} back={:.3} stress={:.3} memory={:.0} stress_mpa={:.3}",
                s.elements,
                s.dofs,
                s.threads,
                s.mesh_s,
                s.assemble_s,
                s.build_s,
                s.order_s,
                s.symbolic_s,
                s.factor_s,
                s.back_s,
                s.recover_s,
                rolidium_fea::machine::peak_memory_mb().unwrap_or(0.0),
                crate::analyze::believed_stress(&a)
            );
            0
        }
        Err(e) => {
            eprintln!("error: {e}");
            1
        }
    }
}

fn field(line: &str, key: &str) -> f64 {
    line.split_whitespace()
        .find_map(|w| w.strip_prefix(&format!("{key}=")))
        .and_then(|v| v.parse().ok())
        .unwrap_or(f64::NAN)
}

pub fn run(args: &[String]) -> i32 {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("{USAGE}");
        return 0;
    }
    let mut model: Option<PathBuf> = None;
    let mut sizes: Vec<String> = vec!["1.5".into(), "0.95".into()];
    let (physical, logical) = rolidium_fea::machine::cores();
    let mut threads: Vec<usize> = vec![1, 2, 4, 8, logical];
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--model" => model = it.next().map(PathBuf::from),
            "--sizes" => {
                if let Some(v) = it.next() {
                    sizes = v
                        .split(',')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect();
                }
            }
            "--threads" => {
                if let Some(v) = it.next() {
                    threads = v
                        .split(',')
                        .filter_map(|s| {
                            if s.trim() == "all" {
                                Some(logical)
                            } else {
                                s.trim().parse().ok()
                            }
                        })
                        .collect();
                }
            }
            other => {
                eprintln!("unknown option '{other}'\n\n{USAGE}");
                return 2;
            }
        }
    }
    threads.retain(|t| *t >= 1 && *t <= logical.max(1));
    threads.sort_unstable();
    threads.dedup();
    let Some(model) = model.or_else(find_model) else {
        eprintln!("The model examples/models/01-bracket.rolidium was not found next to the program: give it with --model <file>");
        return 2;
    };
    let exe = match std::env::current_exe() {
        Ok(e) => e,
        Err(e) => {
            eprintln!("cannot find the program: {e}");
            return 1;
        }
    };
    // the window program takes the command line commands after `cli`
    let prefix: Vec<&str> = if exe
        .file_stem()
        .is_some_and(|s| s == "rolidium" || s == "rolidium.exe")
    {
        vec!["cli"]
    } else {
        Vec::new()
    };
    let mut out = String::new();
    let header = format!(
        "Rolidium {} {}\nmachine: {physical} physical cores, {logical} logical, load before the run {}, free memory {}\nmodel: {}\n",
        env!("ROLIDIUM_VERSION_LABEL"),
        env!("ROLIDIUM_BUILD_HASH"),
        rolidium_fea::machine::load().map_or("unknown".into(), |l| format!("{l:.2}")),
        rolidium_fea::machine::available_memory_mb().map_or("unknown".into(), |m| format!("{:.1} GB", m / 1024.0)),
        model.display()
    );
    print!("{header}");
    out.push_str(&header);
    let head = "size mm | threads | elements | unknowns | mesh s | matrix s | order s | symbolic s | factorisation s | substitution s | stress s | total s | peak memory MB | stress MPa\n";
    print!("{head}");
    out.push_str(head);
    for size in &sizes {
        let mut one_thread_factor = f64::NAN;
        for &t in &threads {
            let started = std::time::Instant::now();
            let child = Command::new(&exe)
                .args(&prefix)
                .args(["analyze-once"])
                .arg(&model)
                .arg(size)
                .env("ROLIDIUM_FEA_THREADS", t.to_string())
                .output();
            let line = match child {
                Ok(o) => String::from_utf8_lossy(&o.stdout)
                    .lines()
                    .find(|l| l.starts_with("BENCH "))
                    .map(str::to_string),
                Err(_) => None,
            };
            let row = match line {
                Some(l) => {
                    let f = |k: &str| field(&l, k);
                    if t == 1 {
                        one_thread_factor = f("factor");
                    }
                    let speed = if one_thread_factor.is_finite() && f("factor") > 0.0 {
                        format!(" ({:.2}x)", one_thread_factor / f("factor"))
                    } else {
                        String::new()
                    };
                    format!(
                        "{size} | {t} | {:.0} | {:.0} | {:.2} | {:.2} | {:.2} | {:.2} | {:.2}{speed} | {:.2} | {:.2} | {:.1} | {:.0} | {:.2}\n",
                        f("elements"),
                        f("unknowns"),
                        f("mesh"),
                        f("matrix") + f("build"),
                        f("order"),
                        f("symbolic"),
                        f("factor"),
                        f("back"),
                        f("stress"),
                        started.elapsed().as_secs_f64(),
                        f("memory"),
                        f("stress_mpa"),
                    )
                }
                None => format!("{size} | {t} | the calculation failed\n"),
            };
            print!("{row}");
            out.push_str(&row);
        }
    }
    out.push_str("\nThe load of the machine before the run and the other programs that run decide how fast the threads are: run it when the machine is quiet.\n");
    match std::fs::write("rolidium-bench-analysis.txt", &out) {
        Ok(()) => println!("\nWritten to rolidium-bench-analysis.txt: send this file."),
        Err(e) => eprintln!("cannot write rolidium-bench-analysis.txt: {e}"),
    }
    0
}

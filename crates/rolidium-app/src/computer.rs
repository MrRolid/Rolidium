// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The test of a real computer: `rolidium --selftest <folder> --computer` (R4-2). It runs the self test and then the checks that 0.5.0 waits for (docs/TESTING-WINDOWS.md), each in a
//! process of its own with a limit of time, and writes one zip with the report (`zprava.txt`), the log and a few pictures of the window.
//!
//! * This process has no window. It starts the parts one after another (`PARTS`), watches their time and the free memory, ends a part with everything it started (`proctree.rs`) and
//!   goes on with the next one, so a part that fails, crashes or hangs is a line of the report and nothing more.
//! * The parts get folders of their own inside the given one for the settings, the log, the autosaves and the temporary files, and a channel of their own for the live MCP. Nothing of the
//!   person is written; the graphics interface, the number of threads and the frame rate are read from the settings, so the window starts as the person has it.
//! * Everything that goes into the zip passes through [`cleaned`]: no name of the user or of the computer, no home folder, no network address.
//! * The report is in Czech, the language of the person it was made for (R4-2); the words of its table are a part of the assignment.
//!
//! For the tests: `ROLIDIUM_TEST_COMPUTER_PARTS=helper,memory` runs these parts only, `ROLIDIUM_TEST_COMPUTER_HANG=analysis` makes a part hang at its start, `ROLIDIUM_TEST_COMPUTER_CRASH=...`
//! ends it by an abort, `ROLIDIUM_TEST_COMPUTER_LIMIT=20` shortens the limits (s).

use crate::proctree;
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// The option that turns `--selftest <folder>` into the test of the computer.
pub const ARG: &str = "--computer";
/// Internal: one part of the test in its own process: `--computer-part <name> <folder of the work>`.
pub const PART_ARG: &str = "--computer-part";
/// Internal: a part that is made by the window itself: `--computer-window <name>` (`app/computer_window.rs`).
pub const WINDOW_ARG: &str = "--computer-window";
/// Where a part writes what it found.
pub const RESULT_ENV: &str = "ROLIDIUM_COMPUTER_RESULT";
/// The folder of the work inside the folder of the person; it is deleted at the end.
const WORK: &str = "rolidium-computer-work";

/// The free memory that the parts that fill the memory must leave to the system (MB): 4 GB, and a little more, so that the end of a part comes before it.
const FLOOR_MB: f64 = 4096.0;
const FLOOR_MARGIN_MB: f64 = 300.0;
/// The most that the analysis stopped by the guard may hold (MB).
const GUARD_MOST_MB: f64 = 2048.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub enum Status {
    Ok,
    Skipped,
    Warning,
    Error,
}

impl Status {
    /// The word of the table of the report.
    pub fn word(self) -> &'static str {
        match self {
            Status::Ok => "OK",
            Status::Skipped => "PŘESKOČENO",
            Status::Warning => "VAROVÁNÍ",
            Status::Error => "CHYBA",
        }
    }
    fn key(self) -> &'static str {
        match self {
            Status::Ok => "ok",
            Status::Skipped => "skipped",
            Status::Warning => "warning",
            Status::Error => "error",
        }
    }
    fn of_key(k: &str) -> Status {
        match k {
            "ok" => Status::Ok,
            "skipped" => Status::Skipped,
            "warning" => Status::Warning,
            _ => Status::Error,
        }
    }
}

/// One line of the table.
#[derive(Clone, Debug)]
pub struct Row {
    pub status: Status,
    pub name: String,
    pub detail: String,
}

/// What a part found, written to its file after every line, so that a part that dies later leaves what it had.
pub struct Results {
    path: Option<PathBuf>,
    rows: Vec<Row>,
    notes: Vec<String>,
}

impl Results {
    pub fn from_env() -> Results {
        Results {
            path: std::env::var_os(RESULT_ENV).map(PathBuf::from),
            rows: Vec::new(),
            notes: Vec::new(),
        }
    }

    pub fn row(&mut self, status: Status, name: &str, detail: impl Into<String>) {
        let detail = detail.into();
        println!("{}: {name}: {detail}", status.word());
        self.rows.push(Row {
            status,
            name: name.into(),
            detail,
        });
        self.write();
    }

    /// `ok`: a line that is right or an error.
    pub fn check(&mut self, ok: bool, name: &str, detail: impl Into<String>) {
        self.row(if ok { Status::Ok } else { Status::Error }, name, detail);
    }

    /// A line for the part of the report under the table.
    pub fn note(&mut self, text: impl Into<String>) {
        let t = text.into();
        println!("{t}");
        self.notes.push(t);
        self.write();
    }

    fn write(&self) {
        let Some(p) = &self.path else { return };
        let rows: Vec<Value> = self
            .rows
            .iter()
            .map(|r| json!({"status": r.status.key(), "name": r.name, "detail": r.detail}))
            .collect();
        let text = json!({"rows": rows, "notes": self.notes}).to_string();
        let tmp = p.with_extension("tmp");
        if std::fs::write(&tmp, text).is_ok() {
            let _ = std::fs::rename(&tmp, p);
        }
    }

    fn read(path: &Path) -> (Vec<Row>, Vec<String>) {
        let v: Value = std::fs::read_to_string(path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or(Value::Null);
        let text = |v: &Value, k: &str| v[k].as_str().unwrap_or("").to_string();
        let rows = v["rows"].as_array().map_or_else(Vec::new, |a| {
            a.iter()
                .map(|r| Row {
                    status: Status::of_key(r["status"].as_str().unwrap_or("")),
                    name: text(r, "name"),
                    detail: text(r, "detail"),
                })
                .collect()
        });
        let notes = v["notes"].as_array().map_or_else(Vec::new, |a| {
            a.iter().filter_map(|n| n.as_str().map(String::from)).collect()
        });
        (rows, notes)
    }
}

struct Part {
    id: &'static str,
    title: &'static str,
    /// The most it may take (s). The sum of all is under twenty minutes (a test).
    limit: u64,
    /// It is made by the window (`--computer-window`), not by a process without one.
    window: bool,
    /// It fills the memory on purpose, so the free memory of the computer is looked at more often (`FLOOR_MB`; it is watched for every part).
    heavy: bool,
    /// The most memory it was seen to take, with a reserve (MB): with less free above the floor it is not started.
    needs_mb: f64,
}

const fn part(
    id: &'static str,
    title: &'static str,
    limit: u64,
    window: bool,
    heavy: bool,
    needs_mb: f64,
) -> Part {
    Part {
        id,
        title,
        limit,
        window,
        heavy,
        needs_mb,
    }
}

const PARTS: [Part; 10] = [
    part("selftest", "Dnešní selftest", 540, true, false, 2300.0),
    part("graphics", "Grafika", 90, false, false, 400.0),
    part("helper", "Pomocný proces", 60, true, false, 400.0),
    part("maximise", "Maximalizace a klid", 80, true, false, 500.0),
    part("speed", "Rychlost kreslení", 40, true, false, 700.0),
    part("analysis", "Pevnostní analýza", 60, false, false, 500.0),
    part("memory", "Odhad paměti", 130, false, true, 300.0),
    part("guard", "Hlídač paměti", 75, false, true, 300.0),
    part("programs", "Příkazová řádka a MCP", 50, false, false, 500.0),
    part("sound", "Zvuk", 10, false, false, 60.0),
];

/// All of it, with the start, the end and the zip.
const WHOLE_LIMIT: Duration = Duration::from_secs(20 * 60 - 15);

/// How a part ended.
#[derive(Debug, PartialEq)]
enum Ending {
    Code(i32),
    /// By a signal or an exception (what the system said).
    Crash(String),
    TimedOut,
    /// The free memory of the computer fell to the floor (MB free).
    Memory(f64),
    CannotStart(String),
}

struct Done {
    ending: Ending,
    seconds: f64,
    /// How long before its end the part wrote its last line (s).
    silent: f64,
    /// Processes of the part that lived when it had ended.
    left: usize,
    peak_mb: u64,
    log: String,
}

fn say(text: &str) {
    println!("{text}");
    let _ = std::io::stdout().flush();
}

/// `rolidium --selftest <folder> --computer`: the whole test. The exit code: 0 all well (warnings are allowed), 1 an error in the table, 2 the test itself could not run.
pub fn run(args: &[String], folder: &Path) -> i32 {
    crate::winconsole::attach();
    let started = Instant::now();
    let folder = std::path::absolute(folder).unwrap_or_else(|_| folder.to_path_buf());
    let work = folder.join(WORK);
    // (what an interrupted run left would be read as results of this one)
    let _ = std::fs::remove_dir_all(&work);
    if work.exists() {
        eprintln!(
            "Složku {} po dřívější zkoušce nejde smazat; zavřete programy, které ji používají.",
            work.display()
        );
        return 2;
    }
    if let Err(e) = std::fs::create_dir_all(work.join("tmp")) {
        eprintln!("Složku {} nejde vytvořit: {e}", work.display());
        return 2;
    }
    let exe = match std::env::current_exe() {
        Ok(e) => e,
        Err(e) => {
            eprintln!("Program se nenašel: {e}");
            return 2;
        }
    };
    say(&format!(
        "Zkouška počítače, Rolidium {}. Trvá nejvýš 20 minut, sama otevírá a zavírá okna; na nic neklikejte.",
        crate::version_string()
    ));
    let before = person_files();
    write_settings(&work);
    let only: Option<Vec<String>> = std::env::var("ROLIDIUM_TEST_COMPUTER_PARTS")
        .ok()
        .map(|v| v.split(',').map(|s| s.trim().to_string()).collect());
    let shorter: Option<u64> = std::env::var("ROLIDIUM_TEST_COMPUTER_LIMIT")
        .ok()
        .and_then(|v| v.parse().ok());
    let mut table: Vec<(&'static str, Vec<Row>)> = Vec::new();
    let mut notes: Vec<(&'static str, Vec<String>)> = Vec::new();
    let mut logs: Vec<(&'static str, String)> = Vec::new();
    for p in &PARTS {
        if only.as_ref().is_some_and(|o| !o.iter().any(|x| x == p.id)) {
            continue;
        }
        let limit = Duration::from_secs(shorter.map_or(p.limit, |s| s.min(p.limit)))
            .min(WHOLE_LIMIT.saturating_sub(started.elapsed()));
        if limit < Duration::from_secs(3) {
            table.push((
                p.title,
                vec![Row {
                    status: Status::Skipped,
                    name: p.title.into(),
                    detail: "na tuto část už nezbyl čas (celá zkouška má nejvýš 20 minut)".into(),
                }],
            ));
            continue;
        }
        say(&format!("  {} ...", p.title));
        if let Some(free) = free_now().filter(|f| *f < FLOOR_MB + FLOOR_LOOK_MB + p.needs_mb) {
            let r = Row {
                status: Status::Skipped,
                name: p.title.into(),
                detail: format!(
                    "volných je jen {}; tato část potřebuje {} a 4 GB musí zůstat volné",
                    gb(free),
                    gb(p.needs_mb)
                ),
            };
            say(&format!("    {}: {}: {}", r.status.word(), r.name, r.detail));
            table.push((p.title, vec![r]));
            continue;
        }
        let result = work.join(format!("{}.json", p.id));
        let _ = std::fs::remove_file(&result);
        let done = run_part(p, &exe, args, &work, &result, limit);
        let (mut rows, more) = Results::read(&result);
        if p.id == "selftest" {
            rows = selftest_rows(&done);
        } else if p.id == "speed" {
            rows = speed_rows(&done.log);
        }
        let said_nothing = rows.is_empty() && done.ending == Ending::Code(0);
        if let Some(r) = ending_row(p, &done, limit, said_nothing) {
            rows.push(r);
        }
        if p.window && !matches!(done.ending, Ending::CannotStart(_)) {
            rows.push(left_row(p, &done));
        }
        for r in &rows {
            say(&format!("    {}: {}: {}", r.status.word(), r.name, r.detail));
        }
        let mut n = more;
        n.push(format!(
            "Trvalo {:.1} s, nejvíc paměti v jednu chvíli {} MB.",
            done.seconds, done.peak_mb
        ));
        notes.push((p.title, n));
        logs.push((p.id, done.log));
        table.push((p.title, rows));
    }
    table.push(("Soubory uživatele", vec![files_row(&before, &person_files())]));
    let log = std::fs::read(work.join("state").join("rolidium").join("rolidium.log"))
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default();
    let worst = table
        .iter()
        .flat_map(|(_, r)| r)
        .map(|r| r.status)
        .max()
        .unwrap_or(Status::Error);
    let report = report_text(&table, &notes, started.elapsed());
    let mut files: Vec<(String, Vec<u8>)> = vec![
        ("zprava.txt".into(), cleaned(&report, &folder).into_bytes()),
        (
            "log.txt".into(),
            cleaned(&log_text(&log, &logs), &folder).into_bytes(),
        ),
    ];
    files.extend(pictures(&work));
    let name = format!(
        "rolidium-computer-{}-{}.zip",
        env!("ROLIDIUM_VERSION_LABEL"),
        if cfg!(windows) { "windows" } else { "linux" }
    );
    let mut path = folder.join(&name);
    let refs: Vec<(&str, &[u8])> = files.iter().map(|(n, d)| (n.as_str(), d.as_slice())).collect();
    // (a zip of an earlier run that another program holds open cannot be written over on Windows: another name then)
    let written = crate::diagnose::zip_of(&refs).and_then(|z| {
        let mut last = Ok(());
        for k in 1..=5 {
            if k > 1 {
                path = folder.join(name.replace(".zip", &format!("-{k}.zip")));
            }
            last = std::fs::write(&path, &z).map_err(|e| e.to_string());
            if last.is_ok() {
                break;
            }
        }
        last
    });
    if written.is_err() {
        // the results are not thrown away: the same files without the zip
        for (n, d) in &files {
            let to = work.join("vysledky").join(n);
            let _ = to.parent().map(std::fs::create_dir_all);
            let _ = std::fs::write(to, d);
        }
    }
    // (on Windows a file that a process of a part still held a moment ago may refuse at the first try)
    for _ in 0..if written.is_ok() { 10 } else { 0 } {
        if std::fs::remove_dir_all(&work).is_ok() || !work.exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    say("");
    for (title, rows) in &table {
        for r in rows {
            say(&table_line(r.status, title, &r.name));
        }
    }
    if let Err(e) = written {
        say(&format!(
            "Výsledek: CHYBA: soubor {} nejde zapsat: {e}. Výsledky jsou ve složce {}",
            path.display(),
            work.join("vysledky").display()
        ));
        return 2;
    }
    let n = |s: Status| {
        table
            .iter()
            .flat_map(|(_, r)| r)
            .filter(|r| r.status == s)
            .count()
    };
    say(&format!(
        "Výsledek: {} (OK {}, VAROVÁNÍ {}, CHYBA {}, PŘESKOČENO {}). Soubor: {}",
        if worst == Status::Skipped {
            Status::Ok
        } else {
            worst
        }
        .word(),
        n(Status::Ok),
        n(Status::Warning),
        n(Status::Error),
        n(Status::Skipped),
        path.display()
    ));
    i32::from(worst == Status::Error)
}

/// The settings for the windows of the test: those of the person that decide how the window draws and computes, nothing else (no paths, no recent files), and never a look for a new version.
fn write_settings(work: &Path) {
    let s = crate::settings::Settings::load();
    let mut own = crate::settings::Settings {
        backend: s.backend,
        backend_blocked: s.backend_blocked,
        threads: s.threads,
        fps_cap: s.fps_cap,
        msaa: s.msaa,
        render_scale_pct: s.render_scale_pct,
        language: "en".into(),
        ..Default::default()
    };
    own.check_updates = Some(false);
    let dir = work.join("config").join("rolidium");
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(dir.join("settings.conf"), own.to_text());
}

/// The folders of the program of the person: every file with its size and the time of its change.
fn person_files() -> std::collections::BTreeMap<PathBuf, (u64, Option<std::time::SystemTime>)> {
    let mut out = std::collections::BTreeMap::new();
    let bases = [
        crate::dirs::config_base(),
        crate::dirs::data_base(),
        crate::dirs::state_base(),
    ];
    let mut stack: Vec<PathBuf> = bases.into_iter().flatten().map(|b| b.join("rolidium")).collect();
    while let Some(d) = stack.pop() {
        let Ok(dir) = std::fs::read_dir(&d) else { continue };
        for e in dir.flatten() {
            let Ok(m) = e.metadata() else { continue };
            if m.is_dir() {
                stack.push(e.path());
            } else {
                out.insert(e.path(), (m.len(), m.modified().ok()));
            }
        }
    }
    out
}

fn files_row(
    before: &std::collections::BTreeMap<PathBuf, (u64, Option<std::time::SystemTime>)>,
    after: &std::collections::BTreeMap<PathBuf, (u64, Option<std::time::SystemTime>)>,
) -> Row {
    let name = "nastavení, zálohy a poslední soubory beze změny".to_string();
    let changed = before.iter().filter(|(p, v)| after.get(*p) != Some(v)).count()
        + after.keys().filter(|p| !before.contains_key(*p)).count();
    if changed == 0 {
        Row {
            status: Status::Ok,
            name,
            detail: format!("{} souborů programu je stejných jako před zkouškou", before.len()),
        }
    } else {
        Row {
            status: Status::Warning,
            name,
            detail: format!(
                "{changed} souborů programu se během zkoušky změnilo. Zkouška do nich nepíše; nejspíš bylo zároveň otevřené jiné okno Rolidia"
            ),
        }
    }
}

/// The processes of a part, with the folders of the test.
fn command(p: &Part, exe: &Path, args: &[String], work: &Path, result: &Path) -> Command {
    let mut c = Command::new(exe);
    let backend: Vec<&String> = args
        .iter()
        .position(|a| a == "--backend")
        .map(|i| args[i..].iter().take(2).collect())
        .unwrap_or_default();
    if p.window {
        // the self test and the measurement of the speed are what they always were
        match p.id {
            "selftest" => {
                c.arg("--selftest").arg(work.join("selftest"));
            }
            "speed" => {
                c.arg("--bench-viewport");
            }
            _ => {
                c.arg(WINDOW_ARG).arg(p.id).arg("--window-size").arg("1000x700");
            }
        }
        c.args(backend);
    } else {
        c.arg(PART_ARG).arg(p.id).arg(work).args(backend);
    }
    isolate(&mut c, work);
    c.env(RESULT_ENV, result).current_dir(work);
    c
}

/// Everything the program and the drivers write goes under `work`, and nothing asks the network.
fn isolate(c: &mut Command, work: &Path) {
    let tmp = work.join("tmp");
    c.env("XDG_CONFIG_HOME", work.join("config"))
        .env("XDG_DATA_HOME", work.join("data"))
        .env("XDG_STATE_HOME", work.join("state"))
        .env("XDG_CACHE_HOME", work.join("cache"))
        .env("MESA_SHADER_CACHE_DIR", work.join("cache"))
        .env("__GL_SHADER_DISK_CACHE_PATH", work.join("cache"))
        .env("TMPDIR", &tmp)
        .env("TEMP", &tmp)
        .env("TMP", &tmp)
        .env("ROLIDIUM_OFFLINE", "1")
        .env("ROLIDIUM_NO_RECOVERY", "1")
        .env("ROLIDIUM_LIVE_CHANNEL", channel())
        .env_remove("ROLIDIUM_AUTOSAVE_DIR")
        .env_remove("ROLIDIUM_MCP_ROOT");
}

/// The channel of the live MCP of the test. On Linux a name relative to the folder of the work (a path of a socket has at most 107 characters, and the folder may be deep).
fn channel() -> String {
    if cfg!(windows) {
        format!(r"\\.\pipe\rolidium-computer-{}", std::process::id())
    } else {
        "live.sock".into()
    }
}

/// The part is ended this much above the floor: what it takes until it ends (MB).
const FLOOR_LOOK_MB: f64 = 60.0;

/// The free memory of the computer (MB); a test pretends another one.
fn free_now() -> Option<f64> {
    std::env::var("ROLIDIUM_TEST_COMPUTER_FREE_MB")
        .ok()
        .and_then(|v| v.parse().ok())
        .or_else(rolidium_fea::machine::system_free_memory_mb)
}

fn run_part(p: &Part, exe: &Path, args: &[String], work: &Path, result: &Path, limit: Duration) -> Done {
    let log_path = work.join(format!("{}.log", p.id));
    let start = Instant::now();
    let mut c = command(p, exe, args, work, result);
    let files = std::fs::File::create(&log_path).and_then(|f| Ok((f.try_clone()?, f)));
    let tree = files.and_then(|(o, e)| {
        proctree::spawn(
            c.stdin(Stdio::null())
                .stdout(Stdio::from(o))
                .stderr(Stdio::from(e)),
        )
    });
    let mut tree = match tree {
        Ok(t) => t,
        Err(e) => {
            return Done {
                ending: Ending::CannotStart(e.to_string()),
                seconds: 0.0,
                silent: 0.0,
                left: 0,
                peak_mb: 0,
                log: String::new(),
            }
        }
    };
    let mut peak = 0;
    let ending = loop {
        match tree.child.try_wait() {
            Ok(Some(s)) => {
                break match s.code() {
                    // an exception of Windows is a code too: 0xC0000005 and the like
                    Some(c) if (0..=255).contains(&c) => Ending::Code(c),
                    Some(c) => Ending::Crash(format!("výjimka 0x{:08X}", c as u32)),
                    None => Ending::Crash(signal_text(&s)),
                };
            }
            Ok(None) => {}
            Err(e) => break Ending::Crash(e.to_string()),
        }
        if start.elapsed() > limit {
            break Ending::TimedOut;
        }
        let held = tree.memory_mb();
        peak = peak.max(held);
        // the guard of the program is one of the things tested, so this one does not depend on it
        if let Some(free) = free_now() {
            if free < FLOOR_MB + FLOOR_LOOK_MB {
                break Ending::Memory(free);
            }
        }
        std::thread::sleep(Duration::from_millis(if p.heavy { 25 } else { 60 }));
    };
    let seconds = start.elapsed().as_secs_f64();
    let silent = std::fs::metadata(&log_path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok())
        .map_or(seconds, |d| d.as_secs_f64().min(seconds));
    // what the part started ends within a moment of it
    let left = if matches!(ending, Ending::Code(_) | Ending::Crash(_)) {
        let t = Instant::now();
        while !tree.pids().is_empty() && t.elapsed() < Duration::from_secs(3) {
            std::thread::sleep(Duration::from_millis(50));
        }
        tree.pids().len()
    } else {
        0
    };
    tree.kill();
    Done {
        ending,
        seconds,
        silent,
        left,
        peak_mb: peak,
        log: std::fs::read(&log_path)
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .unwrap_or_default(),
    }
}

fn signal_text(s: &std::process::ExitStatus) -> String {
    #[cfg(unix)]
    if let Some(n) = std::os::unix::process::ExitStatusExt::signal(s) {
        return format!("signál {n}");
    }
    s.to_string()
}

/// Whether a part that ran out of its time was slow and not stuck: slow drawing and a slow self test are warnings (point g of the assignment). The self test says every finished check, so one
/// that wrote something in the last minute goes on.
fn slow_only(p: &Part, d: &Done) -> bool {
    match p.id {
        "speed" => true,
        "selftest" => d.silent < 60.0 && !d.log.contains("selftest: FAIL "),
        _ => false,
    }
}

/// The line for a part that did not end as it should; None for one that did.
fn ending_row(p: &Part, d: &Done, limit: Duration, nothing_said: bool) -> Option<Row> {
    let detail = match &d.ending {
        Ending::Code(0) if nothing_said => "část skončila a nic nezjistila".to_string(),
        Ending::Code(0) => return None,
        // the self test says its failures itself
        Ending::Code(1) if p.id == "selftest" => return None,
        Ending::Code(c) => format!("část skončila s kódem {c}"),
        Ending::Crash(what) => format!("část spadla ({what})"),
        Ending::TimedOut if slow_only(p, d) => format!(
            "nestihla se za {} s, je to pomalý počítač; do té chvíle běžela dál bez chyby",
            limit.as_secs()
        ),
        Ending::TimedOut => format!(
            "část se zasekla nebo je příliš pomalá: po {} s byla ukončena, zkouška pokračovala",
            limit.as_secs()
        ),
        Ending::Memory(free) => format!("volná paměť počítače klesla na {}, část byla ukončena", gb(*free)),
        Ending::CannotStart(e) => format!("část nejde spustit: {e}"),
    };
    Some(Row {
        status: if matches!(d.ending, Ending::Memory(_)) || (d.ending == Ending::TimedOut && slow_only(p, d))
        {
            Status::Warning
        } else {
            Status::Error
        },
        name: "průběh části".into(),
        detail,
    })
}

fn left_row(p: &Part, d: &Done) -> Row {
    let name = "po konci okna nezůstal žádný proces".to_string();
    match d.ending {
        Ending::Code(_) | Ending::Crash(_) if d.left == 0 => Row {
            status: Status::Ok,
            name,
            detail: "okno i jeho pomocné procesy skončily".into(),
        },
        Ending::Code(_) | Ending::Crash(_) => Row {
            status: Status::Error,
            name,
            detail: format!("3 s po konci části {} běželo ještě {} procesů", p.title, d.left),
        },
        _ => Row {
            status: Status::Skipped,
            name,
            detail: "část skončila násilně, zbylé procesy ukončila zkouška".into(),
        },
    }
}

/// The checks of the self test that measure time: on a slow computer they are a warning (assignment of R4-2, point g).
fn is_time_check(name: &str) -> bool {
    ["under ", "less than ", "stays under"]
        .iter()
        .any(|w| name.contains(w))
        && name.contains(" ms")
}

fn selftest_rows(d: &Done) -> Vec<Row> {
    let lines = |what: &str| -> Vec<String> {
        let mark = format!("selftest: {what} ");
        d.log
            .lines()
            .filter_map(|l| l.trim().strip_prefix(mark.as_str()))
            .map(String::from)
            .collect()
    };
    let (pass, fail, warn) = (lines("PASS").len(), lines("FAIL"), lines("WARNING"));
    let (slow, bad): (Vec<String>, Vec<String>) = fail.into_iter().partition(|f| is_time_check(f));
    let mut rows = Vec::new();
    let name = "kontroly selftestu".to_string();
    let finished = d.log.contains("failure(s)");
    // the self test counts its failures: more of them than lines about them are failures as well
    let counted = d
        .log
        .lines()
        .filter_map(|l| l.trim().strip_prefix("selftest: ")?.split_once(" failure(s)"))
        .filter_map(|(n, _)| n.trim().parse::<usize>().ok())
        .max()
        .unwrap_or(0);
    let unsaid = counted.saturating_sub(bad.len() + slow.len());
    if bad.is_empty() && !finished && d.ending == Ending::TimedOut && d.silent < 60.0 {
        rows.push(Row {
            status: Status::Warning,
            name,
            detail: format!("prošlo {pass}, na zbytek nezbyl čas"),
        });
    } else if !bad.is_empty() || !finished || unsaid > 0 {
        rows.push(Row {
            status: Status::Error,
            name,
            detail: format!(
                "prošlo {pass}, neprošlo {}{}{}",
                bad.len() + unsaid,
                if finished {
                    ""
                } else {
                    ", selftest nedošel do konce"
                },
                bad.iter().map(|b| format!("; {b}")).collect::<String>()
            ),
        });
    } else {
        rows.push(Row {
            status: Status::Ok,
            name,
            detail: format!("prošlo {pass}"),
        });
    }
    if !slow.is_empty() {
        rows.push(Row {
            status: Status::Warning,
            name: "časy v selftestu".into(),
            detail: format!("pomalejší, než program slibuje: {}", slow.join("; ")),
        });
    }
    for w in warn {
        rows.push(Row {
            status: Status::Warning,
            name: "upozornění selftestu".into(),
            detail: w,
        });
    }
    rows
}

fn table_line(status: Status, part: &str, name: &str) -> String {
    let pad = |s: &str, n: usize| format!("{s}{}", " ".repeat(n.saturating_sub(s.chars().count())));
    format!("{} {} {name}", pad(status.word(), 11), pad(part, 23))
}

fn gb(mb: f64) -> String {
    if mb < 1000.0 {
        format!("{mb:.0} MB")
    } else {
        format!("{:.1} GB", mb / 1024.0).replace('.', ",")
    }
}

fn report_text(table: &[(&str, Vec<Row>)], notes: &[(&str, Vec<String>)], took: Duration) -> String {
    let m = crate::diagnose::machine();
    let mut t = format!(
        "ZKOUŠKA POČÍTAČE, Rolidium {}\nSystém: {}\nTrvání: {} min {} s\n\n",
        crate::version_string(),
        crate::diagnose::system_version(),
        took.as_secs() / 60,
        took.as_secs() % 60
    );
    for (title, rows) in table {
        for r in rows {
            t.push_str(&table_line(r.status, title, &r.name));
            t.push('\n');
        }
    }
    t.push_str("\nPODROBNOSTI\n");
    for (title, rows) in table {
        t.push_str(&format!("\n== {title} ==\n"));
        for r in rows {
            t.push_str(&format!("{}: {}: {}\n", r.status.word(), r.name, r.detail));
        }
        for n in notes.iter().filter(|(x, _)| x == title).flat_map(|(_, n)| n) {
            t.push_str(&format!("  {n}\n"));
        }
    }
    t.push_str(&format!("\n== Počítač ==\n{}\n", machine_text(&m)));
    t
}

fn machine_text(m: &crate::diagnose::Machine) -> String {
    let mut t = format!(
        "Procesor: {}, jádra {}, vlákna {}\n",
        m.cpu_model,
        m.physical.map_or("nezjištěno".to_string(), |n| n.to_string()),
        m.logical
    );
    let v = |x: Option<f64>| x.map_or("nezjištěno".to_string(), gb);
    t.push_str(&format!(
        "Paměť: {}, volná {}\n",
        v(rolidium_fea::machine::total_memory_mb()),
        v(rolidium_fea::machine::system_free_memory_mb())
    ));
    t
}

fn log_text(log: &str, parts: &[(&str, String)]) -> String {
    let mut t = String::new();
    for (id, l) in parts {
        t.push_str(&format!("===== výpis části {id} =====\n{l}\n"));
    }
    t.push_str("===== rolidium.log =====\n");
    t.push_str(log);
    t
}

/// The pictures of the window (they show the window of the test only: no title bar, no path, no name).
fn pictures(work: &Path) -> Vec<(String, Vec<u8>)> {
    let mut v: Vec<(String, Vec<u8>)> = std::fs::read_dir(work.join("pictures"))
        .map(|d| {
            d.flatten()
                .filter_map(|e| {
                    let n = e.file_name().to_str()?.to_string();
                    Some((format!("snimky/{n}"), std::fs::read(e.path()).ok()?))
                })
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

// ---- nothing personal ----

/// The text without the name of the user and of the computer, the home folder, the folder of the test and network addresses.
fn cleaned(text: &str, folder: &Path) -> String {
    let mut personal: Vec<(String, &'static str)> = Vec::new();
    let mut folder_text = |p: &Path, with: &'static str| {
        let p = p.to_string_lossy().into_owned();
        if p.len() > 3 {
            personal.push((p.replace('\\', "/"), with));
            personal.push((p.replace('\\', "\\\\"), with));
            personal.push((p, with));
        }
    };
    folder_text(folder, "<složka zkoušky>");
    if let Ok(c) = folder.canonicalize() {
        folder_text(&c, "<složka zkoušky>");
    }
    if let Some(p) = std::env::current_exe().ok().as_deref().and_then(Path::parent) {
        folder_text(p, "<složka programu>");
    }
    if let Some(h) = crate::browser::places::home_dir() {
        folder_text(&h, "~");
    }
    for var in ["APPDATA", "LOCALAPPDATA", "USERPROFILE"] {
        if let Some(p) = std::env::var_os(var) {
            folder_text(Path::new(&p), "~");
        }
    }
    personal.sort_by_key(|(p, _)| std::cmp::Reverse(p.len()));
    let t = without(text, &personal);
    // the names after the folders, whatever their case: Windows writes them as it likes
    let mut names: Vec<(String, &'static str)> = Vec::new();
    for (var, with) in [
        ("USER", "<uživatel>"),
        ("USERNAME", "<uživatel>"),
        ("LOGNAME", "<uživatel>"),
        ("COMPUTERNAME", "<počítač>"),
        ("HOSTNAME", "<počítač>"),
        ("USERDOMAIN", "<počítač>"),
    ] {
        if let Ok(v) = std::env::var(var) {
            names.push((v, with));
        }
    }
    if let Ok(h) = std::fs::read_to_string("/etc/hostname") {
        names.push((h.trim().to_string(), "<počítač>"));
    }
    // the folder of the person may have another name than the person, and Windows shortens long names (NOVAKJ~1)
    if let Some(n) =
        crate::browser::places::home_dir().and_then(|h| Some(h.file_name()?.to_string_lossy().into_owned()))
    {
        let short: String = n.chars().filter(|c| c.is_alphanumeric()).take(6).collect();
        names.push((format!("{short}~1"), "<uživatel>"));
        names.push((n, "<uživatel>"));
    }
    names.retain(|(n, _)| {
        !n.is_empty() && !["rolidium", "linux", "windows"].contains(&n.to_lowercase().as_str())
    });
    names.sort_by_key(|(n, _)| std::cmp::Reverse(n.len()));
    // (not `diagnose::sanitize`: it replaces the names inside other words too, and a user named "test" had a "Dnešní self<user>")
    without_addresses(&crate::diagnose::mask_model_files(&without_words(&t, &names)))
}

/// Replaces the given texts, whatever the case of their letters.
fn without(text: &str, what: &[(String, &'static str)]) -> String {
    let mut out = text.to_string();
    for (w, with) in what {
        out = replace_folded(&out, w, with, false);
    }
    out
}

/// The same for whole words only: a user named "max" does not take a part of "maximalizace".
fn without_words(text: &str, what: &[(String, &'static str)]) -> String {
    let mut out = text.to_string();
    for (w, with) in what {
        out = replace_folded(&out, w, with, true);
    }
    out
}

fn replace_folded(text: &str, what: &str, with: &str, word: bool) -> String {
    let fold = |c: char| c.to_lowercase().next().unwrap_or(c);
    let w: Vec<char> = what.chars().map(fold).collect();
    if w.is_empty() {
        return text.to_string();
    }
    let t: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < t.len() {
        let hit = i + w.len() <= t.len() && t[i..i + w.len()].iter().zip(&w).all(|(a, b)| fold(*a) == *b);
        let edge = |k: Option<&char>| k.is_none_or(|c| !c.is_alphanumeric());
        if hit && (!word || (edge(i.checked_sub(1).and_then(|k| t.get(k))) && edge(t.get(i + w.len())))) {
            out.push_str(with);
            i += w.len();
        } else {
            out.push(t[i]);
            i += 1;
        }
    }
    out
}

/// Masks the network addresses (IPv4 and IPv6). A version with four numbers up to 255 is taken for an address too: better a version less than an address more.
fn without_addresses(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut word = String::new();
    let flush = |word: &mut String, out: &mut String| {
        if word.is_empty() {
            return;
        }
        // the dots and colons at the ends belong to the sentence
        let core = word.trim_matches(|c| c == '.' || c == ':');
        let v4 = |t: &str| t.parse::<std::net::Ipv4Addr>().is_ok();
        let is = v4(core)
            || core
                .rsplit_once(':')
                .is_some_and(|(a, p)| v4(a) && p.parse::<u16>().is_ok())
            || (core.matches(':').count() >= 2
                && (core.parse::<std::net::Ipv6Addr>().is_ok()
                    || word.parse::<std::net::Ipv6Addr>().is_ok()));
        if is {
            out.push_str("<adresa>");
        } else {
            out.push_str(word);
        }
        word.clear();
    };
    for c in text.chars() {
        if c.is_ascii_hexdigit() || c == '.' || c == ':' {
            word.push(c);
        } else {
            flush(&mut word, &mut out);
            out.push(c);
        }
    }
    flush(&mut word, &mut out);
    out
}

// ---- the parts without a window ----

/// What the tests make a part do at its start.
pub fn test_faults(id: &str) {
    let is = |var: &str| std::env::var(var).is_ok_and(|v| v == id);
    if is("ROLIDIUM_TEST_COMPUTER_HANG") {
        loop {
            std::thread::sleep(Duration::from_secs(1));
        }
    }
    if is("ROLIDIUM_TEST_COMPUTER_CRASH") {
        std::process::abort();
    }
}

/// `--computer-part <name> <folder>`: one part in this process.
pub fn part_main(id: &str, work: &Path, args: &[String]) -> i32 {
    proctree::end_with_the_parent();
    crate::logging::init();
    rolidium_fea::set_log(crate::logging::log_sync);
    if let Ok(me) = std::env::current_exe() {
        rolidium_fea::set_mesh_worker(me);
    }
    test_faults(id);
    if id == "memory-one" {
        return memory_one();
    }
    let mut r = Results::from_env();
    match id {
        "graphics" => graphics(&mut r, work, args),
        "analysis" => analysis(&mut r),
        "memory" => memory(&mut r),
        "guard" => guard(&mut r),
        "programs" => programs(&mut r, work, args),
        "sound" => sound(&mut r),
        _ => return 2,
    }
    0
}

fn graphics(r: &mut Results, work: &Path, args: &[String]) {
    let settings = crate::settings::Settings::load();
    let chosen = crate::graphics::chosen_backend(args, &settings.backend);
    r.note(format!("Rozhraní zvolené v nastavení: {}", chosen.name()));
    let Ok(exe) = std::env::current_exe() else { return };
    let mut works = 0;
    // one after the other, and what each found is written at once: a driver that hangs does not take the results of the others with it
    for backend in crate::diagnose::child_backends() {
        let o = &crate::diagnose::run_child(&exe, backend, Duration::from_secs(26));
        let title = crate::diagnose::backend_title(&o.backend);
        if o.adapters.is_empty() && o.ending == crate::diagnose::Ending::Finished {
            r.row(Status::Skipped, title, "na tomto počítači není");
            continue;
        }
        if o.ending != crate::diagnose::Ending::Finished {
            r.row(
                Status::Warning,
                title,
                format!("zkouška rozhraní neskončila řádně: {}", o.describe_ending()),
            );
        }
        for a in &o.adapters {
            let card = a.description.lines().next().unwrap_or("").to_string();
            match &a.result {
                Ok(how) if how.contains(rolidium_render::MISSING) => r.row(
                    Status::Warning,
                    title,
                    format!(
                        "{card}: ve vykresleném obraze něco chybí ({})",
                        how.replace('\n', "; ")
                    ),
                ),
                Ok(how) => {
                    works += 1;
                    r.row(
                        Status::Ok,
                        title,
                        format!(
                            "{card}: zkušební scéna se vykreslila ({})",
                            how.replace('\n', "; ")
                        ),
                    );
                }
                Err(e) => r.row(
                    Status::Warning,
                    title,
                    format!("{card}: scéna se nevykreslila: {e}"),
                ),
            }
            if let Some(e) = a.errors.first() {
                r.row(
                    Status::Warning,
                    title,
                    format!(
                        "{card}: rozhraní při kreslení ohlásilo {}x chybu: {e}",
                        a.errors.len()
                    ),
                );
            }
            for e in &a.errors {
                r.note(format!("{title}: {e}"));
            }
            if let Some(png) = &a.png {
                save_picture(work, &format!("grafika-{}", a.label), png);
            }
        }
    }
    if works == 0 {
        r.row(
            Status::Error,
            "vykreslení",
            "zkušební scéna se nevykreslila na žádném rozhraní",
        );
    }
}

pub fn save_picture(work: &Path, name: &str, png: &[u8]) {
    let dir = work.join("pictures");
    let _ = std::fs::create_dir_all(&dir);
    let name: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let _ = std::fs::write(dir.join(format!("{name}.png")), png);
}

// ---- the strength analysis ----

/// The bracket of the test: a plate 60 x 40 x 6 mm with a wall 40 mm high and a round of 6 mm between them; the plate is held at its bottom, 1000 N push the wall.
fn bracket() -> Result<rolidium_kernel::Solid, rolidium_kernel::KernelError> {
    use rolidium_kernel::{BooleanOp, DVec3, Solid};
    let plate = Solid::cuboid(DVec3::ZERO, DVec3::new(60.0, 40.0, 6.0))?;
    let wall = Solid::cuboid(DVec3::ZERO, DVec3::new(6.0, 40.0, 40.0))?;
    let l = plate.boolean(&wall, BooleanOp::Fuse)?.solid;
    // the inner edge between the plate and the wall
    let inner = (0..l.edge_count() as u32).map(rolidium_kernel::EdgeId).find(|e| {
        l.edge_info(*e).is_ok_and(|i| {
            let on = |p: DVec3| (p.x - 6.0).abs() < 1e-6 && (p.z - 6.0).abs() < 1e-6;
            on(i.start) && on(i.end)
        })
    });
    match inner {
        Some(e) => Ok(l.fillet(&[e], 6.0)?.solid),
        None => Ok(l),
    }
}

fn bracket_text() -> Result<rolidium_kernel::Solid, String> {
    bracket().map_err(|e| e.to_string())
}

const BRACKET_SETUP: &str =
    "material steel S235\nsize 3\nfix face near 30 20 0\nforce face near 0 20 30 1000 0 0\n";
/// What the bracket gives on Linux (the program of R4-2, elements of 3 mm): the largest stress (MPa), the largest movement (mm).
const BRACKET_STRESS: f64 = 43.89969;
const BRACKET_MOVE: f64 = 0.02693;
/// The allowed difference. The mesh is the same on both systems, so only the rounding of the calculation differs; another version of the mesher would show here.
const STRESS_TOLERANCE: f64 = 0.03;
const MOVE_TOLERANCE: f64 = 0.01;

fn analysis(r: &mut Results) {
    use rolidium_cli::analyze as an;
    let t = Instant::now();
    let solved = bracket().map_err(|e| e.to_string()).and_then(|b| {
        let sf = an::parse_setup(BRACKET_SETUP)?;
        an::solve_settled(&sf, &b, 3.0, true, &|_| {}, &|| false)
    });
    let a = match solved {
        Ok(s) => s,
        Err(e) => {
            r.row(Status::Error, "výpočet držáku", format!("skončil chybou: {e}"));
            return;
        }
    };
    let Some((_, a, _)) = a.levels.last() else {
        r.row(Status::Error, "výpočet držáku", "nedal žádný výsledek");
        return;
    };
    let compare = |r: &mut Results, name: &str, value: f64, known: f64, unit: &str, tol: f64| {
        let off = (value - known) / known * 100.0;
        r.check(
            off.abs() <= tol * 100.0,
            name,
            format!(
                "{value:.5} {unit}, na Linuxu {known:.5} {unit}, rozdíl {off:+.2} % (dovoleno {:.0} %)",
                tol * 100.0
            )
            .replace('.', ","),
        );
    };
    compare(
        r,
        "největší napětí držáku",
        an::believed_stress(a),
        BRACKET_STRESS,
        "MPa",
        STRESS_TOLERANCE,
    );
    compare(
        r,
        "největší posun držáku",
        a.max_displacement,
        BRACKET_MOVE,
        "mm",
        MOVE_TOLERANCE,
    );
    r.note(format!(
        "Síť: {} prvků, {} uzlů, výpočet {:.1} s, vlákna rozkladu {}",
        a.stats.elements,
        a.stats.nodes,
        t.elapsed().as_secs_f64(),
        a.stats.threads
    ));
    r.note(a.stats.log_line());
    for w in &a.warnings {
        r.note(format!("Upozornění analýzy: {w}"));
    }
}

// ---- the memory ----

/// The size of the elements whose first mesh is expected to need `mb` of memory (the forecast of the program; the elements grow with the third power of the size, so a few steps
/// from a coarse mesh are enough and no fine one is made on the way).
fn size_for(solid: &rolidium_kernel::Solid, mb: f64) -> Result<f64, String> {
    use rolidium_fea::machine as mc;
    let wanted = mc::nodes_for_memory(mb) as f64 / mc::NODES_PER_ELEMENT;
    let mut size = 8.0f64;
    for _ in 0..4 {
        let n = rolidium_cli::analyze::forecast(solid, size)?.estimate.elements as f64;
        if (n / wanted - 1.0).abs() < 0.05 {
            break;
        }
        size *= (n / wanted).cbrt().clamp(0.1, 4.0);
    }
    Ok(size)
}

/// The memory that may be filled now (MB): a quarter of the free memory, and never into the four gigabytes that stay free. `free`: what the calculations are told (a test may say
/// less than the computer has); the real memory decides as well.
fn allowance_mb(free: f64, real: f64) -> f64 {
    let free = free.min(real);
    (free / 4.0).min(free - FLOOR_MB - FLOOR_MARGIN_MB)
}

fn memory(r: &mut Results) {
    use rolidium_cli::analyze as an;
    use rolidium_fea::machine as mc;
    let (Some(free), Some(real)) = (mc::available_memory_mb(), mc::system_free_memory_mb()) else {
        r.row(
            Status::Skipped,
            "paměť počítače",
            "systém nesdělil, kolik paměti je volné",
        );
        return;
    };
    let total = mc::total_memory_mb().unwrap_or(0.0);
    let swap = mc::swap_mb().map_or("nezjištěna".to_string(), |(all, left)| {
        format!("{}, z toho volných {}", gb(all), gb(left))
    });
    let limit = mc::group_memory_limit_mb().map_or("žádný".to_string(), gb);
    r.row(
        Status::Ok,
        "paměť počítače",
        format!(
            "celková {}, volná {}, odkládací {swap}, limit skupiny procesů {limit}",
            gb(total),
            gb(free)
        ),
    );
    // too big a calculation is refused, with the numbers; this fills nothing
    match bracket_text().and_then(|b| Ok((an::parse_setup(BRACKET_SETUP)?, b))) {
        Ok((sf, b)) => {
            let size = size_for(&b, 3.0 * total.max(free)).unwrap_or(1.0);
            let t = Instant::now();
            match an::solve_settled(&sf, &b, size, true, &|_| {}, &|| t.elapsed().as_secs() > 20) {
                Ok(_) => r.row(
                    Status::Error,
                    "příliš velká úloha",
                    "spustila se, měla se odmítnout",
                ),
                Err(e) => {
                    let numbers =
                        e.chars().any(|c| c.is_ascii_digit()) && (e.contains("GB") || e.contains("MB"));
                    r.check(
                        numbers && t.elapsed().as_secs() < 20,
                        "příliš velká úloha",
                        format!("odmítla se za {:.1} s: \"{e}\"", t.elapsed().as_secs_f64()),
                    );
                }
            }
        }
        Err(e) => r.row(Status::Error, "příliš velká úloha", e),
    }
    let most = allowance_mb(free, real);
    if most < 500.0 {
        r.row(
            Status::Skipped,
            "odhad paměti proti skutečnosti",
            format!(
                "volných je jen {}; zkouška smí zabrat nejvýš čtvrtinu a musí nechat 4 GB volné, potřebuje tedy aspoň {}",
                gb(free.min(real)),
                gb(FLOOR_MB + FLOOR_MARGIN_MB + 500.0)
            ),
        );
        return;
    }
    // each size in a process of its own: the peak of a process never goes down
    let Ok(exe) = std::env::current_exe() else { return };
    let big = most.min(1500.0);
    for mb in [big * 0.45, big * 0.8] {
        let name = format!("odhad paměti, úloha kolem {}", gb(mb));
        let said = output_of(
            Command::new(&exe)
                .args([PART_ARG, "memory-one", "."])
                .env(ONE_ENV, mb.to_string())
                .env_remove(RESULT_ENV),
            Duration::from_secs(55),
        );
        let v: Vec<f64> = match &said {
            Ok((0, out)) => out
                .lines()
                .find_map(|l| l.strip_prefix("MEASURED "))
                .map(|l| l.split(' ').filter_map(|x| x.parse().ok()).collect())
                .unwrap_or_default(),
            _ => Vec::new(),
        };
        let [size, forecast, nodes, peak] = v[..] else {
            let why = match said {
                Ok((code, out)) => format!("kód {code}: {}", out.lines().last().unwrap_or("")),
                Err(e) => e,
            };
            r.row(Status::Error, &name, why);
            continue;
        };
        let by_nodes = mc::memory_for_nodes_mb(nodes as usize);
        // the rule of the program adds 15 % to the estimate: a peak inside that is what the rule counts with
        let share = peak / by_nodes;
        r.row(
            if (0.5..=mc::MEMORY_MARGIN).contains(&share) {
                Status::Ok
            } else {
                Status::Warning
            },
            &name,
            format!(
                "prvky {} mm, {nodes} uzlů: odhad před výpočtem {}, podle uzlů {}, skutečná špička {} ({:.0} % odhadu podle uzlů)",
                rolidium_fea::mm(size),
                gb(forecast),
                gb(by_nodes),
                gb(peak),
                share * 100.0
            ),
        );
    }
}

/// The memory (MB) that the calculation of `memory-one` is to need.
const ONE_ENV: &str = "ROLIDIUM_COMPUTER_MB";

/// One calculation of about the given memory, measured: the size of the elements, the forecast, the nodes and the peak of the process.
fn memory_one() -> i32 {
    use rolidium_cli::analyze as an;
    let mb = std::env::var(ONE_ENV)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(500.0);
    let solved = bracket_text().and_then(|b| {
        let size = size_for(&b, mb)?;
        let f = an::forecast(&b, size)?.estimate.memory_first_mb;
        let sf = an::parse_setup(BRACKET_SETUP)?;
        let s = an::solve_settled(&sf, &b, size, true, &|_| {}, &|| false)?;
        let nodes = s.levels.last().map(|l| l.1.stats.nodes).ok_or("no result")?;
        let peak = rolidium_fea::machine::peak_memory_mb().ok_or("the peak of the memory is not known")?;
        Ok(format!("MEASURED {size} {f} {nodes} {peak}"))
    });
    match solved {
        Ok(t) => {
            println!("{t}");
            0
        }
        Err(e) => {
            println!("{e}");
            1
        }
    }
}

/// The guard of the memory stops a real analysis: its limit is raised to a little below the free memory, so it has to act while there are still gigabytes free.
fn guard(r: &mut Results) {
    use rolidium_cli::analyze as an;
    use rolidium_fea::machine as mc;
    let name = "hlídač zastavil analýzu";
    let (Some(free), Some(real)) = (mc::available_memory_mb(), mc::system_free_memory_mb()) else {
        r.row(Status::Skipped, name, "systém nesdělil, kolik paměti je volné");
        return;
    };
    let need = FLOOR_MB + FLOOR_MARGIN_MB + GUARD_MOST_MB;
    if free.min(real) < need {
        r.row(
            Status::Skipped,
            name,
            format!(
                "volných je jen {}; zkouška potřebuje {}, aby po zabrání 2 GB zůstaly 4 GB volné",
                gb(free.min(real)),
                gb(need)
            ),
        );
        return;
    }
    // the guard acts after the analysis took about 0.6 GB (sooner when the memory goes fast); until the threads of the factorisation stop, some more is taken (measured: 0.9 GB)
    crate::memwatch::raise_least_free((free - 600.0) as u64);
    crate::memwatch::start();
    let t = Instant::now();
    let solved = bracket_text().and_then(|b| {
        // more than what the guard allows, and it still fits by the rule of the program, so that it starts
        let size = size_for(&b, 1900.0f64.min(mc::usable_memory_mb(free) * 0.95))?;
        let sf = an::parse_setup(BRACKET_SETUP)?;
        an::solve_settled(&sf, &b, size, true, &|_| {}, &|| false)
    });
    let peak = mc::peak_memory_mb().unwrap_or(0.0);
    let left = mc::system_free_memory_mb().unwrap_or(0.0);
    match solved {
        Ok(_) => r.row(
            Status::Error,
            name,
            format!("analýza doběhla až do konce, špička {}", gb(peak)),
        ),
        // the guard looks at the free memory of the whole computer: when other programs took it, it is right to stop, and the test has not shown what it was to show
        Err(e) if e.contains("was stopped") && peak < 200.0 => r.row(
            Status::Warning,
            name,
            format!(
                "hlídač zastavil analýzu, ale paměť mezitím ubraly jiné programy: analýza zabrala jen {}, volných bylo {} a potom {}; zavřete je a zkoušku zopakujte",
                gb(peak),
                gb(free),
                gb(left)
            ),
        ),
        Err(e) => r.check(
            e.contains("was stopped") && peak <= GUARD_MOST_MB,
            name,
            format!(
                "za {:.1} s, analýza do té doby zabrala {} (dovoleno 2 GB), potom bylo volných {}; hláška: \"{e}\"",
                t.elapsed().as_secs_f64(),
                gb(peak),
                gb(left)
            ),
        ),
    }
}

// ---- the command line, the MCP server and the live MCP ----

/// Runs a program to its end within `limit`; its output, or why there is none.
fn output_of(c: &mut Command, limit: Duration) -> Result<(i32, String), String> {
    let mut child = c
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("nejde spustit: {e}"))?;
    let take = |s: Option<Box<dyn Read + Send>>| {
        std::thread::spawn(move || {
            let mut b = Vec::new();
            if let Some(mut s) = s {
                let _ = s.read_to_end(&mut b);
            }
            String::from_utf8_lossy(&b).into_owned()
        })
    };
    let o = take(child.stdout.take().map(|s| Box::new(s) as _));
    let e = take(child.stderr.take().map(|s| Box::new(s) as _));
    let end = Instant::now() + limit;
    loop {
        match child.try_wait() {
            Ok(Some(s)) => {
                let text = o.join().unwrap_or_default() + &e.join().unwrap_or_default();
                return Ok((s.code().unwrap_or(-1), text));
            }
            Ok(None) if Instant::now() > end => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("neodpověděl do {} s", limit.as_secs()));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(30)),
            Err(e) => return Err(e.to_string()),
        }
    }
}

/// A server that is talked to by lines, as the client of an agent does it.
struct Server {
    child: std::process::Child,
    lines: std::sync::mpsc::Receiver<String>,
}

impl Server {
    fn start(c: &mut Command) -> Result<Server, String> {
        let mut child = c
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(|e| format!("nejde spustit: {e}"))?;
        let out = child.stdout.take().ok_or("nemá výstup")?;
        let (tx, lines) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            use std::io::BufRead;
            for l in std::io::BufReader::new(out).lines().map_while(Result::ok) {
                if tx.send(l).is_err() {
                    break;
                }
            }
        });
        let mut s = Server { child, lines };
        s.ask(
            1,
            "initialize",
            json!({"protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": {"name": "zkouska-pocitace", "version": "1"}}),
        )?;
        s.send(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}))?;
        Ok(s)
    }

    fn send(&mut self, v: &Value) -> Result<(), String> {
        let to = self.child.stdin.as_mut().ok_or("nemá vstup")?;
        writeln!(to, "{v}")
            .and_then(|()| to.flush())
            .map_err(|e| e.to_string())
    }

    fn ask(&mut self, id: u32, method: &str, params: Value) -> Result<Value, String> {
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}))?;
        let end = Instant::now() + Duration::from_secs(20);
        loop {
            let left = end.saturating_duration_since(Instant::now());
            let Ok(l) = self.lines.recv_timeout(left) else {
                return Err(format!("na {method} neodpověděl do 20 s"));
            };
            let v: Value = serde_json::from_str(&l).unwrap_or(Value::Null);
            if v["id"] == json!(id) {
                if v.get("error").is_some() {
                    return Err(v["error"].to_string());
                }
                return Ok(v["result"].clone());
            }
        }
    }

    /// A tool: its text, or its error.
    fn call(&mut self, id: u32, tool: &str, args: Value) -> Result<String, String> {
        let r = self.ask(id, "tools/call", json!({"name": tool, "arguments": args}))?;
        let text = r["content"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|c| c["text"].as_str())
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .unwrap_or_default();
        if r["isError"] == json!(true) {
            Err(text)
        } else {
            Ok(text)
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        drop(self.child.stdin.take());
        let end = Instant::now() + Duration::from_secs(3);
        while Instant::now() < end {
            if matches!(self.child.try_wait(), Ok(Some(_))) {
                return;
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn first_line(t: &str) -> String {
    let l = t.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    l.chars().take(160).collect()
}

fn programs(r: &mut Results, work: &Path, args: &[String]) {
    let Ok(exe) = std::env::current_exe() else {
        r.row(Status::Error, "program", "nenašel se");
        return;
    };
    let model = work.join("programs.rolidium");
    let name = "příkazová řádka";
    match output_of(
        Command::new(&exe)
            .args(["cli", "exec", "box 10 20 30", "info", "--file"])
            .arg(&model)
            .arg("--save"),
        Duration::from_secs(20),
    ) {
        Ok((code, out)) => r.check(
            code == 0 && model.is_file() && out.contains("6000"),
            name,
            format!(
                "kvádr 10 x 20 x 30 mm: kód {code}, odpověď \"{}\"",
                first_line(&out)
            ),
        ),
        Err(e) => r.row(Status::Error, name, e),
    }
    let name = "server MCP přes roury";
    let mut c = Command::new(&exe);
    c.arg("mcp").arg("--root").arg(work);
    let said = Server::start(&mut c).and_then(|mut s| {
        s.call(2, "add_box", json!({"x": 10, "y": 20, "z": 30}))?;
        s.call(3, "describe_model", json!({}))
    });
    match said {
        Ok(t) => r.check(
            t.contains("6000"),
            name,
            format!("přidal kvádr a popsal ho: \"{}\"", first_line(&t)),
        ),
        Err(e) => r.row(Status::Error, name, e),
    }
    live(r, &exe, work, args);
}

/// Whether the window of the test listens.
fn channel_is_there(work: &Path) -> bool {
    let name = std::env::var("ROLIDIUM_LIVE_CHANNEL").unwrap_or_else(|_| channel());
    #[cfg(windows)]
    {
        let _ = work;
        crate::winconsole::pipe_exists(&name)
    }
    #[cfg(not(windows))]
    work.join(name).exists()
}

/// The live MCP: a window that listens on the channel of the test and an agent that builds one body in it.
fn live(r: &mut Results, exe: &Path, work: &Path, args: &[String]) {
    let name = "živé MCP přes místní kanál";
    let mut w = Command::new(exe);
    w.arg("--live").args(["--window-size", "900x600"]);
    if let Some(i) = args.iter().position(|a| a == "--backend") {
        w.args(args[i..].iter().take(2));
    }
    let window = w
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::inherit())
        .spawn();
    let mut window = match window {
        Ok(w) => w,
        Err(e) => {
            r.row(Status::Error, name, format!("okno nejde spustit: {e}"));
            return;
        }
    };
    let end = Instant::now() + Duration::from_secs(20);
    let mut said = Err("okno se neozvalo".to_string());
    while Instant::now() < end {
        std::thread::sleep(Duration::from_millis(700));
        if let Ok(Some(s)) = window.try_wait() {
            said = Err(format!("okno skončilo samo ({s})"));
            break;
        }
        // the bridge would start a window of its own when nobody listens: only when the channel is there
        if !channel_is_there(work) {
            continue;
        }
        let mut c = Command::new(exe);
        c.args(["mcp", "--live", "--root"])
            .arg(work)
            .env("ROLIDIUM_LIVE_PATIENCE_MS", "15000");
        said =
            Server::start(&mut c).and_then(|mut s| s.call(2, "add_box", json!({"x": 10, "y": 20, "z": 30})));
        if said.is_ok() {
            break;
        }
    }
    match said {
        Ok(t) => r.row(
            Status::Ok,
            name,
            format!("agent přidal těleso do okna: \"{}\"", first_line(&t)),
        ),
        Err(e) => r.row(Status::Error, name, e),
    }
    let _ = window.kill();
    let _ = window.wait();
}

fn sound(r: &mut Results) {
    let name = "přehrání tónu";
    if std::env::var_os("ROLIDIUM_NO_SOUND").is_some() {
        r.row(
            Status::Skipped,
            name,
            "zvuk je vypnutý proměnnou ROLIDIUM_NO_SOUND",
        );
        return;
    }
    match crate::sound::try_done(0.3) {
        Ok(by) => r.row(
            Status::Ok,
            name,
            format!("systém přijal jeden tón ({by}); jestli byl slyšet, zkouška nepozná"),
        ),
        Err(e) => r.row(Status::Warning, name, format!("systém tón nepřijal: {e}")),
    }
}

/// The lines of the measurement of the speed, from what `--bench-viewport` printed.
fn speed_rows(log: &str) -> Vec<Row> {
    let value = |k: &str| {
        log.lines()
            .find_map(|l| l.strip_prefix(k))
            .map(|v| v.trim().to_string())
    };
    let name = "milion trojúhelníků, otáčení 10 s".to_string();
    let Some(fps) = value("average fps:").and_then(|v| v.parse::<f64>().ok()) else {
        return Vec::new();
    };
    let slow = fps < 20.0;
    vec![Row {
        status: if slow { Status::Warning } else { Status::Ok },
        name,
        detail: format!(
            "{}{fps:.1} snímků za sekundu, nejhorší procento {}, první snímek za {}; karta {}, rozhraní {}, okno {}",
            if slow { "pomalé kreslení (není to chyba): " } else { "" },
            value("worst 1% frames:").unwrap_or_default(),
            value("time to first frame:").unwrap_or_default(),
            value("adapter:").unwrap_or_default(),
            value("backend:").unwrap_or_default(),
            value("resolution (whole window):").unwrap_or_default(),
        ),
    }]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_whole_test_takes_at_most_twenty_minutes() {
        let sum: u64 = PARTS.iter().map(|p| p.limit).sum();
        // (after every part the program waits at most 3 s for its processes)
        assert!(sum + 3 * PARTS.len() as u64 <= WHOLE_LIMIT.as_secs(), "{sum}");
        assert!(WHOLE_LIMIT < Duration::from_secs(1200));
    }

    #[test]
    fn nothing_personal_passes() {
        let user = ["USER", "USERNAME", "LOGNAME"]
            .iter()
            .find_map(|v| std::env::var(v).ok())
            .unwrap_or_default();
        let home = crate::browser::places::home_dir().unwrap_or_default();
        let host = std::fs::read_to_string("/etc/hostname")
            .unwrap_or_default()
            .trim()
            .to_string();
        let folder = home.join("Zkouška").join("dílna");
        let text = format!(
            "soubor {}/a/b.txt, domov {}/x, uživatel {user} a {}, počítač {host}, adresa 192.168.1.17:8080, 10.0.0.3. a fe80::1ff:fe23:4567:890a, čas 12:34:56, verze 0.5.0",
            folder.display(),
            home.display(),
            user.to_uppercase()
        );
        let t = cleaned(&text, &folder);
        for (what, secret) in [
            ("home", home.to_string_lossy().to_string()),
            ("user", user),
            ("host", host),
        ] {
            if secret.len() > 1 {
                assert!(!t.to_lowercase().contains(&secret.to_lowercase()), "{what}: {t}");
            }
        }
        for a in ["192.168", "10.0.0.3", "fe80"] {
            assert!(!t.contains(a), "{a}: {t}");
        }
        assert!(
            t.contains("<složka zkoušky>/a/b.txt") && t.contains("čas 12:34:56, verze 0.5.0"),
            "{t}"
        );
    }

    #[test]
    fn only_whole_words_are_taken_for_a_name() {
        let n = [("max".to_string(), "<uživatel>")];
        assert_eq!(
            without_words("maximalizace, Max, /max/", &n),
            "maximalizace, <uživatel>, /<uživatel>/"
        );
    }

    #[test]
    fn a_failed_check_of_time_is_a_warning_and_another_one_an_error() {
        let done = |log: &str| Done {
            ending: Ending::Code(1),
            seconds: 1.0,
            silent: 0.0,
            left: 0,
            peak_mb: 1,
            log: log.into(),
        };
        let worst = |log: &str| selftest_rows(&done(log)).iter().map(|r| r.status).max().unwrap();
        assert_eq!(worst("selftest: PASS a\nselftest: 0 failure(s)"), Status::Ok);
        assert_eq!(
            worst("selftest: PASS a\nselftest: FAIL pull preview under 16 ms\nselftest: 1 failure(s)"),
            Status::Warning
        );
        assert_eq!(
            worst("selftest: PASS a\nselftest: FAIL ASCII STL file written\nselftest: 1 failure(s)"),
            Status::Error
        );
        // a failure that no line tells about
        assert_eq!(worst("selftest: PASS a\nselftest: 1 failure(s)"), Status::Error);
        // it did not get to its end
        assert_eq!(worst("selftest: PASS a"), Status::Error);
    }

    #[test]
    fn the_memory_that_may_be_filled_leaves_four_gigabytes() {
        for free in [2000.0, 5000.0, 6000.0, 9000.0, 20000.0, 64000.0] {
            let a = allowance_mb(free, free);
            assert!(
                a <= free / 4.0 && (a <= 0.0 || free - a >= FLOOR_MB),
                "{free}: {a}"
            );
        }
        assert!(
            allowance_mb(20000.0, 5000.0) < 700.0,
            "the real memory decides as well"
        );
    }

    #[test]
    fn a_slow_part_is_a_warning_and_a_stuck_one_an_error() {
        let part = |id: &str| PARTS.iter().find(|p| p.id == id).unwrap();
        let out_of_time = |silent: f64, log: &str| Done {
            ending: Ending::TimedOut,
            seconds: 100.0,
            silent,
            left: 0,
            peak_mb: 1,
            log: log.into(),
        };
        let status = |id: &str, d: &Done| {
            ending_row(part(id), d, Duration::from_secs(100), false)
                .unwrap()
                .status
        };
        assert_eq!(status("speed", &out_of_time(90.0, "")), Status::Warning);
        assert_eq!(status("helper", &out_of_time(1.0, "")), Status::Error);
        let going = out_of_time(5.0, "selftest: PASS a");
        assert_eq!(status("selftest", &going), Status::Warning);
        assert!(selftest_rows(&going).iter().all(|r| r.status == Status::Warning));
        assert_eq!(
            status("selftest", &out_of_time(80.0, "selftest: PASS a")),
            Status::Error
        );
        let failed = out_of_time(5.0, "selftest: FAIL ASCII STL file written");
        assert_eq!(status("selftest", &failed), Status::Error);
        assert_eq!(selftest_rows(&failed)[0].status, Status::Error);
    }

    /// The whole way of a text into the zip: a short name of a user does not eat parts of other words.
    #[test]
    fn the_words_of_the_report_stay_whole() {
        let folder = Path::new("/srv/zk");
        for text in [
            "Dnešní selftest",
            "Maximalizace a klid",
            "Pomocný proces",
            "rolidium 0.5.0",
        ] {
            assert_eq!(cleaned(text, folder), text);
        }
    }
}

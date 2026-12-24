// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The test of a real computer (`--selftest <folder> --computer`, R4-2) under a virtual display: a part that fails, crashes or hangs is a line of the report and the others go on,
//! nothing personal gets into the zip, and the files of the person stay as they are.

#![cfg(target_os = "linux")]

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;

struct Run {
    code: Option<i32>,
    out: String,
    files: Vec<(String, Vec<u8>)>,
    home: PathBuf,
}

impl Run {
    fn text(&self, name: &str) -> String {
        let f = self.files.iter().find(|(n, _)| n == name);
        String::from_utf8_lossy(
            &f.unwrap_or_else(|| panic!("no {name} in the zip: {}", self.out))
                .1,
        )
        .into_owned()
    }
    /// The line of the table that starts with this status and holds this text.
    fn has(&self, status: &str, text: &str) -> bool {
        self.text("zprava.txt")
            .lines()
            .take_while(|l| *l != "PODROBNOSTI")
            .any(|l| l.starts_with(status) && l.contains(text))
    }
}

const USER: &str = "jarmila-zkusebni";

fn tree(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut v = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(d).unwrap().flatten() {
            if e.path().is_dir() {
                stack.push(e.path());
            } else {
                v.push((e.path(), std::fs::read(e.path()).unwrap_or_default()));
            }
        }
    }
    v.sort();
    v
}

fn run(name: &str, parts: &str, more: &[(&str, &str)]) -> Run {
    let home = std::env::temp_dir()
        .join(format!("computer-{name}-{}", std::process::id()))
        .join(USER);
    let _ = std::fs::remove_dir_all(&home);
    let settings = home.join(".config/rolidium");
    std::fs::create_dir_all(&settings).unwrap();
    std::fs::write(
        settings.join("settings.conf"),
        "language=cs\ncheck_updates=yes\nrecent=/srv/tajne/dil.rolidium\n",
    )
    .unwrap();
    let before = tree(&home);
    let folder = home.join("moje zkouška");
    let mut c = Command::new("xvfb-run");
    c.args(["-a", "-s", "-screen 0 1280x800x24"])
        .arg(env!("CARGO_BIN_EXE_rolidium"))
        .arg("--selftest")
        .arg(&folder)
        .arg("--computer")
        .env("HOME", &home)
        .env("USER", USER)
        .env("LOGNAME", USER)
        .env_remove("XDG_CONFIG_HOME")
        .env_remove("XDG_DATA_HOME")
        .env_remove("XDG_STATE_HOME")
        .env("ROLIDIUM_NO_SOUND", "1")
        .env("ROLIDIUM_TEST_COMPUTER_PARTS", parts);
    for (k, v) in more {
        c.env(k, v);
    }
    let o = c.output().expect("xvfb-run is needed");
    let out = String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr);
    let mut files = Vec::new();
    let mut left = Vec::new();
    for e in std::fs::read_dir(&folder)
        .unwrap_or_else(|e| panic!("{e}: {out}"))
        .flatten()
    {
        let n = e.file_name().to_string_lossy().to_string();
        if n.starts_with("rolidium-computer-") && n.ends_with("-linux.zip") {
            let mut z = zip::ZipArchive::new(std::fs::File::open(e.path()).unwrap()).unwrap();
            for i in 0..z.len() {
                let mut f = z.by_index(i).unwrap();
                let mut d = Vec::new();
                f.read_to_end(&mut d).unwrap();
                files.push((f.name().map(|n| n.to_string()).unwrap(), d));
            }
        } else {
            left.push(n);
        }
    }
    assert!(
        left.is_empty(),
        "only the zip stays in the folder: {left:?}\n{out}"
    );
    let after: Vec<_> = tree(&home)
        .into_iter()
        .filter(|(p, _)| !p.starts_with(&folder))
        .collect();
    assert_eq!(
        before.iter().map(|(p, _)| p).collect::<Vec<_>>(),
        after.iter().map(|(p, _)| p).collect::<Vec<_>>(),
        "nothing is written outside the folder"
    );
    assert!(before == after, "the settings of the person stay as they are");
    let last = out.trim().lines().last().unwrap_or("").to_string();
    assert!(
        last.starts_with("Výsledek: ") && last.contains(&*folder.to_string_lossy()),
        "the last line says the result and the path: {out}"
    );
    Run {
        code: o.status.code(),
        out,
        files,
        home,
    }
}

fn nothing_personal(r: &Run) {
    let host = std::fs::read_to_string("/etc/hostname")
        .unwrap_or_default()
        .trim()
        .to_lowercase();
    let real = std::env::var("USER").unwrap_or_default().to_lowercase();
    for (n, d) in &r.files {
        let t = (n.clone() + "\n" + &String::from_utf8_lossy(d)).to_lowercase();
        for secret in [
            USER,
            "moje zkouška",
            "tajne",
            &*r.home.to_string_lossy().to_lowercase(),
        ] {
            assert!(!t.contains(secret), "{n} holds {secret}");
        }
        if n.ends_with(".txt") {
            for secret in [&host, &real] {
                let whole = |t: &str| {
                    t.split(|c: char| !c.is_alphanumeric() && c != '-')
                        .any(|w| w == secret.as_str())
                };
                assert!(
                    secret.len() < 3 || !whole(&t),
                    "{n} holds the name of this machine or account"
                );
            }
            for w in t.split(|c: char| !c.is_ascii_hexdigit() && c != '.' && c != ':') {
                let w = w.trim_matches(['.', ':']);
                assert!(
                    w.parse::<std::net::Ipv4Addr>().is_err(),
                    "{n} holds the address {w}"
                );
            }
        }
    }
}

#[test]
fn the_parts_report_and_nothing_personal_is_in_the_zip() {
    let r = run("whole", "graphics,helper,programs", &[]);
    assert_eq!(r.code, Some(0), "{}\n{}", r.out, r.text("zprava.txt"));
    for line in [
        "pomocný proces se použil",
        "operace, která neskončí, jde zrušit",
        "po konci okna nezůstal žádný proces",
        "příkazová řádka",
        "server MCP přes roury",
        "živé MCP přes místní kanál",
        "nastavení, zálohy a poslední soubory beze změny",
    ] {
        assert!(r.has("OK", line), "{line}: {}", r.text("zprava.txt"));
    }
    assert!(
        r.files.iter().any(|(n, _)| n.starts_with("snimky/")),
        "a picture of the window"
    );
    assert!(r.text("log.txt").contains("rolidium.log"));
    nothing_personal(&r);
}

#[test]
fn a_helper_that_does_not_start_is_an_error_of_its_part_only() {
    let r = run(
        "helper",
        "helper,programs",
        &[("ROLIDIUM_TEST_HELPER", "/bin/false")],
    );
    assert_eq!(r.code, Some(1), "{}", r.out);
    assert!(r.has("CHYBA", "pomocný proces se použil"), "{}", r.out);
    assert!(r.has("PŘESKOČENO", "operace, která neskončí"), "{}", r.out);
    assert!(
        r.has("OK", "příkazová řádka"),
        "the parts after it go on: {}",
        r.out
    );
    nothing_personal(&r);
}

#[test]
fn a_part_that_hangs_and_one_that_crashes_do_not_stop_the_others() {
    let r = run(
        "hang",
        "graphics,analysis,sound,programs",
        &[
            ("ROLIDIUM_TEST_COMPUTER_HANG", "graphics"),
            ("ROLIDIUM_TEST_COMPUTER_CRASH", "sound"),
            ("ROLIDIUM_TEST_COMPUTER_LIMIT", "40"),
        ],
    );
    assert_eq!(r.code, Some(1), "{}", r.out);
    let t = r.text("zprava.txt");
    assert!(
        t.contains("část se zasekla nebo je příliš pomalá: po 40 s"),
        "{t}"
    );
    assert!(t.contains("část spadla (signál 6)"), "{t}");
    assert!(
        r.has("OK", "největší napětí držáku") && r.has("OK", "největší posun držáku"),
        "{t}"
    );
    assert!(r.has("OK", "příkazová řádka"), "{t}");
}

#[test]
fn with_little_free_memory_the_parts_that_fill_it_are_skipped_with_the_reason() {
    let r = run("memory", "memory,guard", &[("ROLIDIUM_TEST_FREE_MB", "3000")]);
    assert_eq!(r.code, Some(0), "{}", r.out);
    let t = r.text("zprava.txt");
    assert!(r.has("PŘESKOČENO", "odhad paměti proti skutečnosti"), "{t}");
    assert!(r.has("PŘESKOČENO", "hlídač zastavil analýzu"), "{t}");
    assert!(r.has("OK", "příliš velká úloha"), "{t}");
    assert!(
        t.contains("volných je jen 2,9 GB"),
        "the reason has the numbers: {t}"
    );
}

/// The rule of four free gigabytes holds for every part, not only for those that fill the memory: a part that needs more than is free above them is not started, and says why.
#[test]
fn every_part_leaves_four_gigabytes_free() {
    let r = run(
        "floor",
        "selftest,helper,programs,sound",
        &[("ROLIDIUM_TEST_COMPUTER_FREE_MB", "4300")],
    );
    assert_eq!(r.code, Some(0), "{}", r.out);
    let t = r.text("zprava.txt");
    for part in ["Dnešní selftest", "Pomocný proces", "Příkazová řádka a MCP"] {
        assert!(r.has("PŘESKOČENO", part), "{part}: {t}");
    }
    assert!(t.contains("volných je jen 4,2 GB"), "{t}");
    assert!(!r.has("VAROVÁNÍ", "průběh části"), "{t}");
}

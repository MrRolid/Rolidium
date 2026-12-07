// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The PDF report of a strength analysis in every language of the program (the files of assets/lang, and English). The font that is put into the PDF has the Latin letters with their accents; it does not
//! have the Japanese ones. A report in a language whose letters the font does not have is written in English, and the caller is told: no letter of a report is ever one that the font does not have (an empty
//! box, a question mark).

use rolidium_cli::mcp::Server;
use rolidium_cli::report;
use serde_json::json;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn catalog(file: &Path) -> HashMap<String, String> {
    std::fs::read_to_string(file)
        .unwrap()
        .lines()
        .filter(|l| !l.starts_with('#') && !l.starts_with('@'))
        .filter_map(|l| l.split_once(" => "))
        .map(|(k, v)| (k.to_string(), v.replace("\\n", "\n")))
        .collect()
}

fn text_of(pdf: &Path) -> Option<String> {
    let out = std::process::Command::new("pdftotext")
        .arg("-layout")
        .arg(pdf)
        .arg("-")
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).to_string())
}

#[test]
fn the_report_of_every_language_has_only_letters_that_its_font_has() {
    let dir = std::env::temp_dir().join(format!("rolidium-report-languages-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut s = Server::new(Some(&dir), Duration::from_secs(600)).unwrap();
    assert!(
        !s.call_tool("add_box", &json!({"x": 60.0, "y": 12.0, "z": 8.0}))
            .unwrap()
            .is_error
    );
    let r = s
        .call_tool(
            "analyze",
            &json!({"body": 1, "material": "steel S235", "fix": "-x", "force": "+x 0 0 -100", "size": 3.0, "image": false}),
        )
        .unwrap();
    assert!(!r.is_error, "{}", r.text);
    let last = rolidium_cli::analyze::take_last_result().expect("the result of the analysis");
    let mut files: Vec<PathBuf> = std::fs::read_dir(repo().join("assets/lang"))
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "txt"))
        .collect();
    files.sort();
    assert!(files.len() >= 5, "the language files of the program: {files:?}");
    let mut languages: Vec<(String, HashMap<String, String>)> = vec![("en".into(), HashMap::new())];
    for f in &files {
        languages.push((f.file_stem().unwrap().to_string_lossy().to_string(), catalog(f)));
    }
    let mut in_english = Vec::new();
    for (code, map) in &languages {
        let translate = |pattern: &str, args: &[String]| -> String {
            rolidium_cli::verdict::fill(map.get(pattern).map_or(pattern, |s| s.as_str()), args)
        };
        let path = dir.join(format!("report-{code}.pdf"));
        let (say, english) = report::say_for(&path, &translate);
        assert_eq!(english, !report::language_fits(&translate), "{code}");
        // Markdown has no font: it stays in the language of the program
        assert!(
            !report::say_for(&dir.join("report.md"), &translate).1,
            "{code}: Markdown is never changed to English"
        );
        let pictures = report::standard_pictures(&last.settled.levels.last().unwrap().1, say);
        let rep = report::build(
            report::Source {
                file: "beam.rolidium",
                body: "Body 1",
                program: "test",
                levels: &last.settled.levels,
                settled: last.settled.settled,
                settling: report::settling_line(&last.settled.text),
                automatic_size: false,
                body_material: None,
                gauges: &[],
                pictures,
                time: 1_800_000_000,
            },
            say,
        )
        .unwrap();
        // everything that the report says (the Markdown form holds the same texts) is made of letters that the font of the PDF has
        let all = report::markdown(&rep, &[]);
        let missing: String = all
            .chars()
            .filter(|c| !report::font_covers(&c.to_string()))
            .collect();
        assert!(
            missing.is_empty(),
            "{code}: the font of the report does not have '{missing}'"
        );
        let written = report::write(&rep, &path, say).unwrap();
        let bytes = std::fs::read(&written[0]).unwrap();
        assert!(
            bytes.starts_with(b"%PDF-") && bytes.len() > 20_000,
            "{code}: a PDF of {} bytes",
            bytes.len()
        );
        let title = say(report::TITLE, &[]);
        if let Some(text) = text_of(&path) {
            assert!(
                text.contains(&title),
                "{code}: the report has its title '{title}'"
            );
            assert!(!text.contains('\u{fffd}'), "{code}: no letter is lost");
        }
        if english {
            assert_eq!(title, report::TITLE, "{code}: the report is in English");
            in_english.push(code.clone());
        } else if code != "en" {
            assert_ne!(
                title,
                report::TITLE,
                "{code}: the report is in the language of the program"
            );
        }
        println!("{code}: {} ({} bytes)", title, bytes.len());
    }
    // today: Japanese is the one language of the program whose letters the font of the report does not have
    assert_eq!(
        in_english,
        ["ja"],
        "the languages whose PDF report is written in English"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

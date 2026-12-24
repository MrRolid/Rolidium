// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The report of a strength analysis as a file (the parameter `report` of the tool `analyze`): a PDF and Markdown for the bracket of the examples and for the cantilever of the
//! verification case B-05. The file is made, it is a PDF that the tools of the system read, it holds the summary, the pictures and, with the Czech texts of the program, the
//! Czech letters. A path outside the root directory of the server and a name that is neither `.pdf` nor `.md` are refused.
//! (The texts of this test binary are Czech: the translation of the program is given once for the process.)

use rolidium_cli::mcp::Server;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::Duration;

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The Czech texts of the program (assets/lang/cs.txt) by their English texts.
fn catalog() -> &'static std::collections::HashMap<String, String> {
    static MAP: std::sync::OnceLock<std::collections::HashMap<String, String>> = std::sync::OnceLock::new();
    MAP.get_or_init(|| {
        std::fs::read_to_string(repo().join("assets/lang/cs.txt"))
            .unwrap()
            .lines()
            .filter_map(|l| l.split_once(" => "))
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    })
}

/// The Czech text of an English pattern with its values (the words that the test looks for are taken from the translation file: no Czech text lives outside it).
fn cz(pattern: &str, values: &[&str]) -> String {
    let args: Vec<String> = values.iter().map(|v| v.to_string()).collect();
    rolidium_cli::verdict::fill(
        catalog()
            .get(pattern)
            .unwrap_or_else(|| panic!("the Czech file has no '{pattern}'")),
        &args,
    )
}

/// A number, maybe with a unit after it, with a decimal comma.
fn comma(value: &str) -> String {
    let first = value.split([' ', '+']).next().unwrap_or("");
    if first.parse::<f64>().is_ok() {
        value.replace('.', ",")
    } else {
        value.to_string()
    }
}

/// Whether the text has a number with a decimal point.
fn has_point(text: &str) -> bool {
    let c: Vec<char> = text.chars().collect();
    c.windows(3)
        .any(|w| w[0].is_ascii_digit() && w[1] == '.' && w[2].is_ascii_digit())
}

/// The program speaks Czech: the pattern is translated, then its values are filled in.
fn czech() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        rolidium_cli::summary::set_translator(move |pattern, args| {
            // and writes the numbers among them with a decimal comma, as the window does
            let args: Vec<String> = args.iter().map(|a| comma(a)).collect();
            rolidium_cli::verdict::fill(catalog().get(pattern).map_or(pattern, |s| s.as_str()), &args)
        });
    });
}

fn work_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("rolidium-report-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn call(s: &mut Server, tool: &str, args: Value) -> (String, bool) {
    let r = s.call_tool(tool, &args).unwrap();
    (r.text, r.is_error)
}

/// The text of a PDF by `pdftotext` (None when the tool is not on this machine).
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

fn count(haystack: &[u8], needle: &[u8]) -> usize {
    haystack.windows(needle.len()).filter(|w| *w == needle).count()
}

/// What every report must be: a PDF with pages, the two pictures, the two faces of the font put into the file, and the table that gives the characters back.
fn check_pdf(path: &Path) -> Vec<u8> {
    let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    assert!(bytes.starts_with(b"%PDF-"), "the file starts as a PDF");
    assert!(
        bytes.ends_with(b"%%EOF") || bytes.ends_with(b"%%EOF\n"),
        "and ends as one"
    );
    assert!(
        count(&bytes, b"/Type /Page") >= 2,
        "the tree of the pages and a page at least"
    );
    assert_eq!(
        count(&bytes, b"/Subtype /Image"),
        2,
        "the two pictures of the stress map"
    );
    assert_eq!(
        count(&bytes, b"/FontFile2"),
        2,
        "the regular and the bold face are in the file"
    );
    assert!(count(&bytes, b"LiberationSans") >= 2);
    // A4
    assert!(count(&bytes, b"/MediaBox [0 0 595.28 841.89]") >= 1);
    // the characters of the Czech letters are in the table of the font: e with a caron, r with a caron, u with a ring
    for code in ["<011B>", "<0159>", "<016F>"] {
        assert!(
            count(&bytes, code.as_bytes()) >= 1,
            "the letter {code} is in the report"
        );
    }
    assert!(
        bytes.len() < 600_000,
        "only the glyphs that are used are in the file: {} bytes",
        bytes.len()
    );
    bytes
}

#[test]
fn the_report_of_the_bracket_is_a_pdf_with_the_summary_the_pictures_and_czech_letters() {
    czech();
    let dir = work_dir("bracket");
    std::fs::copy(
        repo().join("examples/models/01-bracket.rolidium"),
        dir.join("bracket.rolidium"),
    )
    .unwrap();
    let mut s = Server::new(Some(&dir), Duration::from_secs(600)).unwrap();
    let (t, e) = call(&mut s, "open_document", json!({"path": "bracket.rolidium"}));
    assert!(!e, "{t}");
    let setup = json!({"body": 1, "material": "aluminium 6061-T6", "fix": "#1", "force": "#8 100 0 0", "size": 3, "quick": true, "image": false});
    // a path outside the root, and a name that is not a report
    let mut bad = setup.clone();
    bad["report"] = json!("../outside.pdf");
    let (t, e) = call(&mut s, "analyze", bad);
    assert!(e && t.contains("outside the root"), "{t}");
    let mut bad = setup.clone();
    bad["report"] = json!("report.txt");
    let (t, e) = call(&mut s, "analyze", bad);
    assert!(e && t.contains(".pdf or .md"), "{t}");
    assert!(!dir.join("report.txt").exists());

    let mut pdf = setup.clone();
    pdf["report"] = json!("zprava.pdf");
    let (t, e) = call(&mut s, "analyze", pdf);
    assert!(!e, "{t}");
    // the answer of the tool: the summary first, in its order (English: the answers of the tools are not translated), and the line that names the file
    let lines: Vec<&str> = t.lines().collect();
    let starts = [
        "RESULT: The part holds. Elastic range",
        "Safety against yield: ",
        "Largest stress that is believed: ",
        "Largest movement: ",
        "Accuracy of the calculation: not checked",
        "Yield at ",
        "Material: aluminium 6061-T6",
    ];
    for (i, want) in starts.iter().enumerate() {
        assert!(
            lines[i].starts_with(want),
            "line {} of the answer is '{}', not '{want}...'",
            i + 1,
            lines[i]
        );
    }
    assert!(t.contains("NOTES:") && t.contains("Experimental feature."), "{t}");
    assert_eq!(
        t.matches("Experimental feature.").count(),
        1,
        "the warning is there once"
    );
    let named = t
        .lines()
        .find(|l| l.starts_with("REPORT: "))
        .expect("the line REPORT");
    assert!(named.ends_with("zprava.pdf"), "{named}");
    let path = dir.join("zprava.pdf");
    check_pdf(&path);
    if let Some(text) = text_of(&path) {
        println!("{}", text.lines().take(48).collect::<Vec<_>>().join("\n"));
        let wants = [
            cz("Strength analysis report", &[]),
            "bracket.rolidium".to_string(),
            cz("Setup", &[]),
            "aluminium 6061-T6".to_string(),
            cz("face {}: it does not move", &["1"]),
            cz(
                "force {} on face {}, direction ({}, {}, {})",
                &["100 N", "8", "1", "0", "0"],
            ),
            cz("The part holds", &[]),
            cz("Safety against yield", &[]),
            cz("Largest stress that is believed", &[]),
            cz("Largest movement", &[]),
            cz("Accuracy of the calculation", &[]),
            cz("Load at yield and at break", &[]),
            cz("Meshes calculated", &[]),
            cz("Places where the stress is not believed", &[]),
        ];
        for want in &wants {
            assert!(text.contains(want.as_str()), "the report says '{want}'");
        }
        // one page, or two (the pictures get smaller rather than leave a last page of a few lines)
        assert!(
            ["1", "2"]
                .iter()
                .any(|n| text.contains(&cz("page {} of {}", &["1", n]))),
            "the report says on which page of how many"
        );
        // the order of the summary
        let order = [
            cz("The part holds", &[]),
            cz("Safety against yield", &[]),
            cz("Largest stress that is believed", &[]),
            cz("Largest movement", &[]),
            cz("Accuracy of the calculation", &[]),
            cz("Load at yield and at break", &[]),
        ];
        let mut from = 0;
        for w in &order {
            let at = text[from..]
                .find(w.as_str())
                .unwrap_or_else(|| panic!("'{w}' comes after the row before it"));
            from += at + w.len();
        }
    } else {
        println!("pdftotext is not on this machine: the text of the PDF was not read");
    }

    // Markdown, with its pictures next to it
    let mut md = setup.clone();
    md["report"] = json!("zprava.md");
    let (t, e) = call(&mut s, "analyze", md);
    assert!(!e, "{t}");
    let text = std::fs::read_to_string(dir.join("zprava.md")).unwrap();
    let wants = [
        format!("# {}", cz("Strength analysis report", &[])),
        format!("## {}", cz("Setup", &[])),
        format!("## {}", cz("Result", &[])),
        format!("**{}.**", cz("The part holds", &[])),
        format!("| {} |", cz("Safety against yield", &[])),
        "![".to_string(),
        "(zprava-1.png)".to_string(),
        "(zprava-2.png)".to_string(),
        format!("## {}", cz("Meshes calculated", &[])),
    ];
    for want in &wants {
        assert!(
            text.contains(want.as_str()),
            "the Markdown says '{want}':\n{text}"
        );
    }
    // every number of the setup, the result and the tables has the decimal comma of the language (R4-2; the head has the version and the date, the pictures have file names)
    let numbers = &text[text.find(&format!("## {}", cz("Setup", &[]))).unwrap()..];
    let points: Vec<&str> = numbers
        .lines()
        .filter(|l| has_point(l) && !l.contains("Rolidium"))
        .collect();
    assert!(points.is_empty(), "numbers with a decimal point: {points:#?}");
    let table = numbers.split(&cz("Meshes calculated", &[])).nth(1).unwrap();
    assert!(table.contains("| 3,0 |") || table.contains("| 3 |"), "{table}");
    for k in 1..=2 {
        let png = std::fs::read(dir.join(format!("zprava-{k}.png"))).unwrap();
        assert!(png.starts_with(&[0x89, b'P', b'N', b'G']) && png.len() > 5000);
    }
}

#[test]
fn the_report_of_the_verification_case_b05_is_written_from_the_setup_of_the_file() {
    czech();
    let dir = work_dir("b05");
    std::fs::copy(
        repo().join("examples/verification/B-05-cantilever-bar-F.rolidium"),
        dir.join("B-05.rolidium"),
    )
    .unwrap();
    let mut s = Server::new(Some(&dir), Duration::from_secs(900)).unwrap();
    let (t, e) = call(&mut s, "open_document", json!({"path": "B-05.rolidium"}));
    assert!(!e, "{t}");
    // no material and no faces: the setup that is saved in the file, with the check of the settling
    let (t, e) = call(&mut s, "analyze", json!({"report": "B-05.pdf", "image": false}));
    assert!(!e, "{t}");
    let path = dir.join("B-05.pdf");
    check_pdf(&path);
    if let Some(text) = text_of(&path) {
        println!("{}", text.lines().take(60).collect::<Vec<_>>().join("\n"));
        let wants = [
            "B-05.rolidium".to_string(),
            "steel S235".to_string(),
            cz(
                "force {} on face {}, direction ({}, {}, {})",
                &["200 N", "1", "0", "0", "1"],
            ),
            cz("Largest movement", &[]),
            "1,28".to_string(),
            cz("Meshes calculated", &[]),
        ];
        for want in &wants {
            assert!(text.contains(want.as_str()), "the report says '{want}'");
        }
    }
    // the first page as a picture, for the eye (kept in target/verification)
    let out = repo().join("target/verification");
    let _ = std::fs::create_dir_all(&out);
    let _ = std::fs::copy(&path, out.join("report-B-05.pdf"));
}

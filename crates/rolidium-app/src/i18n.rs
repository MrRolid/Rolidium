// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Translations. English is built in: the English text itself is the key, so a missing
//! translation simply shows the English text. Other languages are plain text files (one per
//! language) that can be edited without compiling:
//!
//! ```text
//! # comment
//! @name = Language name shown in Settings
//! English text => Translated text
//! Text with a value: {} mm => Translation with the value: {} mm
//! ```
//!
//! `\n` stands for a line break. A `{}` in the English text matches any value, so messages that
//! contain numbers can be translated as a whole (the values are copied over in order).
//! Files are looked for in `~/.config/rolidium/lang/`, then in `lang/` next to the program, and
//! the file shipped with the program is built in as a fallback; later sources override earlier.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{OnceLock, RwLock};

#[derive(Default, Clone, Debug)]
pub struct Catalog {
    pub name: String,
    exact: HashMap<String, String>,
    patterns: Vec<(Vec<String>, String)>,
    /// The counted texts: the English text with `{}` for the count and its forms (one after the other, separated by " | "). They are not patterns: "{} faces" must not turn
    /// every message that ends with " faces" into a count.
    counted: HashMap<String, String>,
    /// The language writes a decimal comma: the numbers among the values of a message are written with it (R3-6, [`number_in`]).
    comma: bool,
}

fn unescape(s: &str) -> String {
    s.replace("\\n", "\n")
}

impl Catalog {
    pub fn parse(text: &str) -> Catalog {
        let mut c = Catalog::default();
        c.merge(text);
        c
    }

    /// The catalogue of the language `code` (its decimal mark included) from the text of its file.
    pub fn for_language(code: &str, text: &str) -> Catalog {
        let mut c = Catalog::parse(text);
        c.comma = decimal_comma(code);
        c
    }

    /// Adds the entries of a language file; existing entries are replaced.
    pub fn merge(&mut self, text: &str) {
        for line in text.lines() {
            let line = line.trim_end_matches('\r');
            if line.trim().is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(rest) = line.strip_prefix('@') {
                if let Some((k, v)) = rest.split_once('=') {
                    if k.trim() == "name" {
                        self.name = v.trim().to_string();
                    }
                }
                continue;
            }
            let Some((k, v)) = line.split_once(" => ") else {
                continue;
            };
            let (k, v) = (unescape(k.trim()), unescape(v.trim()));
            if v.is_empty() {
                continue;
            }
            if k.contains("{}") && v.contains(" | ") {
                self.counted.insert(k, v);
            } else if k.contains("{}") {
                let parts: Vec<String> = k.split("{}").map(str::to_string).collect();
                self.patterns.retain(|(p, _)| *p != parts);
                self.patterns.push((parts, v));
            } else {
                self.exact.insert(k, v);
            }
        }
    }

    #[cfg(test)]
    pub fn has(&self, key: &str) -> bool {
        self.exact.contains_key(key)
            || self.counted.contains_key(key)
            || self.patterns.iter().any(|(p, _)| p.join("{}") == key)
    }

    pub fn translate(&self, text: &str) -> String {
        self.translate_depth(text, 0)
    }

    /// The translation of a message; a text with the values of a pattern translates the values too (a message that has another message inside it), and the name of
    /// the native operation that the kernel puts before its message ("fillet: ...") is left out when the rest is known.
    fn translate_depth(&self, text: &str, depth: u32) -> String {
        if let Some(t) = self.exact.get(text) {
            return t.clone();
        }
        if depth > 4 {
            return text.to_string();
        }
        // the pattern with the most fixed text wins: "{}: {} mm" also fits "Deviation from the original: largest 1 mm, mean 2 mm", and the pattern made for that message must not lose to it
        let mut best: Option<(usize, Vec<String>, &String)> = None;
        for (parts, out) in &self.patterns {
            let fixed: usize = parts.iter().map(|p| p.len()).sum();
            if best.as_ref().is_some_and(|b| b.0 >= fixed) {
                continue;
            }
            if let Some(vals) = match_pattern(parts, text) {
                best = Some((fixed, vals, out));
            }
        }
        if let Some((_, vals, out)) = best {
            // a value that is a number (or a point, a size) takes the decimal mark of the language, a value that is a message is translated (R3-6)
            let mut it = vals.into_iter().map(|v| {
                let t = self.translate_depth(&v, depth + 1);
                if self.comma && t == v {
                    with_comma(&t)
                } else {
                    t
                }
            });
            let mut res = String::new();
            for (i, piece) in out.split("{}").enumerate() {
                if i > 0 {
                    res.push_str(&it.next().unwrap_or_default());
                }
                res.push_str(piece);
            }
            return res;
        }
        // "fillet: fillet failed (...)": the name of the native call and a colon in front of a message that is known
        if let Some((head, rest)) = text.split_once(": ") {
            if !head.is_empty()
                && head
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
            {
                let t = self.translate_depth(rest, depth + 1);
                if t != rest {
                    return t;
                }
            }
        }
        text.to_string()
    }
}

/// Splits `text` along the literal `parts` of a pattern; the pieces between them are the values.
fn match_pattern(parts: &[String], text: &str) -> Option<Vec<String>> {
    let first = parts.first()?;
    let mut rest = text.strip_prefix(first.as_str())?;
    let mut vals = Vec::new();
    for (i, lit) in parts.iter().enumerate().skip(1) {
        let last = i + 1 == parts.len();
        if last {
            let v = rest.strip_suffix(lit.as_str())?;
            vals.push(v.to_string());
            rest = "";
        } else {
            let at = if lit.is_empty() {
                rest.len()
            } else {
                rest.find(lit.as_str())?
            };
            vals.push(rest[..at].to_string());
            rest = &rest[at + lit.len()..];
        }
    }
    rest.is_empty().then_some(vals)
}

struct State {
    code: String,
    catalog: Catalog,
}

fn state() -> &'static RwLock<State> {
    static S: OnceLock<RwLock<State>> = OnceLock::new();
    S.get_or_init(|| {
        RwLock::new(State {
            code: "en".into(),
            catalog: Catalog::default(),
        })
    })
}

/// Translates a built-in English text (or a message that matches a `{}` pattern).
pub fn tr(text: &str) -> String {
    let s = state().read().unwrap_or_else(|e| e.into_inner());
    if s.code == "en" {
        return text.to_string();
    }
    s.catalog.translate(text)
}

/// Translates a message that may be several sentences joined by "; " (a notice of an operation with several things to say): the whole text when it is known,
/// else each sentence by itself.
pub fn tr_joined(text: &str) -> String {
    let whole = tr(text);
    if whole != text || !text.contains("; ") {
        return whole;
    }
    text.split("; ").map(tr).collect::<Vec<_>>().join("; ")
}

/// Translates `text` and fills its `{}` placeholders with `args`, in order; a value that is a number is written with the decimal mark of the language (R3-6:
/// every message of the window, not only those of the analysis, R3-1).
pub fn trf(text: &str, args: &[String]) -> String {
    let args: Vec<String> = args.iter().map(|a| local_number(a)).collect();
    let t = tr(text);
    let mut out = String::new();
    let mut it = args.iter();
    for (i, piece) in t.split("{}").enumerate() {
        if i > 0 {
            out.push_str(it.next().map_or("", |s| s.as_str()));
        }
        out.push_str(piece);
    }
    out
}

/// Whether the language `code` writes a decimal comma ("10,1 GB").
fn decimal_comma(code: &str) -> bool {
    matches!(code, "cs" | "sk" | "de" | "es" | "fr")
}

/// Whether `w` is a number as the program writes it: digits with at most one decimal point, a sign, an exponent ("0.8", "-3.379", "1.5e-4", "12").
fn is_number(w: &str) -> bool {
    !w.is_empty()
        && w.chars().any(|c| c.is_ascii_digit())
        && w.chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '.' | '-' | '+' | 'e' | 'E'))
        && w.matches('.').count() <= 1
        && w.parse::<f64>().is_ok()
}

/// A value of a message with the decimal mark of `code` (R3-1, R3-6): "10.1 GB" is "10,1 GB" in Czech. A value is changed only when it is made of numbers and
/// words without digits: a number alone or with a unit ("0.8", "10.1 GB", "-3.379 mm3", "1.5e-4 mm"), a size ("2.5 x 3.0 mm"), or a point in brackets, which
/// is then written with semicolons ("(1.5, 2.0)" is "(1,5; 2,0)"). A name with a number ("Box 2.5"), a version ("0.5.0") or a list stays as it is.
fn number_in(code: &str, value: &str) -> String {
    if decimal_comma(code) {
        with_comma(value)
    } else {
        value.to_string()
    }
}

/// [`number_in`] for a language with a decimal comma.
fn with_comma(value: &str) -> String {
    if !value.contains('.') {
        return value.to_string();
    }
    // a point: "(1.5, 2.0, 3.0)", maybe with a unit after it
    if let Some(inner) = value.strip_prefix('(') {
        if let Some((inside, after)) = inner.split_once(')') {
            let parts: Vec<&str> = inside.split(", ").collect();
            if parts.len() >= 2
                && parts.iter().all(|p| is_number(p))
                && !after.chars().any(|c| c.is_ascii_digit())
            {
                let parts: Vec<String> = parts.iter().map(|p| p.replace('.', ",")).collect();
                return format!("({}){after}", parts.join("; "));
            }
        }
        return value.to_string();
    }
    // numbers (a unit may be written to them: "12.5°", "30 %") and words that do not start with a digit ("mm3", "x", "GB"), a number first ("2.5 x 3.0 mm",
    // "-3.379 mm3"); a word that starts with a digit and is not a number ("2b", "0.5.0") leaves the value alone
    let number = |w: &str| -> Option<(String, String)> {
        let cut = w
            .char_indices()
            .rev()
            .take_while(|(_, c)| !c.is_ascii_alphanumeric() && !matches!(c, '.' | ',' | ';'))
            .last()
            .map_or(w.len(), |(i, _)| i);
        let (n, unit) = w.split_at(cut);
        is_number(n).then(|| (n.replace('.', ","), unit.to_string()))
    };
    let words: Vec<&str> = value.split(' ').collect();
    if number(words[0]).is_none() {
        return value.to_string();
    }
    let mut out = Vec::new();
    for w in &words {
        match number(w) {
            Some((n, unit)) => out.push(format!("{n}{unit}")),
            None if w.starts_with(|c: char| c.is_ascii_digit() || c == '.' || c == '-') => {
                return value.to_string()
            }
            None => out.push(w.to_string()),
        }
    }
    out.join(" ")
}

/// `number_in` for the language of the program: the one way a number gets into a text of the window (R3-6).
pub fn local_number(value: &str) -> String {
    let code = state().read().unwrap_or_else(|e| e.into_inner()).code.clone();
    number_in(&code, value)
}

/// A number with `places` decimals for a text of the window, in the decimal mark of its language ([`local_number`]).
pub fn num(v: f64, places: usize) -> String {
    local_number(&format!("{v:.places$}"))
}

/// A point of three numbers for a text of the window: "(1.5, 2.0, 3.0)", in Czech "(1,5; 2,0; 3,0)".
pub fn point(p: [f64; 3], places: usize) -> String {
    local_number(&format!(
        "({:.places$}, {:.places$}, {:.places$})",
        p[0], p[1], p[2]
    ))
}

/// The word `english` of the name of a new body ("Cylinder", "Extrusion", "Body") in the language of the program (R3-1; `rolidium_doc::set_name_words`). The key is
/// "New body name: <word>", because the same English word is a kind of a face elsewhere (the adjective of a cylindrical face); without a translation the word stays English.
pub fn body_name_word(english: &str) -> String {
    let key = format!("{NEW_BODY_NAME}{english}");
    let t = tr(&key);
    if t == key {
        english.to_string()
    } else {
        t
    }
}

const NEW_BODY_NAME: &str = "New body name: ";

/// Which form of a counted noun a language uses for the number `n` (0 is the first form). The forms of a text are written in the language file one after the other, separated by " | ":
/// English, German and Spanish have two (one, other), French two (0 and 1, other), Czech three (1, 2 to 4, 0 and 5 or more), Japanese one (written twice, so that the text is a counted text like the others).
pub fn plural_form(code: &str, n: usize) -> usize {
    match code {
        "ja" => 0,
        "cs" | "sk" => match n {
            1 => 0,
            2..=4 => 1,
            _ => 2,
        },
        "fr" => usize::from(n > 1),
        _ => usize::from(n != 1),
    }
}

/// A counted message in the form its language needs: `plural` is the English text with `{}` for the count (it is the key of the language file, where the forms follow one another
/// separated by " | "), `singular` the English text for exactly one. "{} overlaps" gives three different forms for 1, for 2 to 4 and for 5 or more in Czech.
pub fn trn(plural: &str, singular: &str, n: usize) -> String {
    let s = state().read().unwrap_or_else(|e| e.into_inner());
    count_text(&s.catalog, &s.code, plural, singular, n)
}

fn count_text(catalog: &Catalog, code: &str, plural: &str, singular: &str, n: usize) -> String {
    let translated = (code != "en")
        .then(|| {
            catalog
                .counted
                .get(plural)
                .cloned()
                .or_else(|| catalog.exact.get(plural).cloned())
        })
        .flatten();
    let text = match translated {
        Some(t) => {
            let forms: Vec<&str> = t.split(" | ").collect();
            forms[plural_form(code, n).min(forms.len() - 1)].to_string()
        }
        None => (if n == 1 { singular } else { plural }).to_string(),
    };
    text.replacen("{}", &n.to_string(), 1)
}

#[cfg(test)]
pub fn current_language() -> String {
    state().read().unwrap_or_else(|e| e.into_inner()).code.clone()
}

const EMBEDDED: &[(&str, &str)] = &[
    ("cs", include_str!("../../../assets/lang/cs.txt")),
    ("de", include_str!("../../../assets/lang/de.txt")),
    ("es", include_str!("../../../assets/lang/es.txt")),
    ("fr", include_str!("../../../assets/lang/fr.txt")),
    ("ja", include_str!("../../../assets/lang/ja.txt")),
];

fn lang_dirs() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Some(exe) = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("lang")))
    {
        v.push(exe);
    }
    if let Some(b) = crate::dirs::config_base() {
        v.push(b.join("rolidium").join("lang"));
    }
    if let Some(d) = std::env::var_os("ROLIDIUM_LANG_DIR") {
        v.push(PathBuf::from(d));
    }
    v
}

/// Loads a language: built-in file first, then files next to the program, then the user's own.
pub fn load(code: &str) -> Option<Catalog> {
    let mut cat: Option<Catalog> = None;
    if let Some((_, text)) = EMBEDDED.iter().find(|(c, _)| *c == code) {
        cat = Some(Catalog::for_language(code, text));
    }
    for d in lang_dirs() {
        if let Ok(text) = std::fs::read_to_string(d.join(format!("{code}.txt"))) {
            cat.get_or_insert_with(|| Catalog::for_language(code, ""))
                .merge(&text);
        }
    }
    cat
}

/// All languages that can be chosen: `(code, name)`, English first.
pub fn available() -> Vec<(String, String)> {
    let mut codes: Vec<String> = EMBEDDED.iter().map(|(c, _)| c.to_string()).collect();
    for d in lang_dirs() {
        if let Ok(rd) = std::fs::read_dir(d) {
            for e in rd.flatten() {
                let p = e.path();
                if p.extension().is_some_and(|x| x == "txt") {
                    if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                        if !codes.iter().any(|c| c == stem) && stem != "en" {
                            codes.push(stem.to_string());
                        }
                    }
                }
            }
        }
    }
    codes.sort();
    let mut out = vec![("en".to_string(), "English".to_string())];
    for c in codes {
        if let Some(cat) = load(&c) {
            let name = if cat.name.is_empty() {
                c.clone()
            } else {
                cat.name.clone()
            };
            out.push((c, name));
        }
    }
    out
}

/// The two-letter language code of a locale name such as `cs_CZ.UTF-8`, `cs-CZ` or `ja`.
pub fn language_of(locale: &str) -> Option<String> {
    let code: String = locale
        .chars()
        .take_while(|c| c.is_ascii_alphabetic())
        .collect::<String>()
        .to_lowercase();
    (!code.is_empty() && code != "c" && code != "posix").then_some(code)
}

/// Language of the system: the environment (`LC_ALL`, `LC_MESSAGES`, `LANG`), else the system locale (Windows, macOS),
/// else English.
pub fn system_language() -> String {
    for var in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(v) = std::env::var(var) {
            let code: String = v
                .chars()
                .take_while(|c| c.is_ascii_alphabetic())
                .collect::<String>()
                .to_lowercase();
            if !code.is_empty() && code != "c" && code != "posix" {
                return code;
            }
        }
    }
    sys_locale::get_locale()
        .and_then(|l| language_of(&l))
        .unwrap_or_else(|| "en".into())
}

/// Switches the language at once. An empty `setting` follows the system; an unknown language
/// falls back to English.
pub fn set_language(setting: &str) {
    let code = if setting.is_empty() {
        system_language()
    } else {
        setting.to_string()
    };
    let (code, catalog) = match load(&code) {
        Some(c) if code != "en" => (code, c),
        _ => ("en".to_string(), Catalog::default()),
    };
    *state().write().unwrap_or_else(|e| e.into_inner()) = State { code, catalog };
}

/// Parses a number typed by the user; both `.` and `,` are accepted as the decimal mark.
pub fn parse_num(s: &str) -> Option<f64> {
    let v: f64 = s.trim().replace(',', ".").parse().ok()?;
    v.is_finite().then_some(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_and_pattern_translation() {
        let c = Catalog::parse(
            "@name = Test\nPull => Tah\nPull {} mm done => Tah {} mm hotov\nLine\\nbreak => A\\nB\n",
        );
        assert_eq!(c.name, "Test");
        assert_eq!(c.translate("Pull"), "Tah");
        assert_eq!(c.translate("Pull +5.00 mm done"), "Tah +5.00 mm hotov");
        assert_eq!(
            c.translate("Unknown text"),
            "Unknown text",
            "missing text stays English"
        );
        assert_eq!(c.translate("Line\nbreak"), "A\nB");
    }

    #[test]
    fn patterns_with_several_values() {
        let c = Catalog::parse("The {} of {} mm does not fit => {} {} mm nesedi\n");
        assert_eq!(
            c.translate("The radius of 5 mm does not fit"),
            "radius 5 mm nesedi"
        );
        assert_eq!(
            c.translate("The radius of 5 does not fit"),
            "The radius of 5 does not fit"
        );
    }

    #[test]
    fn numbers_accept_point_and_comma() {
        assert_eq!(parse_num("12.5"), Some(12.5));
        assert_eq!(parse_num(" 12,5 "), Some(12.5));
        assert_eq!(parse_num("-3,25"), Some(-3.25));
        assert_eq!(parse_num("abc"), None);
        assert_eq!(parse_num("NaN"), None);
        assert_eq!(parse_num("inf"), None);
    }

    /// A message of the kernel that another message wraps, with the name of the native call in front, is translated as a whole.
    #[test]
    fn composed_messages_of_the_kernel_are_translated_inside_out() {
        // (the catalogue itself, not the language of the program: tests run side by side)
        let cs = Catalog::parse(include_str!("../../../assets/lang/cs.txt"));
        let join = |t: &str| -> String {
            let whole = cs.translate(t);
            if whole != t || !t.contains("; ") {
                whole
            } else {
                t.split("; ")
                    .map(|p| cs.translate(p))
                    .collect::<Vec<_>>()
                    .join("; ")
            }
        };
        let t = join("The inner edges could not be rounded: fillet: fillet failed (radius too large for the selected edges?)");
        assert!(
            t.starts_with("Vnit") && t.contains("zaoblen") && !t.contains("fillet"),
            "{t}"
        );
        let t = join("The outer edges could not be rounded: fillet: fillet: the kernel crashed with SIGSEGV (a bad memory access or a stack overflow)");
        assert!(t.contains("SIGSEGV") && !t.contains("kernel crashed"), "{t}");
        let t = join("The outer edges could not be rounded: The operation produced an invalid solid, so it was not applied");
        assert!(t.starts_with("Vn") && !t.contains("produced"), "{t}");
    }

    #[test]
    fn language_switch_without_restart() {
        // Uses a private directory so the test does not depend on installed files.
        let dir = std::env::temp_dir().join(format!("rolidium-lang-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("xx.txt"), "@name = Xx\nPull => Zieh\n").unwrap();
        std::env::set_var("ROLIDIUM_LANG_DIR", &dir);
        set_language("xx");
        assert_eq!(tr("Pull"), "Zieh");
        assert_eq!(tr("Select"), "Select");
        assert!(available().iter().any(|(c, n)| c == "xx" && n == "Xx"));
        set_language("en");
        assert_eq!(tr("Pull"), "Pull");
        set_language("nonexistent");
        assert_eq!(current_language(), "en");
    }
}

#[cfg(test)]
pub(crate) mod coverage {
    use super::*;
    use std::path::{Path, PathBuf};

    fn root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    /// `{size}` / `{distance:.1}` (a value named inside the text) becomes `{}`: that is how the message is translated.
    fn inline_values(s: &str) -> String {
        let mut out = String::new();
        let mut rest = s;
        while let Some(i) = rest.find('{') {
            out.push_str(&rest[..i]);
            let after = &rest[i + 1..];
            match after.find('}') {
                Some(j)
                    if after[..j].chars().all(|c| {
                        c.is_ascii_alphanumeric() || c == '_' || c == ':' || c == '.' || c == '+'
                    }) && !after[..j].is_empty() =>
                {
                    out.push_str("{}");
                    rest = &after[j + 1..];
                }
                _ => {
                    out.push('{');
                    rest = after;
                }
            }
        }
        out.push_str(rest);
        out
    }

    /// Texts handed to `tr`/`trf`/`set_status`/`Invalid` as string literals, found in the sources.
    fn scan(text: &str, out: &mut Vec<String>) {
        let text = text.split("#[cfg(test)]").next().unwrap_or(text);
        let bytes = text.as_bytes();
        for name in [
            "tr",
            "trf",
            "trn",
            "set_status",
            "set_status_quiet",
            "Invalid",
            "fail",
            "notes.push",
            "warnings.push",
            // messages that are put together from parts (a reason from the kernel inside a message of the document, a text with the numbers of a result)
            "Err",
            "Native",
            "failure = ",
            "reason = ",
            "reason: ",
            "why = ",
            "problem = ",
        ] {
            let pat = if name.ends_with(' ') || name.ends_with(':') {
                name.to_string()
            } else {
                format!("{name}(")
            };
            let mut from = 0;
            while let Some(i) = text[from..].find(&pat) {
                let at = from + i;
                from = at + pat.len();
                if at > 0 && (bytes[at - 1].is_ascii_alphanumeric() || bytes[at - 1] == b'_') {
                    continue;
                }
                let rest = text[from..].trim_start();
                // `Invalid(format!("... {size} ..."))`: the message with its values in the place of the names
                let rest = rest.strip_prefix("format!(").map_or(rest, str::trim_start);
                if let Some(lit) = rest.strip_prefix('"') {
                    let mut s = String::new();
                    let mut chars = lit.chars();
                    while let Some(c) = chars.next() {
                        match c {
                            '\\' => match chars.next() {
                                Some('n') => s.push('\n'),
                                Some(o) => s.push(o),
                                None => break,
                            },
                            '"' => break,
                            c => s.push(c),
                        }
                    }
                    out.push(inline_values(&s));
                }
            }
        }
        // The names of the steps of Undo and Redo, and the texts that say a command was done: `self.done(st, "Colour")`, `label = if .. { "Close hole" } else { "Remove pin" };`,
        // `Some((Command::.., "Hidden"))` and `run_doc_command(cmd, "Renamed")`.
        let literals_in = |span: &str, out: &mut Vec<String>| {
            let mut chars = span.chars();
            while let Some(c) = chars.next() {
                if c != '"' {
                    continue;
                }
                let mut s = String::new();
                while let Some(c) = chars.next() {
                    match c {
                        '\\' => {
                            if let Some(o) = chars.next() {
                                s.push(o);
                            }
                        }
                        '"' => break,
                        c => s.push(c),
                    }
                }
                if s.chars().next().is_some_and(|c| c.is_uppercase()) {
                    out.push(inline_values(&s));
                }
            }
        };
        for (pat, end) in [
            ("done(st, ", ")"),
            ("done(state, ", ")"),
            ("label = ", ";"),
            ("run_doc_command(", ";"),
            ("Some((Command::", ";"),
            ("Some((c, ", ";"),
            ("Some((cmd, ", ";"),
        ] {
            let mut from = 0;
            while let Some(i) = text[from..].find(pat) {
                let at = from + i + pat.len();
                from = at;
                let stop = text[at..].find(end).map_or(text.len(), |j| at + j);
                // a statement may be longer than its first line, but a text is not searched beyond 600 characters
                let span = &text[at..stop.min(at + 600)];
                literals_in(span, out);
            }
        }
        // `#[error("...")]` messages without values
        let mut from = 0;
        while let Some(i) = text[from..].find("#[error(\"") {
            let start = from + i + 9;
            from = start;
            if let Some(end) = text[start..].find("\")]") {
                let m = &text[start..start + end];
                if !m.contains('{') {
                    out.push(m.to_string());
                }
            }
        }
    }

    /// `format!` texts that are lines of the log, of the journal of the kernel or of a report for the developers, not messages for the person.
    const NOT_MESSAGES: &[&str] = &[
        // the mesh of the estimate that a slow operation is compared with: without it the operation is calculated in another way (R4-1)
        "a face could not be meshed",
        "no mesh",
        // R3-7: only in the log (why there is no helper process of the kernel)
        "the greeting of the process cannot be read",
        "the helper process was lost during a call: {}; the operation ends and is not made again",
        "the process cannot be started ({})",
        "the process did not greet within {} s",
        "there is no helper process in this run, everything is calculated in this process: {}",
        // R4-2: the shell that is refused because its wall is not there
        "the volume says {} of the body is left, its places say {}",
        "{} of {} places in the wall are empty",
        "distance {} edges {} on {} faces",
        "face {} distance {} on {} faces",
        "face {} to {} on {} faces",
        "radius {} edges {} on {} faces",
        "size {} chamfer {} faces {} on {} faces",
        "thickness {} {} open faces {} round corners {} on {} faces ({})",
        "planes {}, cylinders {}, cones {}, spheres {}, tori {}, other {}",
        "the report is larger than 2 MB",
        "the test process ended while this adapter was being used",
    ];

    /// The literals of `format!("...")` that read as a sentence (four words or more).
    fn scan_formats(text: &str, out: &mut Vec<String>) {
        let text = text.split("#[cfg(test)]").next().unwrap_or(text);
        let mut from = 0;
        while let Some(i) = text[from..].find("format!(") {
            let at = from + i + 8;
            from = at;
            let rest = text[at..].trim_start();
            let Some(lit) = rest.strip_prefix('"') else {
                continue;
            };
            let mut s = String::new();
            let mut chars = lit.chars();
            while let Some(c) = chars.next() {
                match c {
                    '\\' => match chars.next() {
                        Some('n') => s.push('\n'),
                        Some(o) => s.push(o),
                        None => break,
                    },
                    '"' => break,
                    c => s.push(c),
                }
            }
            let s = inline_values(&s);
            let words = s
                .split_whitespace()
                .filter(|w| w.chars().any(|c| c.is_alphabetic()))
                .count();
            if words >= 4
                && !s.contains("{:?}")
                && !s.contains(":?}")
                && !s.contains('\n')
                && s.chars().next().is_some_and(|c| c.is_alphabetic() || c == '{')
                && !NOT_MESSAGES.contains(&s.as_str())
            {
                out.push(s);
            }
        }
    }

    fn rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                rs_files(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs") {
                out.push(p);
            }
        }
    }

    /// Texts that reach the screen through tables or `format!`, so the scan cannot see them.
    const EXTRA: &[&str] = &[
        // R3-4: a cut that left only pieces of no volume
        rolidium_doc::threadcut::NOTHING_TO_REMOVE_DROPPED,
        // R3-6: a cut that left the body in one piece but only touches it
        rolidium_doc::threadcut::NOTHING_TO_REMOVE_TOUCHES,
        // the plain texts of a cut that removed nothing, given to `threadcut::nothing_text`
        "There is nothing to remove here: the region does not overlap the body",
        "There is nothing to remove here: the shape does not overlap any body",
        // R3-1: the rows of the list of the meshes calculated
        rolidium_cli::analyze::MESH_ROW,
        rolidium_cli::analyze::MESH_ROW_FINER,
        // D179: the refusals of a strength calculation (rolidium_fea::refusal: constants given to `trf` by the panel) and the movements that nothing stops
        rolidium_fea::refusal::MEMORY,
        rolidium_fea::refusal::LATTICE_MEMORY,
        rolidium_fea::refusal::FACTOR_MEMORY,
        rolidium_fea::refusal::PARTS,
        rolidium_fea::refusal::RIGID,
        rolidium_fea::refusal::NUMERIC,
        rolidium_fea::refusal::STOPPED,
        rolidium_fea::refusal::MESH_FAILED,
        rolidium_fea::refusal::LATTICE_NOTE,
        "the movement along X", "the movement along Y", "the movement along Z", "the turn about X", "the turn about Y", "the turn about Z",
        // D178: the hints of the Pull (what a drag pulls), the snap labels and fields of the sketch, the sentences of a refusal of faces that nearly touch and of the
        // advice of a pin pulled to no length (joined by "; ")
        "Drag pulls the sketch region", "Drag pulls the sketch shape", "Drag pulls the face", "Drag changes the round", "Drag rounds the edge",
        "edge radius", "dx", "dy", "tangent", "aligned", "extension", "parallel", "perpendicular", "intersection", "quadrant", "symmetric", "equal distance", "edge middle",
        "circle centre (3D)", "on edge (3D)", "vertex (3D)", "edge midpoint (3D)", "face vertex", "on face edge", "on curve", "endpoint", "midpoint", "center", "grid",
        "and {} more", "the operation was not made, because faces that nearly touch make the calculation unreliable",
        "'Align to the edge' moves the shapes onto the exact values and makes the operation",
        "The plane of the sketch nearly lies on a face of '{}'", "The plane of the sketch was moved onto the face",
        "The solid would have no length left, so nothing was changed",
        "a hole into another body is made by pulling a sketch region into it, or with Combine and its option Cut",
        "Nothing to align: no circle or arc lies less than 0.05 mm off a round face", "Nothing to align: no round face lies less than 0.05 mm off",
        "'{}' was aligned to the round faces of '{}'", "Align to the edges works in a sketch: press K to start one",
        // the fields of the move of shapes (D168): their names are passed to a helper
        "Turn about X",
        "Turn about Y",
        "A field does not hold a number",
        // the export of the field of a result: the titles of its file dialog and what its writer says
        "There is no result to export", "Export results", "Results (*.vtk, *.csv)", "This result has no field to export (only its numbers were kept): calculate again", "The field of a result is written as .csv (a row for every node) or as .vtk (an unstructured grid): give the name such an end",
        // the Shapes of the sketch: the labels of the kinds and the fields, the titles of the file dialog
        "Ellipse", "Superellipse", "Wing profile", "Profile from a file", "Half axis X", "Half axis Y", "Exponent", "Profile (four or five digits)", "Chord", "Points on a side", "Profile coordinates", "Coordinates (*.dat, *.txt, *.csv)", "Choose a file of coordinates", "No closed region there",
        "The wall of the body is thinner than two elements of {} mm at about {} % of the surface (the thinnest {} mm): bending is stiffer in the result than in the part, and the stress there is not to be trusted; ask for smaller elements", "The body can move as a whole or the system cannot be solved: the supports hold {} nodes of the mesh of {} (a fixed face holds the body in all directions; a face that only slides holds it in the directions that it takes away). If the held face is narrower than the elements of {} mm, ask for smaller elements",
        "There is only one body in the document: a shape pulled from a body is added to it; pull it as a New body to get a second one",
        "Mesh of {} mm", "Finer mesh, round {} of {} ({} places)",
        "About {} elements in the first mesh, up to {} with the finer ones, about {} in all, about {} of memory",
        "Experimental feature. The result is a rough guide and does not replace the judgment of an expert. Do not use it to design things whose failure could endanger health, life or property.",
        "Accuracy of the calculation: settled", "Accuracy of the calculation: not settled (the number still changes as the mesh gets finer)", "Accuracy of the calculation: not checked (no finer mesh was made to compare)",
        "Elastic range: the part returns to its original shape after the load is taken off", "Yield strength exceeded: the part is permanently deformed", "Ultimate strength exceeded: the part probably breaks",
        "Yield at {} times the load given ({}), break at {} times ({})", "Yield at {} times the load given, break at {} times",
        "Above the yield strength the calculation is linear (the material is taken as elastic): the numbers are only a guide",
        "Only one mesh was made", "No more rounds: the finer meshes agree", "No more rounds: the error of the stress is small everywhere",
        "The rounds ended: a finer mesh would have too many elements (more than 150 000)", "The rounds ended: a further refinement would not fit in the memory (needs about {} with 15 % added and 1 GB for the system, {} free); the result of the meshes made stays", "The rounds ended: the time for the check is used up",
        "The rounds ended: a finer mesh could not be made", "The rounds ended: the most that the check makes (three finer meshes) were made",
        "The size of the elements was chosen by the program: it takes the thin walls into account but is limited so that the calculation stays within minutes and within the memory (about 40 000 regular elements); a smaller size in the field of the size (the forecast under it says the time and the memory) resolves the walls",
        rolidium_cli::analyze::REFUSAL_PATTERN,
        // D181: the guard of the memory (the line of the memory, "Calculate anyway" and its warning, the note of a calculation larger than the machine) and the safety
        // across the layers that decides (the mark, the multiples, the row of the load)
        rolidium_cli::analyze::MEMORY_LINE,
        rolidium_fea::refusal::ANYWAY_WARNING,
        rolidium_fea::refusal::NEVER_NOTE,
        // R3-7: the helper process of the kernel, the guard of the memory, the copy before "Calculate anyway"
        rolidium_kernel::remote::HELPER_LOST,
        rolidium_fea::refusal::LOW_MEMORY,
        "“{}” cannot be read as a number: {} stays",
        "The calculation was stopped because the computer was running out of memory ({} MB free). The model is unchanged. Close other programs or use a simpler shape",
        "The rounds ended: the computer was running out of memory ({} free) and the calculation was stopped; the result of the meshes made stays",
        "Saving a copy of the unsaved work before the calculation…",
        "The calculation was not started: the copy of the unsaved work could not be written ({}). Save the document, or press “Calculate anyway” once more to calculate without the copy",
        rolidium_cli::verdict::MARK_SAFETY_ACROSS,
        rolidium_cli::verdict::MULTIPLES_ACROSS,
        rolidium_cli::verdict::MULTIPLES_ACROSS_NO_FORCE,
        rolidium_cli::summary::VALUE_LOAD_ACROSS,
        rolidium_cli::summary::VALUE_LOAD_ACROSS_NO_FORCE,
        "Limit load: yield safety {}; ultimate load ({} times): reserve factor {}",
        "Limit load: safety across the layers {}; ultimate load ({} times): reserve factor across the layers {}",
        "The strength analysis was not run: it would not fit in the free memory (see the panel Analysis)",
        "The strength analysis did not run to the end: the panel Analysis says why",
        "A face of the setup is no longer on the body (the body was changed there): {}. Mark the face again",
        "the end of a support", "the end of a load", "a sharp inner edge", "a force on an edge or at a point", "the real part is held by a surface that gives a little, not by an edge that does not move at all: spread the support over more of the face, or round the edge", "spread the load over a larger face, or round the edge where it ends", "the stress in a sharp inner corner is infinite in the theory and in the real part it is set by the radius of the corner: round it (a radius of a few tenths of the thickness)", "a force on a line or a point is infinite in the theory: give it a width (the size of the real contact) or put it on a face",
        "Pieces", "The material is not in the list", "Mark the faces that are held", "Mark the faces that are loaded", "The faces of the analysis must all belong to one body", "The inner edges could not be rounded: {}", "The outer edges could not be rounded: {}",
        "The inner edges could not be rounded with {} mm: the largest radius that works is about {} mm",
        "The outer edges could not be rounded with {} mm: the largest radius that works is about {} mm",
        "The inner edges were rounded with {} mm instead of {} mm (the most that fits)", "The outer edges were rounded with {} mm instead of {} mm (the most that fits)",
        "Only {} of the {} inner edges could be rounded with {} mm, the others stay sharp", "Only {} of the {} outer edges could be rounded with {} mm, the others stay sharp",
        "The inner edges could not be rounded with {} mm on {} of {} edges: a smaller radius or the option the most that fits makes the rest work",
        "The outer edges could not be rounded with {} mm on {} of {} edges: a smaller radius or the option the most that fits makes the rest work",
        "{} of {} edges got a smaller radius than {} mm (the most that fits)",
        "the flat faces do not close ({} edges belong to one face only; the part has details as small as the accuracy)",
        "two points of a face are the same point (edge {})", "an arc of a face could not be made (edge {}, kind {}, error {}, parameters {} {}, radius {})",
        "a flat face could not be made (face {})", "a face could not be made (face {})", "the faces could not be sewn together ({} edges stay open)",
        "The body '{}' is made by the link '{}', so this edit would break the link. Adding or removing material and moving or turning the body are allowed; for any other edit remove the link first (the command 'unlink' keeps the bodies as they are), or leave the body alone",
        "selected face number {} (of {})", "selected region number {}", "Open CASCADE error: {}", "unspecified failure", "unknown native error",
        "the kernel crashed with {}", "SIGSEGV (a bad memory access or a stack overflow)", "SIGBUS (a bad memory access)", "SIGFPE (an arithmetic fault)",
        "SIGILL (an illegal instruction)", "SIGABRT (the library aborted)",
        "The kernel crashed during the last operation, which was cancelled. Save your work and restart the program soon.",
        "Round size {} → {} mm", "Diameter {} → {} mm", "the round is gone", "the hole is closed", "the pin is gone",
        "Organic model, it stays a mesh", "The round next to the wall could not be kept at the new place, so the wall was moved without it",
        "The pull went away from the body, so it was cut the other way", "{} edges where two parts of the mesh touched were separated",
        "the mesh had {} separate pieces: a solid was made of each", "Checking the mesh", "Converting a piece of the mesh", "Looking for flat and round faces", "Looking for the largest radius that fits", "Looking for the largest chamfer that fits", "Looking for the largest wall that fits", "stopped after the time limit of this step",
            "the kernel is busy with a calculation",
            "This size does not fit these edges. The search for the largest one was stopped, because one try did not end within 30 seconds; try a smaller size", "the calculation ended unexpectedly (its process is gone)", "The shell did not end in the time it may take, so it was stopped; the model is unchanged. Try another wall thickness, or make the shell before the small details", "The round or chamfer did not end within 5 minutes, so it was stopped; the model is unchanged. Try another size, or round these edges before the cuts that interrupt them", "The result could not be checked in time (another way of calculating it did not finish within the time limit), so it was not applied; the model is unchanged. Try again when the computer is less busy",
        "Looking for flat faces and cylinders only", "Making the solid from the faces found", "Making the solid from flat faces and cylinders", "Making flat faces",
        "Making flat faces at a finer accuracy", "Making a face of every triangle",
        "Click the flat rectangular face the copies go into (Pick the face)",
        "Into a face needs a hole or a pin: click its round face first",
        "The hole would lie outside the body", "The pin would not touch the body", "The shift must be numbers",
        "Plane through the axis of the helix and the point", "Plane square to the curve", "Plane square to the axis of the helix",
        "Plane square to the edge", "Plane of the round edge", "Plane of the face", "Plane square to the face through its axis", "Plane square to the face through its axis, turned by 90 degrees", "Plane through the axis of the face and the point", "Plane tangent to the face", "Plane square to the axis of the face", "Plane parallel to XY", "Plane parallel to XZ", "Plane parallel to YZ", "Free plane",
        "Mirror the body itself", "The body is mirrored where it is.", "Keep the original", "The mirror image is a new body.",
        "Merge into one body", "The image is fused with the original into one symmetric body (the body must touch the plane).",
        "Live mirror", "The mirror image follows when you change the original. A merged body cannot be live: an edit of one half could not be carried to the other reliably.",
        "Click the body to repeat or mirror", "Click the body the pieces are added to or cut out of",
        "Select the bodies to group first", "Group made", "Group dissolved", "Moved", "The link was removed",
        "There is nothing to cut: the bodies do not overlap",
        "The result of the operation does not add up (its volume is impossible for these bodies), so nothing was changed. Try moving one body by a hundredth of a millimetre, or combine the bodies in another order",
        "Select", "Pull", "Sketch", "Line", "Rectangle", "Circle", "Plan view", "3D mode", "Edges", "Round",
        "Chamfer", "Edit", "Undo", "Redo", "View", "Top", "Front", "Right", "Isometric", "Fit all", "File",
        "Export STL", "Export STL or 3MF", "Settings", "Draft", "Standard", "Fine", "Custom", "Auto", "Add", "Cut", "Radius",
        "Distance", "Size", "Diameter", "Width", "Height", "Length", "Plane", "Cylinder", "Cone", "Sphere",
        "Torus", "Other", "quadrant", "on curve", "endpoint", "midpoint", "center", "face vertex", "on face edge", "grid",
        "Pull {} mm done", "Exported {} ({} triangles)", "Top view", "Front view", "Right view",
        "Measuring needs a body, a curve or a sketch", "Cylindrical face of {}", "Face of {}", "Distance", "Δ X", "Δ Y", "Δ Z", "Distance of the parallel faces", "Distance of the axes", "Angle", "Custom", "Mass", "Material changed", "The body no longer exists", "steel", "aluminium", "brass", "copper", "PLA", "PETG", "ABS", "Cancel", "Isometric view", "Edges ({})", "Pin", "Hole", "Hidden", "Shown", "Show", "Merge", "Intersect", "New body", "Ruled", "Smooth", "Name", "Modified", "Face", "Volume", "Surface area", "Size X", "Size Y", "Size Z", "Total area", "Area", "Diameter", "Radius", "Total length", "Length", "Choose the Line tool first", "Sweep needs a profile (a sketch region or a flat face) and a path", "The profile does not lie at the start of the path; the sweep was made anyway", "The profile is not perpendicular to the path where it starts; the sweep was made anyway", "Helix", "3D line", "Sweep", "Start a sketch first", "Nothing to pull yet: draw a sketch or open a model", "There is no body to move", "Combine needs at least two bodies", "Loft needs at least two profiles: sketch regions or flat faces", "Select an edge first", "There is nothing to undo", "There is nothing to redo", "There is nothing to export", "Wait until the running operation finishes", "More", "Light", "Dark", "Follow the system", "New", "The round could not be made cleanly, so the model was not changed. Try a smaller size or select the whole edge loop.", "The chamfer could not be made cleanly, so the model was not changed. Try a smaller size or select the whole edge loop.", "Distance of the sketch plane from where it started; positive is along its normal", "Not available while a shape is being drawn: finish it first", "Rolidium documents (*.rolidium)", "STEP files (*.step, *.stp)", "STL files (*.stl)", "You do not have permission to open this folder.", "This folder does not exist. A disk may have been removed.", "This is not a folder.", "Cannot read this folder: {}", "Home", "File system", "Desktop", "Documents", "Downloads", "The axis must lie in the plane of the profile",
        "The axis passes through the profile; it must be beside it or along its edge", "The axis has no direction",
        "There is nothing to remove here: the shape does not overlap the body", "Renamed", "Deleted (Ctrl+Z brings it back)", "vertex (3D)",
        "edge midpoint (3D)", "circle centre (3D)", "on edge (3D)", "intersection", "aligned", "extension", "parallel",
        "perpendicular", "symmetric", "Move", "Open", "Save As", "Import STEP", "Export STEP", "{} seconds ago", "{} minutes ago",
        "{} hours ago",
        "This is not a valid Rolidium file or it is damaged: {}. Nothing was changed.",
        "This file was saved by a newer Rolidium (file format {}; this program understands up to {}). It was not opened and not changed. Please update Rolidium.", "on a face", "on XY",
        "The radius of {} mm does not fit these edges (it is too large or the edges meet in a way that cannot be rounded)",
        "The chamfer of {} mm does not fit these edges (it is too large or the edges meet in a way that cannot be chamfered)",
        "The radius of {} mm does not fit here (it is too large for the neighbouring faces)",
        "The chamfer of {} mm does not fit here (it is too large for the neighbouring faces)",
        "The radius of {} mm does not fit these edges. The largest radius that works is about {} mm; a neighbouring face limits it.",
        "The chamfer of {} mm does not fit these edges. The largest chamfer that works is about {} mm; a neighbouring face limits it.",
        "The radius of {} mm does not fit these edges, and no radius works here: the edges meet in a way that cannot be rounded",
        "The chamfer of {} mm does not fit these edges, and no chamfer works here: the edges meet in a way that cannot be chamfered",
        "The chamfer of {} mm at {} degrees does not fit these edges. The largest distance that works is about {} mm (the second distance is then {} mm); a neighbouring face limits it. With the two sides swapped (Flip) up to about {} mm works.",
        "The chamfer of {} mm at {} degrees does not fit these edges. The largest distance that works is about {} mm (the second distance is then {} mm); a neighbouring face limits it.",
        "The chamfer of {} mm at {} degrees does not fit these edges. With the two sides swapped (Flip) up to about {} mm works.",
        "The chamfer of {} mm at {} degrees does not fit these edges, and no distance works here: the edges meet in a way that cannot be chamfered with two distances",
        "too large for the neighbouring faces, or the edges meet in a way that cannot be rounded or chamfered",
        "The new volume shares a face with the body, but the two could not be made into one solid, so it stays a separate body",
        "The new volume lies on a face of the body with a gap of {} mm and the two could not be made into one solid, so it stays a separate body",
        "The new volume touches the body only along an edge, so it stays a separate body. Pull it so that it shares a face with the body: then it joins",
        "The new volume touches the body only at a point, so it stays a separate body. Pull it so that it shares a face with the body: then it joins",
        "The new volume does not touch the body (it is {} mm away), so it stays a separate body",
        "Joined with a tolerance of {} mm: the faces did not lie exactly on each other",
        "The merge gave a solid of {} mm3, which is not the two bodies together ({} and {} mm3), so it was not applied",
        "There is no such edge",
        "These edges do not form a closed loop, so there is nothing to fill",
        "These edges do not lie in one plane, so they cannot be filled with a flat region",
        "Several edges meet here, so it is not clear which loop is meant. Select the edges of the loop one by one",
        "There is nothing to fill yet: draw lines or open a model",
        "There are no open lines to join yet: draw lines or a 3D line first",
        "The round or chamfer cannot be changed here: {}",
        "The helix would leave the face. The largest height is {} mm",
        "The rounds next to the new one could not be made together with it ({}); the new one was made alone",
        "The display mesh of the body could not be made, so the view was not changed",
        "The rounds next to the face cannot be moved with it: {}",
        "Internal error while computing the operation; the model was not changed ({})",
        // messages of the mesh library (STL) that reach the status line
        "A neighbouring wall is not square to this wall (a slope or a bevel), so it cannot be moved without bending the mesh. Tick “Move anyway, the neighbouring walls slant” in the panel to allow it",
        "The move would make the mesh cut through itself",
        "The move would turn a neighbouring wall inside out (the wall would be pulled through the opposite one)",
        "The mesh is not closed or not consistent: repair it first",
        "The diameter must be a positive number",
        "The hole is not round enough to change its diameter",
        "The file is not an STL file (no triangles were found)",
        "The file contains numbers that are not finite",
        // the Shell and the Text tools, and the sketch pattern wizard
        "Type the text", "The height of the letters must be a positive number",
        "Click a point of the sketch, the centre of a circle, or an axis", "Click a line, an arc, a circle or an edge",
        "The wall thickness must be a positive number", "A face that was to be taken away is not on the body any more",
        "A wall of {} mm leaves no cavity in this body: the largest wall that does is about {} mm", "A wall of {} mm leaves no cavity in this body",
        "the shell cannot be made (the wall leaves no cavity, or the small details of the body are thinner than the wall)",
        "the shell cannot be made (the face that was to be taken away is still there)", "the shell cannot be made (the wall is not where it should be)", "the wall leaves no cavity",
        "A wall that was to be thickened is not on the body any more", "A wall that is an opening cannot be thickened",
        "A wall that was to be thickened could not be found in the shell (only flat walls can be changed one by one)",
        "A wall would be thinner than nothing",
        "X-ray view: every body is half transparent (Q turns it off)", "Solid view", "Making the letters", "Joining the letters to the body",
        "The rounds next to the wall could not be kept, so the wall was pulled without following them",
        // the report of the strength analysis: the dialog, the errors of the writer, the sentences of the settling that the report takes from the text of the rounds, and the
        // message of the kernel about pieces of a profile that do not meet (put together with the numbers on the C++ side)
        "Export report", "Reports (*.pdf, *.md)", "There is no result to report", "The report is a PDF (a name that ends with .pdf) or Markdown (.md)",
        // the check of a body before its analysis (the patterns of the analysis), the label of its repair in the history, the notices of an out-of-date result, the report that is written
        // in English, and the sentence of a stress that is still on its way
        "The body cannot be analysed as it is: it is not one valid closed solid (the check of the kernel finds a fault in its faces or edges, or it is made of several solids). Repair the body (the button Repair the body in the panel Analysis merges the faces that lie on one surface and tidies the edges), or make it again from its parts",
        "The body cannot be analysed as it is: it encloses no volume. Repair the body (the button Repair the body in the panel Analysis merges the faces that lie on one surface and tidies the edges), or make it again from its parts",
        "The body cannot be analysed as it is: its surface is not closed ({} edges belong to one face only). Repair the body (the button Repair the body in the panel Analysis merges the faces that lie on one surface and tidies the edges), or make it again from its parts",
        "The body cannot be analysed as it is: it is made of {} separate pieces. Analyse the pieces one by one, or join them into one body with Combine",
        "Repair body", "The body was repaired",
        // an invalid result whose fault the check of the kernel names (the constants of the kernel)
        // the messages of a join of profiles that the kernel puts together from a pattern
        "All profiles must have the same number of holes: profile {} has {}, profile {} has {}",
        // the elbows of the Loft (D173): messages kept in constants and patterns of the kernel
        "The arc elbow does not fit: its radius must be larger than the {} mm the profile reaches towards the centre of the bend, and then the bend needs {} mm from where the axes meet, but the nearer profile is {} mm from there: {} mm are missing. The mitre elbow needs as much room: move the profiles further apart",
        "The mitre elbow does not fit: the plane of the mitre would pass through the profiles, which are {} mm from where the axes meet and need {} mm: {} mm are missing. Move the profiles further apart",
        "An elbow needs two profiles whose axes meet in front of both of them: choose the smooth join for these profiles",
        "The bend radius {} mm is larger than the room allows: the nearer profile is {} mm from where the axes meet, so the radius is at most {} mm",
        "The bend radius {} mm is not larger than the {} mm the profile reaches towards the centre of the bend: the wall would cut through itself",
        "The path between the profiles turns too sharply for their size: its smallest radius is {} mm and the profiles reach {} mm from their middles, so the wall would cut through itself. Make the tangents (the straight runs along the axes) shorter or longer, or move the profiles further apart",
        "Nothing of the body would be left at this diameter",
        "The operation would leave nothing of the body, so it was not applied",
        "The calculation in the kernel failed: it gave no body although the bodies do not cover each other whole, so the operation was not applied",
        "Nothing would be left of the body '{}': the cut takes all of it, so the operation was not applied",
        "{} A body here has faces made along a helix (a thread or a spring), where the calculation in the kernel fails easily: make the thread as the last operation, or change a size a little so that faces do not lie on each other.",
        "The operation produced a body whose surface is not closed (a face is missing or does not meet its neighbour), so it was not applied",
        "The operation produced a body with a face that cuts through itself (the shape folds over itself here: a smaller distance or radius may work), so it was not applied",
        "The operation produced a body that is turned inside out at a face (the shape passes through itself here: a smaller distance may work), so it was not applied",
        "Out of date: the body, what is held, the loads or the material changed after the calculation. The numbers below are those of the setup before the change: calculate again",
        "The result is out of date (the model or the setup changed after the calculation): calculate again, then export the report",
        "The result is NOT SETTLED: the mesh with {} elements and the one with {} differ by {} % in the stress that can be believed and by {} % in the largest movement, which is within the limits (5 % and 3 %), but the stress went the same way in the round before and the last step is above {} %: it is still on its way. Refine further.",
        "The result is SETTLED: the mesh with {} elements and the one with {} differ by {} % in the stress that can be believed and by {} % in the largest movement (limits 5 % and 3 %).",
        "The result is NOT SETTLED: the mesh with {} elements and the one with {} differ by {} % in the stress that can be believed and by {} % in the largest movement (limits 5 % and 3 %). The stress at a sharp corner, a hole or a support changes with the size of the elements. Give `size` a smaller value, round the corner, or read the safety as an estimate.",
        "profile segments do not connect: segment {} of {} starts {} mm from the end of segment {} (ends closer than {} mm are joined; draw the pieces end to end, or use join_ends with max_gap above the gap)",
        // texts chosen by an `if` or a `match` inside `tr(...)`
        "Check the mesh",
        "STL and 3MF files (*.stl, *.3mf)",
        "Cylindrical surface",
        "The neighbouring wall is not square to this one: tick “Move anyway” in the panel",
        "Too far: the wall would go through the opposite one",
        "The mesh would cut through itself",
        "The mesh has holes or turned triangles: check and repair it first",
        "This wall cannot be pulled",
        "Undo: the step is taken back",
        "Redo: the step is brought again",
        // the status lines of the tools that a `match` chooses (the test of the status lines finds them), and the rows of the properties of the body of a face
        "Sweep: click the path (a curve, a chain of sketch lines or a chain of edges)",
        "Sweep: click the profile (a sketch region or a flat face), then the path",
        "A grid: set the numbers in the panel, Enter applies, Esc cancels",
        "A row: set the number in the panel, Enter applies, Esc cancels",
        "Into the corners: change the options in the panel, Enter applies, Esc cancels",
        "Mirror: change the options in the panel, Enter applies, Esc cancels",
        "Body",
        "Body volume",
        "Body mass",
        "up",
        "down",
        "towards +X",
        "towards -X",
        "towards +Y",
        "towards -Y",
    ];

    fn all_keys() -> Vec<String> {
        let mut files = Vec::new();
        rs_files(&root().join("crates/rolidium-app/src"), &mut files);
        // every message of the kernel and of the document that can reach the user
        rs_files(&root().join("crates/rolidium-kernel/src"), &mut files);
        rs_files(&root().join("crates/rolidium-doc/src"), &mut files);
        rs_files(&root().join("crates/rolidium-sketch/src"), &mut files);
        rs_files(&root().join("crates/rolidium-mesh/src"), &mut files);
        let mut keys = Vec::new();
        // the C++ side of the kernel: `fail("...")` messages
        if let Ok(cpp) = std::fs::read_to_string(root().join("crates/rolidium-kernel/src/bridge.cpp")) {
            scan(&cpp, &mut keys);
        }
        for f in files {
            let name = f.file_name().unwrap().to_string_lossy().to_string();
            if [
                "selftest.rs",
                "computer.rs",
                "computer_window.rs",
                "bench.rs",
                "i18n.rs",
                "assets_index.rs",
                "logging.rs",
            ]
            .contains(&name.as_str())
            {
                continue;
            }
            let text = std::fs::read_to_string(&f).unwrap();
            scan(&text, &mut keys);
            // the libraries below the window make their messages with `format!` (a reason of the kernel inside a message of the document, the numbers of a result): every
            // such text of four words or more is a message that can reach the person, unless it is a line of the log (a `{:?}`) or a key of the file
            if !f.starts_with(root().join("crates/rolidium-app")) {
                scan_formats(&text, &mut keys);
            }
        }
        // help cards
        let json: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(root().join("assets/help/tools.json")).unwrap())
                .unwrap();
        for e in json.as_array().unwrap() {
            for k in ["title", "text"] {
                keys.push(e[k].as_str().unwrap().to_string());
            }
            for t in e["tips"].as_array().unwrap() {
                keys.push(t.as_str().unwrap().to_string());
            }
        }
        keys.extend(EXTRA.iter().map(|s| s.to_string()));
        // R3-1: the words of the names of new bodies
        keys.extend(
            rolidium_doc::NAME_WORDS
                .iter()
                .map(|w| format!("{NEW_BODY_NAME}{w}")),
        );
        // the texts of the summary of a result and of its report: every `pub const NAME: &str = "..."` of the two files of the command-line crate (the window translates them)
        for file in ["summary.rs", "report.rs"] {
            let text = std::fs::read_to_string(root().join("crates/rolidium-cli/src").join(file)).unwrap();
            let mut rest = text.as_str();
            while let Some(i) = rest.find("pub const ") {
                rest = &rest[i + 10..];
                // the text of the constant: from the first quotation mark after `&str =` to the one that closes it (a text may hold a semicolon)
                let Some(eq) = rest.find('=') else { break };
                if !rest[..eq].contains(": &str") {
                    continue;
                }
                let Some(q) = rest[eq..].find('"').map(|q| eq + q + 1) else {
                    break;
                };
                let mut close = None;
                let mut escaped = false;
                for (k, c) in rest[q..].char_indices() {
                    if escaped {
                        escaped = false;
                    } else if c == '\\' {
                        escaped = true;
                    } else if c == '"' {
                        close = Some(q + k);
                        break;
                    }
                }
                let Some(close) = close else { break };
                keys.push(rest[q..close].replace("\\\"", "\""));
                rest = &rest[close..];
            }
        }
        keys.retain(|k| !NOT_MESSAGES.contains(&k.as_str()));
        // a text that is nothing but placeholders and punctuation has nothing to translate
        // the first piece of a message the C++ side puts together with the numbers (`"... (edge " + n + ")"`) is not a message: the whole one is in EXTRA
        keys.retain(|k| !(k.ends_with('(') || k.ends_with(' ')));
        keys.retain(|k| {
            k.chars().any(|c| c.is_alphabetic())
                && !k
                    .chars()
                    .all(|c| c == '{' || c == '}' || c == ':' || c == ' ' || c == ',')
        });
        keys.sort();
        keys.dedup();
        keys.retain(|k| !k.is_empty());
        keys
    }

    /// Lists every text that has no entry in the Czech file. Run `cargo test -p rolidium-app
    /// czech -- --nocapture` to see the list; the test fails while the list is not empty.
    #[test]
    fn czech_file_has_every_text() {
        let cs = Catalog::parse(include_str!("../../../assets/lang/cs.txt"));
        let missing: Vec<String> = all_keys().into_iter().filter(|k| !cs.has(k)).collect();
        if !missing.is_empty() {
            eprintln!("Texts missing in assets/lang/cs.txt ({}):", missing.len());
            for m in &missing {
                eprintln!("{m} => ");
            }
        }
        assert!(
            missing.is_empty(),
            "{} texts are missing in the Czech file",
            missing.len()
        );
    }

    /// A counted text has the right form for every count in every language: Czech has three (1, 2 to 4, and 0 or 5 and more), French counts 0 as singular, Japanese has one.
    #[test]
    fn counted_texts_have_the_forms_of_their_language() {
        let files = [
            ("cs", include_str!("../../../assets/lang/cs.txt"), 3),
            ("de", include_str!("../../../assets/lang/de.txt"), 2),
            ("es", include_str!("../../../assets/lang/es.txt"), 2),
            ("fr", include_str!("../../../assets/lang/fr.txt"), 2),
            ("ja", include_str!("../../../assets/lang/ja.txt"), 2),
        ];
        let counts = [
            0usize, 1, 2, 3, 4, 5, 10, 11, 12, 21, 22, 100, 101, 102, 302, 1000,
        ];
        for (code, text, nforms) in files {
            let cat = Catalog::parse(text);
            for key in ["{} overlaps", "{} touches", "{} near", "{} faces", "{} edges"] {
                let forms: Vec<&str> = cat
                    .counted
                    .get(key)
                    .unwrap_or_else(|| panic!("{code}: no forms of '{key}'"))
                    .split(" | ")
                    .collect();
                assert_eq!(forms.len(), nforms, "{code}: the forms of '{key}'");
                for n in counts {
                    // the form each language uses, by the rules written out here once more
                    let want = match code {
                        "cs" => match n {
                            1 => 0,
                            2..=4 => 1,
                            _ => 2,
                        },
                        "fr" => usize::from(n > 1),
                        "ja" => 0,
                        _ => usize::from(n != 1),
                    };
                    let got = count_text(&cat, code, key, key, n);
                    assert_eq!(
                        got,
                        forms[want].replace("{}", &n.to_string()),
                        "{code}: '{key}' for {n}"
                    );
                }
            }
        }
        // English, and a language that has no entry: one, other
        let none = Catalog::default();
        assert_eq!(
            count_text(&none, "en", "{} overlaps", "{} overlap", 1),
            "1 overlap"
        );
        assert_eq!(
            count_text(&none, "en", "{} overlaps", "{} overlap", 4),
            "4 overlaps"
        );
        assert_eq!(
            count_text(&none, "xx", "{} overlaps", "{} overlap", 0),
            "0 overlaps"
        );
        // "{} faces" is no pattern: a message that only ends with those words is not turned into a count
        let cs = Catalog::parse(files[0].1);
        assert_eq!(cs.translate("Select the faces"), "Select the faces");
    }

    /// The string literals of a Rust source (without the comments and the test module).
    pub(crate) fn literals(text: &str) -> Vec<String> {
        let text = text.split("#[cfg(test)]").next().unwrap_or(text);
        let mut out = Vec::new();
        let mut chars = text.chars().peekable();
        let mut prev = ' ';
        while let Some(c) = chars.next() {
            // a line comment or a char literal such as '"' is no string
            if c == '/' && chars.peek() == Some(&'/') {
                for d in chars.by_ref() {
                    if d == '\n' {
                        break;
                    }
                }
                continue;
            }
            if c == '\'' {
                // 'x', '\n', '"': skip the char literal (a lifetime has no closing quote right after one char)
                let rest: String = chars.clone().take(3).collect();
                if rest.starts_with('"') && rest.chars().nth(1) == Some('\'') {
                    chars.next();
                    chars.next();
                }
                prev = c;
                continue;
            }
            if c != '"' || prev == 'r' || prev == '#' {
                prev = c;
                continue;
            }
            let mut s = String::new();
            while let Some(d) = chars.next() {
                match d {
                    '\\' => match chars.next() {
                        Some('n') => s.push('\n'),
                        Some('\n') => {
                            while chars.peek().is_some_and(|x| x.is_whitespace()) {
                                chars.next();
                            }
                        }
                        Some(o) => s.push(o),
                        None => break,
                    },
                    '"' => break,
                    d => s.push(d),
                }
            }
            out.push(s);
            prev = '"';
        }
        out
    }
    /// The status lines and the hints of the tools (0.4.2: the line of the Mirror tool was English in Czech, a literal chosen by a `match` that the scan of the calls does not see):
    /// every string literal of the window that reads as an instruction to the person (it holds a word like Enter, Esc, click, drag, type, press, select) and has four words or more
    /// is in the language file. A text that is no message of the window (a log line, a key) goes into `NOT_STATUS`.
    #[test]
    fn every_status_line_and_hint_of_the_tools_is_in_the_language_files() {
        const NOT_STATUS: &[&str] = &[];
        let cs = Catalog::parse(include_str!("../../../assets/lang/cs.txt"));
        let mut files = Vec::new();
        rs_files(&root().join("crates/rolidium-app/src"), &mut files);
        let mut missing = Vec::new();
        for f in files {
            let name = f.file_name().unwrap().to_string_lossy().to_string();
            if [
                "selftest.rs",
                "computer.rs",
                "computer_window.rs",
                "bench.rs",
                "editbench.rs",
                "i18n.rs",
                "probe.rs",
                "assets_index.rs",
                "logging.rs",
            ]
            .contains(&name.as_str())
            {
                continue;
            }
            for lit in literals(&std::fs::read_to_string(&f).unwrap()) {
                let words = lit.split_whitespace().count();
                let says = [
                    "Enter", "Esc ", "Esc,", "Esc)", "click", "Click", "drag", "Drag", "type ", "Type ",
                    "press", "Press", "select", "Select", "Choose", "choose", "Shift", "Ctrl", "Tab ",
                    "Hold ", "hold ", "Set ", "set the", "Pick", "pick ", "Move the", "Use ", "Turn ",
                    "Draw ", "Place ",
                ]
                .iter()
                .any(|w| lit.contains(w));
                if words >= 4
                    && lit.chars().next().is_some_and(|c| c.is_alphabetic())
                    && says
                    && lit.is_ascii()
                    && !lit.contains("::")
                    && !lit.contains("{:")
                    && !NOT_STATUS.contains(&lit.as_str())
                    && !cs.has(&lit)
                {
                    missing.push(format!("{}: {lit}", f.file_name().unwrap().to_string_lossy()));
                }
            }
        }
        missing.sort();
        missing.dedup();
        for m in &missing {
            eprintln!("{m}");
        }
        assert!(
            missing.is_empty(),
            "{} status lines or hints are not in the language files",
            missing.len()
        );
    }

    /// The windows of the live MCP, the recording mode, the replay and the menu Video show text only through `tr`/`trf`: a literal handed straight to a label, a button, a checkbox or a
    /// painter would be English in every language. (The marks that are no words are allowed.)
    #[test]
    fn the_screens_of_the_live_mcp_have_no_text_that_skips_the_translation() {
        let files: [(&str, &str); 4] = [
            ("live.rs", include_str!("app/live.rs")),
            ("record.rs", include_str!("app/record.rs")),
            ("replay.rs", include_str!("app/replay.rs")),
            ("toolbar.rs", include_str!("app/toolbar.rs")),
        ];
        let calls = [
            ".label(\"",
            ".button(\"",
            ".heading(\"",
            "RichText::new(\"",
            ".checkbox(",
            ".selectable_value(",
            ".radio_value(",
            "Window::new(\"",
            ".on_hover_text(\"",
            ".colored_label(",
        ];
        let allowed = [
            "\"mm\"",
            "\"●\"",
            "\"x\"",
            "\"1920 x 1080\"",
            "\"1080 x 1920\"",
            "\"s\"",
            "\"x\")",
        ];
        let mut bad = Vec::new();
        for (name, src) in files {
            let src = src.split("#[cfg(test)]").next().unwrap_or(src);
            for (n, line) in src.lines().enumerate() {
                for c in calls {
                    if let Some(i) = line.find(c) {
                        let rest = &line[i + c.len() - if c.ends_with('"') { 1 } else { 0 }..];
                        // the text argument is the first string literal after the call; it must come through tr(...)/trf(...)
                        if let Some(q) = rest.find('"') {
                            let before = &rest[..q];
                            let lit_end = rest[q + 1..].find('"').map(|e| q + 2 + e).unwrap_or(rest.len());
                            let lit = &rest[q..lit_end];
                            let via_tr = before.contains("tr(") || before.contains("trf(");
                            if !via_tr
                                && !allowed
                                    .iter()
                                    .any(|a| lit.starts_with(&a[..a.len().min(lit.len())]) && lit == *a)
                                && lit.chars().any(|ch| ch.is_alphabetic())
                                && !before.contains("format!")
                            {
                                bad.push(format!("{name}:{}: {}", n + 1, line.trim()));
                            }
                        }
                    }
                }
            }
        }
        assert!(
            bad.is_empty(),
            "text that skips the translation:\n{}",
            bad.join("\n")
        );
    }

    /// The Czech file must not translate texts that no longer exist (it would silently rot).
    #[test]
    fn czech_file_has_no_unused_entries() {
        let keys = all_keys();
        let text = include_str!("../../../assets/lang/cs.txt");
        let unused: Vec<&str> = text
            .lines()
            .filter(|l| !l.starts_with('#') && !l.starts_with('@'))
            .filter_map(|l| l.split_once(" => ").map(|(k, _)| k.trim()))
            .filter(|k| !keys.iter().any(|x| x.replace('\n', "\\n") == *k || x == k))
            .collect();
        assert!(unused.is_empty(), "unused entries in the Czech file: {unused:?}");
    }

    /// Czech (any text with Czech letters) may live only in the translation file.
    #[test]
    fn czech_text_only_in_the_translation_file() {
        const CZECH: &str = "\u{e1}\u{10d}\u{10f}\u{e9}\u{11b}\u{ed}\u{148}\u{f3}\u{159}\u{161}\u{165}\u{fa}\u{16f}\u{fd}\u{17e}\u{c1}\u{10c}\u{10e}\u{c9}\u{11a}\u{cd}\u{147}\u{d3}\u{158}\u{160}\u{164}\u{da}\u{16e}\u{dd}\u{17d}"; // escaped so this file stays free of Czech letters
        fn walk(dir: &Path, bad: &mut Vec<String>) {
            for e in std::fs::read_dir(dir).unwrap().flatten() {
                let p = e.path();
                let name = p.file_name().unwrap().to_string_lossy().to_string();
                if p.is_dir() {
                    if ["target", ".git", "dist", "lang", "verification"].contains(&name.as_str()) {
                        continue;
                    }
                    walk(&p, bad);
                // the report of the test of the computer is in Czech whatever the language of the window (R4-2, docs/DECISIONS.md): it is no text of the interface
                } else if !["Cargo.lock", "computer.rs", "computer_window.rs"].contains(&name.as_str()) {
                    if let Ok(t) = std::fs::read_to_string(&p) {
                        if t.chars().any(|c| CZECH.contains(c)) {
                            bad.push(p.display().to_string());
                        }
                    }
                }
            }
        }
        let mut bad = Vec::new();
        walk(&root(), &mut bad);
        assert!(bad.is_empty(), "Czech text outside assets/lang: {bad:?}");
    }

    /// There are six languages: English (the language of the source texts, so it needs no file) and the five of the files. The tests
    /// below go through `EMBEDDED`, so every language that is shipped is checked and a new one cannot be forgotten.
    #[test]
    fn there_are_six_languages_and_the_tests_cover_all_of_them() {
        let mut codes: Vec<&str> = EMBEDDED.iter().map(|(c, _)| *c).collect();
        codes.push("en");
        codes.sort_unstable();
        assert_eq!(codes, vec!["cs", "de", "en", "es", "fr", "ja"]);
        // English is the identity: a message is shown as it is when no translation is loaded
        set_language("en");
        assert_eq!(tr("Undo"), "Undo");
    }

    /// The messages that were seen in English in the Czech window (a text put together from parts: a reason of the kernel inside a message of the document) come out
    /// translated, with the numbers, in every language.
    #[test]
    fn composed_messages_are_translated_in_every_language() {
        let cases = [
            ("{} triangles are not possible: the sharp edges and the borders of holes cannot be removed (or the surface would fold over); the smallest possible is {}", vec!["500", "1 200"]),
            ("no way worked within {} s; the last one said: {}", vec!["45", "solid_from_polygons: the flat faces do not close (3 edges belong to one face only; the part has details as small as the accuracy)"]),
            ("Deviation from the original: largest {} mm, mean {} mm", vec!["0.0123", "0.00456"]),
            // a failure on a body with a thread along a helix (D176): the reason of the kernel with the advice after it
            ("{} A body here has faces made along a helix (a thread or a spring), where the calculation in the kernel fails easily: make the thread as the last operation, or change a size a little so that faces do not lie on each other.", vec!["The calculation in the kernel failed: it gave no body although the bodies do not cover each other whole, so the operation was not applied"]),
        ];
        for (code, file) in EMBEDDED {
            // (the catalogue itself, not the language of the program: tests run side by side)
            let cat = Catalog::parse(file);
            for (text, vals) in &cases {
                let vals: Vec<String> = vals.iter().map(|v| v.to_string()).collect();
                // the message as the program makes it (English, the values in it), then shown through the translation
                let english = trf_en(text, &vals);
                let out = cat.translate(&english);
                assert_ne!(out, english, "{code}: not translated: {text}");
                assert!(!out.contains("{}"), "{code}: {out}");
                // the reason of the kernel inside the message is translated too
                if text.starts_with("{} A body here") {
                    assert!(
                        !out.contains("gave no body"),
                        "{code}: the inner reason is English: {out}"
                    );
                }
                if text.starts_with("no way") {
                    assert!(
                        !out.contains("flat faces do not close"),
                        "{code}: the inner reason is English: {out}"
                    );
                }
                for v in vals.iter().filter(|v| v.len() < 12) {
                    assert!(out.contains(v.as_str()), "{code}: the value {v} is lost: {out}");
                }
            }
        }
    }

    /// R3-1: a number among the values of a message has the decimal comma in Czech, German, Spanish and French; a name, a list or a point does not change.
    #[test]
    fn numbers_take_the_decimal_mark_of_the_language() {
        assert_eq!(number_in("cs", "10.1 GB"), "10,1 GB");
        assert_eq!(number_in("cs", "0.8"), "0,8");
        assert_eq!(number_in("de", "-1.5e-4 mm"), "-1,5e-4 mm");
        assert_eq!(number_in("cs", "120 MB"), "120 MB");
        assert_eq!(number_in("cs", "Box 2.5"), "Box 2.5");
        assert_eq!(number_in("cs", "(1.5, 2.0)"), "(1,5; 2,0)");
        assert_eq!(number_in("fr", "(1.5, -2.0, 3) mm"), "(1,5; -2,0; 3) mm");
        assert_eq!(number_in("cs", "(1.5, Box)"), "(1.5, Box)");
        assert_eq!(number_in("cs", "2.5 x 3.0"), "2,5 x 3,0");
        assert_eq!(number_in("cs", "-3.379 mm3"), "-3,379 mm3");
        assert_eq!(number_in("cs", "1.5 mm, part 2b"), "1.5 mm, part 2b");
        assert_eq!(number_in("de", "12.5\u{b0}"), "12,5\u{b0}");
        assert_eq!(number_in("es", "-0.25 mm\u{b2}"), "-0,25 mm\u{b2}");
        assert_eq!(number_in("cs", "1.5, 2.5"), "1.5, 2.5");
        assert_eq!(number_in("cs", "0.5.0"), "0.5.0");
        assert_eq!(number_in("en", "10.1 GB"), "10.1 GB");
        assert_eq!(number_in("ja", "10.1 GB"), "10.1 GB");
        // the line of the memory before a calculation, as the Czech file says it
        let cs = Catalog::parse(include_str!("../../../assets/lang/cs.txt"));
        let args: Vec<String> = ["7.6 GB", "10.1 GB"].iter().map(|v| number_in("cs", v)).collect();
        let t = cs.translate(rolidium_cli::analyze::MEMORY_LINE);
        let mut out = String::new();
        for (i, piece) in t.split("{}").enumerate() {
            if i > 0 {
                out.push_str(&args[i - 1]);
            }
            out.push_str(piece);
        }
        assert!(
            out.contains("7,6 GB") && out.contains("10,1 GB") && !out.contains('.') && out != t,
            "{out}"
        );
    }

    /// Whether `t` has a decimal point between two digits ("0.0099").
    fn has_decimal_point(t: &str) -> bool {
        let b = t.as_bytes();
        (1..b.len().saturating_sub(1))
            .any(|i| b[i] == b'.' && b[i - 1].is_ascii_digit() && b[i + 1].is_ascii_digit())
    }

    /// R3-6: the numbers of the messages of the program take the decimal mark of the language in every language: the repair of faces ("0.0099 mm" and
    /// "-3.379 mm3" were seen in the Czech window), the sign of a distance in a mode chosen by hand (from a real pull), a merge with a tolerance, a tool moved
    /// off a thread. A comma in Czech, German, Spanish and French, the point in English and Japanese.
    #[test]
    fn the_numbers_of_messages_take_the_decimal_mark_in_every_language() {
        use rolidium_doc::{Command, Document, PullMode};
        use rolidium_kernel::{DVec3, FaceKind};
        let mut d = Document::new();
        d.apply(Command::AddBox {
            name: "Box".into(),
            min: DVec3::ZERO,
            max: DVec3::new(40.0, 30.0, 20.0),
        })
        .unwrap();
        let body = d.bodies()[0].id;
        let top = |d: &Document| {
            let s = &d.body(body).unwrap().solid;
            s.faces()
                .find(|f| {
                    s.face_info(*f)
                        .is_ok_and(|i| i.kind == FaceKind::Plane && i.normal.z > 0.9)
                })
                .unwrap()
        };
        let mut messages = vec![
            rolidium_doc::repair_text("Wall", 12, 0.0099, -3.379),
            rolidium_doc::join::tolerance_text(0.0004),
            rolidium_doc::threadcut::moved_off_thread_text("Tube", 2.5, 0.001),
        ];
        for (distance, mode) in [(-12.5, PullMode::Add), (2.5, PullMode::Cut)] {
            let f = top(&d);
            let c = d
                .apply(Command::PullFace {
                    body,
                    face: f,
                    distance,
                    mode,
                })
                .unwrap();
            messages.push(
                c.notice
                    .unwrap_or_else(|| panic!("no notice for {distance} in {mode:?}")),
            );
        }
        assert!(
            messages[3].contains("added 12.5 mm") && messages[4].contains("removed 2.5 mm"),
            "{messages:?}"
        );
        for (code, file) in EMBEDDED.iter().copied() {
            let cat = Catalog::for_language(code, file);
            for m in &messages {
                let out = cat.translate(m);
                assert_ne!(&out, m, "{code}: not translated: {m}");
                if decimal_comma(code) {
                    assert!(!has_decimal_point(&out), "{code}: a decimal point: {out}");
                } else {
                    assert!(has_decimal_point(&out), "{code}: the point lost: {out}");
                }
            }
            let repair = cat.translate(&messages[0]);
            if decimal_comma(code) {
                assert!(
                    repair.contains("0,0099") && repair.contains("-3,379"),
                    "{code}: {repair}"
                );
            }
        }
        // English: the messages as they are
        assert!(Catalog::for_language("en", "")
            .translate(&messages[0])
            .contains("0.0099 mm"));
    }

    /// R3-6: every message with a value that a language with a decimal comma translates writes a number among its values with the comma (the pattern
    /// filled with 1.25 everywhere), and a language with the point keeps it.
    #[test]
    fn every_pattern_writes_its_numbers_in_the_mark_of_its_language() {
        for (code, file) in EMBEDDED.iter().copied() {
            let cat = Catalog::for_language(code, file);
            let mut checked = 0;
            for (parts, out) in &cat.patterns {
                if !out.contains("{}") {
                    continue;
                }
                let english = parts.join("1.25");
                let t = cat.translate(&english);
                if decimal_comma(code) {
                    assert!(!t.contains("1.25"), "{code}: {english} => {t}");
                    assert!(t.contains("1,25"), "{code}: {english} => {t}");
                } else {
                    assert!(!t.contains("1,25"), "{code}: {english} => {t}");
                }
                checked += 1;
            }
            assert!(checked > 300, "{code}: {checked}");
        }
    }

    /// R3-6: a number with decimals goes into a text of the window only through the formatting of the language ([`local_number`], [`num`], [`point`], or a
    /// value of [`trf`]): no `format!` with decimals (`{:.2}`) straight into a label, a hint, the status line or a text drawn in the view. The logs, the
    /// self-test, the probe, the diagnostics and the texts of the agent keep the point and are not such texts.
    #[test]
    fn no_decimals_go_into_a_text_of_the_window_without_the_mark_of_the_language() {
        const SINKS: [&str; 9] = [
            "ui.label(",
            "ui.weak(",
            "ui.monospace(",
            "RichText::new(",
            "set_status(",
            "viewlabel::text(",
            "on_hover_text(",
            "painter.text(",
            "ui.heading(",
        ];
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        let mut stack = vec![dir];
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(d).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                } else if p.extension().is_some_and(|x| x == "rs") {
                    files.push(p);
                }
            }
        }
        let mut found = Vec::new();
        for f in files {
            let name = f.file_name().unwrap().to_string_lossy().to_string();
            if [
                "selftest.rs",
                "computer.rs",
                "computer_window.rs",
                "bench.rs",
                "prof.rs",
                "diagnose.rs",
                "logging.rs",
            ]
            .contains(&name.as_str())
            {
                continue;
            }
            let text = std::fs::read_to_string(&f).unwrap();
            for sink in SINKS {
                let mut from = 0;
                while let Some(at) = text[from..].find(sink) {
                    let start = from + at + sink.len();
                    // the arguments of the call, up to its closing bracket (brackets inside strings are rare enough here)
                    let (mut depth, mut end) = (1i32, start);
                    for (i, c) in text[start..].char_indices() {
                        match c {
                            '(' => depth += 1,
                            ')' => depth -= 1,
                            _ => {}
                        }
                        if depth == 0 {
                            end = start + i;
                            break;
                        }
                    }
                    let call = &text[start..end];
                    let decimals = (1..=9).any(|n| call.contains(&format!(":.{n}}}")));
                    let local = ["local_number(", "i18n::num(", "i18n::point(", "trf("]
                        .iter()
                        .any(|w| call.contains(w));
                    if decimals && !local {
                        let line = text[..start].lines().count();
                        found.push(format!(
                            "{name}:{line}: {sink}{}",
                            call.lines().next().unwrap_or("")
                        ));
                    }
                    from = start;
                }
            }
        }
        assert!(
            found.is_empty(),
            "decimals without the mark of the language:\n{}",
            found.join("\n")
        );
    }

    /// R3-1: every language names new bodies in its own words.
    #[test]
    fn the_names_of_new_bodies_are_in_every_language() {
        for (code, file) in EMBEDDED {
            let cat = Catalog::parse(file);
            for w in rolidium_doc::NAME_WORDS {
                let key = format!("{NEW_BODY_NAME}{w}");
                assert!(cat.has(&key), "{code}: no name for '{w}'");
            }
        }
    }

    fn trf_en(text: &str, args: &[String]) -> String {
        let mut out = String::new();
        let mut it = args.iter();
        for (i, piece) in text.split("{}").enumerate() {
            if i > 0 {
                out.push_str(it.next().map_or("", |s| s.as_str()));
            }
            out.push_str(piece);
        }
        out
    }

    /// Every language file has exactly the keys of the others, with the same placeholders.
    #[test]
    fn all_language_files_have_the_same_keys_and_placeholders() {
        let files: Vec<(&str, &str)> = EMBEDDED.to_vec();
        let entries = |text: &str| -> Vec<(String, String)> {
            text.lines()
                .filter(|l| !l.trim().is_empty() && !l.starts_with('#') && !l.starts_with('@'))
                .filter_map(|l| l.split_once(" => "))
                .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
                .collect()
        };
        let base = entries(files[0].1);
        assert!(base.len() > 400);
        for (code, text) in &files[1..] {
            let e = entries(text);
            let missing: Vec<&String> = base
                .iter()
                .map(|(k, _)| k)
                .filter(|k| !e.iter().any(|(x, _)| x == *k))
                .collect();
            let extra: Vec<&String> = e
                .iter()
                .map(|(k, _)| k)
                .filter(|k| !base.iter().any(|(x, _)| x == *k))
                .collect();
            assert!(
                missing.is_empty() && extra.is_empty(),
                "{code}: missing {missing:?}, extra {extra:?}"
            );
            for (k, v) in &e {
                // a counted text has its forms one after the other, each with the same placeholders as the key
                for form in v.split(" | ") {
                    assert_eq!(
                        k.matches("{}").count(),
                        form.matches("{}").count(),
                        "{code}: placeholders of '{k}'"
                    );
                }
                assert!(!v.is_empty(), "{code}: empty translation of '{k}'");
            }
            assert!(text.contains("@name"), "{code}: no language name");
        }
    }

    /// The messages that the operations really produce (with their values filled in) are translated in every language file:
    /// none of them may reach the user in English.
    #[test]
    fn the_messages_of_cuts_through_threads_are_translated_in_every_language() {
        use rolidium_doc::threadcut::{
            flush_text, moved_off_thread_text, NOTHING_TO_REMOVE_DROPPED, NOTHING_TO_REMOVE_TOUCHES,
        };
        // as the program makes them (R3-4): the tool moved both ways, the advice for a flush base and top, the pieces of no volume
        let messages = [
            moved_off_thread_text("Tube", 2.5, 0.001),
            moved_off_thread_text("Tube", 6.0, -0.001),
            flush_text("Tube", 3.323, true, 0.2),
            flush_text("Tube", 4.0, false, 0.125),
            NOTHING_TO_REMOVE_DROPPED.to_string(),
            NOTHING_TO_REMOVE_TOUCHES.to_string(),
        ];
        for (code, text) in EMBEDDED.iter().copied() {
            let c = Catalog::parse(text);
            for m in &messages {
                let t = c.translate(m);
                assert_ne!(&t, m, "{code}: not translated: {m}");
                assert!(
                    !m.contains("Tube") || t.contains("Tube"),
                    "{code}: the name lost: {t}"
                );
            }
        }
    }

    #[test]
    fn real_operation_messages_are_translated_in_every_language() {
        use rolidium_doc::{Command, Document};
        use rolidium_kernel::DVec3;
        let mut d = Document::new();
        d.apply(Command::AddBox {
            name: "Box".into(),
            min: DVec3::ZERO,
            max: DVec3::new(40.0, 30.0, 20.0),
        })
        .unwrap();
        let body = d.bodies()[0].id;
        let s = d.body(body).unwrap().solid.clone();
        let edge = s
            .edges()
            .find(|e| {
                let i = s.edge_info(*e).unwrap();
                (i.start.x - i.end.x).abs() < 1e-9
                    && (i.start.y - i.end.y).abs() < 1e-9
                    && i.start.x < 1.0
                    && i.start.y < 1.0
            })
            .unwrap()
            .0;
        let mut messages: Vec<String> = Vec::new();
        for chamfer in [false, true] {
            messages.push(
                d.apply(Command::FilletEdges {
                    body,
                    edges: vec![edge],
                    size: 500.0,
                    chamfer,
                })
                .unwrap_err()
                .to_string(),
            );
        }
        messages.push(
            d.apply(Command::ChamferAngled {
                body,
                edges: vec![edge],
                distance: 500.0,
                angle_deg: 30.0,
                flip: false,
            })
            .unwrap_err()
            .to_string(),
        );
        messages.push(
            d.apply(Command::ChamferAngled {
                body,
                edges: vec![],
                distance: 5.0,
                angle_deg: 30.0,
                flip: false,
            })
            .unwrap_err()
            .to_string(),
        );
        for (code, text) in EMBEDDED.iter().copied() {
            let c = Catalog::parse(text);
            for m in &messages {
                assert_ne!(&c.translate(m), m, "{code}: not translated: {m}");
            }
        }
    }
}

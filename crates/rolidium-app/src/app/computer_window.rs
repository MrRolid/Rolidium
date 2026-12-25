// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! The parts of the test of the computer that the window makes (`computer.rs`, R4-2): the helper process of the kernel with an operation that never returns, and the window that is
//! maximised and restored five times and then stands still. It is a normal window: its settings, log and autosaves are in the folder of the test.

use super::*;
use crate::computer::{Results, Status};
use rolidium_kernel::remote;

/// The scene, the size and the panels of one frame.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Layout {
    /// The window in pixels.
    window: [i32; 2],
    /// The view between the panels, in points: left, top, right, bottom.
    view: [i32; 4],
}

type Shot = Arc<std::sync::Mutex<Option<Arc<egui::ColorImage>>>>;

pub(super) struct ComputerPart {
    part: String,
    results: Results,
    step: u32,
    since: Instant,
    frames: Vec<f32>,
    last_frame: Instant,
    shot: Option<(String, Shot, Instant)>,
    images: Vec<(String, Arc<egui::ColorImage>)>,
    volume: f64,
    calls: u32,
    // maximising
    layouts: Vec<Layout>,
    start: Option<Layout>,
    round: u32,
    maximised_worked: bool,
    by_size: bool,
    wrong_surface: Vec<String>,
    back_and_forth: Vec<String>,
    unsettled: u32,
    /// How many times the size was right after the window was made larger and after it was made smaller again, and what was seen when it was not.
    sizes_right: u32,
    sizes_wrong: Vec<String>,
    /// How many pictures were compared with the size of the window, and how many were asked for in the rest.
    compared: u32,
    asked: u32,
    settle_ms: Vec<f32>,
    count0: Counts,
    drawn: u32,
    done: bool,
}

/// What the window did so far: frames, meshes of the display, calls of the kernel in the helper.
#[derive(Clone, Copy, Default)]
struct Counts {
    remeshes: u32,
    meshes_set: u32,
    calls: u32,
}

const ROUNDS: u32 = 5;
/// The size of the window that is not maximised (points).
const NORMAL: Vec2 = Vec2::new(1000.0, 650.0);
const REST: std::time::Duration = std::time::Duration::from_secs(10);

/// A sequence of layouts after one command: how many times a layout came back after another one had been there (A, B, A). A window that settles never does.
fn returns(l: &[Layout]) -> usize {
    let mut distinct: Vec<Layout> = Vec::new();
    let mut n = 0;
    for x in l {
        if distinct.last() == Some(x) {
            continue;
        }
        if distinct.contains(x) {
            n += 1;
        }
        distinct.push(*x);
    }
    n
}

/// How two pictures of the same scene differ: the points that differ by more than two steps of a colour, and the largest step.
fn difference(a: &egui::ColorImage, b: &egui::ColorImage) -> Option<(usize, u8)> {
    if a.size != b.size {
        return None;
    }
    let (mut n, mut most) = (0, 0u8);
    for (p, q) in a.pixels.iter().zip(&b.pixels) {
        let d = (0..3).map(|i| p[i].abs_diff(q[i])).max().unwrap_or(0);
        n += usize::from(d > 2);
        most = most.max(d);
    }
    Some((n, most))
}

/// The share of the points of a picture that have the colour of its first point: a window that was not drawn is one colour.
fn one_colour(a: &egui::ColorImage) -> f64 {
    let Some(first) = a.pixels.first() else { return 1.0 };
    a.pixels.iter().filter(|p| *p == first).count() as f64 / a.pixels.len() as f64
}

impl App {
    pub(crate) fn start_computer_part(&mut self, part: &str) {
        crate::computer::test_faults(part);
        self.computer = Some(Box::new(ComputerPart {
            part: part.to_string(),
            results: Results::from_env(),
            step: 0,
            since: Instant::now(),
            frames: Vec::new(),
            last_frame: Instant::now(),
            shot: None,
            images: Vec::new(),
            volume: 0.0,
            calls: 0,
            layouts: Vec::new(),
            start: None,
            round: 0,
            maximised_worked: false,
            by_size: false,
            wrong_surface: Vec::new(),
            back_and_forth: Vec::new(),
            unsettled: 0,
            sizes_right: 0,
            sizes_wrong: Vec::new(),
            compared: 0,
            asked: 0,
            settle_ms: Vec::new(),
            count0: Counts::default(),
            drawn: 0,
            done: false,
        }));
    }

    pub(super) fn computer_tick(&mut self, ctx: &egui::Context) {
        let Some(mut c) = self.computer.take() else { return };
        let now = Instant::now();
        c.frames.push((now - c.last_frame).as_secs_f32() * 1000.0);
        c.last_frame = now;
        c.drawn += 1;
        if let Some((name, slot, asked)) = c.shot.take() {
            let got = slot.lock().ok().and_then(|mut s| s.take());
            match got {
                Some(img) => {
                    self.computer_picture(&name, &img);
                    c.images.push((name, img));
                }
                None if asked.elapsed().as_secs() < 5 => {
                    c.shot = Some((name, slot, asked));
                    ctx.request_repaint_after(std::time::Duration::from_millis(20));
                    self.computer = Some(c);
                    return;
                }
                None => c.results.row(
                    Status::Warning,
                    "snímek okna",
                    format!("snímek {name} nepřišel do 5 s"),
                ),
            }
        }
        if c.done {
            // the window is closing
            self.computer = Some(c);
            return;
        }
        let done = match c.part.as_str() {
            "helper" => self.computer_helper(&mut c, ctx),
            "maximise" => self.computer_maximise(&mut c, ctx),
            _ => true,
        };
        if done {
            c.done = true;
            self.doc.mark_saved();
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            ctx.request_repaint();
        }
        self.computer = Some(c);
    }

    fn computer_shot(&self, c: &mut ComputerPart, ctx: &egui::Context, name: &str) {
        let slot: Shot = Default::default();
        let (s, c2) = (slot.clone(), ctx.clone());
        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::ScreenshotCallback::new(
            move |img| {
                if let Ok(mut s) = s.lock() {
                    *s = Some(img);
                }
                c2.request_repaint();
            },
        )));
        ctx.request_repaint();
        c.shot = Some((name.to_string(), slot, Instant::now()));
    }

    fn computer_picture(&self, name: &str, img: &egui::ColorImage) {
        // (the pictures of the rest are compared, one of them is kept)
        if name.starts_with("klid-") && name != "klid-0" {
            return;
        }
        let rgba: Vec<u8> = img.pixels.iter().flat_map(|p| p.to_array()).collect();
        let (small, w, h) = crate::diagnose::shrink_rgba(&rgba, img.size[0] as u32, img.size[1] as u32, 1600);
        if let Ok(png) = rolidium_render::encode_png(&small, w, h) {
            crate::computer::save_picture(std::path::Path::new("."), name, &png);
        }
    }

    fn computer_volume(&self) -> f64 {
        self.doc
            .bodies()
            .iter()
            .filter_map(|b| b.solid.volume().ok())
            .sum()
    }

    fn computer_round(&mut self) {
        if let Some(b) = self.doc.bodies().first().map(|b| b.id) {
            self.submit(Command::FilletEdges {
                body: b,
                edges: vec![0],
                size: 2.0,
                chamfer: false,
            });
        }
    }

    // ---- the helper process ----

    fn computer_helper(&mut self, c: &mut ComputerPart, ctx: &egui::Context) -> bool {
        ctx.request_repaint_after(std::time::Duration::from_millis(16));
        let next = |c: &mut ComputerPart| {
            c.step += 1;
            c.since = Instant::now();
            c.frames.clear();
        };
        match c.step {
            0 => {
                if self.idle() && !self.meshes.is_empty() && remote::state() != remote::State::Waiting {
                    c.results
                        .note(format!("Karta, na které okno kreslí: {}", self.adapter));
                    c.results
                        .note(format!("Rozhraní, kterým okno kreslí: {}", self.backend));
                    match remote::state() {
                        remote::State::On => {}
                        s => {
                            let why = match s {
                                remote::State::Failed(w) => w,
                                s => format!("{s:?}"),
                            };
                            c.results.row(
                                Status::Error,
                                "pomocný proces se použil",
                                format!("v tomto běhu není, vše se počítá v okně: {why}"),
                            );
                            c.results.row(
                                Status::Skipped,
                                "operace, která neskončí, jde zrušit",
                                "bez pomocného procesu ji nejde ukončit",
                            );
                            return true;
                        }
                    }
                    c.volume = self.computer_volume();
                    c.calls = remote::served();
                    self.computer_round();
                    next(c);
                } else if c.since.elapsed().as_secs() > 25 {
                    c.results.row(Status::Error, "okno", "do 25 s nebylo připravené");
                    return true;
                }
            }
            1 if self.idle() => {
                let (v, n) = (self.computer_volume(), remote::served() - c.calls);
                c.results.check(
                    n > 0 && v < c.volume - 1.0,
                    "pomocný proces se použil",
                    format!(
                        "zaoblení hrany v něm trvalo {:.2} s ({n} volání)",
                        c.since.elapsed().as_secs_f64()
                    ),
                );
                c.volume = v;
                remote::hang_next(false);
                self.computer_round();
                next(c);
            }
            2 if c.since.elapsed().as_secs_f32() > 2.5 => {
                if self.idle() {
                    c.results.row(
                        Status::Error,
                        "operace, která neskončí, jde zrušit",
                        format!("operace skončila sama: {}", self.status.text),
                    );
                    return true;
                }
                self.computer_shot(c, ctx, "vypocet-bezi");
                c.step += 1;
            }
            3 => {
                // the longest pause between two frames while the operation ran
                let n = c.frames.len();
                let worst = c.frames.iter().skip(1).copied().fold(0.0f32, f32::max);
                c.results.row(
                    if worst < 500.0 {
                        Status::Ok
                    } else {
                        Status::Warning
                    },
                    "okno při nekonečné operaci reaguje",
                    format!("{n} snímků, nejdelší pauza mezi nimi {worst:.0} ms"),
                );
                self.cancel_computation();
                next(c);
            }
            4 if self.idle() => {
                let s = c.since.elapsed().as_secs_f64();
                let same = (self.computer_volume() - c.volume).abs() < 1e-9;
                c.results.check(
                    s < 3.0 && same,
                    "operace, která neskončí, jde zrušit",
                    format!(
                        "zrušená za {s:.2} s, model je {}",
                        if same {
                            "stejný jako před ní"
                        } else {
                            "ZMĚNĚNÝ"
                        }
                    ),
                );
                // (in the frame in which the answer of the cancelled operation came: its cancel must not go on to this one)
                self.computer_round();
                if self.cancelling {
                    c.results.row(
                        Status::Error,
                        "další operace po zrušení",
                        "zrušení předchozí operace platí i pro ni",
                    );
                }
                next(c);
            }
            4 if c.since.elapsed().as_secs() > 12 => {
                c.results.row(
                    Status::Error,
                    "operace, která neskončí, jde zrušit",
                    "12 s po zrušení ještě běžela",
                );
                return true;
            }
            5 if self.idle() => {
                let v = self.computer_volume();
                c.results.check(
                    v < c.volume - 1.0,
                    "další operace po zrušení",
                    format!("proběhla za {:.2} s", c.since.elapsed().as_secs_f64()),
                );
                next(c);
                // the window is closed while another operation that never returns runs: nothing of it may stay
                remote::hang_next(false);
                self.computer_round();
            }
            6 if c.since.elapsed().as_secs_f32() > 0.7 => {
                if self.idle() {
                    c.results.row(
                        crate::computer::Status::Warning,
                        "zavření okna při operaci",
                        "operace, která nikdy neskončí, neběžela, takže zavření při ní se nevyzkoušelo",
                    );
                } else {
                    c.results.note(
                        "Okno se zavřelo, zatímco v pomocném procesu běžela operace, která nikdy neskončí.",
                    );
                }
                return true;
            }
            _ => {}
        }
        false
    }

    // ---- the window that is maximised ----

    fn computer_layout(&self, ctx: &egui::Context) -> Layout {
        let (r, p, v) = (ctx.content_rect(), ctx.pixels_per_point(), self.viewport_rect);
        let i = |x: f32| x.round() as i32;
        Layout {
            window: [i(r.width() * p), i(r.height() * p)],
            view: [i(v.min.x), i(v.min.y), i(v.max.x), i(v.max.y)],
        }
    }

    fn computer_counts(&self) -> Counts {
        Counts {
            remeshes: self.remesh.count,
            meshes_set: self.meshes_set,
            calls: remote::served(),
        }
    }

    fn computer_maximise(&mut self, c: &mut ComputerPart, ctx: &egui::Context) -> bool {
        let now = self.computer_layout(ctx);
        if c.step != 5 && c.step != 6 {
            ctx.request_repaint_after(std::time::Duration::from_millis(8));
        }
        let command = |c: &mut ComputerPart, on: bool| {
            if c.by_size {
                let full = ctx
                    .input(|i| i.viewport().monitor_size)
                    .unwrap_or(Vec2::new(1280.0, 800.0));
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(if on { full } else { NORMAL }));
            } else {
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(on));
            }
            c.layouts.clear();
            c.since = Instant::now();
        };
        // the frame in which the layout became what it is now
        let still = |c: &ComputerPart| c.layouts.iter().rev().take_while(|l| **l == now).count();
        c.layouts.push(now);
        match c.step {
            0 => {
                if self.idle() && !self.meshes.is_empty() && c.since.elapsed().as_secs_f32() > 1.5 {
                    c.start = Some(now);
                    c.results.note(format!(
                        "Okno na začátku {} x {} bodů, měřítko {}",
                        now.window[0],
                        now.window[1],
                        ctx.pixels_per_point()
                    ));
                    command(c, true);
                    c.step = 1;
                } else if c.since.elapsed().as_secs() > 25 {
                    c.results.row(Status::Error, "okno", "do 25 s nebylo připravené");
                    return true;
                }
            }
            // 1: made larger, 3: made smaller again; the layout stands for half a second, or it does not within four
            1 | 3 => {
                let t = c.since.elapsed().as_secs_f32();
                let grown = c.start.is_some_and(|s| now.window != s.window);
                if t < 0.8 {
                    return false;
                }
                if c.step == 1 && c.round == 0 && !grown {
                    if t < 2.5 {
                        return false;
                    }
                    if c.by_size {
                        c.results.row(
                            Status::Skipped,
                            "maximalizace",
                            "okno se nezvětšilo ani maximalizací, ani změnou velikosti",
                        );
                        return true;
                    }
                    // no window manager, or one that does not maximise: the size is changed instead
                    c.by_size = true;
                    c.step = 0;
                    ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(NORMAL));
                    c.since = Instant::now();
                    return false;
                }
                // (where a frame takes a third of a second there are not twelve in four seconds)
                let quiet = still(c) >= 12 || (t >= 3.0 && still(c) >= 3 && c.layouts.len() < 24);
                if !quiet && t < 4.0 {
                    return false;
                }
                // every round: larger than at the start, and back at the size of the start
                let back = c
                    .start
                    .is_some_and(|s| (0..2).all(|i| (now.window[i] - s.window[i]).abs() <= 2));
                let larger = c.start.is_some_and(|s| {
                    (0..2).all(|i| now.window[i] >= s.window[i] - 2)
                        && (0..2).any(|i| now.window[i] > s.window[i] + 2)
                });
                if if c.step == 1 { larger } else { back } {
                    c.sizes_right += 1;
                } else {
                    c.sizes_wrong.push(format!(
                        "{}. {}: okno {} x {}",
                        c.round + 1,
                        if c.step == 1 { "zvětšení" } else { "obnovení" },
                        now.window[0],
                        now.window[1]
                    ));
                }
                if !quiet {
                    c.unsettled += 1;
                }
                if c.step == 1 && !c.by_size {
                    c.maximised_worked = true;
                }
                let n = returns(&c.layouts);
                if n > 0 {
                    let mut seen: Vec<Layout> = Vec::new();
                    for l in &c.layouts {
                        if seen.last() != Some(l) {
                            seen.push(*l);
                        }
                    }
                    c.back_and_forth.push(format!(
                        "{}. kolo, {}: {}",
                        c.round + 1,
                        if c.step == 1 { "zvětšení" } else { "obnovení" },
                        seen.iter()
                            .map(|l| format!("{}x{} [{:?}]", l.window[0], l.window[1], l.view))
                            .collect::<Vec<_>>()
                            .join(" -> ")
                    ));
                }
                c.settle_ms
                    .push(c.frames.iter().rev().take(c.layouts.len()).sum::<f32>());
                let name = format!(
                    "okno-{}-{}",
                    if c.step == 1 { "maximalizovane" } else { "obnovene" },
                    c.round + 1
                );
                self.computer_shot(c, ctx, &name);
                c.step += 1;
            }
            2 | 4 => {
                if let Some((name, img)) = c.images.pop() {
                    c.compared += 1;
                    if [img.size[0] as i32, img.size[1] as i32] != now.window {
                        c.wrong_surface.push(format!(
                            "{name}: plocha {} x {}, okno {} x {}",
                            img.size[0], img.size[1], now.window[0], now.window[1]
                        ));
                    }
                    if one_colour(&img) > 0.995 {
                        c.wrong_surface.push(format!("{name}: prázdný snímek"));
                    }
                }
                if c.step == 2 {
                    command(c, false);
                    c.step = 3;
                } else if c.round + 1 < ROUNDS {
                    c.round += 1;
                    command(c, true);
                    c.step = 1;
                } else {
                    self.computer_resized(c);
                    // the rest: nothing of the test asks for a frame until it is over
                    c.count0 = self.computer_counts();
                    c.drawn = 0;
                    c.layouts.clear();
                    c.since = Instant::now();
                    c.step = 5;
                    ctx.request_repaint_after(REST + std::time::Duration::from_millis(50));
                }
            }
            5 => {
                if c.since.elapsed() < REST {
                    // a frame that the window drew by itself: the end of the rest is asked for again
                    ctx.request_repaint_after(
                        REST.saturating_sub(c.since.elapsed()) + std::time::Duration::from_millis(30),
                    );
                    return false;
                }
                let k = self.computer_counts();
                let made = (k.remeshes - c.count0.remeshes)
                    + (k.meshes_set - c.count0.meshes_set)
                    + (k.calls - c.count0.calls);
                let frames = c.drawn.saturating_sub(1);
                c.results.row(
                    if frames <= 40 { Status::Ok } else { Status::Warning },
                    "10 s klidu: překreslení",
                    format!("okno se samo překreslilo {frames}x"),
                );
                c.results.row(
                    if made == 0 { Status::Ok } else { Status::Error },
                    "10 s klidu: jádro nepočítá",
                    format!(
                        "sítě pro zobrazení {}, výměny sítí {}, volání pomocného procesu {}",
                        k.remeshes - c.count0.remeshes,
                        k.meshes_set - c.count0.meshes_set,
                        k.calls - c.count0.calls
                    ),
                );
                c.results.check(
                    returns(&c.layouts) == 0 && c.layouts.windows(2).all(|w| w[0] == w[1]),
                    "10 s klidu: rozložení stojí",
                    "velikost okna a panelů v klidu",
                );
                c.images.clear();
                self.computer_shot(c, ctx, "klid-0");
                c.step = 6;
            }
            6 => {
                let n = c.images.len();
                if n < 6 && c.asked >= 9 {
                    c.results.row(
                        Status::Warning,
                        "po sobě jdoucí snímky stejné scény",
                        format!("z 9 vyžádaných snímků přišlo jen {n}, neporovnalo se nic"),
                    );
                    return true;
                }
                if n < 6 {
                    c.asked += 1;
                    self.computer_shot(c, ctx, &format!("klid-{n}"));
                    return false;
                }
                let mut most = (0usize, 0u8);
                let mut sizes_differ = false;
                for w in c.images.windows(2) {
                    match difference(&w[0].1, &w[1].1) {
                        Some(d) => most = most.max(d),
                        None => sizes_differ = true,
                    }
                }
                c.results.check(
                    !sizes_differ && most.0 == 0,
                    "po sobě jdoucí snímky stejné scény",
                    if sizes_differ {
                        "snímky mají různou velikost".to_string()
                    } else {
                        format!(
                            "6 snímků za sebou, nejvíc se liší {} bodů (nejvyšší rozdíl barvy {})",
                            most.0, most.1
                        )
                    },
                );
                c.results.note("Co tato zkouška nevidí: snímky bere z kreslicí plochy programu, ne z monitoru. Nepozná problikávání, které vzniká až ve správci oken, v ovladači karty nebo při předání snímku monitoru (černý snímek při změně velikosti, trhání obrazu, HDR a proměnná obnovovací frekvence), ani probliknutí kratší než jeden snímek programu.");
                return true;
            }
            _ => {}
        }
        false
    }

    /// The lines of the five rounds.
    fn computer_resized(&self, c: &mut ComputerPart) {
        let how = if c.by_size {
            "správce oken maximalizaci neprovedl (nebo tu žádný není); místo ní se 5x měnila velikost okna"
        } else {
            "okno bylo 5x maximalizované a obnovené"
        };
        c.results.row(
            if c.maximised_worked {
                Status::Ok
            } else {
                Status::Warning
            },
            "maximalizace",
            how,
        );
        let all = 2 * ROUNDS;
        c.results.check(
            c.sizes_wrong.is_empty() && c.sizes_right == all,
            "velikost po zvětšení a po obnovení",
            if c.sizes_wrong.is_empty() {
                format!("{} z {all} správně", c.sizes_right)
            } else {
                format!("{} z {all} správně; {}", c.sizes_right, c.sizes_wrong.join("; "))
            },
        );
        let slowest = c.settle_ms.iter().copied().fold(0.0f32, f32::max);
        c.results.check(
            c.back_and_forth.is_empty() && c.unsettled == 0,
            "rozložení po změně velikosti",
            if c.back_and_forth.is_empty() && c.unsettled == 0 {
                format!("okno i panely se pokaždé ustálily, žádná velikost se nevracela (sledováno nejvýš {slowest:.0} ms po změně)")
            } else {
                format!("neustálilo se {}x, kolísalo: {}", c.unsettled, c.back_and_forth.join("; "))
            },
        );
        c.results.row(
            if !c.wrong_surface.is_empty() {
                Status::Error
            } else if c.compared < all {
                Status::Warning
            } else {
                Status::Ok
            },
            "kreslicí plocha má velikost okna",
            if c.wrong_surface.is_empty() {
                format!("porovnáno {} z {all} snímků po změně velikosti", c.compared)
            } else {
                c.wrong_surface.join("; ")
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l(w: i32) -> Layout {
        Layout {
            window: [w, 100],
            view: [0, 0, w, 50],
        }
    }

    #[test]
    fn a_layout_that_goes_back_and_forth_is_seen() {
        assert_eq!(returns(&[l(1), l(1), l(2), l(3), l(3)]), 0);
        assert_eq!(returns(&[l(1), l(2), l(1), l(2)]), 2);
    }

    #[test]
    fn pictures_of_one_scene_are_compared_by_their_points() {
        let a = egui::ColorImage::filled([4, 4], Color32::from_rgb(10, 20, 30));
        let mut b = a.clone();
        assert_eq!(difference(&a, &b), Some((0, 0)));
        b.pixels[3] = Color32::from_rgb(10, 60, 30);
        assert_eq!(difference(&a, &b), Some((1, 40)));
        assert_eq!(
            difference(&a, &egui::ColorImage::filled([4, 5], Color32::BLACK)),
            None
        );
        assert!(one_colour(&a) > 0.999 && one_colour(&b) < 0.95);
    }
}

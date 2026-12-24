// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
#![recursion_limit = "256"]
#![deny(unsafe_code)]
// On Windows the program is a window program (no console box on a double click); the command-line modes attach to the console they were started from.
#![cfg_attr(windows, windows_subsystem = "windows")]
#[macro_use]
mod prof;
mod app;
mod assets_index;
mod bench;
mod browser;
mod computer;
#[cfg(unix)]
mod crashlog;
mod diagnose;
mod dirs;
mod ending;
mod exportdialog;
mod filedialog;
mod graphics;
mod guide;
mod i18n;
mod icons;
mod livehost;
mod logging;
mod memwatch;
mod numfield;
mod proctree;
mod session;
mod settings;
mod sketchguides;
mod sketchmode;
mod snapcurves;
mod sound;
mod startup;
mod support;
mod theme;
mod viewlabel;
mod viewport;
mod winconsole;
#[cfg(windows)]
mod winsys;
mod worker;

/// Where bug reports and ideas go.
pub const ISSUES_URL: &str = "https://github.com/MrRolid/Rolidium/issues";
/// Where the source code (and so the licences of the parts) can be found.
pub const SOURCE_URL: &str = "https://github.com/MrRolid/Rolidium";

/// The file with the licences of the libraries, the geometry kernel and the fonts: next to the program (the tar.gz and the Windows zip) or
/// in `../share/doc/rolidium` (the .deb installs it to `/usr/share/doc/rolidium`, the AppImage has the same folders under `usr/`).
pub fn third_party_licenses_path() -> Option<std::path::PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    [
        dir.to_path_buf(),
        dir.join(".."),
        dir.join("../share/doc/rolidium"),
    ]
    .iter()
    .map(|d| d.join("THIRD-PARTY-LICENSES.txt"))
    .find(|p| p.is_file())
}

/// "0.1.1 a1b2c3d": version and build hash.
pub fn version_string() -> String {
    format!(
        "{} {}",
        env!("ROLIDIUM_VERSION_LABEL"),
        env!("ROLIDIUM_BUILD_HASH")
    )
}

/// `--window-size 1280x720` (for tests of the layout); the default is 1280 x 800.
fn window_size(args: &[String]) -> [f32; 2] {
    args.iter()
        .position(|a| a == "--window-size")
        .and_then(|i| args.get(i + 1))
        .and_then(|v| v.split_once('x'))
        .and_then(|(w, h)| Some([w.parse().ok()?, h.parse().ok()?]))
        .unwrap_or([1280.0, 800.0])
}

/// The heavy calls of the kernel run in a helper process, this same program. On Linux it is started from the image that runs now: the file may be replaced by an update while the
/// window is open, and both ends have to be the same version.
fn enable_kernel_process() {
    // (for the tests: another program in the place of the helper)
    if let Some(other) = std::env::var_os("ROLIDIUM_TEST_HELPER") {
        rolidium_kernel::remote::enable(other.into(), &version_string());
        return;
    }
    let image = std::path::PathBuf::from("/proc/self/exe");
    if cfg!(target_os = "linux") && image.exists() {
        rolidium_kernel::remote::enable(image, &version_string());
    } else if let Ok(me) = std::env::current_exe() {
        rolidium_kernel::remote::enable(me, &version_string());
    }
}

/// One program, three modes: the window (default), `rolidium cli ...` (scripts, benchmarks) and `rolidium mcp ...` (the MCP server).
/// A copy or a link named `rolidium-cli` or `rolidium-mcp` behaves like the mode of that name. These modes must not start the window,
/// the logger or anything else that could write to the standard output, which the MCP protocol owns.
fn command_line_mode(args: &[String]) -> Option<i32> {
    let program = std::env::args()
        .next()
        .map(|p| {
            std::path::Path::new(&p)
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default()
        })
        .unwrap_or_default();
    // internal: the heavy calls of the kernel run in a child process of this kind, which a cancel can end (R3-6b, rolidium_kernel::remote)
    if args.first().map(String::as_str) == Some(rolidium_kernel::remote::WORKER_ARG) && args.len() == 1 {
        return Some(rolidium_kernel::remote::worker_main(&version_string()));
    }
    // internal: the mesh generator of the strength analysis runs in a child process of this kind (when the library ends the process, the program goes on; rolidium_fea::set_mesh_worker)
    if args.first().map(String::as_str) == Some(rolidium_netgen::WORKER_ARG) && args.len() == 3 {
        return Some(rolidium_netgen::worker_main(
            std::path::Path::new(&args[1]),
            std::path::Path::new(&args[2]),
        ));
    }
    // the command line computes in its own process (a person ends it by ending it); ROLIDIUM_KERNEL_PROCESS=1 runs the verification with the helper process, as the window does
    if std::env::var_os("ROLIDIUM_KERNEL_PROCESS").is_some_and(|v| v == "1") {
        enable_kernel_process();
        // from the first call on (and the person sees when it is not so)
        if let rolidium_kernel::remote::State::Failed(why) = rolidium_kernel::remote::wait_ready() {
            eprintln!("there is no helper process: {why}");
        }
    }
    if let Ok(me) = std::env::current_exe() {
        rolidium_fea::set_mesh_worker(me);
    }
    // internal: the diagnostics run each graphics backend in a child process of this kind (see diagnose.rs)
    if args.first().map(String::as_str) == Some("--diag-child") && args.len() == 3 {
        return Some(diagnose::child_main(&args[1], std::path::Path::new(&args[2])));
    }
    // `rolidium --verify [--level L0|L1|L2|L3] [--report <path>]`: the verification suite of RLD-VER-001 (no window)
    if args.first().map(String::as_str) == Some("--verify") {
        winconsole::attach();
        // the report says which program it is about: the version and the commit
        return Some(rolidium_cli::verify::entry_for(args.to_vec(), &version_string()));
    }
    let (mode, rest): (&str, Vec<String>) = match program.as_str() {
        "rolidium-cli" => ("cli", args.to_vec()),
        "rolidium-mcp" => ("mcp", args.to_vec()),
        _ => match args.first().map(String::as_str) {
            Some(m @ ("cli" | "mcp" | "mcp-config" | "analyze")) => (m, args[1..].to_vec()),
            _ => return None,
        },
    };
    winconsole::attach();
    // what these modes write to a file for a person (the report of the strength analysis) is in the language of the program: the one of the settings, or ROLIDIUM_LANGUAGE
    let language = std::env::var("ROLIDIUM_LANGUAGE")
        .ok()
        .filter(|l| !l.is_empty())
        .unwrap_or_else(|| settings::Settings::load().language);
    i18n::set_language(&language);
    rolidium_cli::summary::set_translator(i18n::trf);
    Some(match mode {
        "cli" => rolidium_cli::entry::cli(rest),
        "mcp" => rolidium_cli::entry::mcp(rest),
        "analyze" => rolidium_cli::entry::analyze(rest),
        _ => rolidium_cli::entry::mcp_config(rest),
    })
}

fn main() -> eframe::Result {
    let started = std::time::Instant::now();
    {
        let args: Vec<String> = std::env::args().skip(1).collect();
        // the test of the computer (R4-2): this process only watches the parts of the test, which are processes of their own
        if args.iter().any(|a| a == computer::ARG) {
            let Ok(Some(folder)) = option_value(&args, "--selftest") else {
                winconsole::attach();
                eprintln!("--computer belongs to --selftest: rolidium --selftest <folder> --computer");
                std::process::exit(2);
            };
            std::process::exit(computer::run(&args, std::path::Path::new(&folder)));
        }
        if args.first().map(String::as_str) == Some(computer::PART_ARG) && args.len() >= 3 {
            let code = computer::part_main(&args[1], std::path::Path::new(&args[2]), &args);
            rolidium_fea::netgen_mesh::exit(code);
        }
        if let Some(code) = command_line_mode(&args) {
            rolidium_fea::netgen_mesh::exit(code);
        }
    }
    logging::init();
    if std::env::var_os(computer::RESULT_ENV).is_some() {
        proctree::end_with_the_parent();
    }
    if let Some(path) = logging::log_path() {
        winconsole::install_crash_log(path);
    }
    ending::watch_signals();
    // for the GUI tests: the finer mesh of this face is never complete (R3-6b)
    if let Some(f) = std::env::var("ROLIDIUM_TEST_REFUSED_FACE")
        .ok()
        .and_then(|v| v.parse().ok())
    {
        rolidium_kernel::REFUSED_FACE.store(f, std::sync::atomic::Ordering::Relaxed);
    }
    // ROLIDIUM_KERNEL_PROCESS=0: every call of the kernel runs in this process (for the comparison and for the tests)
    if std::env::var_os("ROLIDIUM_KERNEL_PROCESS").is_none_or(|v| v != "0") {
        enable_kernel_process();
    }
    // the strength analysis says in the log what it starts before it starts it (the line is on the disk before the mesh generator runs)
    rolidium_fea::set_log(logging::log_sync);
    let args: Vec<String> = std::env::args().skip(1).collect();
    // `--selftest` without its folder would open an empty window that waits for a user forever (a run under a virtual display hung for hours): say so and stop
    let selftest = match option_value(&args, "--selftest") {
        Ok(v) => v,
        Err(()) => {
            eprintln!("--selftest needs a folder for the screenshots: rolidium --selftest /tmp/selftest");
            std::process::exit(2);
        }
    };
    // options that take a value: the value is not a document name
    let valued = [
        "--selftest",
        "--backend",
        "--diagnose",
        "--window-size",
        computer::WINDOW_ARG,
    ];
    let computer_part = option_value(&args, computer::WINDOW_ARG).ok().flatten();
    let bench_viewport = args.iter().any(|a| a == "--bench-viewport");
    let demo = args.iter().any(|a| a == "--demo");
    // `--live`: the live MCP is switched on when the window starts (the agent that started the window is let in without asking)
    if args.iter().any(|a| a == "--record") {
        livehost::START_RECORD.store(true, std::sync::atomic::Ordering::SeqCst);
    }
    if args.iter().any(|a| a == "--live") {
        livehost::START_LIVE.store(true, std::sync::atomic::Ordering::SeqCst);
    }
    // a document given on the command line: the first argument that is not an option (or the value of --selftest)
    let open_path: Option<std::path::PathBuf> = args
        .iter()
        .enumerate()
        .find(|(i, a)| !a.starts_with('-') && !(*i > 0 && valued.contains(&args[*i - 1].as_str())))
        .map(|(_, a)| a.into());
    let bench_run = args.iter().any(|a| a == "--bench");
    app::BENCH_RUN.store(bench_run, std::sync::atomic::Ordering::Relaxed);
    if bench_run && open_path.is_none() {
        eprintln!("--bench needs a file: rolidium --bench model.rolidium");
        std::process::exit(2);
    }
    let exit_after_first_frame = args.iter().any(|a| a == "--measure-start") || bench_run;
    if args
        .iter()
        .any(|a| a == "--version" || a == "-V" || a == "--help" || a == "-h" || a == "--diagnose")
    {
        winconsole::attach();
    }
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("rolidium {}", version_string());
        return Ok(());
    }
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!(
            "rolidium - direct modeling CAD (Alpha - developer version)\n\n\
             USAGE: rolidium [file.rolidium] [--demo] [--live] [--record] [--version] [--selftest <dir>] [--measure-start] [--bench-viewport]\n\
             rolidium cli ...       the command-line tool (rolidium cli help)\n\
             rolidium mcp --root <dir>   the MCP server for AI assistants (docs/MCP.md)\n\
             rolidium mcp-config    prints ready-made commands that connect the MCP server to a client\n\n\
             file.rolidium      open this document at start (the program starts with an empty document otherwise)\n\
             --demo             start with a 40 x 30 x 20 mm box\n\
             --record           start in the recording mode (the view only, 1920 x 1080; F10 leaves it)\n\
             --live             switch the Live MCP on (an AI agent builds in this window, docs/MCP-LIVE.md)\n\
             \
             --backend <b>      graphics backend: auto, dx12, vulkan or gl (default: the setting, else auto)\n\
             --diagnose [file]  save the graphics diagnostics (adapters, log, test pictures) as a zip and exit\n\
             --window-size WxH  size of the window at start, e.g. 1280x720\n\
             --selftest <dir>   drive the main tools automatically, save screenshots into <dir>, exit 0 on success\n\
             --selftest <dir> --computer   test this computer (at most 20 minutes): one zip with the report in <dir>\n\
             --measure-start    print the time to the first rendered frame and exit\n\
             --bench <file>     open the file, time the first frame with content, turn the view for 5 s and time the frames; print the\n\
                                result with the graphics adapter and the backend, write it to rolidium.log and exit\n\
             --bench-viewport   render 1 000 000 triangles for 10 s with vsync off, print and save rolidium-bench.txt"
        );
        return Ok(());
    }
    logging::log_sync(&format!(
        "starting: Rolidium {} on {}",
        version_string(),
        diagnose::system_version()
    ));
    let mut settings = settings::Settings::load();
    i18n::set_language(&settings.language);
    // the report that an agent asks for through the live window is in the language of the window
    rolidium_cli::summary::set_translator(i18n::trf);
    // R3-1: new bodies are named in the language of the window (the command line and the server keep English names)
    rolidium_doc::set_name_words(i18n::body_name_word);
    let backend = graphics::chosen_backend(&args, &settings.backend);
    if let Some(i) = args.iter().position(|a| a == "--diagnose") {
        let path = args
            .get(i + 1)
            .filter(|a| !a.starts_with('-'))
            .map_or_else(diagnose::default_path, std::path::PathBuf::from);
        return match diagnose::write_zip(
            &path,
            None,
            backend.name(),
            &settings::Settings::load().diagnostic_text(),
            &diagnose::summary_text(
                &diagnose::SummaryInput {
                    backend_setting: settings.backend.clone(),
                    forced_by: graphics::forced_by(&args, &settings.backend),
                    blocked: settings
                        .backend_blocked
                        .iter()
                        .map(|b| b.backend.clone())
                        .collect(),
                    threads_setting: settings.threads,
                    threads_used: rolidium_kernel::par::resolve(settings.threads as usize),
                    language: settings.language.clone(),
                    ..Default::default()
                },
                &diagnose::machine(),
            ),
        ) {
            Ok(()) => {
                println!("diagnostics written to {}", path.display());
                Ok(())
            }
            Err(e) => {
                eprintln!("cannot write the diagnostics: {e}");
                std::process::exit(1);
            }
        };
    }
    logging::log(&format!("graphics backend setting: {}", backend.name()));
    // --- the safe start of the graphics (see startup.rs) ---
    // ROLIDIUM_TEST_ORDER=windows: the Windows order of backends on any system (used to test the safeguard)
    let windows = cfg!(windows) || std::env::var("ROLIDIUM_TEST_ORDER").is_ok_and(|v| v == "windows");
    if backend == rolidium_render::BackendChoice::Auto
        && graphics::backend_given(&args)
        && !settings.backend_blocked.is_empty()
    {
        logging::log("--backend auto: the remembered skipped backends are forgotten");
        settings.backend_blocked.clear();
        settings.save();
    }
    let state_dir = logging::state_dir();
    let stale = state_dir
        .as_deref()
        .map(|d| startup::scan_stale(d, env!("CARGO_PKG_VERSION")))
        .unwrap_or_default();
    for m in &stale {
        logging::log_sync(&format!(
            "an earlier start with backend {} did not get through (adapter '{}', driver '{}')",
            m.backend, m.adapter, m.driver
        ));
    }
    let mut failed: Vec<String> = std::env::var(startup::FAILED_ENV)
        .unwrap_or_default()
        .split(',')
        .filter(|s| !s.is_empty())
        .map(String::from)
        .collect();
    if backend == rolidium_render::BackendChoice::Auto {
        let new = startup::register_failures(windows, &mut settings.backend_blocked, &stale);
        if !new.is_empty() {
            settings.save();
            failed.extend(new);
        }
    }
    let steps = startup::plan(windows, backend, &settings.backend_blocked);
    logging::log_sync(&format!(
        "graphics: order of backends: {}",
        steps
            .iter()
            .map(|s| format!(
                "{}{}",
                s.backend.name(),
                if s.hardware_only { " (card)" } else { "" }
            ))
            .collect::<Vec<_>>()
            .join(", ")
    ));
    let Some((step, found)) = startup::select(&steps, |s| startup::probe(s, state_dir.as_deref())) else {
        startup::finish();
        let text = startup::nothing_works_text(logging::log_path().as_deref(), &settings.backend_blocked);
        logging::log_sync("graphics: no backend worked, showing the message");
        winconsole::message_box(&startup::window_title(), &text);
        std::process::exit(1);
    };
    if windows {
        startup::set_notice(failed.clone(), step.backend.name().to_string());
    }
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("Rolidium - direct modeling CAD (Alpha - developer version)")
            .with_app_id("rolidium")
            .with_icon(std::sync::Arc::new(eframe::egui::IconData {
                rgba: include_bytes!("../../../assets/appicon/rolidium-128.rgba").to_vec(),
                width: 128,
                height: 128,
            }))
            .with_inner_size(window_size(&args))
            .with_min_inner_size([640.0, 400.0]),
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };
    let mut options = options;
    options.wgpu_options.wgpu_setup = graphics::wgpu_setup(step);
    let cap = settings::Settings::load().fps_cap;
    let sync = settings::synchronised(&cap) && !bench_viewport;
    options.wgpu_options.surface.present_mode = if sync {
        eframe::wgpu::PresentMode::Fifo
    } else {
        eframe::wgpu::PresentMode::AutoNoVsync
    };
    let _ = settings::PRESENT.set(
        if sync {
            "Fifo (every frame waits for the monitor)"
        } else {
            "AutoNoVsync (Immediate or Mailbox: no waiting for the monitor)"
        }
        .to_string(),
    );
    let result = eframe::run_native(
        "rolidium",
        options,
        Box::new(move |cc| {
            let mut app = app::App::new(
                cc,
                started,
                selftest.map(Into::into),
                exit_after_first_frame,
                bench_viewport,
                open_path,
                demo || computer_part.is_some(),
            );
            if let Some(part) = computer_part {
                app.start_computer_part(&part);
            }
            Ok(Box::new(app))
        }),
    );
    let drawn = startup::frames_drawn();
    // (not when the window could not be made: the next graphics is tried then, or a message waits for the person)
    if result.is_ok() || drawn {
        ending::begin();
    }
    startup::finish();
    let Err(e) = result else { ending::now(0) };
    logging::log_sync(&format!("window start-up error: {e}"));
    if drawn {
        return Err(e); // the window ran; this is not a start-up problem
    }
    // the window could not be created with this backend: remember it and start again with the next one
    // only a graphics error counts against the backend (a missing display or the like says nothing about it)
    let graphics_error = matches!(e, eframe::Error::Wgpu(_));
    if graphics_error
        && backend == rolidium_render::BackendChoice::Auto
        && steps.len() > 1
        && startup::restarts() < 8
    {
        startup::block_now(&mut settings, step.backend.name(), &found.adapter, &found.driver);
        failed.push(step.backend.name().to_string());
        if startup::restart(&args, &failed) {
            std::process::exit(0);
        }
    }
    let text = if graphics_error {
        format!(
            "{e}\n\n{}",
            startup::nothing_works_text(logging::log_path().as_deref(), &settings.backend_blocked)
        )
    } else {
        format!(
            "{e}\n\n{}",
            logging::log_path().map_or_else(String::new, |p| p.display().to_string())
        )
    };
    winconsole::message_box(&startup::window_title(), &text);
    std::process::exit(1);
}

/// The value of an option that takes one (`--selftest <dir>`): `None` when the option is not given, an error when it is given without a value (the last argument, or another
/// option after it).
fn option_value(args: &[String], name: &str) -> Result<Option<String>, ()> {
    let Some(i) = args.iter().position(|a| a == name) else {
        return Ok(None);
    };
    match args.get(i + 1) {
        Some(v) if !v.starts_with("--") => Ok(Some(v.clone())),
        _ => Err(()),
    }
}

#[cfg(test)]
mod option_tests {
    use super::option_value;

    fn args(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn selftest_without_its_folder_is_an_error_not_an_empty_window() {
        assert_eq!(option_value(&args(&["--selftest"]), "--selftest"), Err(()));
        assert_eq!(
            option_value(&args(&["--selftest", "--demo"]), "--selftest"),
            Err(())
        );
        assert_eq!(
            option_value(&args(&["--selftest", "/tmp/shots"]), "--selftest"),
            Ok(Some("/tmp/shots".to_string()))
        );
        assert_eq!(option_value(&args(&["model.rolidium"]), "--selftest"), Ok(None));
    }
}

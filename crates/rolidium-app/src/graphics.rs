// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! How the window gets its graphics: backend choice, adapter selection (a real graphics card beats a software
//! renderer) and logging of every graphics error.

use crate::logging::{log, log_sync};
use eframe::egui_wgpu::{WgpuSetup, WgpuSetupCreateNew};
use rolidium_render::wgpu;
use rolidium_render::{adapter_rank, is_software, BackendChoice, Step};
use std::sync::Arc;

/// The backend to use: `--backend` wins over the environment variable `ROLIDIUM_BACKEND`, which wins over the setting.
pub fn chosen_backend(args: &[String], setting: &str) -> BackendChoice {
    let from_arg = args
        .iter()
        .position(|a| a == "--backend")
        .and_then(|i| args.get(i + 1))
        .map(String::as_str);
    let env = std::env::var("ROLIDIUM_BACKEND").ok();
    let text = from_arg.or(env.as_deref()).unwrap_or(setting);
    BackendChoice::parse(text).unwrap_or_else(|| {
        log(&format!("unknown backend '{text}', using auto"));
        BackendChoice::Auto
    })
}

/// Who fixed the interface (so that it was not chosen automatically): the command line, the environment or the setting.
pub fn forced_by(args: &[String], setting: &str) -> Option<String> {
    if args.iter().any(|a| a == "--backend") {
        Some("command line".into())
    } else if std::env::var("ROLIDIUM_BACKEND").is_ok_and(|v| v != "auto") {
        Some("environment variable ROLIDIUM_BACKEND".into())
    } else if setting != "auto" {
        Some("setting".into())
    } else {
        None
    }
}

/// Whether the user named a backend on the command line or in the environment (`--backend auto` then means "forget the skips").
pub fn backend_given(args: &[String]) -> bool {
    args.iter().any(|a| a == "--backend") || std::env::var("ROLIDIUM_BACKEND").is_ok()
}

/// wgpu setup for eframe for one step: exactly the backend of the step (an instance with one backend only, so no other driver is
/// loaded), and with `hardware_only` software adapters are refused.
pub fn wgpu_setup(step: Step) -> WgpuSetup {
    let hardware_only = step.hardware_only;
    let mut setup = WgpuSetupCreateNew::without_display_handle();
    setup.instance_descriptor.backends = step.backend.backends();
    log_sync(&format!(
        "graphics: handing over to the window library: instance for {}, then adapter, device and surface",
        step.backend.name()
    ));
    let default_descriptor = setup.device_descriptor.clone();
    setup.device_descriptor = Arc::new(move |adapter| {
        let i = adapter.get_info();
        log_sync(&format!(
            "graphics: creating the device on {} ({:?})",
            i.name, i.backend
        ));
        default_descriptor(adapter)
    });
    setup.native_adapter_selector = Some(Arc::new(move |adapters, surface| {
        log_sync("graphics: choosing the adapter for the window");
        let mut usable: Vec<&wgpu::Adapter> = adapters
            .iter()
            .filter(|a| surface.is_none_or(|s| a.is_surface_supported(s)))
            .filter(|a| !(hardware_only && is_software(&a.get_info())))
            .collect();
        usable.sort_by_key(|a| std::cmp::Reverse(adapter_rank(&a.get_info())));
        for a in adapters {
            let i = a.get_info();
            log(&format!(
                "graphics adapter found: {} ({:?}, {:?}){}",
                i.name,
                i.backend,
                i.device_type,
                if surface.is_none_or(|s| a.is_surface_supported(s)) {
                    ""
                } else {
                    " - cannot draw to this window"
                }
            ));
        }
        usable
            .first()
            .map(|a| (*a).clone())
            .ok_or_else(|| "no graphics adapter can draw to the window".to_string())
    }));
    WgpuSetup::CreateNew(setup)
}

/// The graphics errors of this session: the text of each kind and how many times it came (D177: a target that was not there made the same error in every
/// frame, hundreds of lines; now the first one is written whole and the others are only counted).
static ERRORS: std::sync::Mutex<Vec<(String, u64)>> = std::sync::Mutex::new(Vec::new());

/// The kind of an error: its text without numbers (the same error of another frame or object is the same kind).
fn error_kind(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_ascii_digit())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Counts an error; true when it is the first of its kind (then it is written whole).
fn count_error(text: &str) -> bool {
    let kind = error_kind(text);
    let mut all = ERRORS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(e) = all.iter_mut().find(|(k, _)| *k == kind) {
        e.1 += 1;
        false
    } else {
        all.push((kind, 1));
        true
    }
}

/// The kinds of graphics errors that came more than once, with their counts (the first line of each), for the diagnostics and the end of the session.
pub fn repeated_errors() -> Vec<(String, u64)> {
    let all = ERRORS.lock().unwrap_or_else(|e| e.into_inner());
    all.iter()
        .filter(|(_, n)| *n > 1)
        .map(|(k, n)| (k.chars().take(120).collect(), *n))
        .collect()
}

/// How many graphics errors came in this session.
pub fn error_count() -> u64 {
    ERRORS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .map(|(_, n)| n)
        .sum()
}

/// Writes the counts of the errors that came again (at the end of the session).
pub fn log_repeated_errors() {
    for (k, n) in repeated_errors() {
        log(&format!("graphics error came {n} times in this session: {k}"));
    }
}

/// Writes every kind of graphics error (validation, pipeline creation, device loss) to the log once; the repeats are counted.
pub fn install_error_logging(device: &wgpu::Device) {
    device.on_uncaptured_error(Arc::new(|e| {
        let text = e.to_string();
        if count_error(&text) {
            log(&format!("graphics error: {text}"));
        }
    }));
    device.set_device_lost_callback(|reason, message| {
        log(&format!("graphics device lost ({reason:?}): {message}"))
    });
}

pub fn is_software_adapter(info: &wgpu::AdapterInfo) -> bool {
    is_software(info)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_error_of_every_frame_is_written_once_and_counted() {
        let one = "Validation Error\n\nCaused by:\n  In a CommandEncoder, label = 'encoder'\n    In a pass parameter\n      TextureView with '' label is invalid";
        let kind = error_kind(one);
        let before = ERRORS
            .lock()
            .unwrap()
            .iter()
            .find(|(k, _)| *k == kind)
            .map(|e| e.1)
            .unwrap_or(0);
        let first = count_error(one);
        assert_eq!(first, before == 0);
        for _ in 0..299 {
            assert!(!count_error(one), "a repeat is only counted");
        }
        // the same error with another number in it is the same kind
        assert!(!count_error(
            &one.replace("label = 'encoder'", "label = 'encoder7'")
        ));
        assert!(repeated_errors().iter().any(|(_, n)| *n >= 300));
        assert!(count_error(
            "Out of Memory: a kind of its own that came for the first time in this test"
        ));
    }
}

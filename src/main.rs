//! Keyboard to Mouse.
//!
//! A keyboard-driven cursor: one modifier opens a full-display 10 × 30 grid
//! on the monitor under the pointer. Choose a column, row and subcell, then
//! press an action key; nothing clicks until that fourth, action-ready step.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod action;
mod config;
mod grid;
mod hover;
mod icon;
mod input;
mod overlay;
mod platform;
mod state;
mod theme;
mod ui;

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::{Arc, Mutex};

use config::Config;
use platform::Shared;
use state::SharedState;

const HELP: &str = "\
Keyboard to Mouse

USAGE:
    k2m [OPTIONS]

OPTIONS:
    --screenshot <DIR>     Render five settings pages and six actual overlay states
                           into fresh PNG files in DIR, then exit with success only
                           after validating the batch. Never reads or writes saved
                           settings or starts the input tap. Refuses existing output
                           names; failures and timeouts exit nonzero. (Also:
                           K2M_SHOT_DIR=<DIR>.)
    --export-icon <FILE>   Write the 1024x1024 app icon as a PNG and exit.
    -h, --help             Show this help.
    -V, --version          Show the version.

The overlay hotkey defaults to Right Command on macOS. A clean tap opens the
grid on the display where the pointer is. Choose a column (A–;), then a row
(Q–/) to open that cell's 3 × 10 subgrid. Standard mode highlights a subcell
on the third key; G/H click, D/T double/triple click, M/B/F middle/Back/Forward
click, and Space or Enter moves without clicking. Quick mode opens from its
paired modifier and mouse button, then clicks with that button on any valid
third key. Backspace steps back; Esc closes without acting. Hover mode uses
its own modifier and direction bindings. macOS only; other targets have no
native input backend.
";

enum Command {
    Run { shot_dir: Option<PathBuf> },
    ExportIcon(PathBuf),
    Help,
    Version,
}

fn parse_args() -> Result<Command, String> {
    let mut args = std::env::args().skip(1);
    let mut shot_dir: Option<PathBuf> = std::env::var_os("K2M_SHOT_DIR").map(PathBuf::from);

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--screenshot" => {
                let dir = args
                    .next()
                    .ok_or_else(|| "--screenshot needs a directory".to_owned())?;
                shot_dir = Some(PathBuf::from(dir));
            }
            "--export-icon" => {
                let path = args
                    .next()
                    .ok_or_else(|| "--export-icon needs an output path".to_owned())?;
                if let Some(rest) = args.next() {
                    return Err(format!("unexpected argument: {rest}"));
                }
                return Ok(Command::ExportIcon(PathBuf::from(path)));
            }
            "-h" | "--help" => return Ok(Command::Help),
            "-V" | "--version" => return Ok(Command::Version),
            other => return Err(format!("unknown argument: {other}")),
        }
    }

    Ok(Command::Run { shot_dir })
}

fn export_icon(path: &std::path::Path) -> Result<(), String> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .map_err(|err| format!("Could not create {}: {err}", parent.display()))?;
    }
    let size = 1024u32;
    let rgba = icon::render(size);
    image::save_buffer(path, &rgba, size, size, image::ColorType::Rgba8)
        .map_err(|err| format!("Could not write {}: {err}", path.display()))?;
    println!("Wrote {}×{size} icon to {}", size, path.display());
    Ok(())
}

fn init_logging(shot_mode: bool) {
    let default_filter = if shot_mode {
        "k2m=info,eframe=warn,egui_winit=warn,winit=warn"
    } else {
        "k2m=info,eframe=warn,egui_winit=error,winit=error"
    };
    let _ =
        env_logger::Builder::from_env(env_logger::Env::default().default_filter_or(default_filter))
            .format_timestamp_millis()
            .try_init();
}

fn run(shot_dir: Option<PathBuf>) -> Result<(), String> {
    let capturing = shot_dir.is_some();
    init_logging(capturing);

    let config = if capturing {
        Config::default()
    } else {
        Config::load()
    };

    let shared: Shared = Arc::new(Mutex::new(SharedState::new(config.clone())));
    let capture = if let Some(dir) = &shot_dir {
        ui::prepare_capture_directory(dir)?;
        Some(Arc::new(Mutex::new(ui::new_capture(
            dir,
            config.scrim_opacity,
        ))))
    } else {
        None
    };

    // Start the platform backend (permission watcher + global input tap on macOS).
    // Screenshot runs drive the UI directly and stay out of the real keyboard.
    if !capturing {
        platform::start(shared.clone());
    }
    #[cfg(target_os = "macos")]
    platform::prepare_native_application();

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Keyboard to Mouse")
            .with_app_id("keyboard-to-mouse")
            .with_inner_size([1160.0, 800.0])
            .with_min_inner_size([1024.0, 700.0])
            .with_active(false)
            .with_taskbar(false)
            .with_icon(Arc::new(icon::window_icon())),
        centered: true,
        persist_window: false,
        ..Default::default()
    };

    let shared_for_app = shared.clone();
    let capture_for_app = capture.clone();
    let native_result = eframe::run_native(
        "Keyboard to Mouse",
        options,
        Box::new(move |cc| {
            #[cfg(target_os = "macos")]
            if !capturing {
                platform::install_tray(cc.egui_ctx.clone());
            }
            let app = ui::K2mApp::new(
                cc,
                shared_for_app.clone(),
                config.clone(),
                capture_for_app.clone(),
            );
            Ok(Box::new(app))
        }),
    );
    platform::shutdown();
    let native_error = native_result
        .err()
        .map(|err| format!("Keyboard to Mouse could not start its window: {err}"));
    let capture_error = capture.as_ref().and_then(|capture| {
        let (mut state, poisoned) = match capture.lock() {
            Ok(guard) => (guard, false),
            Err(err) => (err.into_inner(), true),
        };
        state.cancel_if_running();
        if poisoned {
            return Some(
                "Keyboard to Mouse screenshot capture lock was poisoned; batch cannot be verified"
                    .to_owned(),
            );
        }
        match state.outcome() {
            Some(Ok(())) => None,
            Some(Err(err)) => Some(err.clone()),
            None => Some(
                "Keyboard to Mouse screenshot batch ended without a successful capture outcome"
                    .to_owned(),
            ),
        }
    });
    match (native_error, capture_error) {
        (Some(native), Some(capture)) => Err(format!("{native} ({capture})")),
        (Some(native), None) => Err(native),
        (None, Some(capture)) => Err(capture),
        (None, None) => Ok(()),
    }
}

fn main() -> ExitCode {
    match parse_args() {
        Ok(Command::Help) => {
            println!("{HELP}");
            ExitCode::SUCCESS
        }
        Ok(Command::Version) => {
            println!("Keyboard to Mouse {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Ok(Command::ExportIcon(path)) => match export_icon(&path) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("k2m: {err}");
                ExitCode::FAILURE
            }
        },
        Ok(Command::Run { shot_dir }) => {
            // On non-macOS builds the backend is a stub; the GUI still runs.
            match run(shot_dir) {
                Ok(()) => ExitCode::SUCCESS,
                Err(err) => {
                    eprintln!("k2m: {err}");
                    ExitCode::FAILURE
                }
            }
        }
        Err(err) => {
            eprintln!("k2m: {err}\n\nTry `k2m --help`.");
            ExitCode::FAILURE
        }
    }
}

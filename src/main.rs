//! K2M — keyboard two mouse.
//!
//! A keyboard-driven cursor: one modifier opens a 26 × 26 A–Z grid on the
//! display under the pointer; two letters pick a cell and a third key clicks,
//! right-clicks or simply moves there.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod action;
mod config;
mod grid;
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
K2M — keyboard two mouse

USAGE:
    k2m [OPTIONS]

OPTIONS:
    --screenshot <DIR>     Render every settings page and several overlay states
                           into PNG files in DIR, then exit. Never touches your
                           saved settings. (Also: K2M_SHOT_DIR=<DIR>.)
    --export-icon <FILE>   Write the 1024x1024 app icon as a PNG and exit.
    -h, --help             Show this help.
    -V, --version          Show the version.

The overlay hotkey defaults to Right Command on macOS. Press it to open the
grid on the display where the pointer is; type a column (A–Z), a row (A–Z),
then G (left click), H (right click), D (double), T (triple), M (middle),
B (back), F (forward) or Space (move only). Backspace steps back, Esc closes.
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

    if let Some(dir) = &shot_dir {
        std::fs::create_dir_all(dir).map_err(|err| {
            format!(
                "Could not create screenshot directory {}: {err}",
                dir.display()
            )
        })?;
    }

    let config = if capturing {
        Config::default()
    } else {
        Config::load()
    };

    let shared: Shared = Arc::new(Mutex::new(SharedState::new(config.clone())));

    // Start the platform backend (permission watcher + global input tap on macOS).
    // Screenshot runs drive the UI directly and stay out of the real keyboard.
    if !capturing {
        platform::start(shared.clone());
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("K2M")
            .with_app_id("K2M")
            .with_inner_size([1160.0, 800.0])
            .with_min_inner_size([1024.0, 700.0])
            .with_icon(Arc::new(icon::window_icon())),
        centered: true,
        persist_window: false,
        ..Default::default()
    };

    let shared_for_app = shared.clone();
    let shot_for_app = shot_dir;
    eframe::run_native(
        "K2M",
        options,
        Box::new(move |cc| {
            let app = ui::K2mApp::new(
                cc,
                shared_for_app.clone(),
                config.clone(),
                shot_for_app.clone(),
            );
            platform::bring_app_to_front();
            Ok(Box::new(app))
        }),
    )
    .map_err(|err| format!("K2M could not start its window: {err}"))?;
    Ok(())
}

fn main() -> ExitCode {
    match parse_args() {
        Ok(Command::Help) => {
            println!("{HELP}");
            ExitCode::SUCCESS
        }
        Ok(Command::Version) => {
            println!("k2m {}", env!("CARGO_PKG_VERSION"));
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

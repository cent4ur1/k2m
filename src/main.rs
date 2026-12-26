use std::path::PathBuf;

use k2m::core::config::{ClickMode, Config};
use k2m::core::grid::{DEFAULT_PALETTE, MAX_OPACITY, MIN_OPACITY, Rect};
use k2m::core::keys::OsKind;
use k2m::core::logging::AppLogger;
use k2m::core::state::GridStage;
use k2m::platform::{LaunchOptions, current_os_description, run_app};
use k2m::render::canvas::RgbaBuffer;
use k2m::render::egui_software::{EguiSoftwareRenderer, render_egui_frame};
use k2m::render::overlay::{
    OverlayRenderParams, hover_badge_rect, render_hover_badge, render_overlay,
};
use k2m::ui::settings::{SETTINGS_HEIGHT_PTS, SETTINGS_WIDTH_PTS, SettingsState, SettingsTab};
use k2m::ui::theme;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut options = LaunchOptions::default();
    let mut screenshot_dir: Option<PathBuf> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--version" | "-V" => {
                println!("Key to Mouse (K2M) v{}", env!("CARGO_PKG_VERSION"));
                return;
            }
            "--help" | "-h" => {
                print_help();
                return;
            }
            "--hidden" => {
                options.start_hidden_override = Some(true);
            }
            "--settings" => {
                options.open_settings_immediately = true;
            }
            "--trigger" => {
                if let Some(cmd) = args.get(i + 1) {
                    #[cfg(target_os = "linux")]
                    {
                        if let Err(err) = k2m::platform::linux::ipc::send_trigger(cmd) {
                            eprintln!("{err}");
                            std::process::exit(1);
                        }
                        return;
                    }
                    #[cfg(not(target_os = "linux"))]
                    {
                        let _ = cmd;
                        eprintln!("--trigger IPC is used on Linux (Wayland/X11) sessions.");
                        std::process::exit(2);
                    }
                } else {
                    eprintln!(
                        "--trigger requires a command: grid | quick-left | quick-right | hover | settings"
                    );
                    std::process::exit(2);
                }
            }
            "--render-screenshots" => {
                if let Some(dir) = args.get(i + 1) {
                    screenshot_dir = Some(PathBuf::from(dir));
                    i += 1;
                } else {
                    eprintln!("--render-screenshots requires an output directory");
                    std::process::exit(2);
                }
            }
            other => {
                eprintln!("Unknown option: {other}");
                print_help();
                std::process::exit(2);
            }
        }
        i += 1;
    }

    if let Some(dir) = screenshot_dir {
        if let Err(err) = render_verification_screenshots(&dir) {
            eprintln!("Failed to render verification screenshots: {err}");
            std::process::exit(1);
        }
        return;
    }

    let config = Config::load_or_default();
    let logger = AppLogger::default_instance();
    if let Err(err) = run_app(config, logger, options) {
        eprintln!("Key to Mouse failed to start: {err}");
        std::process::exit(1);
    }
}

fn print_help() {
    println!(
        "Key to Mouse (K2M) v{}\n\
         Control the mouse pointer entirely from the keyboard.\n\n\
         USAGE:\n\
         \tk2m [OPTIONS]\n\n\
         OPTIONS:\n\
         \t--hidden                     Start hidden in the menu bar / system tray\n\
         \t--settings                   Open the Settings window on launch\n\
         \t--trigger <CMD>              Trigger a running Linux instance (grid|quick-left|quick-right|hover|settings)\n\
         \t--render-screenshots <DIR>   Render overlay and Settings PNGs for visual inspection\n\
         \t-V, --version                Print version information\n\
         \t-h, --help                   Print this help message",
        env!("CARGO_PKG_VERSION")
    );
}

fn render_verification_screenshots(out_dir: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(out_dir)?;

    // Build a realistic sample desktop backdrop to verify translucency at 10%, 55%, and 96%.
    let w = 1440u32;
    let h = 900u32;
    let backdrop = make_sample_desktop_backdrop(w, h);

    for (name, opacity, tinted, stage) in [
        (
            "overlay-50-clear.png",
            0.50f32,
            false,
            GridStage::AwaitingColumn,
        ),
        (
            "overlay-10.png",
            MIN_OPACITY,
            false,
            GridStage::AwaitingColumn,
        ),
        (
            "overlay-100.png",
            MAX_OPACITY,
            false,
            GridStage::AwaitingColumn,
        ),
        (
            "overlay-custom-colors.png",
            0.50f32,
            true,
            GridStage::AwaitingColumn,
        ),
        (
            "overlay-subgrid.png",
            0.50f32,
            false,
            GridStage::AwaitingSubCell { col: 2, row: 12 },
        ),
    ] {
        let ov = render_overlay(OverlayRenderParams {
            width: w,
            height: h,
            scale_factor: 1.0,
            opacity,
            fade_factor: 1.0,
            stage,
            column_tints_enabled: tinted,
            column_colors: DEFAULT_PALETTE,
            column_colors_mirrored: false,
        });
        let comp = ov.composite_over(&backdrop);
        comp.save_png(&out_dir.join(name))?;
    }

    // Composite the "Hover Mode" top-center indicator box over the desktop backdrop.
    {
        let badge = render_hover_badge(1.0);
        let visible = Rect::new(0.0, 28.0, f64::from(w), f64::from(h - 28));
        let rect = hover_badge_rect(visible);
        let mut layer = RgbaBuffer::new_transparent(w, h);
        let ox = rect.x.round() as i32;
        let oy = rect.y.round() as i32;
        for by in 0..badge.height {
            for bx in 0..badge.width {
                let idx = ((by * badge.width + bx) * 4) as usize;
                let px = [
                    badge.data[idx],
                    badge.data[idx + 1],
                    badge.data[idx + 2],
                    badge.data[idx + 3],
                ];
                layer.blend_premul(ox + bx as i32, oy + by as i32, px);
            }
        }
        layer
            .composite_over(&backdrop)
            .save_png(&out_dir.join("overlay-hover-badge.png"))?;
    }

    // Render all Settings tabs (including both Standard and Quick modes on Actions tab).
    let ctx = egui::Context::default();
    let mut renderer = EguiSoftwareRenderer::new();
    let mut state = SettingsState::new(OsKind::current());
    if let Some((iw, ih, rgba)) = k2m::icons::decode_app_icon_128() {
        state.set_app_icon(&ctx, iw as usize, ih as usize, &rgba);
    }

    #[cfg(target_os = "macos")]
    let caps = k2m::platform::macos::permissions::build_capability_report();
    #[cfg(not(target_os = "macos"))]
    let caps = k2m::platform::CapabilityReport {
        os_label: current_os_description(),
        backend_name: "Preview Backend",
        is_untested_preview: true,
        permissions: Vec::new(),
        workspace_note: None,
        limitations: Vec::new(),
    };
    let _ = current_os_description();

    let mut cfg = Config::default();
    let tab_cases = [
        (
            "settings-introduction.png",
            SettingsTab::Introduction,
            ClickMode::Standard,
        ),
        (
            "settings-general.png",
            SettingsTab::General,
            ClickMode::Standard,
        ),
        (
            "settings-appearance.png",
            SettingsTab::Appearance,
            ClickMode::Standard,
        ),
        (
            "settings-actions-standard.png",
            SettingsTab::Actions,
            ClickMode::Standard,
        ),
        (
            "settings-actions-quick.png",
            SettingsTab::Actions,
            ClickMode::Quick,
        ),
        (
            "settings-about.png",
            SettingsTab::About,
            ClickMode::Standard,
        ),
    ];

    for (file, tab, mode) in tab_cases {
        state.active_tab = tab;
        cfg.click_mode = mode;
        // Run two frames so egui layout settles cleanly on first render.
        let mut last = None;
        for _ in 0..2 {
            let (buf, _) = render_egui_frame(
                &ctx,
                &mut renderer,
                SETTINGS_WIDTH_PTS,
                SETTINGS_HEIGHT_PTS,
                2.0,
                theme::CLEAR_PREMUL,
                |ctx| {
                    let _ = state.ui(ctx, &mut cfg, &caps, false);
                },
            );
            last = Some(buf);
        }
        if let Some(buf) = last {
            buf.save_png(&out_dir.join(file))?;
        }
    }

    Ok(())
}

fn make_sample_desktop_backdrop(w: u32, h: u32) -> RgbaBuffer {
    let mut bg = RgbaBuffer::new_solid(w, h, 36, 40, 48, 255);
    // Light browser window on the left half + dark terminal & video panel on the right half
    // to verify legibility across light and dark desktop content.
    bg.fill_rect_rgb(
        24,
        40,
        (w / 2) as i32 - 12,
        h as i32 - 24,
        k2m::core::grid::Rgb::new(236, 238, 242),
        1.0,
    );
    bg.fill_rect_rgb(
        24,
        40,
        (w / 2) as i32 - 12,
        82,
        k2m::core::grid::Rgb::new(212, 216, 224),
        1.0,
    );
    bg.fill_rect_rgb(
        (w / 2) as i32 + 12,
        40,
        w as i32 - 24,
        (h / 2) as i32 - 10,
        k2m::core::grid::Rgb::new(26, 30, 38),
        1.0,
    );
    bg.fill_rect_rgb(
        (w / 2) as i32 + 12,
        (h / 2) as i32 + 10,
        w as i32 - 24,
        h as i32 - 24,
        k2m::core::grid::Rgb::new(56, 72, 62),
        1.0,
    );
    // Add dark text-like bars on the light pane so transparency is unmistakably readable.
    for row in 0..14 {
        let y = 120 + row * 48;
        bg.fill_rect_rgb(
            64,
            y,
            (w / 2) as i32 - 90 - ((row * 53) % 160),
            y + 14,
            k2m::core::grid::Rgb::new(42, 46, 54),
            0.85,
        );
    }
    bg
}

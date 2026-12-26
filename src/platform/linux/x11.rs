//! Linux X11 backend using `x11rb` (32-bit ARGB translucent overlay, XInput2 raw solo-taps,
//! XTest pointer/click synthesis, Motif borderless square Settings window, and SNI tray).
//! Labeled as an untested preview until verified on real Linux hardware.

use std::path::Path;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use x11rb::COPY_DEPTH_FROM_PARENT;
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::randr;
use x11rb::protocol::shape::{self, SK, SO};
use x11rb::protocol::xinput::{self, EventMask, XIEventMask};
use x11rb::protocol::xproto::{
    AtomEnum, ChangeWindowAttributesAux, ColormapAlloc, ConnectionExt, CreateGCAux,
    CreateWindowAux, EventMask as XEventMask, GrabMode, ImageFormat, PropMode, VisualClass,
    WindowClass,
};
use x11rb::protocol::xtest;
use x11rb::rust_connection::RustConnection;

use crate::core::config::{ClickMode, Config};
use crate::core::grid::{Point, Rect, fade_in_factor};
use crate::core::keys::{MouseAction, MouseButton, OsKind};
use crate::core::logging::{AppLogger, LogEvent};
use crate::core::state::{
    AppMode, EngineEffect, GridIntent, GridSession, InputEngine, KeyDisposition, ScrollPhase,
};
use crate::platform::keymaps::{x11_keycode_to_logical, x11_keycode_to_modifier};
use crate::platform::linux::ipc::{self, IpcCommand};
use crate::platform::linux::tray::{LinuxTray, TrayCommand};
use crate::platform::{
    CapabilityReport, LaunchOptions, PermissionItem, PermissionState, PlatformBackend,
    open_url_default, reveal_file_default,
};
use crate::render::canvas::RgbaBuffer;
use crate::render::egui_software::EguiSoftwareRenderer;
use crate::render::overlay::{
    HOVER_BADGE_HEIGHT_PTS, HOVER_BADGE_WIDTH_PTS, OverlayRenderParams, hover_badge_rect,
    render_hover_badge, render_overlay,
};
use crate::ui::settings::{
    SETTINGS_HEIGHT_PTS, SETTINGS_WIDTH_PTS, SettingsAction, SettingsState, logical_to_egui_key,
};
use crate::ui::theme;

const X11_MOTION_NOTIFY: u8 = 6;
const X11_BUTTON_PRESS: u8 = 4;
const X11_BUTTON_RELEASE: u8 = 5;

struct FadeState {
    started_at: Instant,
    duration_ms: u32,
}

pub struct X11Backend {
    conn: RustConnection,
    screen_num: usize,
    root: u32,
    overlay_win: u32,
    overlay_gc: u32,
    overlay_depth: u8,
    overlay_visible: bool,
    hover_badge_win: u32,
    hover_badge_gc: u32,
    hover_badge_visible: bool,
    hover_badge_display: Option<Rect>,
    last_session: Option<GridSession>,
    fade: Option<FadeState>,
    keyboard_grabbed: bool,
    tray: LinuxTray,
}

impl X11Backend {
    fn new(tray: LinuxTray) -> Result<Self, String> {
        let (conn, screen_num) =
            RustConnection::connect(None).map_err(|e| format!("X11 connect failed: {e}"))?;
        let screen = &conn.setup().roots[screen_num];
        let root = screen.root;

        // Discover a 32-bit ARGB TrueColor visual for true per-pixel alpha translucency.
        let (overlay_depth, overlay_visual) =
            find_argb_visual(screen).unwrap_or((screen.root_depth, screen.root_visual));

        let colormap = conn.generate_id().map_err(|e| e.to_string())?;
        conn.create_colormap(ColormapAlloc::NONE, colormap, root, overlay_visual)
            .map_err(|e| e.to_string())?;

        let overlay_win = conn.generate_id().map_err(|e| e.to_string())?;
        let aux = CreateWindowAux::new()
            .background_pixel(0)
            .border_pixel(0)
            .override_redirect(1)
            .colormap(colormap);
        conn.create_window(
            overlay_depth,
            overlay_win,
            root,
            0,
            0,
            100,
            100,
            0,
            WindowClass::INPUT_OUTPUT,
            overlay_visual,
            &aux,
        )
        .map_err(|e| e.to_string())?;

        // Make overlay 100% click-through via empty XShape input region.
        let _ = shape::rectangles(
            &conn,
            SO::SET,
            SK::INPUT,
            x11rb::protocol::xproto::ClipOrdering::UNSORTED,
            overlay_win,
            0,
            0,
            &[],
        );

        let overlay_gc = conn.generate_id().map_err(|e| e.to_string())?;
        conn.create_gc(overlay_gc, overlay_win, &CreateGCAux::new())
            .map_err(|e| e.to_string())?;

        // Small click-through override-redirect window for the "Hover Mode" top-center box.
        let hover_badge_win = conn.generate_id().map_err(|e| e.to_string())?;
        conn.create_window(
            overlay_depth,
            hover_badge_win,
            root,
            0,
            0,
            HOVER_BADGE_WIDTH_PTS as u16,
            HOVER_BADGE_HEIGHT_PTS as u16,
            0,
            WindowClass::INPUT_OUTPUT,
            overlay_visual,
            &aux,
        )
        .map_err(|e| e.to_string())?;
        let _ = shape::rectangles(
            &conn,
            SO::SET,
            SK::INPUT,
            x11rb::protocol::xproto::ClipOrdering::UNSORTED,
            hover_badge_win,
            0,
            0,
            &[],
        );
        let hover_badge_gc = conn.generate_id().map_err(|e| e.to_string())?;
        conn.create_gc(hover_badge_gc, hover_badge_win, &CreateGCAux::new())
            .map_err(|e| e.to_string())?;

        // Subscribe to XInput2 raw keyboard & mouse events on root for solo-tap detection.
        let _ = xinput::xi_query_version(&conn, 2, 0);
        let mask = EventMask {
            deviceid: 1, // XIAllMasterDevices
            mask: vec![
                XIEventMask::RAW_KEY_PRESS
                    | XIEventMask::RAW_KEY_RELEASE
                    | XIEventMask::RAW_BUTTON_PRESS,
            ],
        };
        let _ = xinput::xi_select_events(&conn, root, &[mask]);
        let _ = conn.flush();

        Ok(Self {
            conn,
            screen_num,
            root,
            overlay_win,
            overlay_gc,
            overlay_depth,
            overlay_visible: false,
            hover_badge_win,
            hover_badge_gc,
            hover_badge_visible: false,
            hover_badge_display: None,
            last_session: None,
            fade: None,
            keyboard_grabbed: false,
            tray,
        })
    }

    fn position_hover_badge(&mut self, force_render: bool) {
        let (display, scale) = self.active_display_under_pointer();
        if !force_render && self.hover_badge_display == Some(display) {
            return;
        }
        let rect = hover_badge_rect(display);
        let cfg_aux = x11rb::protocol::xproto::ConfigureWindowAux::new()
            .x(rect.x.round() as i32)
            .y(rect.y.round() as i32)
            .width(rect.width.round().max(1.0) as u32)
            .height(rect.height.round().max(1.0) as u32)
            .stack_mode(x11rb::protocol::xproto::StackMode::ABOVE);
        let _ = self.conn.configure_window(self.hover_badge_win, &cfg_aux);
        let _ = self.conn.map_window(self.hover_badge_win);
        let buf = render_hover_badge(scale);
        put_rgba_image(
            &self.conn,
            self.hover_badge_win,
            self.hover_badge_gc,
            self.overlay_depth,
            &buf,
        );
        self.hover_badge_visible = true;
        self.hover_badge_display = Some(display);
    }

    fn sync_hover_badge_monitor(&mut self) {
        if self.hover_badge_visible {
            self.position_hover_badge(false);
        }
    }

    fn set_keyboard_grab(&mut self, grab: bool) {
        if self.keyboard_grabbed == grab {
            return;
        }
        if grab {
            let _ = self.conn.grab_keyboard(
                false,
                self.root,
                x11rb::CURRENT_TIME,
                GrabMode::ASYNC,
                GrabMode::ASYNC,
            );
        } else {
            let _ = self.conn.ungrab_keyboard(x11rb::CURRENT_TIME);
        }
        let _ = self.conn.flush();
        self.keyboard_grabbed = grab;
    }

    fn draw_overlay_frame(&self, session: &GridSession, config: &Config, fade_factor: f32) {
        let w = session.display.width.round().max(1.0) as u32;
        let h = session.display.height.round().max(1.0) as u32;
        let buf = render_overlay(OverlayRenderParams::from_session(
            session,
            w,
            h,
            1.0,
            config,
            fade_factor,
        ));
        put_rgba_image(
            &self.conn,
            self.overlay_win,
            self.overlay_gc,
            self.overlay_depth,
            &buf,
        );
    }

    fn tick_fade(&mut self, config: &Config) {
        let Some(fade) = &self.fade else {
            return;
        };
        let Some(session) = self.last_session else {
            self.fade = None;
            return;
        };
        let elapsed_ms = fade.started_at.elapsed().as_secs_f32() * 1000.0;
        let factor = fade_in_factor(elapsed_ms, fade.duration_ms, true);
        self.draw_overlay_frame(&session, config, factor);
        if factor >= 1.0 {
            self.fade = None;
        }
    }
}

impl PlatformBackend for X11Backend {
    fn capabilities(&self) -> CapabilityReport {
        CapabilityReport {
            os_label: crate::platform::current_os_description(),
            backend_name: "Linux X11 (x11rb + XInput2 + XTest)",
            is_untested_preview: true,
            permissions: vec![
                PermissionItem {
                    name: "X11 Session (XInput2, XTest, XShape)".to_string(),
                    state: PermissionState::NotRequired,
                    summary: "X11 permits global modifier solo-taps, click-through ARGB overlays, and simulated clicks without elevated permissions.".to_string(),
                    instructions: "Ensure an X11 compositor (e.g. picom, KWin, Mutter, XFWM4) is running for smooth alpha transparency.".to_string(),
                    action_label: None,
                    action_id: None,
                },
                PermissionItem {
                    name: "System Tray (StatusNotifierItem)".to_string(),
                    state: if self.tray.is_available() {
                        PermissionState::Granted
                    } else {
                        PermissionState::Missing
                    },
                    summary: "Provides the tray menu with Open settings and Quit when the window is closed.".to_string(),
                    instructions: "Run a StatusNotifierItem tray host (KDE, XFCE, Polybar, or GNOME with AppIndicator extension).".to_string(),
                    action_label: None,
                    action_id: None,
                },
            ],
            workspace_note: Some(
                "The X11 overlay uses override-redirect with an empty XShape input region so tiling window managers (i3, bspwm, awesome, dwm) never tile or refocus it."
                    .to_string(),
            ),
            limitations: vec![
                "Linux X11 build is an untested preview until confirmed on real Linux hardware."
                    .to_string(),
            ],
        }
    }

    fn open_permission_settings(&self, _action_id: &str) {}

    fn open_url(&self, url: &str) {
        open_url_default(url);
    }

    fn reveal_file(&self, path: &Path) {
        reveal_file_default(path);
    }

    fn active_display_under_pointer(&self) -> (Rect, f32) {
        let ptr = self
            .conn
            .query_pointer(self.root)
            .ok()
            .and_then(|c| c.reply().ok())
            .map(|r| Point::new(f64::from(r.root_x), f64::from(r.root_y)))
            .unwrap_or(Point::new(0.0, 0.0));

        if let Ok(res_cookie) = randr::get_screen_resources(&self.conn, self.root)
            && let Ok(res) = res_cookie.reply()
        {
            for &crtc in &res.crtcs {
                if let Ok(info_cookie) =
                    randr::get_crtc_info(&self.conn, crtc, res.config_timestamp)
                    && let Ok(info) = info_cookie.reply()
                    && info.width > 0
                    && info.height > 0
                {
                    let rect = Rect::new(
                        f64::from(info.x),
                        f64::from(info.y),
                        f64::from(info.width),
                        f64::from(info.height),
                    );
                    if rect.contains(ptr) {
                        return (rect, 1.0);
                    }
                }
            }
        }

        let screen = &self.conn.setup().roots[self.screen_num];
        (
            Rect::new(
                0.0,
                0.0,
                f64::from(screen.width_in_pixels),
                f64::from(screen.height_in_pixels),
            ),
            1.0,
        )
    }

    fn show_overlay(&mut self, session: GridSession, config: &Config, animate_fade: bool) {
        let (display, _) = self.active_display_under_pointer();
        let session = GridSession { display, ..session };
        self.last_session = Some(session);

        let cfg_aux = x11rb::protocol::xproto::ConfigureWindowAux::new()
            .x(display.x.round() as i32)
            .y(display.y.round() as i32)
            .width(display.width.round().max(1.0) as u32)
            .height(display.height.round().max(1.0) as u32)
            .stack_mode(x11rb::protocol::xproto::StackMode::ABOVE);
        let _ = self.conn.configure_window(self.overlay_win, &cfg_aux);
        let _ = self.conn.map_window(self.overlay_win);

        if animate_fade && config.fade_in_enabled {
            self.fade = Some(FadeState {
                started_at: Instant::now(),
                duration_ms: config.fade_in_duration_ms,
            });
            self.draw_overlay_frame(&session, config, 0.05);
        } else {
            self.fade = None;
            self.draw_overlay_frame(&session, config, 1.0);
        }
        self.set_keyboard_grab(true);
        self.overlay_visible = true;
    }

    fn update_overlay(&mut self, session: GridSession, config: &Config) {
        self.last_session = Some(session);
        self.draw_overlay_frame(&session, config, 1.0);
    }

    fn hide_overlay(&mut self) {
        self.fade = None;
        self.overlay_visible = false;
        self.last_session = None;
        self.set_keyboard_grab(false);
        let _ = self.conn.unmap_window(self.overlay_win);
        let _ = self.conn.flush();
    }

    fn move_pointer(&self, point: Point) {
        let _ = xtest::fake_input(
            &self.conn,
            X11_MOTION_NOTIFY,
            0,
            x11rb::CURRENT_TIME,
            self.root,
            point.x.round() as i16,
            point.y.round() as i16,
            0,
        );
        let _ = self.conn.flush();
    }

    fn move_pointer_relative(&self, dx: f64, dy: f64, _dragging: bool) {
        let _ = xtest::fake_input(
            &self.conn,
            X11_MOTION_NOTIFY,
            1, // detail = 1 means relative motion in XTest
            x11rb::CURRENT_TIME,
            x11rb::NONE,
            dx.round() as i16,
            dy.round() as i16,
            0,
        );
        let _ = self.conn.flush();
    }

    fn set_mouse_button(&self, button: MouseButton, pressed: bool) {
        let btn = match button {
            MouseButton::Left => 1u8,
            MouseButton::Right => 3u8,
        };
        let ev_type = if pressed {
            X11_BUTTON_PRESS
        } else {
            X11_BUTTON_RELEASE
        };
        let _ = xtest::fake_input(
            &self.conn,
            ev_type,
            btn,
            x11rb::CURRENT_TIME,
            self.root,
            0,
            0,
            0,
        );
        let _ = self.conn.flush();
    }

    fn scroll(&self, dx: i32, dy: i32, smooth: bool, _phase: ScrollPhase) {
        if dx == 0 && dy == 0 {
            return;
        }
        // XTest scroll buttons: 4=up, 5=down, 6=left, 7=right.
        let v_steps = if smooth {
            (dy / 16).clamp(-8, 8)
        } else {
            dy.clamp(-10, 10)
        };
        let h_steps = if smooth {
            (dx / 16).clamp(-8, 8)
        } else {
            dx.clamp(-10, 10)
        };
        let emit_btn = |btn: u8, count: i32| {
            for _ in 0..count.abs() {
                let _ = xtest::fake_input(
                    &self.conn,
                    X11_BUTTON_PRESS,
                    btn,
                    x11rb::CURRENT_TIME,
                    self.root,
                    0,
                    0,
                    0,
                );
                let _ = xtest::fake_input(
                    &self.conn,
                    X11_BUTTON_RELEASE,
                    btn,
                    x11rb::CURRENT_TIME,
                    self.root,
                    0,
                    0,
                    0,
                );
            }
        };
        if v_steps > 0 {
            emit_btn(4, v_steps);
        } else if v_steps < 0 {
            emit_btn(5, -v_steps);
        } else if smooth && dy != 0 {
            emit_btn(if dy > 0 { 4 } else { 5 }, 1);
        }
        if h_steps < 0 {
            emit_btn(6, -h_steps);
        } else if h_steps > 0 {
            emit_btn(7, h_steps);
        }
        let _ = self.conn.flush();
    }

    fn perform_mouse_action(&self, action: MouseAction, point: Option<Point>) {
        if let Some(p) = point {
            self.move_pointer(p);
        }
        let (btn, count) = match action {
            MouseAction::MoveOnly => return,
            MouseAction::LeftClick => (1u8, 1),
            MouseAction::MiddleClick => (2u8, 1),
            MouseAction::RightClick => (3u8, 1),
            MouseAction::DoubleClick => (1u8, 2),
            MouseAction::TripleClick => (1u8, 3),
            MouseAction::Back => (8u8, 1),
            MouseAction::Forward => (9u8, 1),
        };
        for _ in 0..count {
            let _ = xtest::fake_input(
                &self.conn,
                X11_BUTTON_PRESS,
                btn,
                x11rb::CURRENT_TIME,
                self.root,
                0,
                0,
                0,
            );
            let _ = xtest::fake_input(
                &self.conn,
                X11_BUTTON_RELEASE,
                btn,
                x11rb::CURRENT_TIME,
                self.root,
                0,
                0,
                0,
            );
        }
        let _ = self.conn.flush();
    }

    fn set_hover_indicator(&mut self, active: bool, show_badge: bool) {
        self.set_keyboard_grab(active);
        self.tray.set_hover_active(active);
        if active && show_badge {
            self.position_hover_badge(!self.hover_badge_visible);
        } else if self.hover_badge_visible {
            let _ = self.conn.unmap_window(self.hover_badge_win);
            let _ = self.conn.flush();
            self.hover_badge_visible = false;
            self.hover_badge_display = None;
        }
    }
}

pub fn run(mut config: Config, logger: AppLogger, options: LaunchOptions) -> Result<(), String> {
    logger.log(LogEvent::AppStarted {
        version: env!("CARGO_PKG_VERSION"),
        os: "linux",
        arch: std::env::consts::ARCH,
    });
    logger.log(LogEvent::BackendInitialized {
        backend: "linux_x11_preview",
    });

    let (tray_tx, tray_rx): (_, Receiver<TrayCommand>) = mpsc::channel();
    let tray = LinuxTray::spawn(tray_tx);
    let (ipc_tx, ipc_rx) = mpsc::channel();
    let _ipc_path = ipc::spawn_listener(ipc_tx);

    let mut backend = X11Backend::new(tray)?;
    let screen = &backend.conn.setup().roots[backend.screen_num];
    let settings_depth = screen.root_depth;
    let settings_win = backend.conn.generate_id().map_err(|e| e.to_string())?;
    let win_w = SETTINGS_WIDTH_PTS as u16;
    let win_h = SETTINGS_HEIGHT_PTS as u16;

    let set_aux = CreateWindowAux::new()
        .background_pixel(0x141519)
        .event_mask(
            XEventMask::EXPOSURE
                | XEventMask::POINTER_MOTION
                | XEventMask::BUTTON_PRESS
                | XEventMask::BUTTON_RELEASE
                | XEventMask::KEY_PRESS
                | XEventMask::KEY_RELEASE,
        );
    backend
        .conn
        .create_window(
            COPY_DEPTH_FROM_PARENT,
            settings_win,
            backend.root,
            120,
            120,
            win_w,
            win_h,
            0,
            WindowClass::INPUT_OUTPUT,
            screen.root_visual,
            &set_aux,
        )
        .map_err(|e| e.to_string())?;

    // Request borderless square-cornered decoration via _MOTIF_WM_HINTS.
    if let Ok(cookie) = backend.conn.intern_atom(false, b"_MOTIF_WM_HINTS")
        && let Ok(reply) = cookie.reply()
    {
        let hints: [u32; 5] = [2, 0, 0, 0, 0]; // flags = MWM_HINTS_DECORATIONS, decorations = 0
        let bytes: Vec<u8> = hints.iter().flat_map(|v| v.to_ne_bytes()).collect();
        let _ = backend.conn.change_property(
            PropMode::REPLACE,
            settings_win,
            reply.atom,
            reply.atom,
            32,
            5,
            &bytes,
        );
    }

    let settings_gc = backend.conn.generate_id().map_err(|e| e.to_string())?;
    backend
        .conn
        .create_gc(settings_gc, settings_win, &CreateGCAux::new())
        .map_err(|e| e.to_string())?;

    let mut engine = InputEngine::new();
    let egui_ctx = egui::Context::default();
    let mut egui_renderer = EguiSoftwareRenderer::new();
    let mut settings_state = SettingsState::new(OsKind::Linux);
    if let Some((w, h, rgba)) = crate::icons::decode_app_icon_128() {
        settings_state.set_app_icon(&egui_ctx, w as usize, h as usize, &rgba);
    }
    let mut egui_events: Vec<egui::Event> = Vec::new();
    let mut capabilities = backend.capabilities();

    let start_hidden = options.start_hidden_override.unwrap_or(config.start_hidden)
        && !options.open_settings_immediately;
    let mut settings_visible = !start_hidden;
    if settings_visible {
        let _ = backend.conn.map_window(settings_win);
        let _ = backend.conn.flush();
    }

    let started_at = Instant::now();
    let mut last_tick = Instant::now();
    let mut need_settings_paint = settings_visible;
    let mut drag_anchor: Option<(i16, i16)> = None;

    loop {
        // 1. Drain tray commands.
        while let Ok(cmd) = tray_rx.try_recv() {
            match cmd {
                TrayCommand::OpenSettings => {
                    capabilities = backend.capabilities();
                    settings_visible = true;
                    need_settings_paint = true;
                    let _ = backend.conn.map_window(settings_win);
                    let _ = backend.conn.flush();
                    logger.log(LogEvent::SettingsOpened);
                }
                TrayCommand::Quit => return Ok(()),
            }
        }

        // 2. Drain IPC triggers.
        while let Ok(cmd) = ipc_rx.try_recv() {
            let (display, _) = backend.active_display_under_pointer();
            let effects = match cmd {
                IpcCommand::TriggerGrid => {
                    engine.toggle_grid(GridIntent::Standard, display, &config)
                }
                IpcCommand::TriggerQuickLeft => {
                    engine.toggle_grid(GridIntent::QuickLeft, display, &config)
                }
                IpcCommand::TriggerQuickRight => {
                    engine.toggle_grid(GridIntent::QuickRight, display, &config)
                }
                IpcCommand::ToggleHover => engine.toggle_hover(&config),
                IpcCommand::OpenSettings => {
                    settings_visible = true;
                    need_settings_paint = true;
                    let _ = backend.conn.map_window(settings_win);
                    let _ = backend.conn.flush();
                    Vec::new()
                }
            };
            apply_x11_effects(&mut backend, &config, &logger, effects);
        }

        // 3. Drain X11 events non-blockingly.
        while let Ok(Some(ev)) = backend.conn.poll_for_event() {
            match ev {
                Event::Expose(e) if e.window == settings_win => {
                    need_settings_paint = true;
                }
                Event::MotionNotify(e) if e.event == settings_win => {
                    if let Some((ox, oy)) = drag_anchor {
                        let nx = i32::from(e.root_x) - i32::from(ox);
                        let ny = i32::from(e.root_y) - i32::from(oy);
                        let aux = x11rb::protocol::xproto::ConfigureWindowAux::new()
                            .x(nx)
                            .y(ny);
                        let _ = backend.conn.configure_window(settings_win, &aux);
                        let _ = backend.conn.flush();
                    } else {
                        egui_events.push(egui::Event::PointerMoved(egui::pos2(
                            f32::from(e.event_x),
                            f32::from(e.event_y),
                        )));
                        need_settings_paint = true;
                    }
                }
                Event::ButtonPress(e) if e.event == settings_win => {
                    if e.detail == 4 || e.detail == 5 {
                        let dy = if e.detail == 4 { 32.0 } else { -32.0 };
                        egui_events.push(egui::Event::MouseWheel {
                            unit: egui::MouseWheelUnit::Point,
                            delta: egui::vec2(0.0, dy),
                            modifiers: egui::Modifiers::NONE,
                        });
                    } else if e.detail == 1 || e.detail == 3 {
                        egui_events.push(egui::Event::PointerButton {
                            pos: egui::pos2(f32::from(e.event_x), f32::from(e.event_y)),
                            button: if e.detail == 1 {
                                egui::PointerButton::Primary
                            } else {
                                egui::PointerButton::Secondary
                            },
                            pressed: true,
                            modifiers: egui::Modifiers::NONE,
                        });
                        if e.detail == 1 && f32::from(e.event_y) < 38.0 {
                            drag_anchor = Some((e.event_x, e.event_y));
                        }
                    }
                    need_settings_paint = true;
                }
                Event::ButtonRelease(e) if e.event == settings_win => {
                    drag_anchor = None;
                    if e.detail == 1 || e.detail == 3 {
                        egui_events.push(egui::Event::PointerButton {
                            pos: egui::pos2(f32::from(e.event_x), f32::from(e.event_y)),
                            button: if e.detail == 1 {
                                egui::PointerButton::Primary
                            } else {
                                egui::PointerButton::Secondary
                            },
                            pressed: false,
                            modifiers: egui::Modifiers::NONE,
                        });
                        need_settings_paint = true;
                    }
                }
                Event::KeyPress(e) if e.event == settings_win => {
                    let key = x11_keycode_to_logical(u32::from(e.detail));
                    if settings_state.is_capturing() {
                        let acts = settings_state.handle_captured_key(key, &mut config);
                        handle_x11_settings_actions(
                            acts,
                            &mut backend,
                            &mut config,
                            &mut engine,
                            &mut capabilities,
                            &logger,
                            settings_win,
                            &mut settings_visible,
                            &mut need_settings_paint,
                        );
                    } else {
                        if let Some(ekey) = logical_to_egui_key(key) {
                            egui_events.push(egui::Event::Key {
                                key: ekey,
                                physical_key: None,
                                pressed: true,
                                repeat: false,
                                modifiers: egui::Modifiers::NONE,
                            });
                        }
                        if let Some(txt) = logical_key_text(key) {
                            egui_events.push(egui::Event::Text(txt.to_string()));
                        }
                        need_settings_paint = true;
                    }
                }
                Event::XinputRawKeyPress(e) => {
                    let code = e.detail;
                    if let Some(modifier) = x11_keycode_to_modifier(code) {
                        let now_ms = started_at.elapsed().as_millis() as u64;
                        let (display, _) = backend.active_display_under_pointer();
                        let eff =
                            engine.on_modifier_event(modifier, true, now_ms, display, &config);
                        apply_x11_effects(&mut backend, &config, &logger, eff);
                    } else {
                        let key = x11_keycode_to_logical(code);
                        let (disp, eff) = engine.on_key_event(key, true, &config);
                        let _ = disp == KeyDisposition::Consume;
                        apply_x11_effects(&mut backend, &config, &logger, eff);
                    }
                }
                Event::XinputRawKeyRelease(e) => {
                    let code = e.detail;
                    if let Some(modifier) = x11_keycode_to_modifier(code) {
                        let now_ms = started_at.elapsed().as_millis() as u64;
                        let (display, _) = backend.active_display_under_pointer();
                        let eff =
                            engine.on_modifier_event(modifier, false, now_ms, display, &config);
                        apply_x11_effects(&mut backend, &config, &logger, eff);
                    } else {
                        let key = x11_keycode_to_logical(code);
                        let (_, eff) = engine.on_key_event(key, false, &config);
                        apply_x11_effects(&mut backend, &config, &logger, eff);
                    }
                }
                Event::XinputRawButtonPress(_) => {
                    engine.on_mouse_button_down();
                }
                _ => {}
            }
        }

        // 4. Advance overlay pop-up delay, fade-in animation, & smooth Hover movement.
        let now = Instant::now();
        let dt = now.duration_since(last_tick).as_secs_f32();
        last_tick = now;
        if let Some(eff) = engine.tick_overlay_delay(dt) {
            apply_x11_effects(&mut backend, &config, &logger, vec![eff]);
        }
        if let Some(eff) = engine.tick_hover_delay(dt) {
            apply_x11_effects(&mut backend, &config, &logger, vec![eff]);
        }
        backend.tick_fade(&config);
        let hover_eff = engine.tick_hover(dt);
        if !hover_eff.is_empty() {
            apply_x11_effects(&mut backend, &config, &logger, hover_eff);
        }
        backend.sync_hover_badge_monitor();

        // 5. Repaint Settings window if dirty.
        if settings_visible && need_settings_paint {
            need_settings_paint = false;
            let raw = egui::RawInput {
                time: Some(started_at.elapsed().as_secs_f64()),
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(SETTINGS_WIDTH_PTS, SETTINGS_HEIGHT_PTS),
                )),
                events: std::mem::take(&mut egui_events),
                ..Default::default()
            };
            let hover_active = matches!(engine.mode(), AppMode::Hover(_));
            let mut actions = Vec::new();
            egui_ctx.set_pixels_per_point(1.0);
            let out = egui_ctx.run(raw, |ctx| {
                actions = settings_state.ui(ctx, &mut config, &capabilities, hover_active);
            });
            egui_renderer.update_textures(&out.textures_delta);
            let prims = egui_ctx.tessellate(out.shapes, 1.0);
            let mut buf =
                RgbaBuffer::new_transparent(SETTINGS_WIDTH_PTS as u32, SETTINGS_HEIGHT_PTS as u32);
            egui_renderer.paint(&mut buf, 1.0, &prims, theme::CLEAR_PREMUL);
            egui_renderer.free_textures(&out.textures_delta);
            put_rgba_image(
                &backend.conn,
                settings_win,
                settings_gc,
                settings_depth,
                &buf,
            );

            if !actions.is_empty() {
                handle_x11_settings_actions(
                    actions,
                    &mut backend,
                    &mut config,
                    &mut engine,
                    &mut capabilities,
                    &logger,
                    settings_win,
                    &mut settings_visible,
                    &mut need_settings_paint,
                );
            }
        }

        thread::sleep(Duration::from_millis(16));
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_x11_settings_actions(
    actions: Vec<SettingsAction>,
    backend: &mut X11Backend,
    config: &mut Config,
    engine: &mut InputEngine,
    capabilities: &mut CapabilityReport,
    logger: &AppLogger,
    settings_win: u32,
    settings_visible: &mut bool,
    need_paint: &mut bool,
) {
    for action in actions {
        match action {
            SettingsAction::ConfigChanged => {
                if config.save().is_ok() {
                    logger.log(LogEvent::ConfigSaved);
                }
                if let Some(session) = backend.last_session
                    && backend.overlay_visible
                {
                    backend.update_overlay(session, config);
                }
                let hover_active = matches!(engine.mode(), AppMode::Hover(_));
                backend.set_hover_indicator(hover_active, config.hover_show_indicator);
                *need_paint = true;
            }
            SettingsAction::CloseToTray => {
                *settings_visible = false;
                let _ = backend.conn.unmap_window(settings_win);
                let _ = backend.conn.flush();
                logger.log(LogEvent::SettingsHidden);
            }
            SettingsAction::StartWindowDrag => {}
            SettingsAction::PreviewOverlay { animate_fade } => {
                let (display, _) = backend.active_display_under_pointer();
                let intent = match config.click_mode {
                    ClickMode::Standard => GridIntent::Standard,
                    ClickMode::Quick => GridIntent::QuickLeft,
                };
                let mut preview_cfg = config.clone();
                preview_cfg.fade_in_enabled = animate_fade;
                let eff = engine.toggle_grid(intent, display, &preview_cfg);
                apply_x11_effects(backend, config, logger, eff);
            }
            SettingsAction::RefreshPermissions => {
                *capabilities = backend.capabilities();
                *need_paint = true;
            }
            SettingsAction::OpenPermissionSettings(id) => backend.open_permission_settings(id),
            SettingsAction::OpenUrl(url) => backend.open_url(&url),
            SettingsAction::ShowLogFile => {
                logger.ensure_exists();
                backend.reveal_file(logger.path());
            }
            SettingsAction::CaptureModeChanged(capturing) => {
                let eff = engine.set_suspended_for_capture(capturing);
                apply_x11_effects(backend, config, logger, eff);
                *need_paint = true;
            }
        }
    }
}

fn apply_x11_effects(
    backend: &mut X11Backend,
    config: &Config,
    logger: &AppLogger,
    effects: Vec<EngineEffect>,
) {
    for effect in effects {
        match effect {
            EngineEffect::ShowOverlay {
                session,
                animate_fade,
            } => {
                backend.show_overlay(session, config, animate_fade);
                logger.log(LogEvent::OverlayShown);
            }
            EngineEffect::UpdateOverlay { session } => backend.update_overlay(session, config),
            EngineEffect::HideOverlay => {
                backend.hide_overlay();
                logger.log(LogEvent::OverlayHidden);
            }
            EngineEffect::MovePointer { point } => backend.move_pointer(point),
            EngineEffect::MovePointerRelative { dx, dy, dragging } => {
                backend.move_pointer_relative(dx, dy, dragging);
            }
            EngineEffect::SetMouseButton { button, pressed } => {
                backend.set_mouse_button(button, pressed);
            }
            EngineEffect::Scroll {
                dx,
                dy,
                smooth,
                phase,
            } => backend.scroll(dx, dy, smooth, phase),
            EngineEffect::PerformAction { action, point } => {
                backend.perform_mouse_action(action, point);
            }
            EngineEffect::HoverStateChanged { active } => {
                backend.set_hover_indicator(active, config.hover_show_indicator);
                logger.log(LogEvent::ModeChanged {
                    mode: if active { "hover" } else { "idle" },
                });
            }
        }
    }
}

fn find_argb_visual(screen: &x11rb::protocol::xproto::Screen) -> Option<(u8, u32)> {
    for depth in &screen.allowed_depths {
        if depth.depth == 32 {
            for vis in &depth.visuals {
                if vis.class == VisualClass::TRUE_COLOR {
                    return Some((32, vis.visual_id));
                }
            }
        }
    }
    None
}

fn put_rgba_image(conn: &RustConnection, win: u32, gc: u32, depth: u8, buf: &RgbaBuffer) {
    let bgra = buf.to_bgra_premul();
    let row_bytes = (buf.width as usize) * 4;
    if row_bytes == 0 || buf.height == 0 {
        return;
    }
    // Send in horizontal strips so large 4K overlays stay well below X11's max request size.
    let strip_rows = (65536 / row_bytes).max(1) as u32;
    let mut y = 0u32;
    while y < buf.height {
        let h = strip_rows.min(buf.height - y);
        let start = (y as usize) * row_bytes;
        let end = ((y + h) as usize) * row_bytes;
        let _ = conn.put_image(
            ImageFormat::Z_PIXMAP,
            win,
            gc,
            buf.width as u16,
            h as u16,
            0,
            y as i16,
            0,
            depth,
            &bgra[start..end],
        );
        y += h;
    }
    let _ = conn.flush();
}

#[allow(dead_code)]
fn _unused_x11_types() {
    let _ = (AtomEnum::STRING, ChangeWindowAttributesAux::new());
}

fn logical_key_text(key: crate::core::keys::LogicalKey) -> Option<&'static str> {
    use crate::core::keys::LogicalKey;
    match key {
        LogicalKey::Digit0 => Some("0"),
        LogicalKey::Digit1 => Some("1"),
        LogicalKey::Digit2 => Some("2"),
        LogicalKey::Digit3 => Some("3"),
        LogicalKey::Digit4 => Some("4"),
        LogicalKey::Digit5 => Some("5"),
        LogicalKey::Digit6 => Some("6"),
        LogicalKey::Digit7 => Some("7"),
        LogicalKey::Digit8 => Some("8"),
        LogicalKey::Digit9 => Some("9"),
        LogicalKey::A => Some("A"),
        LogicalKey::B => Some("B"),
        LogicalKey::C => Some("C"),
        LogicalKey::D => Some("D"),
        LogicalKey::E => Some("E"),
        LogicalKey::F => Some("F"),
        _ => None,
    }
}

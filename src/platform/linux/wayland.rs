//! Honest Linux Wayland backend using `wayland-client`, `xdg-shell`, `wlr-layer-shell`,
//! `wlr-virtual-pointer`, `evdev`/`uinput`, StatusNotifierItem tray, and local Unix socket IPC.
//!
//! Never fakes unsupported compositor protocols: probes the real Wayland registry and `/dev/input`
//! permissions at runtime and reports exact limitations in the Permissions tab.

use std::fs::OpenOptions;
use std::io::Write;
use std::os::unix::io::AsFd;
use std::path::Path;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use wayland_client::protocol::{
    wl_buffer, wl_compositor, wl_keyboard, wl_output, wl_pointer, wl_region, wl_registry, wl_seat,
    wl_shm, wl_shm_pool, wl_surface,
};
use wayland_client::{Connection, Dispatch, QueueHandle, WEnum};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};
use wayland_protocols_wlr::layer_shell::v1::client::{zwlr_layer_shell_v1, zwlr_layer_surface_v1};
use wayland_protocols_wlr::virtual_pointer::v1::client::{
    zwlr_virtual_pointer_manager_v1, zwlr_virtual_pointer_v1,
};

use crate::core::config::{ClickMode, Config};
use crate::core::grid::{Point, Rect, fade_in_factor};
use crate::core::keys::{MouseAction, MouseButton, OsKind};
use crate::core::logging::{AppLogger, LogEvent};
use crate::core::state::{
    AppMode, EngineEffect, GridIntent, GridSession, InputEngine, ScrollPhase,
};
use crate::platform::keymaps::linux_evdev_to_logical;
use crate::platform::linux::evdev_input::{
    EvdevInputEvent, EvdevPermissions, UinputPointer, spawn_evdev_listeners,
};
use crate::platform::linux::ipc::{self, IpcCommand};
use crate::platform::linux::tray::{LinuxTray, TrayCommand};
use crate::platform::{
    CapabilityReport, LaunchOptions, PermissionItem, PermissionState, PlatformBackend,
    open_url_default, reveal_file_default,
};
use crate::render::canvas::RgbaBuffer;
use crate::render::egui_software::EguiSoftwareRenderer;
use crate::render::overlay::{
    HOVER_BADGE_HEIGHT_PTS, HOVER_BADGE_TOP_MARGIN_PTS, HOVER_BADGE_WIDTH_PTS, OverlayRenderParams,
    render_hover_badge, render_overlay,
};
use crate::ui::settings::{
    SETTINGS_HEIGHT_PTS, SETTINGS_WIDTH_PTS, SettingsAction, SettingsState, logical_to_egui_key,
};
use crate::ui::theme;

const BTN_LEFT: u32 = 0x110;
const BTN_RIGHT: u32 = 0x111;
const BTN_MIDDLE: u32 = 0x112;
const BTN_SIDE: u32 = 0x113;
const BTN_EXTRA: u32 = 0x114;

struct WaylandAppState {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    xdg_wm_base: Option<xdg_wm_base::XdgWmBase>,
    layer_shell: Option<zwlr_layer_shell_v1::ZwlrLayerShellV1>,
    virtual_pointer_mgr: Option<zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1>,
    virtual_pointer: Option<zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1>,
    seat: Option<wl_seat::WlSeat>,
    output_size: (u32, u32),

    // Settings xdg_toplevel surface state
    settings_surface: Option<wl_surface::WlSurface>,
    settings_xdg_surface: Option<xdg_surface::XdgSurface>,
    settings_toplevel: Option<xdg_toplevel::XdgToplevel>,
    settings_configured: bool,
    settings_close_requested: bool,
    pointer_pos: (f32, f32),
    last_pointer_serial: u32,
    egui_events: Vec<egui::Event>,
    captured_keys: Vec<crate::core::keys::LogicalKey>,

    // Overlay wlr-layer-shell surface state
    overlay_surface: Option<wl_surface::WlSurface>,
    overlay_layer_surface: Option<zwlr_layer_surface_v1::ZwlrLayerSurfaceV1>,
    overlay_configured: bool,
    overlay_size: (u32, u32),
    overlay_keys: Vec<(u32, bool)>,

    // Hover mode indicator wlr-layer-shell surface state
    hover_badge_surface: Option<wl_surface::WlSurface>,
    hover_badge_layer_surface: Option<zwlr_layer_surface_v1::ZwlrLayerSurfaceV1>,
    hover_badge_configured: bool,
    hover_badge_needs_draw: bool,
}

impl WaylandAppState {
    fn new() -> Self {
        Self {
            compositor: None,
            shm: None,
            xdg_wm_base: None,
            layer_shell: None,
            virtual_pointer_mgr: None,
            virtual_pointer: None,
            seat: None,
            output_size: (1920, 1080),
            settings_surface: None,
            settings_xdg_surface: None,
            settings_toplevel: None,
            settings_configured: false,
            settings_close_requested: false,
            pointer_pos: (0.0, 0.0),
            last_pointer_serial: 0,
            egui_events: Vec::new(),
            captured_keys: Vec::new(),
            overlay_surface: None,
            overlay_layer_surface: None,
            overlay_configured: false,
            overlay_size: (1920, 1080),
            overlay_keys: Vec::new(),
            hover_badge_surface: None,
            hover_badge_layer_surface: None,
            hover_badge_configured: false,
            hover_badge_needs_draw: false,
        }
    }
}

impl Dispatch<wl_registry::WlRegistry, ()> for WaylandAppState {
    fn event(
        state: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = event
        {
            match interface.as_str() {
                "wl_compositor" => {
                    state.compositor = Some(registry.bind::<wl_compositor::WlCompositor, _, _>(
                        name,
                        version.min(4),
                        qh,
                        (),
                    ));
                }
                "wl_shm" => {
                    state.shm = Some(registry.bind::<wl_shm::WlShm, _, _>(name, 1, qh, ()));
                }
                "xdg_wm_base" => {
                    state.xdg_wm_base = Some(registry.bind::<xdg_wm_base::XdgWmBase, _, _>(
                        name,
                        version.min(2),
                        qh,
                        (),
                    ));
                }
                "zwlr_layer_shell_v1" => {
                    state.layer_shell = Some(
                        registry.bind::<zwlr_layer_shell_v1::ZwlrLayerShellV1, _, _>(
                            name,
                            version.min(4),
                            qh,
                            (),
                        ),
                    );
                }
                "zwlr_virtual_pointer_manager_v1" => {
                    let mgr = registry
                        .bind::<zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1, _, _>(
                            name,
                            version.min(2),
                            qh,
                            (),
                        );
                    let vp = mgr.create_virtual_pointer(None, qh, ());
                    state.virtual_pointer_mgr = Some(mgr);
                    state.virtual_pointer = Some(vp);
                }
                "wl_seat" => {
                    let seat = registry.bind::<wl_seat::WlSeat, _, _>(name, version.min(5), qh, ());
                    let _ = seat.get_pointer(qh, ());
                    let _ = seat.get_keyboard(qh, ());
                    state.seat = Some(seat);
                }
                "wl_output" => {
                    let _ =
                        registry.bind::<wl_output::WlOutput, _, _>(name, version.min(3), qh, ());
                }
                _ => {}
            }
        }
    }
}

impl Dispatch<wl_compositor::WlCompositor, ()> for WaylandAppState {
    fn event(
        _: &mut Self,
        _: &wl_compositor::WlCompositor,
        _: wl_compositor::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
impl Dispatch<wl_shm::WlShm, ()> for WaylandAppState {
    fn event(
        _: &mut Self,
        _: &wl_shm::WlShm,
        _: wl_shm::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
impl Dispatch<wl_shm_pool::WlShmPool, ()> for WaylandAppState {
    fn event(
        _: &mut Self,
        _: &wl_shm_pool::WlShmPool,
        _: wl_shm_pool::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
impl Dispatch<wl_buffer::WlBuffer, ()> for WaylandAppState {
    fn event(
        _: &mut Self,
        _: &wl_buffer::WlBuffer,
        _: wl_buffer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
impl Dispatch<wl_surface::WlSurface, ()> for WaylandAppState {
    fn event(
        _: &mut Self,
        _: &wl_surface::WlSurface,
        _: wl_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
impl Dispatch<wl_region::WlRegion, ()> for WaylandAppState {
    fn event(
        _: &mut Self,
        _: &wl_region::WlRegion,
        _: wl_region::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
impl Dispatch<wl_seat::WlSeat, ()> for WaylandAppState {
    fn event(
        _: &mut Self,
        _: &wl_seat::WlSeat,
        _: wl_seat::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
impl Dispatch<zwlr_layer_shell_v1::ZwlrLayerShellV1, ()> for WaylandAppState {
    fn event(
        _: &mut Self,
        _: &zwlr_layer_shell_v1::ZwlrLayerShellV1,
        _: zwlr_layer_shell_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
impl Dispatch<zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1, ()>
    for WaylandAppState
{
    fn event(
        _: &mut Self,
        _: &zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1,
        _: zwlr_virtual_pointer_manager_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
impl Dispatch<zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1, ()> for WaylandAppState {
    fn event(
        _: &mut Self,
        _: &zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1,
        _: zwlr_virtual_pointer_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_output::WlOutput, ()> for WaylandAppState {
    fn event(
        state: &mut Self,
        _: &wl_output::WlOutput,
        event: wl_output::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_output::Event::Mode { width, height, .. } = event
            && width > 0
            && height > 0
        {
            state.output_size = (width as u32, height as u32);
        }
    }
}

impl Dispatch<xdg_wm_base::XdgWmBase, ()> for WaylandAppState {
    fn event(
        _: &mut Self,
        wm: &xdg_wm_base::XdgWmBase,
        event: xdg_wm_base::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_wm_base::Event::Ping { serial } = event {
            wm.pong(serial);
        }
    }
}

impl Dispatch<xdg_surface::XdgSurface, ()> for WaylandAppState {
    fn event(
        state: &mut Self,
        xdg_surf: &xdg_surface::XdgSurface,
        event: xdg_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = event {
            xdg_surf.ack_configure(serial);
            state.settings_configured = true;
        }
    }
}

impl Dispatch<xdg_toplevel::XdgToplevel, ()> for WaylandAppState {
    fn event(
        state: &mut Self,
        _: &xdg_toplevel::XdgToplevel,
        event: xdg_toplevel::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_toplevel::Event::Close = event {
            state.settings_close_requested = true;
        }
    }
}

impl Dispatch<zwlr_layer_surface_v1::ZwlrLayerSurfaceV1, ()> for WaylandAppState {
    fn event(
        state: &mut Self,
        layer: &zwlr_layer_surface_v1::ZwlrLayerSurfaceV1,
        event: zwlr_layer_surface_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zwlr_layer_surface_v1::Event::Configure {
            serial,
            width,
            height,
        } = event
        {
            layer.ack_configure(serial);
            if state.overlay_layer_surface.as_ref() == Some(layer) {
                if width > 0 && height > 0 {
                    state.overlay_size = (width, height);
                }
                state.overlay_configured = true;
            } else if state.hover_badge_layer_surface.as_ref() == Some(layer) {
                state.hover_badge_configured = true;
                state.hover_badge_needs_draw = true;
            }
        }
    }
}

impl Dispatch<wl_pointer::WlPointer, ()> for WaylandAppState {
    fn event(
        state: &mut Self,
        _: &wl_pointer::WlPointer,
        event: wl_pointer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_pointer::Event::Motion {
                surface_x,
                surface_y,
                ..
            } => {
                state.pointer_pos = (surface_x as f32, surface_y as f32);
                state.egui_events.push(egui::Event::PointerMoved(egui::pos2(
                    state.pointer_pos.0,
                    state.pointer_pos.1,
                )));
            }
            wl_pointer::Event::Button {
                serial,
                button,
                state: btn_state,
                ..
            } => {
                state.last_pointer_serial = serial;
                let pressed = matches!(btn_state, WEnum::Value(wl_pointer::ButtonState::Pressed));
                if button == BTN_LEFT || button == BTN_RIGHT {
                    state.egui_events.push(egui::Event::PointerButton {
                        pos: egui::pos2(state.pointer_pos.0, state.pointer_pos.1),
                        button: if button == BTN_LEFT {
                            egui::PointerButton::Primary
                        } else {
                            egui::PointerButton::Secondary
                        },
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    });
                }
            }
            wl_pointer::Event::Axis { value, .. } => {
                state.egui_events.push(egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, -(value as f32) * 2.0),
                    modifiers: egui::Modifiers::NONE,
                });
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_keyboard::WlKeyboard, ()> for WaylandAppState {
    fn event(
        state: &mut Self,
        _: &wl_keyboard::WlKeyboard,
        event: wl_keyboard::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_keyboard::Event::Key {
            key,
            state: key_state,
            ..
        } = event
        {
            let pressed = matches!(key_state, WEnum::Value(wl_keyboard::KeyState::Pressed));
            state.overlay_keys.push((key, pressed));
            if pressed {
                state.captured_keys.push(linux_evdev_to_logical(key as u16));
            }
        }
    }
}

/// Helper struct implementing `PlatformBackend` for Wayland sessions.
pub struct WaylandBackend {
    qh: QueueHandle<WaylandAppState>,
    state: WaylandAppState,
    evdev_perms: EvdevPermissions,
    uinput_ptr: Option<UinputPointer>,
    tray: LinuxTray,
    overlay_visible: bool,
    last_session: Option<GridSession>,
    fade: Option<(Instant, u32)>,
}

impl WaylandBackend {
    fn attach_shm_buffer(&self, surface: &wl_surface::WlSurface, buf: &RgbaBuffer) {
        let Some(shm) = &self.state.shm else {
            return;
        };
        let bgra = buf.to_bgra_premul();
        let stride = (buf.width as i32) * 4;
        let byte_len = bgra.len();
        if byte_len == 0 {
            return;
        }
        let path = std::env::temp_dir().join(format!(
            "k2m-wl-shm-{}-{}.bin",
            std::process::id(),
            buf.width ^ buf.height
        ));
        let Ok(mut file) = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(&path)
        else {
            return;
        };
        let _ = std::fs::remove_file(&path);
        if file.write_all(&bgra).is_err() {
            return;
        }
        let pool = shm.create_pool(file.as_fd(), byte_len as i32, &self.qh, ());
        let wl_buf = pool.create_buffer(
            0,
            buf.width as i32,
            buf.height as i32,
            stride,
            wl_shm::Format::Argb8888,
            &self.qh,
            (),
        );
        surface.attach(Some(&wl_buf), 0, 0);
        surface.damage_buffer(0, 0, buf.width as i32, buf.height as i32);
        surface.commit();
        wl_buf.destroy();
        pool.destroy();
    }

    fn render_overlay_now(&self, session: &GridSession, config: &Config, fade_factor: f32) {
        let Some(surface) = &self.state.overlay_surface else {
            return;
        };
        let (w, h) = self.state.overlay_size;
        let buf = render_overlay(OverlayRenderParams::from_session(
            session,
            w.max(1),
            h.max(1),
            1.0,
            config,
            fade_factor,
        ));
        self.attach_shm_buffer(surface, &buf);
    }

    fn tick_fade(&mut self, config: &Config) {
        let Some((started, duration_ms)) = self.fade else {
            return;
        };
        let Some(session) = self.last_session else {
            self.fade = None;
            return;
        };
        let elapsed_ms = started.elapsed().as_secs_f32() * 1000.0;
        let factor = fade_in_factor(elapsed_ms, duration_ms, true);
        self.render_overlay_now(&session, config, factor);
        if factor >= 1.0 {
            self.fade = None;
        }
    }
}

impl PlatformBackend for WaylandBackend {
    fn capabilities(&self) -> CapabilityReport {
        let has_layer_shell = self.state.layer_shell.is_some();
        let has_virtual_pointer = self.state.virtual_pointer.is_some();
        let ev = self.evdev_perms;
        let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_else(|_| "Unknown".into());

        let mut limitations = vec![
            "Linux Wayland build is an untested preview until confirmed on real Linux hardware."
                .to_string(),
        ];
        if !has_layer_shell {
            limitations.push(format!(
                "Compositor ({desktop}) does not expose zwlr_layer_shell_v1 (GNOME/Mutter lacks layer-shell). Full-screen click-through overlays cannot be shown without faking windows."
            ));
        }
        if !ev.can_read_input_devices {
            limitations.push(
                "Wayland blocks global solo-tap modifier hotkeys by design. Add your user to the `input` group for evdev hotkeys, or bind compositor shortcuts to `k2m --trigger grid` / `k2m --trigger hover`."
                    .to_string(),
            );
        }
        if !has_virtual_pointer && !ev.can_write_uinput {
            limitations.push(
                "Neither zwlr_virtual_pointer_v1 nor /dev/uinput is available, so simulated pointer movement and clicks are disabled until /dev/uinput access is granted."
                    .to_string(),
            );
        }

        CapabilityReport {
            os_label: crate::platform::current_os_description(),
            backend_name: "Linux Wayland (wlr-layer-shell / evdev / uinput)",
            is_untested_preview: true,
            permissions: vec![
                PermissionItem {
                    name: "Wayland Overlay (wlr-layer-shell)".to_string(),
                    state: if has_layer_shell {
                        PermissionState::Granted
                    } else {
                        PermissionState::Unavailable
                    },
                    summary: if has_layer_shell {
                        "Compositor supports zwlr_layer_shell_v1 for click-through full-screen overlays.".to_string()
                    } else {
                        "Compositor does not support zwlr_layer_shell_v1 (e.g. GNOME/Mutter).".to_string()
                    },
                    instructions: "Supported on Sway, Hyprland, River, Wayfire, Labwc, and KDE Plasma 6. See docs/wayland.md for full details.".to_string(),
                    action_label: None,
                    action_id: None,
                },
                PermissionItem {
                    name: "Global Solo-Tap Hotkeys (/dev/input evdev)".to_string(),
                    state: if ev.can_read_input_devices && ev.keyboard_count > 0 {
                        PermissionState::Granted
                    } else {
                        PermissionState::Missing
                    },
                    summary: "Wayland isolates global keyboard events; reading /dev/input/event* enables solo-tap modifier hotkeys.".to_string(),
                    instructions: "Run `sudo usermod -aG input $USER` and log back in, OR bind compositor shortcuts to `k2m --trigger grid` / `k2m --trigger hover`.".to_string(),
                    action_label: None,
                    action_id: None,
                },
                PermissionItem {
                    name: "Pointer & Click Synthesis (wlr-virtual-pointer / uinput)".to_string(),
                    state: if has_virtual_pointer || ev.can_write_uinput {
                        PermissionState::Granted
                    } else {
                        PermissionState::Missing
                    },
                    summary: if has_virtual_pointer {
                        "Using native zwlr_virtual_pointer_v1 compositor protocol.".to_string()
                    } else if ev.can_write_uinput {
                        "Using /dev/uinput virtual pointer device.".to_string()
                    } else {
                        "No permitted pointer injection interface detected.".to_string()
                    },
                    instructions: "On KDE Plasma / GNOME, add a udev rule granting `input` group write access to `/dev/uinput` (see docs/wayland.md).".to_string(),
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
                    summary: "Provides Open settings and Quit in your desktop panel.".to_string(),
                    instructions: "Works out of the box on KDE Plasma and Waybar; GNOME requires the AppIndicator extension.".to_string(),
                    action_label: None,
                    action_id: None,
                },
            ],
            workspace_note: Some(
                "On wlroots & KDE Plasma 6, K2M attaches the overlay to Layer::Overlay with exclusive_zone(-1) and an empty wl_region input mask so it never shifts tiling workspaces."
                    .to_string(),
            ),
            limitations,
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
        let (w, h) = self.state.output_size;
        (Rect::new(0.0, 0.0, f64::from(w), f64::from(h)), 1.0)
    }

    fn show_overlay(&mut self, session: GridSession, config: &Config, animate_fade: bool) {
        let (Some(compositor), Some(layer_shell)) =
            (&self.state.compositor, &self.state.layer_shell)
        else {
            // Honestly refuse to fake an overlay when compositor lacks wlr-layer-shell.
            return;
        };

        let (display, _) = self.active_display_under_pointer();
        let session = GridSession { display, ..session };
        self.last_session = Some(session);

        if self.state.overlay_surface.is_none() {
            let surf = compositor.create_surface(&self.qh, ());
            let empty_region = compositor.create_region(&self.qh, ());
            surf.set_input_region(Some(&empty_region));
            empty_region.destroy();

            let layer = layer_shell.get_layer_surface(
                &surf,
                None,
                zwlr_layer_shell_v1::Layer::Overlay,
                "k2m-overlay".to_string(),
                &self.qh,
                (),
            );
            layer.set_anchor(
                zwlr_layer_surface_v1::Anchor::Top
                    | zwlr_layer_surface_v1::Anchor::Bottom
                    | zwlr_layer_surface_v1::Anchor::Left
                    | zwlr_layer_surface_v1::Anchor::Right,
            );
            layer.set_exclusive_zone(-1);
            layer.set_keyboard_interactivity(
                zwlr_layer_surface_v1::KeyboardInteractivity::Exclusive,
            );
            surf.commit();

            self.state.overlay_surface = Some(surf);
            self.state.overlay_layer_surface = Some(layer);
        }

        self.overlay_visible = true;
        if animate_fade && config.fade_in_enabled {
            self.fade = Some((Instant::now(), config.fade_in_duration_ms));
            self.render_overlay_now(&session, config, 0.05);
        } else {
            self.fade = None;
            self.render_overlay_now(&session, config, 1.0);
        }
    }

    fn update_overlay(&mut self, session: GridSession, config: &Config) {
        self.last_session = Some(session);
        self.render_overlay_now(&session, config, 1.0);
    }

    fn hide_overlay(&mut self) {
        self.fade = None;
        self.overlay_visible = false;
        self.last_session = None;
        if let Some(layer) = self.state.overlay_layer_surface.take() {
            layer.destroy();
        }
        if let Some(surf) = self.state.overlay_surface.take() {
            surf.destroy();
        }
    }

    fn move_pointer(&self, point: Point) {
        let (display, _) = self.active_display_under_pointer();
        if let Some(vp) = &self.state.virtual_pointer {
            let x = (point.x - display.x).round().max(0.0) as u32;
            let y = (point.y - display.y).round().max(0.0) as u32;
            vp.motion_absolute(
                0,
                x,
                y,
                display.width.round().max(1.0) as u32,
                display.height.round().max(1.0) as u32,
            );
            vp.frame();
        }
    }

    fn move_pointer_relative(&self, dx: f64, dy: f64, _dragging: bool) {
        if let Some(vp) = &self.state.virtual_pointer {
            vp.motion(0, dx, dy);
            vp.frame();
        }
    }

    fn set_mouse_button(&self, button: MouseButton, pressed: bool) {
        if let Some(vp) = &self.state.virtual_pointer {
            let btn = match button {
                MouseButton::Left => BTN_LEFT,
                MouseButton::Right => BTN_RIGHT,
            };
            let state = if pressed {
                wl_pointer::ButtonState::Pressed
            } else {
                wl_pointer::ButtonState::Released
            };
            vp.button(0, btn, state);
            vp.frame();
        }
    }

    fn scroll(&self, dx: i32, dy: i32, smooth: bool, phase: ScrollPhase) {
        if let Some(vp) = &self.state.virtual_pointer {
            if smooth {
                if matches!(phase, ScrollPhase::Ended | ScrollPhase::MomentumEnded) {
                    vp.axis_stop(0, wl_pointer::Axis::VerticalScroll);
                    vp.axis_stop(0, wl_pointer::Axis::HorizontalScroll);
                    vp.frame();
                    return;
                }
                if dx == 0 && dy == 0 {
                    return;
                }
                vp.axis_source(wl_pointer::AxisSource::Finger);
                if dy != 0 {
                    // Wayland vertical axis: negative scrolls up, positive scrolls down.
                    vp.axis(0, wl_pointer::Axis::VerticalScroll, -f64::from(dy));
                }
                if dx != 0 {
                    vp.axis(0, wl_pointer::Axis::HorizontalScroll, f64::from(dx));
                }
            } else {
                if dx == 0 && dy == 0 {
                    return;
                }
                vp.axis_source(wl_pointer::AxisSource::Wheel);
                if dy != 0 {
                    vp.axis_discrete(
                        0,
                        wl_pointer::Axis::VerticalScroll,
                        -f64::from(dy) * 15.0,
                        -dy,
                    );
                }
                if dx != 0 {
                    vp.axis_discrete(
                        0,
                        wl_pointer::Axis::HorizontalScroll,
                        f64::from(dx) * 15.0,
                        dx,
                    );
                }
            }
            vp.frame();
        }
    }

    fn perform_mouse_action(&self, action: MouseAction, point: Option<Point>) {
        if let Some(p) = point {
            self.move_pointer(p);
        }
        if let Some(vp) = &self.state.virtual_pointer {
            let (btn, count) = match action {
                MouseAction::MoveOnly => return,
                MouseAction::LeftClick => (BTN_LEFT, 1),
                MouseAction::RightClick => (BTN_RIGHT, 1),
                MouseAction::DoubleClick => (BTN_LEFT, 2),
                MouseAction::TripleClick => (BTN_LEFT, 3),
                MouseAction::MiddleClick => (BTN_MIDDLE, 1),
                MouseAction::Back => (BTN_SIDE, 1),
                MouseAction::Forward => (BTN_EXTRA, 1),
            };
            for _ in 0..count {
                vp.button(0, btn, wl_pointer::ButtonState::Pressed);
                vp.frame();
                vp.button(0, btn, wl_pointer::ButtonState::Released);
                vp.frame();
            }
        }
    }

    fn set_hover_indicator(&mut self, active: bool, show_badge: bool) {
        self.tray.set_hover_active(active);
        if active && show_badge {
            if self.state.hover_badge_surface.is_none()
                && let (Some(compositor), Some(layer_shell)) =
                    (&self.state.compositor, &self.state.layer_shell)
            {
                let surf = compositor.create_surface(&self.qh, ());
                let empty_region = compositor.create_region(&self.qh, ());
                surf.set_input_region(Some(&empty_region));
                empty_region.destroy();

                let layer = layer_shell.get_layer_surface(
                    &surf,
                    None,
                    zwlr_layer_shell_v1::Layer::Overlay,
                    "k2m-hover-badge".to_string(),
                    &self.qh,
                    (),
                );
                layer.set_anchor(zwlr_layer_shell_v1::Anchor::Top);
                layer.set_size(HOVER_BADGE_WIDTH_PTS as u32, HOVER_BADGE_HEIGHT_PTS as u32);
                layer.set_margin(HOVER_BADGE_TOP_MARGIN_PTS as i32, 0, 0, 0);
                layer.set_exclusive_zone(-1);
                layer
                    .set_keyboard_interactivity(zwlr_layer_surface_v1::KeyboardInteractivity::None);
                surf.commit();

                self.state.hover_badge_surface = Some(surf);
                self.state.hover_badge_layer_surface = Some(layer);
                self.state.hover_badge_configured = false;
                self.state.hover_badge_needs_draw = false;
            }
            if self.state.hover_badge_configured
                && let Some(surf) = self.state.hover_badge_surface.clone()
            {
                let buf = render_hover_badge(1.0);
                self.attach_shm_buffer(&surf, &buf);
            }
        } else {
            if let Some(layer) = self.state.hover_badge_layer_surface.take() {
                layer.destroy();
            }
            if let Some(surf) = self.state.hover_badge_surface.take() {
                surf.destroy();
            }
            self.state.hover_badge_configured = false;
            self.state.hover_badge_needs_draw = false;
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
        backend: "linux_wayland_preview",
    });

    let conn = Connection::connect_to_env().map_err(|e| format!("Wayland connect failed: {e}"))?;
    let mut event_queue = conn.new_event_queue::<WaylandAppState>();
    let qh = event_queue.handle();
    let display = conn.display();
    let _registry = display.get_registry(&qh, ());

    let mut state = WaylandAppState::new();
    event_queue
        .roundtrip(&mut state)
        .map_err(|e| format!("Wayland initial roundtrip failed: {e}"))?;
    let _ = event_queue.roundtrip(&mut state);

    let (tray_tx, tray_rx) = mpsc::channel();
    let tray = LinuxTray::spawn(tray_tx);
    let (ipc_tx, ipc_rx) = mpsc::channel();
    let _ipc_path = ipc::spawn_listener(ipc_tx);

    let evdev_perms = EvdevPermissions::probe();
    let (ev_tx, ev_rx) = mpsc::channel();
    let _ev_count = if evdev_perms.can_read_input_devices {
        spawn_evdev_listeners(ev_tx)
    } else {
        0
    };
    let uinput_ptr = if state.virtual_pointer.is_none() && evdev_perms.can_write_uinput {
        UinputPointer::open()
    } else {
        None
    };

    let mut backend = WaylandBackend {
        qh: qh.clone(),
        state,
        evdev_perms,
        uinput_ptr,
        tray,
        overlay_visible: false,
        last_session: None,
        fade: None,
    };

    let mut engine = InputEngine::new();
    let egui_ctx = egui::Context::default();
    let mut egui_renderer = EguiSoftwareRenderer::new();
    let mut settings_state = SettingsState::new(OsKind::Linux);
    if let Some((w, h, rgba)) = crate::icons::decode_app_icon_128() {
        settings_state.set_app_icon(&egui_ctx, w as usize, h as usize, &rgba);
    }
    let mut capabilities = backend.capabilities();

    let start_hidden = options.start_hidden_override.unwrap_or(config.start_hidden)
        && !options.open_settings_immediately;
    let mut settings_visible = false;
    if !start_hidden {
        open_wayland_settings(&mut backend, &mut settings_visible, &logger);
    }

    let started_at = Instant::now();
    let mut last_tick = Instant::now();
    let mut need_settings_paint = settings_visible;

    loop {
        let _ = event_queue.dispatch_pending(&mut backend.state);
        if backend.state.hover_badge_configured && backend.state.hover_badge_needs_draw {
            backend.state.hover_badge_needs_draw = false;
            if let Some(surf) = backend.state.hover_badge_surface.clone() {
                let buf = render_hover_badge(1.0);
                backend.attach_shm_buffer(&surf, &buf);
            }
        }
        let _ = conn.flush();

        // Handle compositor close request on Settings window by hiding to tray.
        if backend.state.settings_close_requested {
            backend.state.settings_close_requested = false;
            close_wayland_settings(&mut backend, &mut settings_visible, &logger);
        }

        // Handle tray commands.
        while let Ok(cmd) = tray_rx.try_recv() {
            match cmd {
                TrayCommand::OpenSettings => {
                    capabilities = backend.capabilities();
                    open_wayland_settings(&mut backend, &mut settings_visible, &logger);
                    need_settings_paint = true;
                }
                TrayCommand::Quit => return Ok(()),
            }
        }

        // Handle Wayland compositor IPC trigger commands.
        while let Ok(cmd) = ipc_rx.try_recv() {
            let (disp, _) = backend.active_display_under_pointer();
            let effects = match cmd {
                IpcCommand::TriggerGrid => engine.toggle_grid(GridIntent::Standard, disp, &config),
                IpcCommand::TriggerQuickLeft => {
                    engine.toggle_grid(GridIntent::QuickLeft, disp, &config)
                }
                IpcCommand::TriggerQuickRight => {
                    engine.toggle_grid(GridIntent::QuickRight, disp, &config)
                }
                IpcCommand::ToggleHover => engine.toggle_hover(&config),
                IpcCommand::OpenSettings => {
                    open_wayland_settings(&mut backend, &mut settings_visible, &logger);
                    need_settings_paint = true;
                    Vec::new()
                }
            };
            apply_wayland_effects(&mut backend, &config, &logger, effects);
        }

        // Handle evdev global input (when user is in `input` group).
        while let Ok(ev) = ev_rx.try_recv() {
            match ev {
                EvdevInputEvent::Modifier {
                    key,
                    pressed,
                    now_ms,
                } => {
                    let (disp, _) = backend.active_display_under_pointer();
                    let eff = engine.on_modifier_event(key, pressed, now_ms, disp, &config);
                    apply_wayland_effects(&mut backend, &config, &logger, eff);
                }
                EvdevInputEvent::Key { key, pressed } => {
                    let (_, eff) = engine.on_key_event(key, pressed, &config);
                    apply_wayland_effects(&mut backend, &config, &logger, eff);
                }
                EvdevInputEvent::MouseButtonDown => engine.on_mouse_button_down(),
            }
        }

        // Handle keys delivered directly to the exclusive layer-shell overlay surface.
        let overlay_keys = std::mem::take(&mut backend.state.overlay_keys);
        for (code, pressed) in overlay_keys {
            if backend.overlay_visible {
                let key = linux_evdev_to_logical(code as u16);
                let (_, eff) = engine.on_key_event(key, pressed, &config);
                apply_wayland_effects(&mut backend, &config, &logger, eff);
            }
        }

        // Handle key capture or text/number editing inside Settings window.
        let captured = std::mem::take(&mut backend.state.captured_keys);
        for key in captured {
            if settings_state.is_capturing() {
                let acts = settings_state.handle_captured_key(key, &mut config);
                process_wayland_settings_actions(
                    acts,
                    &mut backend,
                    &mut config,
                    &mut engine,
                    &mut capabilities,
                    &logger,
                    &mut settings_visible,
                    &mut need_settings_paint,
                );
            } else {
                if let Some(ekey) = logical_to_egui_key(key) {
                    backend.state.egui_events.push(egui::Event::Key {
                        key: ekey,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: egui::Modifiers::NONE,
                    });
                }
                if let Some(txt) = wayland_key_text(key) {
                    backend
                        .state
                        .egui_events
                        .push(egui::Event::Text(txt.to_string()));
                }
                need_settings_paint = true;
            }
        }

        // Advance overlay pop-up delay, fade-in, and Hover movement.
        let now = Instant::now();
        let dt = now.duration_since(last_tick).as_secs_f32();
        last_tick = now;
        if let Some(eff) = engine.tick_overlay_delay(dt) {
            apply_wayland_effects(&mut backend, &config, &logger, vec![eff]);
        }
        if let Some(eff) = engine.tick_hover_delay(dt) {
            apply_wayland_effects(&mut backend, &config, &logger, vec![eff]);
        }
        backend.tick_fade(&config);
        let hover_eff = engine.tick_hover(dt);
        if !hover_eff.is_empty() {
            apply_wayland_effects(&mut backend, &config, &logger, hover_eff);
        }

        if !backend.state.egui_events.is_empty() {
            need_settings_paint = true;
        }

        if settings_visible && backend.state.settings_configured && need_settings_paint {
            need_settings_paint = false;
            let raw = egui::RawInput {
                time: Some(started_at.elapsed().as_secs_f64()),
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(SETTINGS_WIDTH_PTS, SETTINGS_HEIGHT_PTS),
                )),
                events: std::mem::take(&mut backend.state.egui_events),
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

            if let Some(surf) = backend.state.settings_surface.clone() {
                backend.attach_shm_buffer(&surf, &buf);
            }
            if !actions.is_empty() {
                process_wayland_settings_actions(
                    actions,
                    &mut backend,
                    &mut config,
                    &mut engine,
                    &mut capabilities,
                    &logger,
                    &mut settings_visible,
                    &mut need_settings_paint,
                );
            }
        }

        let _ = conn.flush();
        thread::sleep(Duration::from_millis(16));
    }
}

fn open_wayland_settings(
    backend: &mut WaylandBackend,
    settings_visible: &mut bool,
    logger: &AppLogger,
) {
    if *settings_visible {
        return;
    }
    let (Some(compositor), Some(xdg_wm)) = (&backend.state.compositor, &backend.state.xdg_wm_base)
    else {
        return;
    };
    let surf = compositor.create_surface(&backend.qh, ());
    let xdg_surf = xdg_wm.get_xdg_surface(&surf, &backend.qh, ());
    let toplevel = xdg_surf.get_toplevel(&backend.qh, ());
    toplevel.set_title("Key to Mouse".to_string());
    toplevel.set_app_id("k2m".to_string());
    surf.commit();

    backend.state.settings_surface = Some(surf);
    backend.state.settings_xdg_surface = Some(xdg_surf);
    backend.state.settings_toplevel = Some(toplevel);
    backend.state.settings_configured = false;
    *settings_visible = true;
    logger.log(LogEvent::SettingsOpened);
}

fn close_wayland_settings(
    backend: &mut WaylandBackend,
    settings_visible: &mut bool,
    logger: &AppLogger,
) {
    if let Some(tl) = backend.state.settings_toplevel.take() {
        tl.destroy();
    }
    if let Some(xs) = backend.state.settings_xdg_surface.take() {
        xs.destroy();
    }
    if let Some(s) = backend.state.settings_surface.take() {
        s.destroy();
    }
    backend.state.settings_configured = false;
    *settings_visible = false;
    logger.log(LogEvent::SettingsHidden);
}

#[allow(clippy::too_many_arguments)]
fn process_wayland_settings_actions(
    actions: Vec<SettingsAction>,
    backend: &mut WaylandBackend,
    config: &mut Config,
    engine: &mut InputEngine,
    capabilities: &mut CapabilityReport,
    logger: &AppLogger,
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
                close_wayland_settings(backend, settings_visible, logger);
            }
            SettingsAction::StartWindowDrag => {
                if let (Some(tl), Some(seat)) =
                    (&backend.state.settings_toplevel, &backend.state.seat)
                {
                    tl._move(seat, backend.state.last_pointer_serial);
                }
            }
            SettingsAction::PreviewOverlay { animate_fade } => {
                let (display, _) = backend.active_display_under_pointer();
                let intent = match config.click_mode {
                    ClickMode::Standard => GridIntent::Standard,
                    ClickMode::Quick => GridIntent::QuickLeft,
                };
                let mut preview_cfg = config.clone();
                preview_cfg.fade_in_enabled = animate_fade;
                let eff = engine.toggle_grid(intent, display, &preview_cfg);
                apply_wayland_effects(backend, config, logger, eff);
            }
            SettingsAction::RefreshPermissions => {
                backend.evdev_perms = EvdevPermissions::probe();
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
                apply_wayland_effects(backend, config, logger, eff);
                *need_paint = true;
            }
        }
    }
}

fn apply_wayland_effects(
    backend: &mut WaylandBackend,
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
            EngineEffect::MovePointer { point } => {
                if backend.state.virtual_pointer.is_some() {
                    backend.move_pointer(point);
                } else {
                    let (disp, _) = backend.active_display_under_pointer();
                    if let Some(uinput) = backend.uinput_ptr.as_mut() {
                        uinput.move_absolute(point, disp);
                    }
                }
            }
            EngineEffect::MovePointerRelative { dx, dy, dragging } => {
                if backend.state.virtual_pointer.is_some() {
                    backend.move_pointer_relative(dx, dy, dragging);
                } else if let Some(uinput) = backend.uinput_ptr.as_mut() {
                    uinput.move_relative(dx, dy);
                }
            }
            EngineEffect::SetMouseButton { button, pressed } => {
                if backend.state.virtual_pointer.is_some() {
                    backend.set_mouse_button(button, pressed);
                } else if let Some(uinput) = backend.uinput_ptr.as_mut() {
                    uinput.set_button(button, pressed);
                }
            }
            EngineEffect::Scroll {
                dx,
                dy,
                smooth,
                phase,
            } => {
                if backend.state.virtual_pointer.is_some() {
                    backend.scroll(dx, dy, smooth, phase);
                } else if (dx != 0 || dy != 0)
                    && let Some(uinput) = backend.uinput_ptr.as_mut()
                {
                    uinput.scroll(dx, dy, smooth);
                }
            }
            EngineEffect::PerformAction { action, point } => {
                if backend.state.virtual_pointer.is_some() {
                    backend.perform_mouse_action(action, point);
                } else {
                    let (disp, _) = backend.active_display_under_pointer();
                    if let Some(uinput) = backend.uinput_ptr.as_mut() {
                        uinput.perform_action(action, point, disp);
                    }
                }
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

fn wayland_key_text(key: crate::core::keys::LogicalKey) -> Option<&'static str> {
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

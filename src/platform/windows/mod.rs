//! Windows 11 backend (untested preview until verified on real Windows hardware).
//! Implements `PlatformBackend` using Win32 layered overlay windows, low-level keyboard/mouse
//! hooks, `SendInput` mouse synthesis, DWM square-cornered Settings window, and `Shell_NotifyIconW`.

use std::cell::RefCell;
use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::path::Path;
use std::ptr::{null, null_mut};
use std::time::Instant;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{
    DWM_WINDOW_CORNER_PREFERENCE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND,
    DwmSetWindowAttribute,
};
use windows_sys::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC,
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint, ReleaseDC, SRCCOPY,
    SelectObject, StretchDIBits,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow, SetProcessDpiAwarenessContext,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_MOUSE, MOUSE_EVENT_FLAGS, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_HWHEEL,
    MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP,
    MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_VIRTUALDESK,
    MOUSEEVENTF_WHEEL, MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, MOUSEINPUT, ReleaseCapture, SendInput,
};
use windows_sys::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
    Shell_NotifyIconW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CS_HREDRAW, CS_VREDRAW, CW_USEDEFAULT, CallNextHookEx, CreateIconFromResourceEx,
    CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyMenu, DispatchMessageW,
    GetCursorPos, GetMessageW, GetSystemMetrics, HHOOK, HICON, HTCAPTION, IDC_ARROW,
    KBDLLHOOKSTRUCT, KillTimer, LR_DEFAULTCOLOR, LoadCursorW, MF_SEPARATOR, MF_STRING, MSG,
    PM_REMOVE, PostQuitMessage, RegisterClassW, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN,
    SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SW_HIDE, SW_SHOW, SW_SHOWNOACTIVATE, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE, SendMessageW, SetForegroundWindow, SetTimer, SetWindowPos,
    SetWindowsHookExW, ShowWindow, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TrackPopupMenu,
    TranslateMessage, ULW_ALPHA, UnhookWindowsHookEx, UpdateLayeredWindow, WH_KEYBOARD_LL,
    WH_MOUSE_LL, WHEEL_DELTA, WM_APP, WM_CHAR, WM_CLOSE, WM_COMMAND, WM_DESTROY, WM_KEYDOWN,
    WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MOUSEMOVE, WM_MOUSEWHEEL,
    WM_NCLBUTTONDOWN, WM_PAINT, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_TIMER,
    WM_XBUTTONDOWN, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP,
};

use crate::core::config::Config;
use crate::core::grid::{Point, Rect, fade_in_factor};
use crate::core::keys::{MouseAction, MouseButton, OsKind};
use crate::core::logging::{AppLogger, LogEvent};
use crate::core::state::{
    AppMode, EngineEffect, GridIntent, GridSession, InputEngine, KeyDisposition, ScrollPhase,
};
use crate::platform::keymaps::{windows_vk_to_logical, windows_vk_to_modifier};
use crate::platform::{
    CapabilityReport, LaunchOptions, PermissionItem, PermissionState, PlatformBackend,
    open_url_default, reveal_file_default,
};
use crate::render::canvas::RgbaBuffer;
use crate::render::egui_software::EguiSoftwareRenderer;
use crate::render::overlay::{
    OverlayRenderParams, hover_badge_rect, render_hover_badge, render_overlay,
};
use crate::ui::settings::{
    SETTINGS_HEIGHT_PTS, SETTINGS_WIDTH_PTS, SettingsAction, SettingsState, logical_to_egui_key,
};
use crate::ui::theme;

const WM_TRAY_CALLBACK: u32 = WM_APP + 1;
const CMD_OPEN_SETTINGS: usize = 1001;
const CMD_QUIT: usize = 1002;
const TICK_TIMER_ID: usize = 2001;
const XBUTTON1_DATA: u32 = 1;
const XBUTTON2_DATA: u32 = 2;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Builds an honest Windows 11 capability report (labeled as an untested preview).
pub fn build_capability_report() -> CapabilityReport {
    CapabilityReport {
        os_label: format!("Windows 11 ({})", std::env::consts::ARCH),
        backend_name: "Windows Win32 (LL Hooks + Layered Window + SendInput)",
        is_untested_preview: true,
        permissions: vec![
            PermissionItem {
                name: "Global Hooks & Pointer Injection".to_string(),
                state: PermissionState::NotRequired,
                summary: "Standard Windows desktop apps can use WH_KEYBOARD_LL and SendInput without a system privacy toggle.".to_string(),
                instructions: "No extra OS setting is required for normal applications.".to_string(),
                action_label: None,
                action_id: None,
            },
            PermissionItem {
                name: "Elevated Windows (UIPI)".to_string(),
                state: PermissionState::Missing,
                summary: "Windows User Interface Privilege Isolation (UIPI) blocks non-elevated apps from clicking or intercepting keys inside Administrator windows.".to_string(),
                instructions: "To control elevated apps (e.g., Task Manager or Administrator terminals), run K2M as Administrator.".to_string(),
                action_label: None,
                action_id: None,
            },
        ],
        workspace_note: Some(
            "The overlay uses WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW so it never steals focus or alters window tiling layouts."
                .to_string(),
        ),
        limitations: vec![
            "Windows build is an untested preview until confirmed on a physical Windows 11 machine."
                .to_string(),
        ],
    }
}

struct FadeState {
    started_at: Instant,
    duration_ms: u32,
}

pub struct WindowsBackend {
    overlay_hwnd: HWND,
    overlay_bgra: Option<Vec<u8>>,
    overlay_size: (i32, i32),
    overlay_pos: (i32, i32),
    overlay_visible: bool,
    hover_badge_hwnd: HWND,
    hover_badge_visible: bool,
    hover_badge_display: Option<Rect>,
    last_session: Option<GridSession>,
    last_scale: f32,
    fade: Option<FadeState>,
    tray_hwnd: HWND,
    tray_icon: HICON,
}

impl WindowsBackend {
    fn upload_layered_to(
        hwnd: HWND,
        pos: (i32, i32),
        size: (i32, i32),
        bgra: &[u8],
        alpha_mult: f32,
    ) {
        let (w, h) = size;
        if w <= 0 || h <= 0 {
            return;
        }
        // SAFETY: Valid Win32 GDI calls with matching DIB dimensions and clean resource release.
        unsafe {
            let screen_dc = GetDC(null_mut());
            let mem_dc = CreateCompatibleDC(screen_dc);
            let mut bmi: BITMAPINFO = zeroed();
            bmi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            bmi.bmiHeader.biWidth = w;
            bmi.bmiHeader.biHeight = -h; // top-down DIB
            bmi.bmiHeader.biPlanes = 1;
            bmi.bmiHeader.biBitCount = 32;
            bmi.bmiHeader.biCompression = BI_RGB;

            let mut bits: *mut c_void = null_mut();
            let hbm = CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if !hbm.is_null() && !bits.is_null() {
                std::ptr::copy_nonoverlapping(bgra.as_ptr(), bits.cast::<u8>(), bgra.len());
                let old = SelectObject(mem_dc, hbm);
                let pt_dst = POINT { x: pos.0, y: pos.1 };
                let sz = SIZE { cx: w, cy: h };
                let pt_src = POINT { x: 0, y: 0 };
                let blend = BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: (alpha_mult.clamp(0.0, 1.0) * 255.0).round() as u8,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                };
                UpdateLayeredWindow(
                    hwnd, screen_dc, &pt_dst, &sz, mem_dc, &pt_src, 0, &blend, ULW_ALPHA,
                );
                SelectObject(mem_dc, old);
                DeleteObject(hbm);
            }
            DeleteDC(mem_dc);
            ReleaseDC(null_mut(), screen_dc);
        }
    }

    fn upload_layered_frame(&self, alpha_mult: f32) {
        let Some(bgra) = &self.overlay_bgra else {
            return;
        };
        Self::upload_layered_to(
            self.overlay_hwnd,
            self.overlay_pos,
            self.overlay_size,
            bgra,
            alpha_mult,
        );
    }

    fn active_work_area_under_pointer(&self) -> (Rect, f32) {
        // SAFETY: Standard Win32 monitor work-area query under cursor.
        unsafe {
            let mut pt = POINT { x: 0, y: 0 };
            GetCursorPos(&mut pt);
            let hmon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
            let mut mi: MONITORINFO = zeroed();
            mi.cbSize = size_of::<MONITORINFO>() as u32;
            if GetMonitorInfoW(hmon, &mut mi) != 0 {
                let r = mi.rcWork;
                let dpi = GetDpiForWindow(self.hover_badge_hwnd).max(96);
                return (
                    Rect::new(
                        f64::from(r.left),
                        f64::from(r.top),
                        f64::from((r.right - r.left).max(1)),
                        f64::from((r.bottom - r.top).max(1)),
                    ),
                    dpi as f32 / 96.0,
                );
            }
        }
        self.active_display_under_pointer()
    }

    fn position_hover_badge(&mut self, force_render: bool) {
        let (work, scale) = self.active_work_area_under_pointer();
        if !force_render && self.hover_badge_display == Some(work) {
            return;
        }
        let buf = render_hover_badge(scale);
        let bw = buf.width as i32;
        let bh = buf.height as i32;
        let top_margin =
            (crate::render::overlay::HOVER_BADGE_TOP_MARGIN_PTS * f64::from(scale)).round() as i32;
        let bx = work.x.round() as i32 + (work.width.round() as i32 - bw) / 2;
        let by = work.y.round() as i32 + top_margin;
        let bgra = buf.to_bgra_premul();
        let _ = hover_badge_rect(work);

        // SAFETY: Positions and shows non-activating click-through Hover Mode badge.
        unsafe {
            SetWindowPos(
                self.hover_badge_hwnd,
                -1isize as HWND,
                bx,
                by,
                bw,
                bh,
                SWP_NOACTIVATE,
            );
            ShowWindow(self.hover_badge_hwnd, SW_SHOWNOACTIVATE);
        }
        Self::upload_layered_to(self.hover_badge_hwnd, (bx, by), (bw, bh), &bgra, 1.0);
        self.hover_badge_visible = true;
        self.hover_badge_display = Some(work);
    }

    fn sync_hover_badge_monitor(&mut self) {
        if self.hover_badge_visible {
            self.position_hover_badge(false);
        }
    }

    fn tick_fade(&mut self) {
        let Some(fade) = &self.fade else {
            return;
        };
        let elapsed_ms = fade.started_at.elapsed().as_secs_f32() * 1000.0;
        let factor = fade_in_factor(elapsed_ms, fade.duration_ms, true);
        self.upload_layered_frame(factor);
        if factor >= 1.0 {
            self.fade = None;
        }
    }

    fn rerender_current_overlay(&mut self, config: &Config) {
        if !self.overlay_visible {
            return;
        }
        let Some(session) = self.last_session else {
            return;
        };
        let w = session.display.width.round().max(1.0) as u32;
        let h = session.display.height.round().max(1.0) as u32;
        let buf = render_overlay(OverlayRenderParams::from_session(
            &session,
            w,
            h,
            self.last_scale,
            config,
            1.0,
        ));
        self.overlay_bgra = Some(buf.to_bgra_premul());
        self.overlay_size = (w as i32, h as i32);
        self.overlay_pos = (
            session.display.x.round() as i32,
            session.display.y.round() as i32,
        );
        self.upload_layered_frame(1.0);
    }
}

impl PlatformBackend for WindowsBackend {
    fn capabilities(&self) -> CapabilityReport {
        build_capability_report()
    }

    fn open_permission_settings(&self, _action_id: &str) {}

    fn open_url(&self, url: &str) {
        open_url_default(url);
    }

    fn reveal_file(&self, path: &Path) {
        reveal_file_default(path);
    }

    fn active_display_under_pointer(&self) -> (Rect, f32) {
        // SAFETY: Standard Win32 monitor query under current cursor position.
        unsafe {
            let mut pt = POINT { x: 0, y: 0 };
            GetCursorPos(&mut pt);
            let hmon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
            let mut mi: MONITORINFO = zeroed();
            mi.cbSize = size_of::<MONITORINFO>() as u32;
            if GetMonitorInfoW(hmon, &mut mi) != 0 {
                let r = mi.rcMonitor;
                let dpi = GetDpiForWindow(self.overlay_hwnd).max(96);
                return (
                    Rect::new(
                        f64::from(r.left),
                        f64::from(r.top),
                        f64::from((r.right - r.left).max(1)),
                        f64::from((r.bottom - r.top).max(1)),
                    ),
                    dpi as f32 / 96.0,
                );
            }
        }
        (Rect::new(0.0, 0.0, 1920.0, 1080.0), 1.0)
    }

    fn show_overlay(&mut self, session: GridSession, config: &Config, animate_fade: bool) {
        let (display, scale) = self.active_display_under_pointer();
        let session = GridSession { display, ..session };
        self.last_session = Some(session);
        self.last_scale = scale;

        let w = display.width.round().max(1.0) as u32;
        let h = display.height.round().max(1.0) as u32;
        let buf = render_overlay(OverlayRenderParams::from_session(
            &session, w, h, scale, config, 1.0,
        ));
        self.overlay_bgra = Some(buf.to_bgra_premul());
        self.overlay_size = (w as i32, h as i32);
        self.overlay_pos = (display.x.round() as i32, display.y.round() as i32);

        // SAFETY: Showing click-through WS_EX_NOACTIVATE overlay window without taking focus.
        unsafe {
            SetWindowPos(
                self.overlay_hwnd,
                -1isize as HWND, // HWND_TOPMOST
                self.overlay_pos.0,
                self.overlay_pos.1,
                self.overlay_size.0,
                self.overlay_size.1,
                SWP_NOACTIVATE,
            );
            ShowWindow(self.overlay_hwnd, SW_SHOWNOACTIVATE);
        }

        if animate_fade && config.fade_in_enabled {
            self.upload_layered_frame(0.0);
            self.fade = Some(FadeState {
                started_at: Instant::now(),
                duration_ms: config.fade_in_duration_ms,
            });
        } else {
            self.fade = None;
            self.upload_layered_frame(1.0);
        }
        self.overlay_visible = true;
    }

    fn update_overlay(&mut self, session: GridSession, config: &Config) {
        self.last_session = Some(session);
        self.rerender_current_overlay(config);
    }

    fn hide_overlay(&mut self) {
        self.fade = None;
        self.overlay_visible = false;
        self.last_session = None;
        // SAFETY: Hides our owned overlay window.
        unsafe {
            ShowWindow(self.overlay_hwnd, SW_HIDE);
        }
    }

    fn move_pointer(&self, point: Point) {
        send_absolute_move(point);
    }

    fn move_pointer_relative(&self, dx: f64, dy: f64, _dragging: bool) {
        // SAFETY: Standard Win32 cursor query + absolute clamped virtual-desktop move.
        unsafe {
            let mut pt = POINT { x: 0, y: 0 };
            if GetCursorPos(&mut pt) != 0 {
                send_absolute_move(Point::new(f64::from(pt.x) + dx, f64::from(pt.y) + dy));
            }
        }
    }

    fn set_mouse_button(&self, button: MouseButton, pressed: bool) {
        let flags = match (button, pressed) {
            (MouseButton::Left, true) => MOUSEEVENTF_LEFTDOWN,
            (MouseButton::Left, false) => MOUSEEVENTF_LEFTUP,
            (MouseButton::Right, true) => MOUSEEVENTF_RIGHTDOWN,
            (MouseButton::Right, false) => MOUSEEVENTF_RIGHTUP,
        };
        send_mouse_flag(flags);
    }

    fn scroll(&self, dx: i32, dy: i32, smooth: bool, _phase: ScrollPhase) {
        if dx == 0 && dy == 0 {
            return;
        }
        let scale = if smooth { 6 } else { WHEEL_DELTA as i32 };
        if dy != 0 {
            send_wheel(MOUSEEVENTF_WHEEL, dy.saturating_mul(scale));
        }
        if dx != 0 {
            send_wheel(MOUSEEVENTF_HWHEEL, dx.saturating_mul(scale));
        }
    }

    fn perform_mouse_action(&self, action: MouseAction, point: Option<Point>) {
        if let Some(p) = point {
            send_absolute_move(p);
        }
        match action {
            MouseAction::MoveOnly => {}
            MouseAction::LeftClick => {
                send_mouse_click(MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, 0, 1)
            }
            MouseAction::RightClick => {
                send_mouse_click(MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, 0, 1)
            }
            MouseAction::DoubleClick => {
                send_mouse_click(MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, 0, 2)
            }
            MouseAction::TripleClick => {
                send_mouse_click(MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, 0, 3)
            }
            MouseAction::MiddleClick => {
                send_mouse_click(MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, 0, 1)
            }
            MouseAction::Back => {
                send_mouse_click(MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, XBUTTON1_DATA, 1)
            }
            MouseAction::Forward => {
                send_mouse_click(MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, XBUTTON2_DATA, 1)
            }
        }
    }

    fn set_hover_indicator(&mut self, active: bool, show_badge: bool) {
        update_tray_tooltip(
            self.tray_hwnd,
            self.tray_icon,
            if active {
                "Key to Mouse (K2M) — Hover active"
            } else {
                "Key to Mouse (K2M)"
            },
        );
        if active && show_badge {
            self.position_hover_badge(!self.hover_badge_visible);
        } else if self.hover_badge_visible {
            // SAFETY: Hides our owned Hover badge window.
            unsafe {
                ShowWindow(self.hover_badge_hwnd, SW_HIDE);
            }
            self.hover_badge_visible = false;
            self.hover_badge_display = None;
        }
    }
}

fn send_absolute_move(point: Point) {
    // SAFETY: Standard Win32 SendInput across the full multi-monitor virtual desktop.
    unsafe {
        let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1);
        let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1);
        let clamped_x = point.x.clamp(f64::from(vx), f64::from(vx + vw - 1));
        let clamped_y = point.y.clamp(f64::from(vy), f64::from(vy + vh - 1));
        let norm_x =
            (((clamped_x - f64::from(vx)) * 65535.0) / f64::from((vw - 1).max(1))).round() as i32;
        let norm_y =
            (((clamped_y - f64::from(vy)) * 65535.0) / f64::from((vh - 1).max(1))).round() as i32;

        let input = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx: norm_x,
                    dy: norm_y,
                    mouseData: 0,
                    dwFlags: MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        SendInput(1, &input, size_of::<INPUT>() as i32);
    }
}

fn send_mouse_click(down: MOUSE_EVENT_FLAGS, up: MOUSE_EVENT_FLAGS, data: u32, count: u32) {
    // SAFETY: Standard Win32 SendInput mouse click synthesis.
    unsafe {
        for _ in 0..count {
            let inputs = [
                INPUT {
                    r#type: INPUT_MOUSE,
                    Anonymous: INPUT_0 {
                        mi: MOUSEINPUT {
                            dx: 0,
                            dy: 0,
                            mouseData: data,
                            dwFlags: down,
                            time: 0,
                            dwExtraInfo: 0,
                        },
                    },
                },
                INPUT {
                    r#type: INPUT_MOUSE,
                    Anonymous: INPUT_0 {
                        mi: MOUSEINPUT {
                            dx: 0,
                            dy: 0,
                            mouseData: data,
                            dwFlags: up,
                            time: 0,
                            dwExtraInfo: 0,
                        },
                    },
                },
            ];
            SendInput(2, inputs.as_ptr(), size_of::<INPUT>() as i32);
        }
    }
}

fn send_mouse_flag(flags: MOUSE_EVENT_FLAGS) {
    // SAFETY: Standard Win32 SendInput single button press or release.
    unsafe {
        let input = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx: 0,
                    dy: 0,
                    mouseData: 0,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        SendInput(1, &input, size_of::<INPUT>() as i32);
    }
}

fn send_wheel(flags: MOUSE_EVENT_FLAGS, delta: i32) {
    // SAFETY: Standard Win32 SendInput scroll wheel synthesis.
    unsafe {
        let input = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx: 0,
                    dy: 0,
                    mouseData: delta as u32,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        SendInput(1, &input, size_of::<INPUT>() as i32);
    }
}

struct WinRuntime {
    started_at: Instant,
    last_tick: Instant,
    config: Config,
    logger: AppLogger,
    engine: InputEngine,
    backend: WindowsBackend,
    settings_hwnd: HWND,
    settings_buf: Option<RgbaBuffer>,
    settings_state: SettingsState,
    egui_ctx: egui::Context,
    egui_renderer: EguiSoftwareRenderer,
    egui_events: Vec<egui::Event>,
    capabilities: CapabilityReport,
    settings_visible: bool,
}

thread_local! {
    static WIN_RUNTIME: RefCell<Option<WinRuntime>> = const { RefCell::new(None) };
}

impl WinRuntime {
    fn apply_effects(&mut self, effects: Vec<EngineEffect>) {
        for effect in effects {
            match effect {
                EngineEffect::ShowOverlay {
                    session,
                    animate_fade,
                } => {
                    self.backend
                        .show_overlay(session, &self.config, animate_fade);
                    self.logger.log(LogEvent::OverlayShown);
                }
                EngineEffect::UpdateOverlay { session } => {
                    self.backend.update_overlay(session, &self.config);
                }
                EngineEffect::HideOverlay => {
                    self.backend.hide_overlay();
                    self.logger.log(LogEvent::OverlayHidden);
                }
                EngineEffect::MovePointer { point } => self.backend.move_pointer(point),
                EngineEffect::MovePointerRelative { dx, dy, dragging } => {
                    self.backend.move_pointer_relative(dx, dy, dragging);
                }
                EngineEffect::SetMouseButton { button, pressed } => {
                    self.backend.set_mouse_button(button, pressed);
                }
                EngineEffect::Scroll {
                    dx,
                    dy,
                    smooth,
                    phase,
                } => {
                    self.backend.scroll(dx, dy, smooth, phase);
                }
                EngineEffect::PerformAction { action, point } => {
                    self.backend.perform_mouse_action(action, point);
                }
                EngineEffect::HoverStateChanged { active } => {
                    self.backend
                        .set_hover_indicator(active, self.config.hover_show_indicator);
                    self.logger.log(LogEvent::ModeChanged {
                        mode: if active { "hover" } else { "idle" },
                    });
                    if self.settings_visible {
                        self.repaint_settings();
                    }
                }
            }
        }
    }

    fn show_settings(&mut self) {
        self.capabilities = self.backend.capabilities();
        let (display, scale) = self.backend.active_display_under_pointer();
        let phys_w = (SETTINGS_WIDTH_PTS * scale).round() as i32;
        let phys_h = (SETTINGS_HEIGHT_PTS * scale).round() as i32;
        let x = display.x.round() as i32 + (display.width.round() as i32 - phys_w) / 2;
        let y = display.y.round() as i32 + (display.height.round() as i32 - phys_h) / 2;
        // SAFETY: Positions and shows owned Settings HWND on active monitor.
        unsafe {
            SetWindowPos(self.settings_hwnd, null_mut(), x, y, phys_w, phys_h, 0);
            ShowWindow(self.settings_hwnd, SW_SHOW);
            SetForegroundWindow(self.settings_hwnd);
        }
        self.settings_visible = true;
        self.repaint_settings();
        self.logger.log(LogEvent::SettingsOpened);
    }

    fn hide_settings(&mut self) {
        if self.settings_state.is_capturing() {
            self.settings_state.capture_target = None;
            let eff = self.engine.set_suspended_for_capture(false);
            self.apply_effects(eff);
        }
        self.settings_visible = false;
        // SAFETY: Hides Settings HWND to system tray without terminating the app.
        unsafe {
            ShowWindow(self.settings_hwnd, SW_HIDE);
        }
        self.logger.log(LogEvent::SettingsHidden);
    }

    fn repaint_settings(&mut self) {
        // SAFETY: Querying DPI of our owned Settings window.
        let dpi = unsafe { GetDpiForWindow(self.settings_hwnd).max(96) };
        let ppp = dpi as f32 / 96.0;
        let events = std::mem::take(&mut self.egui_events);
        let raw_input = egui::RawInput {
            time: Some(self.started_at.elapsed().as_secs_f64()),
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(SETTINGS_WIDTH_PTS, SETTINGS_HEIGHT_PTS),
            )),
            events,
            ..Default::default()
        };
        let hover_active = matches!(self.engine.mode(), AppMode::Hover(_));
        let mut actions = Vec::new();
        self.egui_ctx.set_pixels_per_point(ppp);
        let full_output = self.egui_ctx.run(raw_input, |ctx| {
            actions =
                self.settings_state
                    .ui(ctx, &mut self.config, &self.capabilities, hover_active);
        });
        self.egui_renderer
            .update_textures(&full_output.textures_delta);
        let primitives = self.egui_ctx.tessellate(full_output.shapes, ppp);
        let phys_w = (SETTINGS_WIDTH_PTS * ppp).round().max(1.0) as u32;
        let phys_h = (SETTINGS_HEIGHT_PTS * ppp).round().max(1.0) as u32;
        let mut buf = RgbaBuffer::new_transparent(phys_w, phys_h);
        self.egui_renderer
            .paint(&mut buf, ppp, &primitives, theme::CLEAR_PREMUL);
        self.egui_renderer
            .free_textures(&full_output.textures_delta);
        self.settings_buf = Some(buf);
        self.blit_settings_window();

        if !actions.is_empty() {
            self.process_settings_actions(actions);
        }
    }

    fn blit_settings_window(&self) {
        let Some(buf) = &self.settings_buf else {
            return;
        };
        let bgra = buf.to_bgra_premul();
        // SAFETY: Blits top-down 32-bit BGRA buffer into our owned Settings HWND.
        unsafe {
            let hdc = GetDC(self.settings_hwnd);
            if !hdc.is_null() {
                let mut bmi: BITMAPINFO = zeroed();
                bmi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
                bmi.bmiHeader.biWidth = buf.width as i32;
                bmi.bmiHeader.biHeight = -(buf.height as i32);
                bmi.bmiHeader.biPlanes = 1;
                bmi.bmiHeader.biBitCount = 32;
                bmi.bmiHeader.biCompression = BI_RGB;
                StretchDIBits(
                    hdc,
                    0,
                    0,
                    buf.width as i32,
                    buf.height as i32,
                    0,
                    0,
                    buf.width as i32,
                    buf.height as i32,
                    bgra.as_ptr().cast::<c_void>(),
                    &bmi,
                    DIB_RGB_COLORS,
                    SRCCOPY,
                );
                ReleaseDC(self.settings_hwnd, hdc);
            }
        }
    }

    fn process_settings_actions(&mut self, actions: Vec<SettingsAction>) {
        let mut need_repaint = false;
        for action in actions {
            match action {
                SettingsAction::ConfigChanged => {
                    if self.config.save().is_ok() {
                        self.logger.log(LogEvent::ConfigSaved);
                    }
                    self.backend.rerender_current_overlay(&self.config);
                    let hover_active = matches!(self.engine.mode(), AppMode::Hover(_));
                    self.backend
                        .set_hover_indicator(hover_active, self.config.hover_show_indicator);
                    need_repaint = true;
                }
                SettingsAction::CloseToTray => {
                    self.hide_settings();
                    return;
                }
                SettingsAction::StartWindowDrag => {
                    // SAFETY: Initiates standard Win32 non-client caption drag on borderless window.
                    unsafe {
                        ReleaseCapture();
                        SendMessageW(self.settings_hwnd, WM_NCLBUTTONDOWN, HTCAPTION as usize, 0);
                    }
                }
                SettingsAction::PreviewOverlay { animate_fade } => {
                    let (display, _) = self.backend.active_display_under_pointer();
                    let intent = match self.config.click_mode {
                        crate::core::config::ClickMode::Standard => GridIntent::Standard,
                        crate::core::config::ClickMode::Quick => GridIntent::QuickLeft,
                    };
                    let mut preview_cfg = self.config.clone();
                    preview_cfg.fade_in_enabled = animate_fade;
                    let eff = self.engine.toggle_grid(intent, display, &preview_cfg);
                    self.apply_effects(eff);
                }
                SettingsAction::RefreshPermissions => {
                    self.capabilities = self.backend.capabilities();
                    need_repaint = true;
                }
                SettingsAction::OpenPermissionSettings(id) => {
                    self.backend.open_permission_settings(id);
                }
                SettingsAction::OpenUrl(url) => self.backend.open_url(&url),
                SettingsAction::ShowLogFile => {
                    self.logger.ensure_exists();
                    self.backend.reveal_file(self.logger.path());
                }
                SettingsAction::CaptureModeChanged(capturing) => {
                    let eff = self.engine.set_suspended_for_capture(capturing);
                    self.apply_effects(eff);
                    need_repaint = true;
                }
            }
        }
        if need_repaint && self.settings_visible {
            self.repaint_settings();
        }
    }
}

unsafe extern "system" fn keyboard_hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 && lparam != 0 {
        // SAFETY: Valid KBDLLHOOKSTRUCT pointer when code >= 0.
        let kb = unsafe { &*(lparam as *const KBDLLHOOKSTRUCT) };
        let pressed = matches!(wparam as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
        let released = matches!(wparam as u32, WM_KEYUP | WM_SYSKEYUP);
        if pressed || released {
            let mut consume = false;
            WIN_RUNTIME.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut()
                    && let Some(rt) = guard.as_mut()
                {
                    if let Some(modifier) = windows_vk_to_modifier(kb.vkCode) {
                        let now_ms = rt.started_at.elapsed().as_millis() as u64;
                        let (display, _) = rt.backend.active_display_under_pointer();
                        let eff = rt
                            .engine
                            .on_modifier_event(modifier, pressed, now_ms, display, &rt.config);
                        rt.apply_effects(eff);
                    } else {
                        let key = windows_vk_to_logical(kb.vkCode);
                        let (disp, eff) = rt.engine.on_key_event(key, pressed, &rt.config);
                        rt.apply_effects(eff);
                        consume = disp == KeyDisposition::Consume;
                    }
                }
            });
            if consume {
                return 1;
            }
        }
    }
    // SAFETY: Forward unhandled hook events down the Win32 hook chain.
    unsafe { CallNextHookEx(null_mut(), code, wparam, lparam) }
}

unsafe extern "system" fn mouse_hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0
        && matches!(
            wparam as u32,
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN
        )
    {
        WIN_RUNTIME.with(|cell| {
            if let Ok(mut guard) = cell.try_borrow_mut()
                && let Some(rt) = guard.as_mut()
            {
                rt.engine.on_mouse_button_down();
            }
        });
    }
    // SAFETY: Always pass mouse events through unchanged.
    unsafe { CallNextHookEx(null_mut(), code, wparam, lparam) }
}

unsafe extern "system" fn overlay_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: Standard Win32 default window procedure for non-interactive overlay.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

unsafe extern "system" fn settings_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let scale = {
        // SAFETY: Querying DPI of our Settings HWND.
        let dpi = unsafe { GetDpiForWindow(hwnd).max(96) };
        dpi as f32 / 96.0
    };

    match msg {
        WM_CLOSE => {
            WIN_RUNTIME.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut()
                    && let Some(rt) = guard.as_mut()
                {
                    rt.hide_settings();
                }
            });
            return 0;
        }
        WM_PAINT => {
            WIN_RUNTIME.with(|cell| {
                if let Ok(guard) = cell.try_borrow()
                    && let Some(rt) = guard.as_ref()
                {
                    rt.blit_settings_window();
                }
            });
        }
        WM_TIMER if wparam == TICK_TIMER_ID => {
            WIN_RUNTIME.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut()
                    && let Some(rt) = guard.as_mut()
                {
                    let now = Instant::now();
                    let dt = now.duration_since(rt.last_tick).as_secs_f32();
                    rt.last_tick = now;
                    if let Some(eff) = rt.engine.tick_overlay_delay(dt) {
                        rt.apply_effects(vec![eff]);
                    }
                    if let Some(eff) = rt.engine.tick_hover_delay(dt) {
                        rt.apply_effects(vec![eff]);
                    }
                    rt.backend.tick_fade();
                    let hover_eff = rt.engine.tick_hover(dt);
                    if !hover_eff.is_empty() {
                        rt.apply_effects(hover_eff);
                    }
                    rt.backend.sync_hover_badge_monitor();
                }
            });
            return 0;
        }
        WM_MOUSEMOVE => {
            let x = (lparam as i16) as f32 / scale;
            let y = ((lparam >> 16) as i16) as f32 / scale;
            WIN_RUNTIME.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut()
                    && let Some(rt) = guard.as_mut()
                {
                    rt.egui_events
                        .push(egui::Event::PointerMoved(egui::pos2(x, y)));
                    rt.repaint_settings();
                }
            });
            return 0;
        }
        WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONDOWN | WM_RBUTTONUP => {
            let x = (lparam as i16) as f32 / scale;
            let y = ((lparam >> 16) as i16) as f32 / scale;
            let primary = matches!(msg, WM_LBUTTONDOWN | WM_LBUTTONUP);
            let pressed = matches!(msg, WM_LBUTTONDOWN | WM_RBUTTONDOWN);
            WIN_RUNTIME.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut()
                    && let Some(rt) = guard.as_mut()
                {
                    rt.egui_events.push(egui::Event::PointerButton {
                        pos: egui::pos2(x, y),
                        button: if primary {
                            egui::PointerButton::Primary
                        } else {
                            egui::PointerButton::Secondary
                        },
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    });
                    rt.repaint_settings();
                }
            });
            return 0;
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam >> 16) as i16) as f32 / 120.0 * 32.0;
            WIN_RUNTIME.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut()
                    && let Some(rt) = guard.as_mut()
                {
                    rt.egui_events.push(egui::Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: egui::vec2(0.0, delta),
                        modifiers: egui::Modifiers::NONE,
                    });
                    rt.repaint_settings();
                }
            });
            return 0;
        }
        WM_KEYDOWN => {
            let key = windows_vk_to_logical(wparam as u32);
            WIN_RUNTIME.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut()
                    && let Some(rt) = guard.as_mut()
                {
                    if rt.settings_state.is_capturing() {
                        let acts = rt.settings_state.handle_captured_key(key, &mut rt.config);
                        rt.process_settings_actions(acts);
                        rt.repaint_settings();
                    } else if let Some(ekey) = logical_to_egui_key(key) {
                        rt.egui_events.push(egui::Event::Key {
                            key: ekey,
                            physical_key: None,
                            pressed: true,
                            repeat: false,
                            modifiers: egui::Modifiers::NONE,
                        });
                        rt.repaint_settings();
                    }
                }
            });
            return 0;
        }
        WM_CHAR => {
            if let Some(ch) = char::from_u32(wparam as u32)
                && !ch.is_control()
            {
                WIN_RUNTIME.with(|cell| {
                    if let Ok(mut guard) = cell.try_borrow_mut()
                        && let Some(rt) = guard.as_mut()
                        && !rt.settings_state.is_capturing()
                    {
                        rt.egui_events.push(egui::Event::Text(ch.to_string()));
                        rt.repaint_settings();
                    }
                });
            }
            return 0;
        }
        WM_TRAY_CALLBACK => {
            let event = (lparam as u32) & 0xFFFF;
            if event == WM_RBUTTONUP || event == WM_LBUTTONUP {
                show_tray_menu(hwnd);
            }
            return 0;
        }
        WM_COMMAND => match wparam & 0xFFFF {
            CMD_OPEN_SETTINGS => {
                WIN_RUNTIME.with(|cell| {
                    if let Ok(mut guard) = cell.try_borrow_mut()
                        && let Some(rt) = guard.as_mut()
                    {
                        rt.show_settings();
                    }
                });
                return 0;
            }
            CMD_QUIT => {
                // SAFETY: Terminates the Win32 message loop cleanly.
                unsafe {
                    PostQuitMessage(0);
                }
                return 0;
            }
            _ => {}
        },
        WM_DESTROY => {
            // SAFETY: Clean exit when window is destroyed.
            unsafe {
                PostQuitMessage(0);
            }
            return 0;
        }
        _ => {}
    }

    // SAFETY: Standard Win32 default handler.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

fn show_tray_menu(hwnd: HWND) {
    // SAFETY: Builds and displays a standard Win32 tray popup menu with Open settings and Quit.
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        let open_txt = wide("Open settings");
        let quit_txt = wide("Quit");
        AppendMenuW(menu, MF_STRING, CMD_OPEN_SETTINGS, open_txt.as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        AppendMenuW(menu, MF_STRING, CMD_QUIT, quit_txt.as_ptr());

        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        SetForegroundWindow(hwnd);
        TrackPopupMenu(
            menu,
            TPM_LEFTALIGN | TPM_BOTTOMALIGN,
            pt.x,
            pt.y,
            0,
            hwnd,
            null(),
        );
        DestroyMenu(menu);
    }
}

fn create_embedded_tray_hicon() -> HICON {
    let bytes = crate::icons::TRAY_ICON_PNG;
    // SAFETY: Vista+ Win32 CreateIconFromResourceEx directly accepts raw PNG bytes (dwVer = 0x00030000).
    unsafe {
        CreateIconFromResourceEx(
            bytes.as_ptr(),
            bytes.len() as u32,
            1,
            0x0003_0000,
            32,
            32,
            LR_DEFAULTCOLOR,
        )
    }
}

fn install_tray_icon(hwnd: HWND, icon: HICON) {
    // SAFETY: Registers a standard Shell_NotifyIconW tray entry.
    unsafe {
        let mut nid: NOTIFYICONDATAW = zeroed();
        nid.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = 1;
        nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        nid.uCallbackMessage = WM_TRAY_CALLBACK;
        nid.hIcon = icon;
        let tip = wide("Key to Mouse (K2M)");
        let copy_len = tip.len().min(nid.szTip.len());
        nid.szTip[..copy_len].copy_from_slice(&tip[..copy_len]);
        Shell_NotifyIconW(NIM_ADD, &nid);
    }
}

fn update_tray_tooltip(hwnd: HWND, icon: HICON, text: &str) {
    // SAFETY: Updates tooltip on our registered Shell_NotifyIconW entry.
    unsafe {
        let mut nid: NOTIFYICONDATAW = zeroed();
        nid.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = 1;
        nid.uFlags = NIF_TIP | NIF_ICON;
        nid.hIcon = icon;
        let tip = wide(text);
        let copy_len = tip.len().min(nid.szTip.len());
        nid.szTip[..copy_len].copy_from_slice(&tip[..copy_len]);
        Shell_NotifyIconW(NIM_MODIFY, &nid);
    }
}

fn remove_tray_icon(hwnd: HWND) {
    // SAFETY: Removes our Shell_NotifyIconW tray entry before exit.
    unsafe {
        let mut nid: NOTIFYICONDATAW = zeroed();
        nid.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = 1;
        Shell_NotifyIconW(NIM_DELETE, &nid);
    }
}

/// Runs the native Windows 11 application message loop.
pub fn run(config: Config, logger: AppLogger, options: LaunchOptions) -> Result<(), String> {
    logger.log(LogEvent::AppStarted {
        version: env!("CARGO_PKG_VERSION"),
        os: "windows",
        arch: std::env::consts::ARCH,
    });
    logger.log(LogEvent::BackendInitialized {
        backend: "windows_win32_preview",
    });

    // SAFETY: Standard Win32 window registration, creation, hook installation, and message loop.
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let hinstance = GetModuleHandleW(null());

        let ov_class_name = wide("K2MOverlayWindow");
        let ov_class = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(overlay_wnd_proc),
            hInstance: hinstance,
            lpszClassName: ov_class_name.as_ptr(),
            ..zeroed()
        };
        RegisterClassW(&ov_class);

        let set_class_name = wide("K2MSettingsWindow");
        let set_class = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(settings_wnd_proc),
            hInstance: hinstance,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: set_class_name.as_ptr(),
            ..zeroed()
        };
        RegisterClassW(&set_class);

        let ov_title = wide("K2M Overlay");
        let overlay_hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            ov_class_name.as_ptr(),
            ov_title.as_ptr(),
            WS_POPUP,
            0,
            0,
            100,
            100,
            null_mut(),
            null_mut(),
            hinstance,
            null(),
        );
        if overlay_hwnd.is_null() {
            return Err("Failed to create Windows overlay window".into());
        }

        let badge_title = wide("K2M Hover Indicator");
        let hover_badge_hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            ov_class_name.as_ptr(),
            badge_title.as_ptr(),
            WS_POPUP,
            0,
            0,
            100,
            32,
            null_mut(),
            null_mut(),
            hinstance,
            null(),
        );
        if hover_badge_hwnd.is_null() {
            return Err("Failed to create Windows hover indicator window".into());
        }

        let set_title = wide("Key to Mouse");
        let settings_hwnd = CreateWindowExW(
            0,
            set_class_name.as_ptr(),
            set_title.as_ptr(),
            WS_POPUP,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            SETTINGS_WIDTH_PTS as i32,
            SETTINGS_HEIGHT_PTS as i32,
            null_mut(),
            null_mut(),
            hinstance,
            null(),
        );
        if settings_hwnd.is_null() {
            return Err("Failed to create Windows Settings window".into());
        }

        // Enforce crisp square corners on Windows 11 DWM.
        let corner_pref: DWM_WINDOW_CORNER_PREFERENCE = DWMWCP_DONOTROUND;
        let _ = DwmSetWindowAttribute(
            settings_hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            (&corner_pref as *const DWM_WINDOW_CORNER_PREFERENCE).cast::<c_void>(),
            size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
        );

        let tray_icon = create_embedded_tray_hicon();
        install_tray_icon(settings_hwnd, tray_icon);

        let kb_hook: HHOOK =
            SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_hook_proc), hinstance, 0);
        let ms_hook: HHOOK = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook_proc), hinstance, 0);

        SetTimer(settings_hwnd, TICK_TIMER_ID, 16, None);

        let start_hidden = options.start_hidden_override.unwrap_or(config.start_hidden)
            && !options.open_settings_immediately;

        let egui_ctx = egui::Context::default();
        let mut settings_state = SettingsState::new(OsKind::Windows);
        if let Some((w, h, rgba)) = crate::icons::decode_app_icon_128() {
            settings_state.set_app_icon(&egui_ctx, w as usize, h as usize, &rgba);
        }

        let backend = WindowsBackend {
            overlay_hwnd,
            overlay_bgra: None,
            overlay_size: (0, 0),
            overlay_pos: (0, 0),
            overlay_visible: false,
            hover_badge_hwnd,
            hover_badge_visible: false,
            hover_badge_display: None,
            last_session: None,
            last_scale: 1.0,
            fade: None,
            tray_hwnd: settings_hwnd,
            tray_icon,
        };
        let capabilities = backend.capabilities();

        WIN_RUNTIME.with(|cell| {
            *cell.borrow_mut() = Some(WinRuntime {
                started_at: Instant::now(),
                last_tick: Instant::now(),
                config,
                logger,
                engine: InputEngine::new(),
                backend,
                settings_hwnd,
                settings_buf: None,
                settings_state,
                egui_ctx,
                egui_renderer: EguiSoftwareRenderer::new(),
                egui_events: Vec::new(),
                capabilities,
                settings_visible: false,
            });
            if !start_hidden && let Some(rt) = cell.borrow_mut().as_mut() {
                rt.show_settings();
            }
        });

        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        KillTimer(settings_hwnd, TICK_TIMER_ID);
        if !kb_hook.is_null() {
            UnhookWindowsHookEx(kb_hook);
        }
        if !ms_hook.is_null() {
            UnhookWindowsHookEx(ms_hook);
        }
        remove_tray_icon(settings_hwnd);
        if !tray_icon.is_null() {
            DestroyIcon(tray_icon);
        }
        WIN_RUNTIME.with(|cell| {
            *cell.borrow_mut() = None;
        });

        let _ = (
            PM_REMOVE,
            RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            },
            SWP_NOMOVE,
            SWP_NOSIZE,
        );
    }

    Ok(())
}

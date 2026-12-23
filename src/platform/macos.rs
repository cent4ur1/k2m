//! macOS backend: a CoreGraphics event tap for the global hotkey and keys,
//! synthesized mouse events for clicks/moves, and AppKit display/window glue.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::ffi::c_void;
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicPtr, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use core_foundation::base::{CFType, TCFType};
use core_foundation::boolean::CFBoolean;
use core_foundation::dictionary::CFDictionary;
use core_foundation::runloop::{CFRunLoop, kCFRunLoopCommonModes};
use core_foundation::string::CFString;
use core_foundation_sys::string::CFStringRef;
use core_graphics::display::CGDisplay;
use core_graphics::event::{
    CGEvent, CGEventFlags, CGEventTap, CGEventTapLocation, CGEventTapOptions, CGEventTapPlacement,
    CGEventType, CGMouseButton, CallbackResult, EventField, KeyCode,
};
use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};
use core_graphics::geometry::CGPoint;
use objc2_app_kit::{
    NSApplication, NSColor, NSScreen, NSScreenSaverWindowLevel, NSWindowCollectionBehavior,
};
use objc2_foundation::{MainThreadMarker, NSPoint, NSRect, NSSize};

use super::Shared;
use crate::action::Action;
use crate::config::Hotkey;
use crate::grid::{DisplayRect, overlay_layout, target_point};
use crate::input::{self, InputResult, Key};
use crate::state::{DisplayInfo, Feedback, LastAction, notify_after_unlock};

pub const BACKEND_SUPPORTED: bool = true;
pub const BACKEND_NAME: &str = "CoreGraphics event tap + synthesized HID events";

/// Title given to the overlay viewport so AppKit can find and configure it.
pub const OVERLAY_TITLE: &str = "K2M Overlay";

/// The mach port of the installed event tap, used to re-enable it after a
/// timeout. Set and cleared only by the input thread.
static TAP_PORT: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static OVERLAY_WAS_VISIBLE: AtomicBool = AtomicBool::new(false);

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> bool;
    fn AXIsProcessTrustedWithOptions(options: *const c_void) -> bool;
    static kAXTrustedCheckOptionPrompt: CFStringRef;
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGEventTapEnable(tap: *mut c_void, enable: bool);
}

// ---------------------------------------------------------------------------
// Permissions
// ---------------------------------------------------------------------------

/// True when this process (or the terminal that launched it) has been granted
/// Accessibility access.
pub fn accessibility_trusted() -> bool {
    // SAFETY: AXIsProcessTrusted takes no arguments and has no side effects.
    unsafe { AXIsProcessTrusted() }
}

/// Ask macOS to show the Accessibility permission prompt for this app.
pub fn request_accessibility_prompt() {
    // SAFETY: The dictionary contains one valid CFString key and CFBoolean value
    // and lives for the duration of the call.
    unsafe {
        let key = CFString::wrap_under_get_rule(kAXTrustedCheckOptionPrompt);
        let value = CFBoolean::true_value();
        let options: CFDictionary<CFType, CFType> =
            CFDictionary::from_CFType_pairs(&[(key.as_CFType(), value.as_CFType())]);
        let _ = AXIsProcessTrustedWithOptions(options.as_concrete_TypeRef() as *const c_void);
    }
}

/// Open System Settings → Privacy & Security → Accessibility.
pub fn open_accessibility_settings() {
    let url = "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility";
    if let Err(err) = std::process::Command::new("open").arg(url).spawn() {
        log::error!("Could not open System Settings: {err}");
    }
}

// ---------------------------------------------------------------------------
// Displays and pointer
// ---------------------------------------------------------------------------

/// Current pointer position in CoreGraphics global display coordinates
/// (origin at the top-left of the main display, Y down).
pub fn pointer_location() -> Option<(f64, f64)> {
    let source = CGEventSource::new(CGEventSourceStateID::CombinedSessionState).ok()?;
    let event = CGEvent::new(source).ok()?;
    let point = event.location();
    Some((point.x, point.y))
}

/// Snapshot all screens. AppKit screen coordinates have their origin at the
/// bottom-left of the main screen, so flip Y into CoreGraphics coordinates.
/// Must be called on the main thread.
pub fn refresh_displays() -> Vec<DisplayInfo> {
    let Some(mtm) = MainThreadMarker::new() else {
        return Vec::new();
    };
    let screens = NSScreen::screens(mtm);
    let mut all = Vec::with_capacity(screens.count());
    for index in 0..screens.count() {
        all.push(screens.objectAtIndex(index));
    }
    // AppKit's global coordinate space is anchored to the primary display,
    // which is the screen whose frame origin is (0, 0).
    let is_primary =
        |frame: objc2_foundation::NSRect| frame.origin.x == 0.0 && frame.origin.y == 0.0;
    let main_height = all
        .iter()
        .find(|screen| is_primary(screen.frame()))
        .map(|screen| screen.frame().size.height)
        .or_else(|| NSScreen::mainScreen(mtm).map(|screen| screen.frame().size.height))
        .unwrap_or(0.0);

    let mut displays = Vec::with_capacity(all.len());
    for (index, screen) in all.iter().enumerate() {
        let frame = screen.frame();
        let name = screen.localizedName().to_string();
        let lower = name.to_ascii_lowercase();
        displays.push(DisplayInfo {
            id: index as u32,
            is_builtin: lower.contains("built-in") || lower.contains("built in"),
            name,
            rect: DisplayRect::new(
                frame.origin.x,
                main_height - frame.origin.y - frame.size.height,
                frame.size.width,
                frame.size.height,
            ),
            scale: screen.backingScaleFactor(),
            is_main: is_primary(frame),
        });
    }
    displays
}

/// Height of the primary display in AppKit points; used to flip CoreGraphics
/// (top-left origin) rectangles back into AppKit (bottom-left origin) space.
fn primary_screen_height(mtm: MainThreadMarker) -> f64 {
    let screens = NSScreen::screens(mtm);
    for index in 0..screens.count() {
        let screen = screens.objectAtIndex(index);
        let frame = screen.frame();
        if frame.origin.x == 0.0 && frame.origin.y == 0.0 {
            return frame.size.height;
        }
    }
    NSScreen::mainScreen(mtm)
        .map(|screen| screen.frame().size.height)
        .unwrap_or(0.0)
}

/// Fallback used before the first display refresh, built from CoreGraphics only.
pub fn primary_display_info() -> DisplayInfo {
    let bounds = CGDisplay::main().bounds();
    DisplayInfo {
        id: 0,
        name: "Main display".to_owned(),
        rect: DisplayRect::new(
            bounds.origin.x,
            bounds.origin.y,
            bounds.size.width,
            bounds.size.height,
        ),
        scale: 1.0,
        is_main: true,
        is_builtin: false,
    }
}

// ---------------------------------------------------------------------------
// AppKit window glue
// ---------------------------------------------------------------------------

/// Raise the overlay window above normal windows, full-screen apps and Spaces,
/// while keeping it click-through and non-activating. Called on the main thread
/// once per frame after egui has updated the overlay viewport.
///
/// `target` is the display the overlay should cover, in CoreGraphics points.
/// The frame is applied through AppKit directly so the window always lands on
/// the right monitor at exactly 1 point per point, independent of how winit
/// scales positions on mixed-DPI setups.
pub fn configure_overlay_window(visible: bool, target: Option<DisplayRect>) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let app = NSApplication::sharedApplication(mtm);
    let windows = app.windows();
    for index in 0..windows.count() {
        let window = windows.objectAtIndex(index);
        if window.title().to_string() != OVERLAY_TITLE {
            continue;
        }

        // NSScreenSaverWindowLevel (1000) sits above normal and floating windows
        // and remains visible above most full-screen applications.
        window.setLevel(NSScreenSaverWindowLevel);
        window.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::FullScreenAuxiliary
                | NSWindowCollectionBehavior::Stationary
                | NSWindowCollectionBehavior::IgnoresCycle,
        );
        window.setIgnoresMouseEvents(true);
        window.setHidesOnDeactivate(false);
        window.setHasShadow(false);
        window.setOpaque(false);
        window.setBackgroundColor(Some(&NSColor::clearColor()));

        if visible {
            if let Some(rect) = target {
                let main_height = primary_screen_height(mtm);
                let frame = NSRect::new(
                    NSPoint::new(rect.x, main_height - rect.y - rect.height),
                    NSSize::new(rect.width, rect.height),
                );
                let current = window.frame();
                let differs = (current.origin.x - frame.origin.x).abs() > 0.5
                    || (current.origin.y - frame.origin.y).abs() > 0.5
                    || (current.size.width - frame.size.width).abs() > 0.5
                    || (current.size.height - frame.size.height).abs() > 0.5;
                if differs {
                    window.setFrame_display(frame, true);
                }
                let was_visible = OVERLAY_WAS_VISIBLE.swap(true, Ordering::SeqCst);
                if !was_visible {
                    let applied = window.frame();
                    log::info!(
                        "K2M overlay covering display at CG ({:.0}, {:.0}) {:.0} × {:.0}; window frame now ({:.0}, {:.0}) {:.0} × {:.0}",
                        rect.x,
                        rect.y,
                        rect.width,
                        rect.height,
                        applied.origin.x,
                        applied.origin.y,
                        applied.size.width,
                        applied.size.height
                    );
                }
            }
            window.orderFrontRegardless();
        } else {
            OVERLAY_WAS_VISIBLE.store(false, Ordering::SeqCst);
        }
        return;
    }
}

/// Bring the settings window to the front when launched from a terminal.
pub fn bring_app_to_front() {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let app = NSApplication::sharedApplication(mtm);
    #[allow(deprecated)]
    app.activateIgnoringOtherApps(true);
}

// ---------------------------------------------------------------------------
// Mouse actions
// ---------------------------------------------------------------------------

fn post_mouse(
    kind: CGEventType,
    point: CGPoint,
    button: CGMouseButton,
    click_state: i64,
    button_number: Option<i64>,
) -> Result<(), String> {
    let source = CGEventSource::new(CGEventSourceStateID::HIDSystemState)
        .map_err(|_| "Could not create a HID event source".to_owned())?;
    let event = CGEvent::new_mouse_event(source, kind, point, button)
        .map_err(|_| "Could not create a mouse event".to_owned())?;
    if click_state > 0 {
        event.set_integer_value_field(EventField::MOUSE_EVENT_CLICK_STATE, click_state);
    }
    if let Some(number) = button_number {
        event.set_integer_value_field(EventField::MOUSE_EVENT_BUTTON_NUMBER, number);
    }
    event.post(CGEventTapLocation::HID);
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn post_clicks(
    point: CGPoint,
    down: CGEventType,
    up: CGEventType,
    button: CGMouseButton,
    button_number: Option<i64>,
    count: i64,
) -> Result<(), String> {
    for index in 1..=count {
        post_mouse(down, point, button, index, button_number)?;
        // A short gap lets apps that inspect event timing see distinct presses;
        // the click-state field is what makes macOS treat them as multi-clicks.
        thread::sleep(Duration::from_millis(8));
        post_mouse(up, point, button, index, button_number)?;
        if index < count {
            thread::sleep(Duration::from_millis(14));
        }
    }
    Ok(())
}

/// Move the pointer to `(x, y)` in CoreGraphics global coordinates and perform
/// `action` there. Runs on the input thread, never on the UI thread.
pub fn perform_action(action: Action, x: f64, y: f64) -> Result<(), String> {
    let point = CGPoint { x, y };

    post_mouse(CGEventType::MouseMoved, point, CGMouseButton::Left, 0, None)?;
    thread::sleep(Duration::from_millis(6));

    match action {
        Action::MoveOnly => Ok(()),
        Action::LeftClick => post_clicks(
            point,
            CGEventType::LeftMouseDown,
            CGEventType::LeftMouseUp,
            CGMouseButton::Left,
            None,
            1,
        ),
        Action::RightClick => post_clicks(
            point,
            CGEventType::RightMouseDown,
            CGEventType::RightMouseUp,
            CGMouseButton::Right,
            None,
            1,
        ),
        Action::DoubleClick => post_clicks(
            point,
            CGEventType::LeftMouseDown,
            CGEventType::LeftMouseUp,
            CGMouseButton::Left,
            None,
            2,
        ),
        Action::TripleClick => post_clicks(
            point,
            CGEventType::LeftMouseDown,
            CGEventType::LeftMouseUp,
            CGMouseButton::Left,
            None,
            3,
        ),
        Action::MiddleClick => post_clicks(
            point,
            CGEventType::OtherMouseDown,
            CGEventType::OtherMouseUp,
            CGMouseButton::Center,
            Some(2),
            1,
        ),
        Action::Back => post_clicks(
            point,
            CGEventType::OtherMouseDown,
            CGEventType::OtherMouseUp,
            CGMouseButton::Center,
            Some(3),
            1,
        ),
        Action::Forward => post_clicks(
            point,
            CGEventType::OtherMouseDown,
            CGEventType::OtherMouseUp,
            CGMouseButton::Center,
            Some(4),
            1,
        ),
    }
}

// ---------------------------------------------------------------------------
// Input tap
// ---------------------------------------------------------------------------

struct LocalTapState {
    hotkey_down: Cell<bool>,
    /// Key codes whose key-down we swallowed and whose key-up we still owe a
    /// swallow for. Prevents a stray key-up (or auto-repeat) leaking into the
    /// app once the overlay closes.
    consumed_keys: RefCell<HashSet<u16>>,
}

impl LocalTapState {
    fn new() -> Self {
        Self {
            hotkey_down: Cell::new(false),
            consumed_keys: RefCell::new(HashSet::new()),
        }
    }
}

fn hotkey_keycode(hotkey: Hotkey) -> u16 {
    match hotkey {
        Hotkey::RightCommand => KeyCode::RIGHT_COMMAND,
        Hotkey::RightOption => KeyCode::RIGHT_OPTION,
        Hotkey::RightControl => KeyCode::RIGHT_CONTROL,
    }
}

fn hotkey_flag(hotkey: Hotkey) -> CGEventFlags {
    match hotkey {
        Hotkey::RightCommand => CGEventFlags::CGEventFlagCommand,
        Hotkey::RightOption => CGEventFlags::CGEventFlagAlternate,
        Hotkey::RightControl => CGEventFlags::CGEventFlagControl,
    }
}

fn map_key(keycode: u16) -> Option<Key> {
    Some(match keycode {
        KeyCode::ANSI_A => Key::Char('A'),
        KeyCode::ANSI_B => Key::Char('B'),
        KeyCode::ANSI_C => Key::Char('C'),
        KeyCode::ANSI_D => Key::Char('D'),
        KeyCode::ANSI_E => Key::Char('E'),
        KeyCode::ANSI_F => Key::Char('F'),
        KeyCode::ANSI_G => Key::Char('G'),
        KeyCode::ANSI_H => Key::Char('H'),
        KeyCode::ANSI_I => Key::Char('I'),
        KeyCode::ANSI_J => Key::Char('J'),
        KeyCode::ANSI_K => Key::Char('K'),
        KeyCode::ANSI_L => Key::Char('L'),
        KeyCode::ANSI_M => Key::Char('M'),
        KeyCode::ANSI_N => Key::Char('N'),
        KeyCode::ANSI_O => Key::Char('O'),
        KeyCode::ANSI_P => Key::Char('P'),
        KeyCode::ANSI_Q => Key::Char('Q'),
        KeyCode::ANSI_R => Key::Char('R'),
        KeyCode::ANSI_S => Key::Char('S'),
        KeyCode::ANSI_T => Key::Char('T'),
        KeyCode::ANSI_U => Key::Char('U'),
        KeyCode::ANSI_V => Key::Char('V'),
        KeyCode::ANSI_W => Key::Char('W'),
        KeyCode::ANSI_X => Key::Char('X'),
        KeyCode::ANSI_Y => Key::Char('Y'),
        KeyCode::ANSI_Z => Key::Char('Z'),
        KeyCode::ANSI_SEMICOLON => Key::Char(';'),
        KeyCode::ANSI_COMMA => Key::Char(','),
        KeyCode::ANSI_PERIOD => Key::Char('.'),
        KeyCode::ANSI_SLASH => Key::Char('/'),
        KeyCode::SPACE => Key::Space,
        KeyCode::RETURN | KeyCode::ANSI_KEYPAD_ENTER => Key::Enter,
        KeyCode::DELETE => Key::Backspace,
        KeyCode::ESCAPE => Key::Escape,
        _ => return None,
    })
}

fn on_event(
    shared: &Shared,
    local: &LocalTapState,
    event_type: CGEventType,
    event: &CGEvent,
) -> CallbackResult {
    match event_type {
        CGEventType::TapDisabledByTimeout | CGEventType::TapDisabledByUserInput => {
            log::warn!("K2M event tap was disabled by the system; re-enabling");
            if accessibility_trusted() {
                let port = TAP_PORT.load(Ordering::SeqCst);
                if !port.is_null() {
                    // SAFETY: `port` is the CFMachPort of our live tap while
                    // `install_tap` is blocked in CFRunLoop::run_current().
                    unsafe { CGEventTapEnable(port, true) };
                }
            }
            CallbackResult::Keep
        }
        CGEventType::FlagsChanged => {
            handle_flags_changed(shared, local, event);
            CallbackResult::Keep
        }
        CGEventType::KeyDown => handle_key_down(shared, local, event),
        CGEventType::KeyUp => handle_key_up(shared, local, event),
        _ => CallbackResult::Keep,
    }
}

fn handle_flags_changed(shared: &Shared, local: &LocalTapState, event: &CGEvent) {
    let keycode = event.get_integer_value_field(EventField::KEYBOARD_EVENT_KEYCODE) as u16;

    let (hotkey, enabled) = {
        let state = shared.lock().unwrap();
        (state.config.hotkey, state.config.enabled)
    };

    if keycode != hotkey_keycode(hotkey) {
        return;
    }

    let down = event.get_flags().contains(hotkey_flag(hotkey));
    let was_down = local.hotkey_down.get();

    if down && !was_down {
        local.hotkey_down.set(true);
        if enabled {
            toggle_overlay(shared);
        }
    } else if !down && was_down {
        local.hotkey_down.set(false);
    }
}

fn toggle_overlay(shared: &Shared) {
    let pointer = pointer_location();
    let ctx = {
        let mut state = shared.lock().unwrap();
        if state.overlay_is_open() {
            state.dismiss_overlay();
        } else {
            state.open_overlay_at(pointer, false);
        }
        state.repaint_ctx()
    };
    notify_after_unlock(ctx);
}

fn handle_key_down(shared: &Shared, local: &LocalTapState, event: &CGEvent) -> CallbackResult {
    let keycode = event.get_integer_value_field(EventField::KEYBOARD_EVENT_KEYCODE) as u16;
    let is_repeat = event.get_integer_value_field(EventField::KEYBOARD_EVENT_AUTOREPEAT) != 0;

    let overlay_open = shared.lock().unwrap().overlay_is_open();
    if !overlay_open {
        // Auto-repeat from a key whose press was swallowed while the overlay was
        // open must not leak into the newly focused app.
        if is_repeat && local.consumed_keys.borrow().contains(&keycode) {
            return CallbackResult::Drop;
        }
        return CallbackResult::Keep;
    }

    local.consumed_keys.borrow_mut().insert(keycode);

    // Holding a key should not skip through columns; ignore repeats while open.
    if is_repeat {
        return CallbackResult::Drop;
    }

    let Some(key) = map_key(keycode) else {
        return CallbackResult::Drop;
    };

    let mut to_run: Option<(Action, f64, f64, String, String)> = None;

    let ctx = {
        let mut state = shared.lock().unwrap();
        if !state.overlay_is_open() {
            return CallbackResult::Drop;
        }

        match input::press(&mut state.sequence, key) {
            InputResult::None => {}
            InputResult::Updated => {
                state.feedback = None;
            }
            InputResult::Rejected(message) => {
                state.feedback = Some(Feedback {
                    message,
                    created_at: Instant::now(),
                });
            }
            InputResult::Dismiss => {
                state.dismiss_overlay();
            }
            InputResult::Action(action) => {
                // An action key only maps to a physical target when the third
                // key has highlighted a subcell. Take the session before
                // reporting the final coordinate for that exact subcell.
                if let (Some(column), Some(row), Some((subcolumn, subrow))) = (
                    state.sequence.column,
                    state.sequence.row,
                    state.sequence.subcell,
                ) && let Some(session) = state.overlay.take()
                {
                    let layout = overlay_layout(
                        session.display.rect.width as f32,
                        session.display.rect.height as f32,
                    );
                    let (x, y) = target_point(
                        &session.display.rect,
                        &layout,
                        column,
                        row,
                        subcolumn,
                        subrow,
                    );
                    to_run = Some((
                        action,
                        x,
                        y,
                        state.sequence.selection_label(),
                        session.display.name.clone(),
                    ));
                }
                state.reset_input();
            }
        }

        state.repaint_ctx()
    };
    notify_after_unlock(ctx);

    if let Some((action, x, y, coordinate, display_name)) = to_run {
        match perform_action(action, x, y) {
            Ok(()) => {
                log::info!(
                    "K2M {} at ({x:.1}, {y:.1}) for coordinate {coordinate} on {display_name}",
                    action.label()
                );
                let ctx = {
                    let mut state = shared.lock().unwrap();
                    state.status.last_action = Some(LastAction {
                        action,
                        coordinate,
                        target: (x, y),
                        display_name,
                    });
                    state.repaint_ctx()
                };
                notify_after_unlock(ctx);
            }
            Err(err) => {
                log::error!("K2M could not perform {}: {err}", action.label());
            }
        }
    }

    CallbackResult::Drop
}

fn handle_key_up(shared: &Shared, local: &LocalTapState, event: &CGEvent) -> CallbackResult {
    let keycode = event.get_integer_value_field(EventField::KEYBOARD_EVENT_KEYCODE) as u16;
    let overlay_open = shared.lock().unwrap().overlay_is_open();

    if overlay_open {
        local.consumed_keys.borrow_mut().remove(&keycode);
        CallbackResult::Drop
    } else if local.consumed_keys.borrow_mut().remove(&keycode) {
        CallbackResult::Drop
    } else {
        CallbackResult::Keep
    }
}

fn install_tap(shared: Shared) -> Result<(), String> {
    let callback_shared = shared.clone();
    let local = LocalTapState::new();

    let tap = CGEventTap::new(
        CGEventTapLocation::Session,
        CGEventTapPlacement::HeadInsertEventTap,
        CGEventTapOptions::Default,
        vec![
            CGEventType::KeyDown,
            CGEventType::KeyUp,
            CGEventType::FlagsChanged,
        ],
        move |_proxy, event_type, event| on_event(&callback_shared, &local, event_type, event),
    )
    .map_err(|_| "Could not create the keyboard event tap".to_owned())?;

    let source = tap
        .mach_port()
        .create_runloop_source(0)
        .map_err(|_| "Could not create a run-loop source for the event tap".to_owned())?;

    // SAFETY: `source` is a valid run-loop source and the common-modes string
    // is an Apple-provided constant; both CF objects outlive run_current below.
    unsafe {
        CFRunLoop::get_current().add_source(&source, kCFRunLoopCommonModes);
    }

    TAP_PORT.store(
        tap.mach_port().as_concrete_TypeRef() as *mut c_void,
        Ordering::SeqCst,
    );
    tap.enable();

    log::info!("K2M keyboard event tap installed");

    let ctx = {
        let mut state = shared.lock().unwrap();
        state.status.accessibility = true;
        state.status.tap_installed = true;
        state.status.tap_error = None;
        state.repaint_ctx()
    };
    notify_after_unlock(ctx);

    CFRunLoop::run_current();

    TAP_PORT.store(ptr::null_mut(), Ordering::SeqCst);
    Ok(())
}

fn input_thread(shared: Shared) {
    loop {
        if !accessibility_trusted() {
            thread::sleep(Duration::from_millis(250));
            continue;
        }

        if let Err(err) = install_tap(shared.clone()) {
            log::warn!("{err}; retrying");
            let ctx = {
                let mut state = shared.lock().unwrap();
                state.status.tap_installed = false;
                state.status.tap_error = Some(err);
                state.repaint_ctx()
            };
            notify_after_unlock(ctx);
            thread::sleep(Duration::from_millis(600));
        }
    }
}

fn permission_thread(shared: Shared) {
    loop {
        let trusted = accessibility_trusted();
        let ctx = {
            let mut state = shared.lock().unwrap();
            let changed = state.status.accessibility != trusted;
            state.status.accessibility = trusted;
            if !trusted {
                state.status.tap_installed = false;
            }
            if changed { state.repaint_ctx() } else { None }
        };
        if ctx.is_some() {
            notify_after_unlock(ctx);
        }
        thread::sleep(Duration::from_millis(700));
    }
}

/// Start the permission watcher and the global input thread.
pub fn start(shared: Shared) {
    if let Err(err) = thread::Builder::new().name("k2m-input".to_owned()).spawn({
        let shared = shared.clone();
        move || input_thread(shared)
    }) {
        log::error!("Could not start K2M input thread: {err}");
    }
    if let Err(err) = thread::Builder::new()
        .name("k2m-permissions".to_owned())
        .spawn(move || permission_thread(shared))
    {
        log::error!("Could not start K2M permission thread: {err}");
    }
}

/// Expose the backend name to the settings diagnostics page.
pub fn backend_name() -> &'static str {
    BACKEND_NAME
}

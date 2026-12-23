//! macOS backend: a CoreGraphics event tap for the global hotkey and keys,
//! synthesized mouse events for clicks/moves, and AppKit display/window glue.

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
    CGEvent, CGEventTap, CGEventTapLocation, CGEventTapOptions, CGEventTapPlacement, CGEventType,
    CGMouseButton, CallbackResult, EventField,
};
use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};
use core_graphics::geometry::CGPoint;
use objc2_app_kit::{
    NSApplication, NSColor, NSScreen, NSScreenSaverWindowLevel, NSWindowCollectionBehavior,
};
use objc2_foundation::{MainThreadMarker, NSPoint, NSRect, NSSize};

use super::Shared;
use crate::action::Action;
use crate::grid::{DisplayRect, overlay_layout, target_point};
use crate::state::{DisplayInfo, Feedback, LastAction, notify_after_unlock};

pub const BACKEND_SUPPORTED: bool = true;
pub const BACKEND_NAME: &str = "CoreGraphics event tap + synthesized HID events";

/// Title given to the overlay viewport so AppKit can find and configure it.
pub const OVERLAY_TITLE: &str = "K2M Overlay";

static OVERLAY_WAS_VISIBLE: AtomicBool = AtomicBool::new(false);

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> bool;
    fn AXIsProcessTrustedWithOptions(options: *const c_void) -> bool;
    static kAXTrustedCheckOptionPrompt: CFStringRef;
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
pub fn configure_overlay_window(visible: bool, target: Option<DisplayRect>, alpha: f32) {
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
            // AppKit applies the entrance envelope to this complete egui
            // surface. Painted backdrop opacity is separate from window alpha.
            let alpha = if alpha.is_finite() {
                alpha.clamp(0.0, 1.0)
            } else {
                1.0
            };
            window.setAlphaValue(f64::from(alpha));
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
            // Do not let a new session inherit a partially faded, unmapped
            // window. Its next visible frame installs the session's envelope.
            window.setAlphaValue(1.0);
            // `with_visible(false)` does not hide an already mapped winit
            // window; explicitly remove it from the window server.
            window.orderOut(None);
        }
        return;
    }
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
    event.set_integer_value_field(
        EventField::EVENT_SOURCE_USER_DATA,
        super::macos_input::SYNTHETIC_EVENT_USER_DATA,
    );
    event.set_integer_value_field(
        EventField::EVENT_SOURCE_UNIX_PROCESS_ID,
        std::process::id() as i64,
    );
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
    // Called inside the posting gate held for the whole gesture. In particular,
    // the gaps are not safe windows in which revocation can interleave a hover
    // move or cancel a press before its matching release.
    for index in 1..=count {
        post_mouse(down, point, button, index, button_number)?;
        // A short gap lets apps that inspect event timing see distinct presses;
        // the click-state field is what makes macOS treat them as multi-clicks.
        thread::sleep(Duration::from_millis(8));
        if let Err(error) = post_mouse(up, point, button, index, button_number) {
            // The down event may already be in the HID stream and cannot be
            // recalled. Attempt its matching release while the gate is held;
            // CGEvent::post has no delivery acknowledgement, so report cleanup
            // as best effort rather than claiming the button was restored.
            let cleanup = post_mouse(up, point, button, index, button_number);
            return match cleanup {
                Ok(()) => Err(format!("{error}; attempted matching release")),
                Err(cleanup_error) => Err(format!(
                    "{error}; matching release also failed: {cleanup_error}"
                )),
            };
        }
        if index < count {
            thread::sleep(Duration::from_millis(14));
        }
    }
    Ok(())
}

struct ActionGuard {
    epoch: u64,
}

impl ActionGuard {
    fn run(&self, post: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
        // Keep the revision stable across the posting call without taking
        // SharedState. Revocation serializes on this gate too, so it cannot
        // slip between validation and an already-stale move or click entering
        // the HID stream. This does not recall events already posted.
        run_epoch_guarded(
            crate::state::action_post_gate(),
            crate::state::postable_input_epoch,
            self.epoch,
            post,
        )
    }
}

fn run_epoch_guarded<T>(
    _posting: std::sync::MutexGuard<'_, ()>,
    current_epoch: impl FnOnce() -> u64,
    wanted_epoch: u64,
    post: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    if current_epoch() != wanted_epoch {
        return Err("Pointer action cancelled before native posting".to_owned());
    }
    post()
}

fn post_guarded(
    guard: &Option<ActionGuard>,
    kind: CGEventType,
    point: CGPoint,
    button: CGMouseButton,
    click_state: i64,
    button_number: Option<i64>,
) -> Result<(), String> {
    let post = || post_mouse(kind, point, button, click_state, button_number);
    match guard {
        Some(guard) => guard.run(post),
        None => post(),
    }
}

#[cfg(target_os = "macos")]
pub(super) fn post_hover_for_epoch(x: f64, y: f64, epoch: u64) -> Result<(), String> {
    post_guarded(
        &Some(ActionGuard { epoch }),
        CGEventType::MouseMoved,
        CGPoint::new(x, y),
        CGMouseButton::Left,
        0,
        None,
    )
}

/// Move the pointer to `(x, y)` in CoreGraphics global coordinates and perform
/// `action` there. Runs on the bounded action worker, never on the UI thread.
fn execute_action(
    action: Action,
    x: f64,
    y: f64,
    guard: &Option<ActionGuard>,
) -> Result<(), String> {
    match guard {
        Some(guard) => guard.run(|| execute_action_unguarded(action, x, y)),
        None => execute_action_unguarded(action, x, y),
    }
}

/// Caller owns the posting gate for the entire move and click sequence when
/// this action is guarded. The sleeps intentionally happen under that gate:
/// revocation waits for at most the bounded gesture instead of being able to
/// interleave a hover move mid-click or an attempted release under a newer
/// input epoch. Posting still gives no acknowledgement that the OS delivered,
/// or that the target button ever released.
fn execute_action_unguarded(action: Action, x: f64, y: f64) -> Result<(), String> {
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

struct PostedAction {
    action: Action,
    x: f64,
    y: f64,
    guard: Option<ActionGuard>,
}

struct ActionWorker {
    sender: std::sync::mpsc::SyncSender<PostedAction>,
    stopping: std::sync::Arc<AtomicBool>,
    handle: thread::JoinHandle<()>,
}

static ACTION_WORKER: std::sync::Mutex<Option<ActionWorker>> = std::sync::Mutex::new(None);

/// Queue a click without sleeping on the event-tap run loop. `guard` ties the
/// queued work to the input epoch that resolved its target. On the worker the
/// epoch is checked once before acquiring the posting gate and holding it for
/// the entire move/click attempt (including the bounded inter-event gaps).
pub(crate) fn perform_action_for_epoch(
    action: Action,
    x: f64,
    y: f64,
    epoch: u64,
) -> Result<(), String> {
    perform_queued_action(action, x, y, Some(ActionGuard { epoch }))
}

fn perform_queued_action(
    action: Action,
    x: f64,
    y: f64,
    guard: Option<ActionGuard>,
) -> Result<(), String> {
    if !x.is_finite() || !y.is_finite() {
        return Err("Refusing a non-finite pointer target".to_owned());
    }
    let mut slot = ACTION_WORKER
        .lock()
        .map_err(|_| "Action worker lock poisoned".to_owned())?;
    if slot.is_none() {
        let (sender, receiver) = std::sync::mpsc::sync_channel::<PostedAction>(16);
        let stopping = std::sync::Arc::new(AtomicBool::new(false));
        let stop = stopping.clone();
        let handle = thread::Builder::new()
            .name("k2m-actions".to_owned())
            .spawn(move || {
                while let Ok(job) = receiver.recv() {
                    if stop.load(Ordering::Acquire) {
                        break;
                    }
                    if let Err(error) = execute_action(job.action, job.x, job.y, &job.guard) {
                        log::error!("K2M could not post pointer action: {error}");
                    }
                }
            })
            .map_err(|error| format!("Could not start action worker: {error}"))?;
        *slot = Some(ActionWorker {
            sender,
            stopping,
            handle,
        });
    }
    let worker = slot
        .as_ref()
        .ok_or_else(|| "Action worker is unavailable".to_owned())?;
    worker
        .sender
        .try_send(PostedAction {
            action,
            x,
            y,
            guard,
        })
        .map_err(|_| "Pointer action queue is busy or unavailable".to_owned())
}

// ---------------------------------------------------------------------------
// Input tap
// ---------------------------------------------------------------------------

include!("macos_runtime.rs");

/// Expose the backend name to the settings diagnostics page.
pub fn backend_name() -> &'static str {
    BACKEND_NAME
}

#[cfg(test)]
mod posting_guard_tests {
    use super::run_epoch_guarded;
    use std::sync::{Arc, Mutex, mpsc};
    use std::thread;
    use std::time::Duration;

    #[test]
    fn revoked_attempt_never_enters_native_posting() {
        let gate = Mutex::new(());
        let result = run_epoch_guarded(
            gate.lock().unwrap(),
            || 8,
            7,
            || -> Result<(), String> {
                panic!("a cancelled attempt must not post");
            },
        );
        assert_eq!(
            result.unwrap_err(),
            "Pointer action cancelled before native posting"
        );
    }

    #[test]
    fn revocation_waits_for_the_whole_attempt_including_its_release() {
        // A deterministic stand-in for one move/down/gap/up attempt. The
        // boundary is the same helper ActionGuard uses; no native event is
        // constructed or posted here.
        let gate = Arc::new(Mutex::new(()));
        let epoch = Arc::new(std::sync::atomic::AtomicU64::new(7));
        let events = Arc::new(Mutex::new(Vec::new()));
        let (entered, waiting_for_release) = mpsc::channel();
        let (release_request, release_received) = mpsc::channel();
        let (cleanup_finished, await_cleanup) = mpsc::channel();
        let attempt = {
            let gate = gate.clone();
            let epoch = epoch.clone();
            let events = events.clone();
            thread::spawn(move || {
                run_epoch_guarded(
                    gate.lock().unwrap_or_else(|poisoned| poisoned.into_inner()),
                    || epoch.load(std::sync::atomic::Ordering::Acquire),
                    7,
                    || -> Result<(), String> {
                        for stage in ["move", "down"] {
                            events.lock().unwrap().push(stage);
                        }
                        entered.send(()).unwrap();
                        release_received
                            .recv_timeout(Duration::from_secs(2))
                            .unwrap();
                        events.lock().unwrap().push("cleanup/up");
                        cleanup_finished.send(()).unwrap();
                        Ok(())
                    },
                )
            })
        };
        waiting_for_release
            .recv_timeout(Duration::from_secs(2))
            .unwrap();
        let revoke = {
            let gate = gate.clone();
            let epoch = epoch.clone();
            let events = events.clone();
            thread::spawn(move || {
                let _revoking = gate.lock().unwrap();
                epoch.fetch_add(1, std::sync::atomic::Ordering::Release);
                events.lock().unwrap().push("revoke");
            })
        };
        // The revoker is trying to acquire the same gate. It cannot publish a
        // newer epoch or interleave a movement until the release has returned.
        assert_eq!(
            await_cleanup.recv_timeout(Duration::from_millis(40)),
            Err(mpsc::RecvTimeoutError::Timeout)
        );
        assert_eq!(*events.lock().unwrap(), vec!["move", "down"]);
        release_request.send(()).unwrap();
        attempt.join().unwrap().unwrap();
        revoke.join().unwrap();
        assert_eq!(
            *events.lock().unwrap(),
            vec!["move", "down", "cleanup/up", "revoke"]
        );
        assert_eq!(epoch.load(std::sync::atomic::Ordering::Acquire), 8);
    }
}

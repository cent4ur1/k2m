//! Native macOS menu-bar item for reopening settings and quitting Keyboard to Mouse.
//!
//! The status item and its Objective-C action target are retained for the life
//! of the process. AppKit objects must stay on the main thread, so they live in
//! a main-thread `thread_local!` rather than in a global `Mutex`.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject};
use objc2::{AnyThread, DefinedClass, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSMenu, NSMenuItem, NSStatusBar, NSStatusItem,
    NSVariableStatusItemLength,
};
use objc2_foundation::{MainThreadMarker, NSString};

/// The UI polls this flag each frame and foregrounds the settings window when
/// it is set. `swap` makes a request visible to exactly one consumer.
static OPEN_SETTINGS_REQUEST: AtomicBool = AtomicBool::new(false);
static QUIT_REQUEST: AtomicBool = AtomicBool::new(false);

const STATUS_ITEM_TITLE: &str = "Keyboard to Mouse";
const OPEN_SETTINGS_TITLE: &str = "Open settings";
const QUIT_TITLE: &str = "Quit";

#[derive(Clone)]
struct TrayActionIvars {
    ctx: egui::Context,
}

// AppKit menu items do not retain their action target. TRAY_STATE keeps this
// object alive, while the target keeps its own cloned context so that an action
// never needs to borrow the tray state.
define_class!(
    #[unsafe(super(NSObject))]
    #[ivars = TrayActionIvars]
    struct TrayActionTarget;

    impl TrayActionTarget {
        #[unsafe(method(openSettings:))]
        fn __open_settings(&self, _sender: *mut AnyObject) {
            OPEN_SETTINGS_REQUEST.store(true, Ordering::Release);
            self.ivars().ctx.request_repaint();
            activate_application();
        }

        #[unsafe(method(quit:))]
        fn __quit(&self, _sender: *mut AnyObject) {
            if MainThreadMarker::new().is_none() {
                log::error!("Keyboard to Mouse tray Quit was invoked off the main thread");
                return;
            }
            // AppKit exits through the same UI path as the window close action,
            // where accepted preferences can be flushed before stopping workers.
            QUIT_REQUEST.store(true, Ordering::Release);
            self.ivars().ctx.request_repaint();
        }
    }
);

impl TrayActionTarget {
    fn new(ctx: egui::Context) -> Retained<Self> {
        let this = Self::alloc().set_ivars(TrayActionIvars { ctx });
        // SAFETY: TrayActionTarget inherits NSObject and has no custom -init
        // requirements; NSObject's init is the designated initializer.
        unsafe { msg_send![super(this), init] }
    }
}

struct TrayState {
    _status_item: Retained<NSStatusItem>,
    _menu: Retained<NSMenu>,
    _open_settings_item: Retained<NSMenuItem>,
    _quit_item: Retained<NSMenuItem>,
    _target: Retained<TrayActionTarget>,
}

thread_local! {
    static TRAY_STATE: RefCell<Option<TrayState>> = const { RefCell::new(None) };
}

#[allow(deprecated)]
fn activate_application() {
    if let Some(mtm) = MainThreadMarker::new() {
        let app = NSApplication::sharedApplication(mtm);
        app.activateIgnoringOtherApps(true);
    } else {
        log::error!("Keyboard to Mouse tray Open settings was invoked off the main thread");
    }
}

/// Turn Keyboard to Mouse into a menu-bar accessory before eframe creates windows.
///
/// This must be called on the main thread. An accessory application can own
/// windows but has no Dock icon or application menu of its own.
pub fn prepare_native_application() {
    let Some(mtm) = MainThreadMarker::new() else {
        log::error!("Keyboard to Mouse must set its activation policy on the main thread");
        return;
    };
    let app = NSApplication::sharedApplication(mtm);
    if !app.setActivationPolicy(NSApplicationActivationPolicy::Accessory) {
        log::warn!("Keyboard to Mouse could not switch macOS to accessory activation policy");
    }
}

/// Return whether the tray requested that settings be shown since the last
/// call. The result is consumed atomically.
pub fn take_open_settings_request() -> bool {
    OPEN_SETTINGS_REQUEST.swap(false, Ordering::AcqRel)
}

pub fn take_quit_request() -> bool {
    QUIT_REQUEST.swap(false, Ordering::AcqRel)
}

/// Install the Keyboard to Mouse status item. Call on the main thread after eframe has created
/// its context. Repeated calls keep the original item instead of adding another.
pub fn install_tray(ctx: egui::Context) {
    let Some(mtm) = MainThreadMarker::new() else {
        log::error!("Keyboard to Mouse can only install its status item on the main thread");
        return;
    };

    TRAY_STATE.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot.is_some() {
            return;
        }

        let status_bar = NSStatusBar::systemStatusBar();
        let status_item = status_bar.statusItemWithLength(NSVariableStatusItemLength);
        let Some(button) = status_item.button(mtm) else {
            log::error!("Keyboard to Mouse could not create the status item button");
            return;
        };
        button.setTitle(&NSString::from_str(STATUS_ITEM_TITLE));
        button.sizeToFit();

        let target = TrayActionTarget::new(ctx);

        // SAFETY: The menu and both items are main-thread-only AppKit objects.
        // The selectors are implemented by TrayActionTarget above, and the
        // target is retained in TRAY_STATE for at least as long as the menu.
        unsafe {
            let menu =
                NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str(STATUS_ITEM_TITLE));
            menu.setAutoenablesItems(false);

            let open_settings_item = NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(mtm),
                &NSString::from_str(OPEN_SETTINGS_TITLE),
                Some(objc2::sel!(openSettings:)),
                &NSString::from_str(""),
            );
            open_settings_item.setTarget(Some(target.as_ref()));

            let quit_item = NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(mtm),
                &NSString::from_str(QUIT_TITLE),
                Some(objc2::sel!(quit:)),
                &NSString::from_str(""),
            );
            quit_item.setTarget(Some(target.as_ref()));

            menu.addItem(&open_settings_item);
            menu.addItem(&quit_item);
            status_item.setMenu(Some(&menu));

            *slot = Some(TrayState {
                _status_item: status_item,
                _menu: menu,
                _open_settings_item: open_settings_item,
                _quit_item: quit_item,
                _target: target,
            });
        }
    });
}

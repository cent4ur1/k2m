//! macOS AppKit windows:
//! - Non-activating borderless `NSPanel` for the translucent click-through overlay (never switches workspaces).
//! - Genuine macOS `NSWindow` (`AXStandardWindow`) for Settings so AeroSpace manages it properly on its workspace.
//! - `NSStatusItem` menu bar tray ("Open settings" and "Quit").

use std::cell::RefCell;
use std::rc::Rc;

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{
    AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send, sel,
};
use objc2_app_kit::{
    NSApplication, NSBackingStoreType, NSBitmapImageRep, NSColor, NSEvent, NSEventModifierFlags,
    NSGraphicsContext, NSImage, NSMenu, NSMenuItem, NSPanel, NSSquareStatusItemLength, NSStatusBar,
    NSStatusItem, NSView, NSWindow, NSWindowCollectionBehavior, NSWindowDelegate,
    NSWindowStyleMask, NSWindowTitleVisibility,
};
use objc2_core_foundation::{CFData, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{
    CGBitmapInfo, CGColorRenderingIntent, CGColorSpace, CGContext, CGDataProvider, CGImage,
    CGImageAlphaInfo,
};
use objc2_foundation::{
    NSNotification, NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString,
};

use crate::core::keys::LogicalKey;
use crate::platform::macos::keymap::logical_key_from_keycode;
use crate::render::canvas::RgbaBuffer;

/// Window level above the macOS menu bar, Dock, and fullscreen spaces (`NSScreenSaverWindowLevel`).
const OVERLAY_WINDOW_LEVEL: isize = 1000;

/// Events delivered from the Settings AppKit view/window back into the macOS runtime controller.
#[derive(Debug, Clone)]
pub enum SettingsViewEvent {
    PointerMoved {
        x: f32,
        y: f32,
    },
    PointerButton {
        x: f32,
        y: f32,
        primary: bool,
        pressed: bool,
    },
    Scroll {
        dx: f32,
        dy: f32,
    },
    KeyDown {
        key: LogicalKey,
        text: Option<String>,
        command: bool,
    },
    WindowResized,
    WindowCloseRequested,
    QuitRequested,
    DragRequested,
}

pub type SettingsEventCallback = Rc<RefCell<Box<dyn FnMut(SettingsViewEvent)>>>;

// ---------------------------------------------------------------------------
// Non-activating Overlay NSPanel (never takes focus, never switches workspaces)
// ---------------------------------------------------------------------------

define_class!(
    #[unsafe(super(NSPanel))]
    #[thread_kind = MainThreadOnly]
    #[name = "K2MOverlayPanel"]
    pub struct OverlayPanel;

    impl OverlayPanel {
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_become_key_window(&self) -> bool {
            false
        }

        #[unsafe(method(canBecomeMainWindow))]
        fn can_become_main_window(&self) -> bool {
            false
        }
    }
);

impl OverlayPanel {
    pub fn new(mtm: MainThreadMarker, frame: NSRect) -> Retained<Self> {
        let style = NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel;
        let alloc = mtm.alloc::<Self>();
        // SAFETY: initWithContentRect:styleMask:backing:defer: is NSPanel's designated initializer.
        let panel: Retained<Self> = unsafe {
            msg_send![
                alloc,
                initWithContentRect: frame,
                styleMask: style,
                backing: NSBackingStoreType::Buffered,
                defer: false
            ]
        };
        panel.setLevel(OVERLAY_WINDOW_LEVEL);
        panel.setOpaque(false);
        panel.setBackgroundColor(Some(&NSColor::clearColor()));
        panel.setHasShadow(false);
        panel.setIgnoresMouseEvents(true);
        panel.setHidesOnDeactivate(false);
        // SAFETY: Retaining ownership via Retained<Self> requires disabling auto-release on close.
        unsafe {
            panel.setReleasedWhenClosed(false);
        }
        panel.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::FullScreenAuxiliary
                | NSWindowCollectionBehavior::Stationary
                | NSWindowCollectionBehavior::IgnoresCycle,
        );
        panel
    }
}

// ---------------------------------------------------------------------------
// Genuine macOS NSWindow for Settings (AXStandardWindow -> managed by AeroSpace)
// ---------------------------------------------------------------------------

pub struct SettingsDelegateIvars {
    callback: SettingsEventCallback,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "K2MSettingsWindowDelegate"]
    #[ivars = SettingsDelegateIvars]
    pub struct SettingsWindowDelegate;

    unsafe impl NSObjectProtocol for SettingsWindowDelegate {}

    unsafe impl NSWindowDelegate for SettingsWindowDelegate {
        #[unsafe(method(windowShouldClose:))]
        fn window_should_close(&self, _sender: &NSWindow) -> bool {
            if let Ok(mut cb) = self.ivars().callback.try_borrow_mut() {
                cb(SettingsViewEvent::WindowCloseRequested);
            }
            // Hide to menu bar instead of destroying the window.
            false
        }

        #[unsafe(method(windowDidResize:))]
        fn window_did_resize(&self, _notification: &NSNotification) {
            if let Ok(mut cb) = self.ivars().callback.try_borrow_mut() {
                cb(SettingsViewEvent::WindowResized);
            }
        }
    }
);

impl SettingsWindowDelegate {
    pub fn new(mtm: MainThreadMarker, callback: SettingsEventCallback) -> Retained<Self> {
        let this = mtm
            .alloc::<Self>()
            .set_ivars(SettingsDelegateIvars { callback });
        // SAFETY: NSObject init.
        unsafe { msg_send![super(this), init] }
    }
}

/// Creates a genuine `NSWindow` (`AXStandardWindow`) so AeroSpace keeps Settings pinned to the
/// workspace where it was opened and tiles/hides it properly when switching workspaces.
pub fn create_settings_window(
    mtm: MainThreadMarker,
    frame: NSRect,
    delegate: &SettingsWindowDelegate,
) -> Retained<NSWindow> {
    let style = NSWindowStyleMask::Titled
        | NSWindowStyleMask::Closable
        | NSWindowStyleMask::Miniaturizable
        | NSWindowStyleMask::Resizable
        | NSWindowStyleMask::FullSizeContentView;
    let alloc = mtm.alloc::<NSWindow>();
    // SAFETY: initWithContentRect:styleMask:backing:defer: is NSWindow's designated initializer.
    let window: Retained<NSWindow> = unsafe {
        msg_send![
            alloc,
            initWithContentRect: frame,
            styleMask: style,
            backing: NSBackingStoreType::Buffered,
            defer: false
        ]
    };
    window.setTitle(&NSString::from_str("Key to Mouse"));
    window.setTitlebarAppearsTransparent(true);
    window.setTitleVisibility(NSWindowTitleVisibility::Hidden);
    window.setMinSize(NSSize::new(720.0, 580.0));
    window.setOpaque(true);
    window.setHasShadow(true);
    window.setAcceptsMouseMovedEvents(true);
    window.setCollectionBehavior(NSWindowCollectionBehavior::Default);
    // SAFETY: Retaining ownership via Retained<NSWindow> requires disabling auto-release on close.
    unsafe {
        window.setReleasedWhenClosed(false);
    }
    let proto: &ProtocolObject<dyn NSWindowDelegate> = ProtocolObject::from_ref(delegate);
    window.setDelegate(Some(proto));
    window
}

// ---------------------------------------------------------------------------
// Overlay RGBA View
// ---------------------------------------------------------------------------

pub struct RgbaViewIvars {
    buffer: RefCell<Option<RgbaBuffer>>,
}

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "K2MRgbaView"]
    #[ivars = RgbaViewIvars]
    pub struct RgbaView;

    impl RgbaView {
        #[unsafe(method(isOpaque))]
        fn is_opaque(&self) -> bool {
            false
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty_rect: NSRect) {
            if let Some(buf) = self.ivars().buffer.borrow().as_ref() {
                draw_rgba_buffer(self.bounds(), buf);
            }
        }
    }
);

impl RgbaView {
    pub fn new(mtm: MainThreadMarker, frame: NSRect) -> Retained<Self> {
        let this = mtm.alloc::<Self>().set_ivars(RgbaViewIvars {
            buffer: RefCell::new(None),
        });
        // SAFETY: initWithFrame: is NSView's designated initializer.
        unsafe { msg_send![super(this), initWithFrame: frame] }
    }

    pub fn set_buffer(&self, buffer: RgbaBuffer) {
        *self.ivars().buffer.borrow_mut() = Some(buffer);
        self.setNeedsDisplay(true);
    }
}

// ---------------------------------------------------------------------------
// Interactive Settings RGBA View (egui software rasterized)
// ---------------------------------------------------------------------------

pub struct SettingsViewIvars {
    buffer: RefCell<Option<RgbaBuffer>>,
    callback: SettingsEventCallback,
    last_mouse_down_event: RefCell<Option<Retained<NSEvent>>>,
}

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "K2MSettingsView"]
    #[ivars = SettingsViewIvars]
    pub struct SettingsView;

    impl SettingsView {
        #[unsafe(method(isOpaque))]
        fn is_opaque(&self) -> bool {
            true
        }

        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            true
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty_rect: NSRect) {
            if let Some(buf) = self.ivars().buffer.borrow().as_ref() {
                draw_rgba_buffer(self.bounds(), buf);
            }
        }

        #[unsafe(method(mouseMoved:))]
        fn mouse_moved(&self, event: &NSEvent) {
            let (x, y) = self.event_pos_top_left(event);
            self.emit(SettingsViewEvent::PointerMoved { x, y });
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &NSEvent) {
            let (x, y) = self.event_pos_top_left(event);
            self.emit(SettingsViewEvent::PointerMoved { x, y });
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            *self.ivars().last_mouse_down_event.borrow_mut() = Some(event.retain());
            let (x, y) = self.event_pos_top_left(event);
            self.emit(SettingsViewEvent::PointerButton {
                x,
                y,
                primary: true,
                pressed: true,
            });
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, event: &NSEvent) {
            let (x, y) = self.event_pos_top_left(event);
            self.emit(SettingsViewEvent::PointerButton {
                x,
                y,
                primary: true,
                pressed: false,
            });
        }

        #[unsafe(method(rightMouseDown:))]
        fn right_mouse_down(&self, event: &NSEvent) {
            let (x, y) = self.event_pos_top_left(event);
            self.emit(SettingsViewEvent::PointerButton {
                x,
                y,
                primary: false,
                pressed: true,
            });
        }

        #[unsafe(method(rightMouseUp:))]
        fn right_mouse_up(&self, event: &NSEvent) {
            let (x, y) = self.event_pos_top_left(event);
            self.emit(SettingsViewEvent::PointerButton {
                x,
                y,
                primary: false,
                pressed: false,
            });
        }

        #[unsafe(method(scrollWheel:))]
        fn scroll_wheel(&self, event: &NSEvent) {
            let dx = event.scrollingDeltaX() as f32;
            let dy = event.scrollingDeltaY() as f32;
            self.emit(SettingsViewEvent::Scroll { dx, dy });
        }

        #[unsafe(method(performKeyEquivalent:))]
        fn perform_key_equivalent(&self, event: &NSEvent) -> bool {
            let flags = event.modifierFlags();
            if flags.contains(NSEventModifierFlags::Command) {
                let key = logical_key_from_keycode(event.keyCode());
                if key == LogicalKey::Q {
                    self.emit(SettingsViewEvent::QuitRequested);
                    true
                } else if key == LogicalKey::W {
                    self.emit(SettingsViewEvent::WindowCloseRequested);
                    true
                } else {
                    false
                }
            } else {
                false
            }
        }

        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            let key = logical_key_from_keycode(event.keyCode());
            let flags = event.modifierFlags();
            let command = flags.contains(NSEventModifierFlags::Command);
            let text = event
                .characters()
                .map(|s| s.to_string())
                .filter(|s| !s.is_empty() && !s.chars().all(|c| c.is_control()));
            self.emit(SettingsViewEvent::KeyDown { key, text, command });
        }
    }
);

impl SettingsView {
    pub fn new(
        mtm: MainThreadMarker,
        frame: NSRect,
        callback: SettingsEventCallback,
    ) -> Retained<Self> {
        let this = mtm.alloc::<Self>().set_ivars(SettingsViewIvars {
            buffer: RefCell::new(None),
            callback,
            last_mouse_down_event: RefCell::new(None),
        });
        // SAFETY: initWithFrame: is NSView's designated initializer.
        unsafe { msg_send![super(this), initWithFrame: frame] }
    }

    pub fn set_buffer(&self, buffer: RgbaBuffer) {
        *self.ivars().buffer.borrow_mut() = Some(buffer);
        self.setNeedsDisplay(true);
    }

    pub fn begin_window_drag(&self) {
        let ev = self.ivars().last_mouse_down_event.borrow().clone();
        if let (Some(win), Some(ev)) = (self.window(), ev) {
            win.performWindowDragWithEvent(&ev);
        }
    }

    fn event_pos_top_left(&self, event: &NSEvent) -> (f32, f32) {
        let local: NSPoint = self.convertPoint_fromView(event.locationInWindow(), None);
        let bounds = self.bounds();
        (local.x as f32, (bounds.size.height - local.y) as f32)
    }

    fn emit(&self, ev: SettingsViewEvent) {
        if let Ok(mut cb) = self.ivars().callback.try_borrow_mut() {
            cb(ev);
        }
    }
}

// ---------------------------------------------------------------------------
// Menu Bar Status Item ("Open settings" and "Quit")
// ---------------------------------------------------------------------------

pub struct TrayTargetIvars {
    on_open_settings: RefCell<Box<dyn FnMut()>>,
    on_quit: RefCell<Box<dyn FnMut()>>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "K2MTrayTarget"]
    #[ivars = TrayTargetIvars]
    pub struct TrayTarget;

    unsafe impl NSObjectProtocol for TrayTarget {}

    impl TrayTarget {
        #[unsafe(method(openSettings:))]
        fn open_settings(&self, _sender: Option<&AnyObject>) {
            if let Ok(mut cb) = self.ivars().on_open_settings.try_borrow_mut() {
                cb();
            }
        }

        #[unsafe(method(quitApp:))]
        fn quit_app(&self, _sender: Option<&AnyObject>) {
            if let Ok(mut cb) = self.ivars().on_quit.try_borrow_mut() {
                cb();
            }
        }
    }
);

pub struct MenuBarTray {
    pub status_item: Retained<NSStatusItem>,
    _target: Retained<TrayTarget>,
    _menu: Retained<NSMenu>,
}

impl MenuBarTray {
    pub fn new(
        mtm: MainThreadMarker,
        icon_rgba: Option<(u32, u32, &[u8])>,
        on_open_settings: Box<dyn FnMut()>,
        on_quit: Box<dyn FnMut()>,
    ) -> Self {
        let target_alloc = mtm.alloc::<TrayTarget>().set_ivars(TrayTargetIvars {
            on_open_settings: RefCell::new(on_open_settings),
            on_quit: RefCell::new(on_quit),
        });
        // SAFETY: NSObject init.
        let target: Retained<TrayTarget> = unsafe { msg_send![super(target_alloc), init] };

        let status_bar = NSStatusBar::systemStatusBar();
        let status_item = status_bar.statusItemWithLength(NSSquareStatusItemLength);

        if let Some(button) = status_item.button(mtm) {
            button.setToolTip(Some(&NSString::from_str("Key to Mouse (K2M)")));
            if let Some((w, h, rgba)) = icon_rgba {
                if let Some(img) = nsimage_from_rgba(w, h, rgba, 18.0) {
                    img.setTemplate(true);
                    button.setImage(Some(&img));
                }
            } else {
                button.setTitle(&NSString::from_str("K2M"));
            }
        }

        let menu = NSMenu::new(mtm);
        // SAFETY: Selectors match methods defined on TrayTarget above.
        let open_item = unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(
                mtm.alloc(),
                &NSString::from_str("Open settings"),
                Some(sel!(openSettings:)),
                &NSString::from_str(""),
            )
        };
        // SAFETY: Target stays alive inside MenuBarTray for the lifetime of the menu.
        unsafe {
            open_item.setTarget(Some(&target));
        }
        menu.addItem(&open_item);

        menu.addItem(&NSMenuItem::separatorItem(mtm));

        // SAFETY: Selector matches `quitApp:` on TrayTarget.
        let quit_item = unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(
                mtm.alloc(),
                &NSString::from_str("Quit"),
                Some(sel!(quitApp:)),
                &NSString::from_str("q"),
            )
        };
        // SAFETY: Target stays alive inside MenuBarTray for the lifetime of the menu.
        unsafe {
            quit_item.setTarget(Some(&target));
        }
        menu.addItem(&quit_item);

        status_item.setMenu(Some(&menu));

        Self {
            status_item,
            _target: target,
            _menu: menu,
        }
    }

    pub fn set_hover_active(&self, mtm: MainThreadMarker, active: bool) {
        if let Some(button) = self.status_item.button(mtm) {
            let tip = if active {
                "Key to Mouse (K2M) — Hover mode active"
            } else {
                "Key to Mouse (K2M)"
            };
            button.setToolTip(Some(&NSString::from_str(tip)));
        }
    }
}

/// Shared CoreGraphics RGBA blitter for `RgbaView` and `SettingsView`.
fn draw_rgba_buffer(bounds: NSRect, buf: &RgbaBuffer) {
    if buf.width == 0 || buf.height == 0 || buf.data.is_empty() {
        return;
    }
    let Some(gc) = NSGraphicsContext::currentContext() else {
        return;
    };
    let cg_ctx = gc.CGContext();
    let cf_data = CFData::from_bytes(&buf.data);
    let Some(provider) = CGDataProvider::with_cf_data(Some(&cf_data)) else {
        return;
    };
    let Some(color_space) = CGColorSpace::new_device_rgb() else {
        return;
    };
    let bitmap_info = CGBitmapInfo(CGImageAlphaInfo::PremultipliedLast.0);
    // SAFETY: `provider` holds a retained CFData copy of `buf.data` with exact dimensions & stride.
    let image = unsafe {
        CGImage::new(
            buf.width as usize,
            buf.height as usize,
            8,
            32,
            (buf.width as usize) * 4,
            Some(&color_space),
            bitmap_info,
            Some(&provider),
            std::ptr::null(),
            false,
            CGColorRenderingIntent::RenderingIntentDefault,
        )
    };
    if let Some(img) = image {
        let dest = CGRect::new(
            CGPoint::new(0.0, 0.0),
            CGSize::new(bounds.size.width, bounds.size.height),
        );
        CGContext::draw_image(Some(&cg_ctx), dest, Some(&img));
    }
}

/// Builds an `NSImage` from straight RGBA8 bytes scaled to `point_size`.
fn nsimage_from_rgba(
    width: u32,
    height: u32,
    rgba: &[u8],
    point_size: f64,
) -> Option<Retained<NSImage>> {
    if width == 0 || height == 0 || rgba.len() < (width * height * 4) as usize {
        return None;
    }
    // SAFETY: Creating an owned NSBitmapImageRep with standard 8-bit RGBA layout.
    let rep = unsafe {
        NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(),
            std::ptr::null_mut(),
            width as isize,
            height as isize,
            8,
            4,
            true,
            false,
            &NSString::from_str("NSCalibratedRGBColorSpace"),
            (width * 4) as isize,
            32,
        )
    }?;
    // SAFETY: `bitmapData` returns a writable buffer of size `height * bytesPerRow`.
    let dst = rep.bitmapData();
    if dst.is_null() {
        return None;
    }
    unsafe {
        std::ptr::copy_nonoverlapping(rgba.as_ptr(), dst, (width * height * 4) as usize);
    }
    let img = NSImage::initWithSize(NSImage::alloc(), NSSize::new(point_size, point_size));
    img.addRepresentation(&rep);
    Some(img)
}

/// Installs a minimal macOS application menu bar with `Quit Key to Mouse (Cmd+Q)` so
/// Cmd+Q from the Settings window or top menu bar always quits the entire application cleanly.
pub fn install_main_menu(mtm: MainThreadMarker) {
    let app = NSApplication::sharedApplication(mtm);
    let main_menu = NSMenu::new(mtm);
    let app_menu_item = NSMenuItem::new(mtm);
    main_menu.addItem(&app_menu_item);

    let app_menu = NSMenu::initWithTitle(mtm.alloc(), &NSString::from_str("Key to Mouse"));
    // SAFETY: `terminate:` is a standard NSApplication action selector.
    let quit_item = unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            mtm.alloc(),
            &NSString::from_str("Quit Key to Mouse"),
            Some(sel!(terminate:)),
            &NSString::from_str("q"),
        )
    };
    app_menu.addItem(&quit_item);
    app_menu_item.setSubmenu(Some(&app_menu));
    app.setMainMenu(Some(&main_menu));
}

/// Helper to terminate the macOS NSApplication cleanly.
pub fn terminate_app(mtm: MainThreadMarker) {
    let app = NSApplication::sharedApplication(mtm);
    app.terminate(None);
}

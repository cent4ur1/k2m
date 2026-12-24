//! macOS `CGEventTap` global solo-tap detector and active-mode key interceptor.

use std::ffi::c_void;
use std::ptr::NonNull;
use std::time::Instant;

use objc2_core_foundation::{
    CFMachPort, CFRetained, CFRunLoop, CFRunLoopSource, kCFRunLoopCommonModes,
};
use objc2_core_graphics::{
    CGEvent, CGEventField, CGEventMask, CGEventTapLocation, CGEventTapOptions, CGEventTapPlacement,
    CGEventTapProxy, CGEventType,
};

use crate::core::keys::{LogicalKey, ModifierKey};
use crate::core::state::KeyDisposition;
use crate::platform::macos::keymap::{
    is_modifier_down, logical_key_from_keycode, modifier_from_keycode,
};

/// Incoming raw input event translated from `CGEventTap`.
#[derive(Debug, Clone, Copy)]
pub enum TapInput {
    Modifier {
        key: ModifierKey,
        pressed: bool,
        now_ms: u64,
    },
    Key {
        key: LogicalKey,
        pressed: bool,
    },
    MouseButtonDown,
}

type TapHandler = Box<dyn FnMut(TapInput) -> KeyDisposition>;

struct TapContext {
    started_at: Instant,
    handler: TapHandler,
    port: Option<CFRetained<CFMachPort>>,
}

/// Active macOS `CGEventTap` installed on the main `CFRunLoop`.
pub struct EventTapHandle {
    _port: CFRetained<CFMachPort>,
    source: CFRetained<CFRunLoopSource>,
    ctx_ptr: *mut TapContext,
}

impl EventTapHandle {
    /// Installs a session-level active `CGEventTap` for modifier solo-taps, keys, and mouse clicks.
    /// Returns `None` if Accessibility permission is not yet granted.
    pub fn install(handler: TapHandler) -> Option<Self> {
        let mask: CGEventMask = (1u64 << CGEventType::KeyDown.0)
            | (1u64 << CGEventType::KeyUp.0)
            | (1u64 << CGEventType::FlagsChanged.0)
            | (1u64 << CGEventType::LeftMouseDown.0)
            | (1u64 << CGEventType::RightMouseDown.0)
            | (1u64 << CGEventType::OtherMouseDown.0);

        let ctx_box = Box::new(TapContext {
            started_at: Instant::now(),
            handler,
            port: None,
        });
        let ctx_ptr = Box::into_raw(ctx_box);

        // SAFETY: Callback uses `ctx_ptr`, which stays alive for the lifetime of EventTapHandle
        // and is removed from the run loop before being freed in Drop.
        let port = unsafe {
            CGEvent::tap_create(
                CGEventTapLocation::SessionEventTap,
                CGEventTapPlacement::HeadInsertEventTap,
                CGEventTapOptions::Default,
                mask,
                Some(event_tap_callback),
                ctx_ptr.cast::<c_void>(),
            )
        };

        let Some(port) = port else {
            // SAFETY: Tap creation failed; reclaim context immediately.
            unsafe {
                drop(Box::from_raw(ctx_ptr));
            }
            return None;
        };

        // SAFETY: Store a retained clone of the mach port inside TapContext for re-enabling on timeout.
        unsafe {
            (*ctx_ptr).port = Some(port.clone());
        }

        let source = CFMachPort::new_run_loop_source(None, Some(&port), 0)?;
        if let Some(run_loop) = CFRunLoop::main() {
            // SAFETY: Adding a valid CFRunLoopSource to the main run loop in common modes.
            unsafe {
                run_loop.add_source(Some(&source), kCFRunLoopCommonModes);
            }
        }
        CGEvent::tap_enable(&port, true);

        Some(Self {
            _port: port,
            source,
            ctx_ptr,
        })
    }
}

impl Drop for EventTapHandle {
    fn drop(&mut self) {
        if let Some(run_loop) = CFRunLoop::main() {
            // SAFETY: Removing our source from the main run loop before freeing ctx_ptr.
            unsafe {
                run_loop.remove_source(Some(&self.source), kCFRunLoopCommonModes);
            }
        }
        CGEvent::tap_enable(&self._port, false);
        // SAFETY: Source is detached and tap disabled; no further callbacks can fire.
        unsafe {
            drop(Box::from_raw(self.ctx_ptr));
        }
    }
}

unsafe extern "C-unwind" fn event_tap_callback(
    _proxy: CGEventTapProxy,
    event_type: CGEventType,
    event: NonNull<CGEvent>,
    user_info: *mut c_void,
) -> *mut CGEvent {
    if user_info.is_null() {
        return event.as_ptr();
    }
    // SAFETY: user_info points to our live TapContext on the main run loop thread.
    let ctx = unsafe { &mut *user_info.cast::<TapContext>() };

    // Immediately re-enable if macOS temporarily disabled the tap due to timeout.
    if event_type == CGEventType::TapDisabledByTimeout
        || event_type == CGEventType::TapDisabledByUserInput
    {
        if let Some(port) = &ctx.port {
            CGEvent::tap_enable(port, true);
        }
        return event.as_ptr();
    }

    // SAFETY: `event` is guaranteed valid by CoreGraphics for the duration of this callback.
    let ev_ref = unsafe { event.as_ref() };

    let disposition = match event_type {
        CGEventType::FlagsChanged => {
            let keycode =
                CGEvent::integer_value_field(Some(ev_ref), CGEventField::KeyboardEventKeycode)
                    as u16;
            if let Some(modifier) = modifier_from_keycode(keycode) {
                let raw_flags = CGEvent::flags(Some(ev_ref)).0;
                let pressed = is_modifier_down(modifier, raw_flags);
                let now_ms = ctx.started_at.elapsed().as_millis() as u64;
                (ctx.handler)(TapInput::Modifier {
                    key: modifier,
                    pressed,
                    now_ms,
                })
            } else {
                // Other modifiers (Shift, Caps Lock, Fn) poison solo-taps.
                (ctx.handler)(TapInput::Key {
                    key: LogicalKey::Other,
                    pressed: true,
                });
                KeyDisposition::PassThrough
            }
        }
        CGEventType::KeyDown => {
            let keycode =
                CGEvent::integer_value_field(Some(ev_ref), CGEventField::KeyboardEventKeycode)
                    as u16;
            let key = logical_key_from_keycode(keycode);
            (ctx.handler)(TapInput::Key { key, pressed: true })
        }
        CGEventType::KeyUp => {
            let keycode =
                CGEvent::integer_value_field(Some(ev_ref), CGEventField::KeyboardEventKeycode)
                    as u16;
            let key = logical_key_from_keycode(keycode);
            (ctx.handler)(TapInput::Key {
                key,
                pressed: false,
            })
        }
        CGEventType::LeftMouseDown | CGEventType::RightMouseDown | CGEventType::OtherMouseDown => {
            (ctx.handler)(TapInput::MouseButtonDown)
        }
        _ => KeyDisposition::PassThrough,
    };

    match disposition {
        KeyDisposition::PassThrough => event.as_ptr(),
        KeyDisposition::Consume => std::ptr::null_mut(),
    }
}

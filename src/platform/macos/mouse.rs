//! macOS multi-monitor geometry and CoreGraphics pointer/click synthesis.

use objc2::MainThreadMarker;
use objc2_app_kit::NSScreen;
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_core_graphics::{
    CGAssociateMouseAndMouseCursorPosition, CGDisplayBounds, CGEvent, CGEventField,
    CGEventTapLocation, CGEventType, CGMainDisplayID, CGMouseButton, CGScrollEventUnit,
    CGWarpMouseCursorPosition,
};
use objc2_foundation::{NSPoint, NSRect, NSSize};

use crate::core::grid::{Point, Rect};
use crate::core::keys::{MouseAction, MouseButton};
use crate::core::state::ScrollPhase;

/// Returns the height of the macOS primary display (used to convert between AppKit bottom-left
/// coordinates and CoreGraphics top-left coordinates).
pub fn primary_display_height() -> f64 {
    let bounds: CGRect = CGDisplayBounds(CGMainDisplayID());
    bounds.size.height
}

/// Converts a CoreGraphics top-left `Rect` into an AppKit bottom-left `NSRect`.
pub fn cg_rect_to_ns_rect(rect: Rect) -> NSRect {
    let primary_h = primary_display_height();
    NSRect::new(
        NSPoint::new(rect.x, primary_h - rect.y - rect.height),
        NSSize::new(rect.width, rect.height),
    )
}

/// Converts an AppKit bottom-left `NSRect` into a CoreGraphics top-left `Rect`.
pub fn ns_rect_to_cg_rect(ns: NSRect) -> Rect {
    let primary_h = primary_display_height();
    Rect::new(
        ns.origin.x,
        primary_h - ns.origin.y - ns.size.height,
        ns.size.width,
        ns.size.height,
    )
}

/// Returns the current mouse pointer position in CoreGraphics top-left coordinates.
pub fn current_pointer_cg() -> Point {
    if let Some(ev) = CGEvent::new(None) {
        let loc = CGEvent::location(Some(&ev));
        return Point::new(loc.x, loc.y);
    }
    Point::new(0.0, 0.0)
}

/// Finds the display containing the mouse pointer, returning its CoreGraphics top-left `Rect`
/// and Retina backing scale factor.
pub fn active_display_under_pointer(mtm: MainThreadMarker) -> (Rect, f32) {
    let pointer = current_pointer_cg();
    let screens = NSScreen::screens(mtm);
    for screen in screens.iter() {
        let cg = ns_rect_to_cg_rect(screen.frame());
        if cg.contains(pointer) {
            return (cg, screen.backingScaleFactor() as f32);
        }
    }
    if let Some(main) = NSScreen::mainScreen(mtm) {
        return (
            ns_rect_to_cg_rect(main.frame()),
            main.backingScaleFactor() as f32,
        );
    }
    let bounds = CGDisplayBounds(CGMainDisplayID());
    (
        Rect::new(
            bounds.origin.x,
            bounds.origin.y,
            bounds.size.width,
            bounds.size.height,
        ),
        2.0,
    )
}

/// Finds the usable/visible area (below the macOS menu bar & camera notch) of the display
/// currently containing the pointer, in CoreGraphics top-left coordinates.
pub fn active_display_visible_under_pointer(mtm: MainThreadMarker) -> (Rect, f32) {
    let pointer = current_pointer_cg();
    let screens = NSScreen::screens(mtm);
    for screen in screens.iter() {
        let full = ns_rect_to_cg_rect(screen.frame());
        if full.contains(pointer) {
            return (
                ns_rect_to_cg_rect(screen.visibleFrame()),
                screen.backingScaleFactor() as f32,
            );
        }
    }
    if let Some(main) = NSScreen::mainScreen(mtm) {
        return (
            ns_rect_to_cg_rect(main.visibleFrame()),
            main.backingScaleFactor() as f32,
        );
    }
    active_display_under_pointer(mtm)
}

/// Computes the bounding rectangle covering all connected screens to clamp relative Hover motion.
fn desktop_bounds_cg(mtm: MainThreadMarker) -> Rect {
    let screens = NSScreen::screens(mtm);
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;

    for screen in screens.iter() {
        let r = ns_rect_to_cg_rect(screen.frame());
        min_x = min_x.min(r.x);
        min_y = min_y.min(r.y);
        max_x = max_x.max(r.x + r.width);
        max_y = max_y.max(r.y + r.height);
    }
    if !min_x.is_finite() {
        let b = CGDisplayBounds(CGMainDisplayID());
        return Rect::new(b.origin.x, b.origin.y, b.size.width, b.size.height);
    }
    Rect::new(
        min_x,
        min_y,
        (max_x - min_x).max(1.0),
        (max_y - min_y).max(1.0),
    )
}

/// Moves the mouse pointer to an absolute CoreGraphics screen coordinate,
/// emitting `LeftMouseDragged` instead of `MouseMoved` when `dragging` is true.
fn move_pointer_with_event(point: Point, dragging: bool) {
    let cg_pt = CGPoint::new(point.x, point.y);
    let _ = CGWarpMouseCursorPosition(cg_pt);
    let _ = CGAssociateMouseAndMouseCursorPosition(true);
    let event_type = if dragging {
        CGEventType::LeftMouseDragged
    } else {
        CGEventType::MouseMoved
    };
    if let Some(ev) = CGEvent::new_mouse_event(None, event_type, cg_pt, CGMouseButton::Left) {
        CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&ev));
    }
}

/// Moves the mouse pointer to an absolute CoreGraphics screen coordinate.
pub fn move_pointer(point: Point) {
    move_pointer_with_event(point, false);
}

/// Moves the mouse pointer smoothly by `(dx, dy)` pixels (clamped to active desktop bounds).
/// Posts `LeftMouseDragged` when `dragging` is true so macOS drag-and-drop and text selection work.
pub fn move_pointer_relative(mtm: MainThreadMarker, dx: f64, dy: f64, dragging: bool) {
    let cur = current_pointer_cg();
    let bounds = desktop_bounds_cg(mtm);
    let nx = (cur.x + dx).clamp(bounds.x, (bounds.x + bounds.width - 1.0).max(bounds.x));
    let ny = (cur.y + dy).clamp(bounds.y, (bounds.y + bounds.height - 1.0).max(bounds.y));
    move_pointer_with_event(Point::new(nx, ny), dragging);
}

/// Presses or releases a mouse button at the current pointer position (used for Hover hold-G drag).
pub fn set_mouse_button(button: MouseButton, pressed: bool) {
    let cur = current_pointer_cg();
    let cg_pt = CGPoint::new(cur.x, cur.y);
    let (ev_type, cg_btn) = match (button, pressed) {
        (MouseButton::Left, true) => (CGEventType::LeftMouseDown, CGMouseButton::Left),
        (MouseButton::Left, false) => (CGEventType::LeftMouseUp, CGMouseButton::Left),
        (MouseButton::Right, true) => (CGEventType::RightMouseDown, CGMouseButton::Right),
        (MouseButton::Right, false) => (CGEventType::RightMouseUp, CGMouseButton::Right),
    };
    if let Some(ev) = CGEvent::new_mouse_event(None, ev_type, cg_pt, cg_btn) {
        CGEvent::set_integer_value_field(Some(&ev), CGEventField::MouseEventClickState, 1);
        CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&ev));
    }
}

/// Emits a native CoreGraphics scroll wheel event:
/// - `smooth == true`: authentic macOS trackpad continuous pixel event (`IsContinuous = 1`,
///   `DeltaAxis1/2 = 0` to prevent discrete line-snapping jumps, exact `PointDelta` + `FixedPtDelta`,
///   and proper `ScrollPhase` / `MomentumPhase` gesture lifecycle).
/// - `smooth == false`: discrete `Line` wheel step with zero inertia.
///
/// Canonical signs: `dy > 0` scrolls up, `dy < 0` scrolls down, `dx < 0` left, `dx > 0` right.
pub fn scroll(dx: i32, dy: i32, smooth: bool, phase: ScrollPhase) {
    if !smooth {
        if dx == 0 && dy == 0 {
            return;
        }
        // CoreGraphics: wheel1 > 0 scrolls up; wheel2 > 0 scrolls left (so negate canonical dx).
        if let Some(ev) =
            CGEvent::new_scroll_wheel_event2(None, CGScrollEventUnit::Line, 2, dy, -dx, 0)
        {
            CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&ev));
        }
        return;
    }

    let is_phase_boundary = matches!(phase, ScrollPhase::Ended | ScrollPhase::MomentumEnded);
    if dx == 0 && dy == 0 && !is_phase_boundary {
        return;
    }

    // Create with (0, 0) so macOS keeps discrete line DeltaAxis1/2 at 0 (no 1-line jumps!),
    // then populate exact continuous pixel & fixed-point deltas plus trackpad gesture phases.
    if let Some(ev) = CGEvent::new_scroll_wheel_event2(None, CGScrollEventUnit::Pixel, 2, 0, 0, 0) {
        CGEvent::set_integer_value_field(Some(&ev), CGEventField::ScrollWheelEventIsContinuous, 1);
        CGEvent::set_integer_value_field(
            Some(&ev),
            CGEventField::ScrollWheelEventPointDeltaAxis1,
            i64::from(dy),
        );
        CGEvent::set_integer_value_field(
            Some(&ev),
            CGEventField::ScrollWheelEventPointDeltaAxis2,
            i64::from(-dx),
        );
        CGEvent::set_double_value_field(
            Some(&ev),
            CGEventField::ScrollWheelEventFixedPtDeltaAxis1,
            f64::from(dy) * 0.1,
        );
        CGEvent::set_double_value_field(
            Some(&ev),
            CGEventField::ScrollWheelEventFixedPtDeltaAxis2,
            f64::from(-dx) * 0.1,
        );

        let (scroll_phase, momentum_phase): (i64, i64) = match phase {
            ScrollPhase::None => (0, 0),
            ScrollPhase::Began => (1, 0),
            ScrollPhase::Changed => (2, 0),
            ScrollPhase::Ended => (4, 0),
            ScrollPhase::MomentumBegan => (0, 1),
            ScrollPhase::MomentumChanged => (0, 2),
            ScrollPhase::MomentumEnded => (0, 3),
        };
        CGEvent::set_integer_value_field(
            Some(&ev),
            CGEventField::ScrollWheelEventScrollPhase,
            scroll_phase,
        );
        CGEvent::set_integer_value_field(
            Some(&ev),
            CGEventField::ScrollWheelEventMomentumPhase,
            momentum_phase,
        );
        CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&ev));
    }
}

/// Executes a synthesized mouse action at `point` (or at the current pointer position if `None`).
pub fn perform_mouse_action(action: MouseAction, point: Option<Point>) {
    let target = match point {
        Some(p) => {
            move_pointer(p);
            p
        }
        None => current_pointer_cg(),
    };
    let cg_pt = CGPoint::new(target.x, target.y);

    match action {
        MouseAction::MoveOnly => {}
        MouseAction::LeftClick => post_button_clicks(
            cg_pt,
            CGEventType::LeftMouseDown,
            CGEventType::LeftMouseUp,
            CGMouseButton::Left,
            None,
            1,
        ),
        MouseAction::RightClick => post_button_clicks(
            cg_pt,
            CGEventType::RightMouseDown,
            CGEventType::RightMouseUp,
            CGMouseButton::Right,
            None,
            1,
        ),
        MouseAction::DoubleClick => post_button_clicks(
            cg_pt,
            CGEventType::LeftMouseDown,
            CGEventType::LeftMouseUp,
            CGMouseButton::Left,
            None,
            2,
        ),
        MouseAction::TripleClick => post_button_clicks(
            cg_pt,
            CGEventType::LeftMouseDown,
            CGEventType::LeftMouseUp,
            CGMouseButton::Left,
            None,
            3,
        ),
        MouseAction::MiddleClick => post_button_clicks(
            cg_pt,
            CGEventType::OtherMouseDown,
            CGEventType::OtherMouseUp,
            CGMouseButton::Center,
            Some(2),
            1,
        ),
        MouseAction::Back => post_button_clicks(
            cg_pt,
            CGEventType::OtherMouseDown,
            CGEventType::OtherMouseUp,
            CGMouseButton::Center,
            Some(3),
            1,
        ),
        MouseAction::Forward => post_button_clicks(
            cg_pt,
            CGEventType::OtherMouseDown,
            CGEventType::OtherMouseUp,
            CGMouseButton::Center,
            Some(4),
            1,
        ),
    }
}

fn post_button_clicks(
    pt: CGPoint,
    down_type: CGEventType,
    up_type: CGEventType,
    button: CGMouseButton,
    button_number: Option<i64>,
    click_count: i64,
) {
    for click_state in 1..=click_count {
        if let Some(down) = CGEvent::new_mouse_event(None, down_type, pt, button) {
            CGEvent::set_integer_value_field(
                Some(&down),
                CGEventField::MouseEventClickState,
                click_state,
            );
            if let Some(num) = button_number {
                CGEvent::set_integer_value_field(
                    Some(&down),
                    CGEventField::MouseEventButtonNumber,
                    num,
                );
            }
            CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&down));
        }
        if let Some(up) = CGEvent::new_mouse_event(None, up_type, pt, button) {
            CGEvent::set_integer_value_field(
                Some(&up),
                CGEventField::MouseEventClickState,
                click_state,
            );
            if let Some(num) = button_number {
                CGEvent::set_integer_value_field(
                    Some(&up),
                    CGEventField::MouseEventButtonNumber,
                    num,
                );
            }
            CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&up));
        }
    }
}

/// Ensures `CGSize` import stays cleanly available for screen geometry conversions.
#[allow(dead_code)]
fn _cg_size(w: f64, h: f64) -> CGSize {
    CGSize::new(w, h)
}

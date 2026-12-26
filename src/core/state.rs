use std::collections::BTreeSet;

use crate::core::config::{ClickMode, Config, MAX_SCROLL_SPEED, MIN_SCROLL_SPEED};
use crate::core::grid::{Point, Rect, subcell_center};
use crate::core::keys::{
    HoverDirection, LogicalKey, ModifierKey, ModifierSide, MouseAction, MouseButton,
};
use crate::core::tap::SoloTapDetector;

/// Click behavior for an active Grid overlay session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GridIntent {
    Standard,
    QuickLeft,
    QuickRight,
}

/// Progressive 3-key targeting stage inside Grid mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GridStage {
    /// Waiting for column key (`A S D F G H J K L ;`).
    AwaitingColumn,
    /// Column selected; waiting for row key (`Q..P`, `A..;`, `Z../`).
    AwaitingRow { col: usize },
    /// Cell selected; 10x3 sub-grid visible; waiting for sub-cell key (`Q..P`, `A..;`, `Z../`).
    AwaitingSubCell { col: usize, row: usize },
    /// Standard mode only: pointer moved to chosen sub-cell; waiting for click/move action key.
    AwaitingAction {
        col: usize,
        row: usize,
        sub_col: usize,
        sub_row: usize,
    },
}

/// Snapshot of an active Grid overlay session for rendering and state transitions.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GridSession {
    pub intent: GridIntent,
    pub stage: GridStage,
    pub display: Rect,
}

/// Touchpad-style gesture phase for smooth scrolling (`None` for instant wheel steps).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScrollPhase {
    None,
    Began,
    Changed,
    Ended,
    MomentumBegan,
    MomentumChanged,
    MomentumEnded,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SmoothScrollGesture {
    #[default]
    Idle,
    Active,
    Momentum,
}

/// Active Hover mode state (pointer motion + Space-held scrolling).
#[derive(Debug, Clone, PartialEq)]
pub struct HoverSession {
    pub held: BTreeSet<HoverDirection>,
    pub speed_px_per_sec: f32,
    pub acceleration: f32,
    pub hold_secs: f32,
    pub left_button_held: bool,
    pub space_held: bool,
    pub smooth_scroll: bool,
    pub scroll_speed: f32,
    pub scroll_vel_x: f64,
    pub scroll_vel_y: f64,
    pub scroll_rem_x: f64,
    pub scroll_rem_y: f64,
    pub scroll_gesture: SmoothScrollGesture,
}

/// Top-level keyboard control mode.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum AppMode {
    #[default]
    Idle,
    Grid(GridSession),
    Hover(HoverSession),
}

/// Whether the platform key hook should swallow or forward a key event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyDisposition {
    PassThrough,
    Consume,
}

/// Side-effect commands returned by the pure `InputEngine` for the platform backend to execute.
#[derive(Debug, Clone, PartialEq)]
pub enum EngineEffect {
    ShowOverlay {
        session: GridSession,
        animate_fade: bool,
    },
    UpdateOverlay {
        session: GridSession,
    },
    HideOverlay,
    MovePointer {
        point: Point,
    },
    MovePointerRelative {
        dx: f64,
        dy: f64,
        /// True while the left mouse button is held in Hover mode (required for macOS `LeftMouseDragged`).
        dragging: bool,
    },
    /// Presses or releases a mouse button without automatically releasing it (used for hold-G drag in Hover mode).
    SetMouseButton {
        button: MouseButton,
        pressed: bool,
    },
    /// Scroll wheel action triggered in Hover mode while holding Space + direction.
    /// Canonical signs: `dy > 0` scrolls UP, `dy < 0` scrolls DOWN,
    /// `dx < 0` scrolls LEFT, `dx > 0` scrolls RIGHT.
    /// When `smooth` is true, units are continuous pixels with authentic trackpad gesture `phase`;
    /// when `smooth` is false, units are discrete instant wheel lines (`ScrollPhase::None`).
    Scroll {
        dx: i32,
        dy: i32,
        smooth: bool,
        phase: ScrollPhase,
    },
    PerformAction {
        action: MouseAction,
        point: Option<Point>,
    },
    HoverStateChanged {
        active: bool,
    },
}

/// Pending delayed Grid overlay pop-up countdown managed purely inside `InputEngine`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct PendingOverlayShow {
    remaining_secs: f32,
    animate_fade: bool,
}

/// Pending delayed Hover mode activation countdown managed purely inside `InputEngine`.
#[derive(Debug, Clone, PartialEq)]
struct PendingHoverActivate {
    remaining_secs: f32,
    session: HoverSession,
}

/// Pure, deterministic state machine coordinating solo-tap detection, Grid mode, and Hover mode.
#[derive(Debug, Clone, Default)]
pub struct InputEngine {
    mode: AppMode,
    tap_detector: SoloTapDetector,
    suspended_for_capture: bool,
    pending_overlay: Option<PendingOverlayShow>,
    pending_hover: Option<PendingHoverActivate>,
}

impl InputEngine {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn mode(&self) -> &AppMode {
        &self.mode
    }

    pub fn is_active(&self) -> bool {
        !matches!(self.mode, AppMode::Idle)
    }

    pub fn has_pending_overlay(&self) -> bool {
        self.pending_overlay.is_some()
    }

    pub fn has_pending_hover(&self) -> bool {
        self.pending_hover.is_some()
    }

    pub fn is_hover_moving(&self) -> bool {
        matches!(&self.mode, AppMode::Hover(h) if !h.held.is_empty())
    }

    /// Suspends global hotkey handling while Settings is capturing a custom key binding.
    pub fn set_suspended_for_capture(&mut self, suspended: bool) -> Vec<EngineEffect> {
        self.suspended_for_capture = suspended;
        self.tap_detector.reset();
        if suspended { self.cancel() } else { Vec::new() }
    }

    /// Notifies the engine of a mouse button press so shortcuts like `Cmd+Click` never trigger solo taps.
    pub fn on_mouse_button_down(&mut self) {
        self.tap_detector.on_other_input();
    }

    /// Processes a modifier press or release at `now_ms`.
    pub fn on_modifier_event(
        &mut self,
        key: ModifierKey,
        pressed: bool,
        now_ms: u64,
        active_display: Rect,
        config: &Config,
    ) -> Vec<EngineEffect> {
        if self.suspended_for_capture {
            return Vec::new();
        }
        if pressed {
            self.tap_detector.on_modifier_down(key, now_ms);
            return Vec::new();
        }

        let Some(tapped) = self.tap_detector.on_modifier_up(key, now_ms) else {
            return Vec::new();
        };

        // Check Hover hotkey first.
        if tapped == config.hover_hotkey {
            return self.toggle_hover(config);
        }

        // Check Grid hotkey according to current ClickMode.
        match config.click_mode {
            ClickMode::Standard => {
                if tapped == config.standard_hotkey {
                    return self.toggle_grid(GridIntent::Standard, active_display, config);
                }
            }
            ClickMode::Quick => {
                if tapped.family() == config.quick_modifier_family {
                    let intent = match tapped.side() {
                        ModifierSide::Left => GridIntent::QuickLeft,
                        ModifierSide::Right => GridIntent::QuickRight,
                    };
                    return self.toggle_grid(intent, active_display, config);
                }
            }
        }

        Vec::new()
    }

    /// Explicitly toggles or opens Grid mode (also usable from IPC or preview triggers).
    pub fn toggle_grid(
        &mut self,
        intent: GridIntent,
        active_display: Rect,
        config: &Config,
    ) -> Vec<EngineEffect> {
        self.pending_hover = None;
        let mut effects = Vec::new();
        match &self.mode {
            AppMode::Grid(current) if current.intent == intent => {
                let was_pending = self.pending_overlay.take().is_some();
                self.mode = AppMode::Idle;
                if !was_pending {
                    effects.push(EngineEffect::HideOverlay);
                }
                return effects;
            }
            AppMode::Grid(current) => {
                // In Quick mode, tapping the opposite side switches left-click <-> right-click intent.
                let updated = GridSession {
                    intent,
                    stage: current.stage,
                    display: current.display,
                };
                self.mode = AppMode::Grid(updated);
                if self.pending_overlay.is_none() {
                    effects.push(EngineEffect::UpdateOverlay { session: updated });
                }
                return effects;
            }
            AppMode::Hover(hover) => {
                if hover.left_button_held {
                    effects.push(EngineEffect::SetMouseButton {
                        button: MouseButton::Left,
                        pressed: false,
                    });
                }
                emit_finish_scroll_gesture(hover.scroll_gesture, &mut effects);
                effects.push(EngineEffect::HoverStateChanged { active: false });
            }
            AppMode::Idle => {}
        }

        let session = GridSession {
            intent,
            stage: GridStage::AwaitingColumn,
            display: active_display,
        };
        self.mode = AppMode::Grid(session);
        if config.overlay_delay_ms > 0 {
            self.pending_overlay = Some(PendingOverlayShow {
                remaining_secs: config.overlay_delay_ms as f32 / 1000.0,
                animate_fade: config.fade_in_enabled,
            });
        } else {
            self.pending_overlay = None;
            effects.push(EngineEffect::ShowOverlay {
                session,
                animate_fade: config.fade_in_enabled,
            });
        }
        effects
    }

    /// Explicitly toggles Hover mode on or off.
    pub fn toggle_hover(&mut self, config: &Config) -> Vec<EngineEffect> {
        let mut effects = Vec::new();
        if self.pending_hover.take().is_some() {
            // Tapping the Hover hotkey again during the activation delay cancels activation.
            return effects;
        }
        match &self.mode {
            AppMode::Hover(hover) => {
                if hover.left_button_held {
                    effects.push(EngineEffect::SetMouseButton {
                        button: MouseButton::Left,
                        pressed: false,
                    });
                }
                emit_finish_scroll_gesture(hover.scroll_gesture, &mut effects);
                self.mode = AppMode::Idle;
                effects.push(EngineEffect::HoverStateChanged { active: false });
                return effects;
            }
            AppMode::Grid(_) => {
                let was_pending = self.pending_overlay.take().is_some();
                self.mode = AppMode::Idle;
                if !was_pending {
                    effects.push(EngineEffect::HideOverlay);
                }
            }
            AppMode::Idle => {}
        }

        let session = HoverSession {
            held: BTreeSet::new(),
            speed_px_per_sec: config.hover_speed_px_per_sec,
            acceleration: config.hover_acceleration,
            hold_secs: 0.0,
            left_button_held: false,
            space_held: false,
            smooth_scroll: config.hover_smooth_scroll,
            scroll_speed: config.hover_scroll_speed,
            scroll_vel_x: 0.0,
            scroll_vel_y: 0.0,
            scroll_rem_x: 0.0,
            scroll_rem_y: 0.0,
            scroll_gesture: SmoothScrollGesture::Idle,
        };

        if config.hover_delay_ms > 0 {
            self.pending_hover = Some(PendingHoverActivate {
                remaining_secs: config.hover_delay_ms as f32 / 1000.0,
                session,
            });
        } else {
            self.mode = AppMode::Hover(session);
            effects.push(EngineEffect::HoverStateChanged { active: true });
        }
        effects
    }

    /// Cancels whichever mode is currently active and returns to Idle.
    pub fn cancel(&mut self) -> Vec<EngineEffect> {
        self.pending_hover = None;
        let mut effects = Vec::new();
        match &self.mode {
            AppMode::Idle => {
                self.pending_overlay = None;
            }
            AppMode::Grid(_) => {
                let was_pending = self.pending_overlay.take().is_some();
                self.mode = AppMode::Idle;
                if !was_pending {
                    effects.push(EngineEffect::HideOverlay);
                }
            }
            AppMode::Hover(hover) => {
                if hover.left_button_held {
                    effects.push(EngineEffect::SetMouseButton {
                        button: MouseButton::Left,
                        pressed: false,
                    });
                }
                emit_finish_scroll_gesture(hover.scroll_gesture, &mut effects);
                self.mode = AppMode::Idle;
                effects.push(EngineEffect::HoverStateChanged { active: false });
            }
        }
        effects
    }

    /// Advances the Grid overlay pop-up delay timer by `dt_secs`, returning `ShowOverlay`
    /// with the latest `GridSession` stage once the delay elapses.
    pub fn tick_overlay_delay(&mut self, dt_secs: f32) -> Option<EngineEffect> {
        let pending = self.pending_overlay.as_mut()?;
        if dt_secs <= 0.0 || !dt_secs.is_finite() {
            return None;
        }
        pending.remaining_secs -= dt_secs;
        if pending.remaining_secs <= 0.0 {
            let animate_fade = pending.animate_fade;
            self.pending_overlay = None;
            if let AppMode::Grid(session) = self.mode {
                return Some(EngineEffect::ShowOverlay {
                    session,
                    animate_fade,
                });
            }
        }
        None
    }

    /// Advances the Hover mode activation delay timer by `dt_secs`, entering Hover mode
    /// and returning `HoverStateChanged { active: true }` once the delay elapses.
    pub fn tick_hover_delay(&mut self, dt_secs: f32) -> Option<EngineEffect> {
        let pending = self.pending_hover.as_mut()?;
        if dt_secs <= 0.0 || !dt_secs.is_finite() {
            return None;
        }
        pending.remaining_secs -= dt_secs;
        if pending.remaining_secs <= 0.0 {
            let pending = self.pending_hover.take()?;
            if matches!(self.mode, AppMode::Idle) {
                self.mode = AppMode::Hover(pending.session);
                return Some(EngineEffect::HoverStateChanged { active: true });
            }
        }
        None
    }

    /// Processes a non-modifier key down/up event.
    pub fn on_key_event(
        &mut self,
        key: LogicalKey,
        pressed: bool,
        config: &Config,
    ) -> (KeyDisposition, Vec<EngineEffect>) {
        if pressed {
            self.tap_detector.on_other_input();
        }
        if self.suspended_for_capture {
            return (KeyDisposition::PassThrough, Vec::new());
        }

        match &mut self.mode {
            AppMode::Idle => {
                if pressed && key == LogicalKey::Escape {
                    self.pending_hover = None;
                }
                (KeyDisposition::PassThrough, Vec::new())
            }
            AppMode::Grid(_) => self.handle_grid_key(key, pressed),
            AppMode::Hover(_) => self.handle_hover_key(key, pressed, config),
        }
    }

    fn handle_grid_key(
        &mut self,
        key: LogicalKey,
        pressed: bool,
    ) -> (KeyDisposition, Vec<EngineEffect>) {
        // Always swallow key-ups while Grid is active so stray releases don't leak.
        if !pressed {
            return (KeyDisposition::Consume, Vec::new());
        }

        if key == LogicalKey::Escape {
            return (KeyDisposition::Consume, self.cancel());
        }

        let AppMode::Grid(mut session) = self.mode.clone() else {
            return (KeyDisposition::PassThrough, Vec::new());
        };

        if key == LogicalKey::Backspace {
            let prev = match session.stage {
                GridStage::AwaitingColumn => GridStage::AwaitingColumn,
                GridStage::AwaitingRow { .. } => GridStage::AwaitingColumn,
                GridStage::AwaitingSubCell { col, .. } => GridStage::AwaitingRow { col },
                GridStage::AwaitingAction { col, row, .. } => {
                    GridStage::AwaitingSubCell { col, row }
                }
            };
            if prev != session.stage {
                session.stage = prev;
                self.mode = AppMode::Grid(session);
                let effects = if self.pending_overlay.is_none() {
                    vec![EngineEffect::UpdateOverlay { session }]
                } else {
                    Vec::new()
                };
                return (KeyDisposition::Consume, effects);
            }
            return (KeyDisposition::Consume, Vec::new());
        }

        match session.stage {
            GridStage::AwaitingColumn => {
                if let Some(col) = key.as_column_index() {
                    session.stage = GridStage::AwaitingRow { col };
                    self.mode = AppMode::Grid(session);
                    let effects = if self.pending_overlay.is_none() {
                        vec![EngineEffect::UpdateOverlay { session }]
                    } else {
                        Vec::new()
                    };
                    return (KeyDisposition::Consume, effects);
                }
            }
            GridStage::AwaitingRow { col } => {
                if let Some(row) = key.as_row_index() {
                    session.stage = GridStage::AwaitingSubCell { col, row };
                    self.mode = AppMode::Grid(session);
                    let effects = if self.pending_overlay.is_none() {
                        vec![EngineEffect::UpdateOverlay { session }]
                    } else {
                        Vec::new()
                    };
                    return (KeyDisposition::Consume, effects);
                }
            }
            GridStage::AwaitingSubCell { col, row } => {
                if let Some((sub_col, sub_row)) = key.as_subgrid_coord()
                    && let Some(point) = subcell_center(session.display, col, row, sub_col, sub_row)
                {
                    match session.intent {
                        GridIntent::QuickLeft => {
                            let was_pending = self.pending_overlay.take().is_some();
                            self.mode = AppMode::Idle;
                            let mut effects = Vec::new();
                            if !was_pending {
                                effects.push(EngineEffect::HideOverlay);
                            }
                            effects.push(EngineEffect::PerformAction {
                                action: MouseAction::LeftClick,
                                point: Some(point),
                            });
                            return (KeyDisposition::Consume, effects);
                        }
                        GridIntent::QuickRight => {
                            let was_pending = self.pending_overlay.take().is_some();
                            self.mode = AppMode::Idle;
                            let mut effects = Vec::new();
                            if !was_pending {
                                effects.push(EngineEffect::HideOverlay);
                            }
                            effects.push(EngineEffect::PerformAction {
                                action: MouseAction::RightClick,
                                point: Some(point),
                            });
                            return (KeyDisposition::Consume, effects);
                        }
                        GridIntent::Standard => {
                            session.stage = GridStage::AwaitingAction {
                                col,
                                row,
                                sub_col,
                                sub_row,
                            };
                            self.mode = AppMode::Grid(session);
                            let mut effects = vec![EngineEffect::MovePointer { point }];
                            if self.pending_overlay.is_none() {
                                effects.push(EngineEffect::UpdateOverlay { session });
                            }
                            return (KeyDisposition::Consume, effects);
                        }
                    }
                }
            }
            GridStage::AwaitingAction {
                col,
                row,
                sub_col,
                sub_row,
            } => {
                if let Some(action) = key.as_standard_action() {
                    let point = subcell_center(session.display, col, row, sub_col, sub_row);
                    let was_pending = self.pending_overlay.take().is_some();
                    self.mode = AppMode::Idle;
                    let mut effects = Vec::new();
                    if !was_pending {
                        effects.push(EngineEffect::HideOverlay);
                    }
                    effects.push(EngineEffect::PerformAction { action, point });
                    return (KeyDisposition::Consume, effects);
                }
            }
        }

        // Consume all keys while the overlay is active so nothing leaks to background apps.
        (KeyDisposition::Consume, Vec::new())
    }

    fn handle_hover_key(
        &mut self,
        key: LogicalKey,
        pressed: bool,
        config: &Config,
    ) -> (KeyDisposition, Vec<EngineEffect>) {
        if key == LogicalKey::Escape {
            if pressed {
                return (KeyDisposition::Consume, self.cancel());
            }
            return (KeyDisposition::Consume, Vec::new());
        }

        if key == LogicalKey::Space {
            let mut effects = Vec::new();
            if let AppMode::Hover(hover) = &mut self.mode {
                let was_held = hover.space_held;
                hover.space_held = pressed;
                hover.smooth_scroll = config.hover_smooth_scroll;
                hover.scroll_speed = config.hover_scroll_speed;
                if pressed && !was_held {
                    hover.hold_secs = 0.0;
                    if !hover.smooth_scroll && !hover.held.is_empty() {
                        let (sx, sy) = hover_scroll_direction_ints(&hover.held);
                        if sx != 0 || sy != 0 {
                            hover.scroll_rem_x = 0.0;
                            hover.scroll_rem_y = 0.0;
                            effects.push(EngineEffect::Scroll {
                                dx: sx,
                                dy: sy,
                                smooth: false,
                                phase: ScrollPhase::None,
                            });
                        }
                    }
                } else if !pressed && (!hover.smooth_scroll || !hover.held.is_empty()) {
                    emit_finish_scroll_gesture(hover.scroll_gesture, &mut effects);
                    hover.scroll_gesture = SmoothScrollGesture::Idle;
                    hover.scroll_vel_x = 0.0;
                    hover.scroll_vel_y = 0.0;
                    hover.scroll_rem_x = 0.0;
                    hover.scroll_rem_y = 0.0;
                }
            }
            return (KeyDisposition::Consume, effects);
        }

        if let Some(dir) = config.hover_direction_for_key(key) {
            let mut effects = Vec::new();
            if let AppMode::Hover(hover) = &mut self.mode {
                hover.speed_px_per_sec = config.hover_speed_px_per_sec;
                hover.acceleration = config.hover_acceleration;
                hover.smooth_scroll = config.hover_smooth_scroll;
                hover.scroll_speed = config.hover_scroll_speed;
                if pressed {
                    let newly_pressed = hover.held.insert(dir);
                    if newly_pressed && hover.space_held && !hover.smooth_scroll {
                        let (sx, sy) = hover_scroll_direction_ints(&hover.held);
                        if sx != 0 || sy != 0 {
                            hover.scroll_rem_x = 0.0;
                            hover.scroll_rem_y = 0.0;
                            effects.push(EngineEffect::Scroll {
                                dx: sx,
                                dy: sy,
                                smooth: false,
                                phase: ScrollPhase::None,
                            });
                        }
                    }
                } else {
                    hover.held.remove(&dir);
                    if hover.held.is_empty() {
                        hover.hold_secs = 0.0;
                        if !hover.smooth_scroll {
                            hover.scroll_rem_x = 0.0;
                            hover.scroll_rem_y = 0.0;
                        }
                    }
                }
            }
            return (KeyDisposition::Consume, effects);
        }

        // G presses/holds left mouse button (tap = click, hold + move = drag click).
        if key == LogicalKey::G {
            let mut effects = Vec::new();
            if let AppMode::Hover(hover) = &mut self.mode {
                if pressed {
                    if !hover.left_button_held {
                        hover.left_button_held = true;
                        effects.push(EngineEffect::SetMouseButton {
                            button: MouseButton::Left,
                            pressed: true,
                        });
                    }
                } else if hover.left_button_held {
                    hover.left_button_held = false;
                    effects.push(EngineEffect::SetMouseButton {
                        button: MouseButton::Left,
                        pressed: false,
                    });
                }
            }
            return (KeyDisposition::Consume, effects);
        }

        if let Some(action) = key.as_hover_action() {
            if pressed {
                return (
                    KeyDisposition::Consume,
                    vec![EngineEffect::PerformAction {
                        action,
                        point: None,
                    }],
                );
            }
            return (KeyDisposition::Consume, Vec::new());
        }

        // Pass through unbound keys or consume? Consuming only hover-bound keys lets users
        // still use system shortcuts if needed while preventing W/A/S/D/Arrows/G/H/Esc from typing.
        (KeyDisposition::PassThrough, Vec::new())
    }

    /// Advances Hover pointer movement (with acceleration) OR Space-held scroll wheel over `dt_secs`.
    pub fn tick_hover(&mut self, dt_secs: f32) -> Vec<EngineEffect> {
        let AppMode::Hover(hover) = &mut self.mode else {
            return Vec::new();
        };
        if dt_secs <= 0.0 || dt_secs.is_nan() {
            return Vec::new();
        }
        let dt = dt_secs.min(0.1);
        let mut effects = Vec::new();

        // 1. Scroll wheel mode when Space is held (or smooth trackpad momentum gliding to rest).
        let coasting_vel = hover.scroll_vel_x.abs() > 2.0 || hover.scroll_vel_y.abs() > 2.0;
        let smooth_coasting = !hover.space_held
            && hover.held.is_empty()
            && hover.smooth_scroll
            && (coasting_vel || hover.scroll_gesture != SmoothScrollGesture::Idle);

        if hover.space_held || smooth_coasting {
            let (dir_x, dir_y) = if hover.space_held {
                let (ix, iy) = hover_scroll_direction_ints(&hover.held);
                (f64::from(ix), f64::from(iy))
            } else {
                (0.0, 0.0)
            };

            if hover.smooth_scroll {
                let actively_scrolling = dir_x != 0.0 || dir_y != 0.0;

                // Trackpad-like glide: smooth exponential ease-in (90 ms) and graceful coast-out (160 ms).
                let target_px_per_sec = hover_scroll_rate(hover.scroll_speed, true);
                let tx = dir_x * target_px_per_sec;
                let ty = dir_y * target_px_per_sec;
                let tau = if actively_scrolling { 0.090 } else { 0.160 };
                let alpha = 1.0 - (-f64::from(dt) / tau).exp();
                hover.scroll_vel_x += (tx - hover.scroll_vel_x) * alpha;
                hover.scroll_vel_y += (ty - hover.scroll_vel_y) * alpha;

                if actively_scrolling {
                    if hover.scroll_gesture == SmoothScrollGesture::Momentum {
                        effects.push(EngineEffect::Scroll {
                            dx: 0,
                            dy: 0,
                            smooth: true,
                            phase: ScrollPhase::MomentumEnded,
                        });
                        hover.scroll_gesture = SmoothScrollGesture::Idle;
                    }

                    hover.scroll_rem_x += hover.scroll_vel_x * f64::from(dt);
                    hover.scroll_rem_y += hover.scroll_vel_y * f64::from(dt);
                    let dx = hover.scroll_rem_x.trunc() as i32;
                    let dy = hover.scroll_rem_y.trunc() as i32;
                    hover.scroll_rem_x -= f64::from(dx);
                    hover.scroll_rem_y -= f64::from(dy);

                    if dx != 0 || dy != 0 {
                        let phase = if hover.scroll_gesture == SmoothScrollGesture::Idle {
                            hover.scroll_gesture = SmoothScrollGesture::Active;
                            ScrollPhase::Began
                        } else {
                            ScrollPhase::Changed
                        };
                        effects.push(EngineEffect::Scroll {
                            dx,
                            dy,
                            smooth: true,
                            phase,
                        });
                    }
                    return effects;
                }

                // Direction keys released -> end active touch phase, then glide with momentum phases.
                if hover.scroll_gesture == SmoothScrollGesture::Active {
                    effects.push(EngineEffect::Scroll {
                        dx: 0,
                        dy: 0,
                        smooth: true,
                        phase: ScrollPhase::Ended,
                    });
                    hover.scroll_gesture = SmoothScrollGesture::Idle;
                }

                if hover.scroll_vel_x.abs() < 2.0 {
                    hover.scroll_vel_x = 0.0;
                    hover.scroll_rem_x = 0.0;
                }
                if hover.scroll_vel_y.abs() < 2.0 {
                    hover.scroll_vel_y = 0.0;
                    hover.scroll_rem_y = 0.0;
                }

                if hover.scroll_vel_x == 0.0 && hover.scroll_vel_y == 0.0 {
                    if hover.scroll_gesture == SmoothScrollGesture::Momentum {
                        effects.push(EngineEffect::Scroll {
                            dx: 0,
                            dy: 0,
                            smooth: true,
                            phase: ScrollPhase::MomentumEnded,
                        });
                        hover.scroll_gesture = SmoothScrollGesture::Idle;
                    }
                    return effects;
                }

                hover.scroll_rem_x += hover.scroll_vel_x * f64::from(dt);
                hover.scroll_rem_y += hover.scroll_vel_y * f64::from(dt);
                let dx = hover.scroll_rem_x.trunc() as i32;
                let dy = hover.scroll_rem_y.trunc() as i32;
                hover.scroll_rem_x -= f64::from(dx);
                hover.scroll_rem_y -= f64::from(dy);

                if dx != 0 || dy != 0 {
                    let phase = if hover.scroll_gesture == SmoothScrollGesture::Idle {
                        hover.scroll_gesture = SmoothScrollGesture::Momentum;
                        ScrollPhase::MomentumBegan
                    } else {
                        ScrollPhase::MomentumChanged
                    };
                    effects.push(EngineEffect::Scroll {
                        dx,
                        dy,
                        smooth: true,
                        phase,
                    });
                }
                return effects;
            } else {
                // Instant discrete scrolling: zero inertia, stops immediately on key release.
                if hover.scroll_gesture != SmoothScrollGesture::Idle {
                    emit_finish_scroll_gesture(hover.scroll_gesture, &mut effects);
                    hover.scroll_gesture = SmoothScrollGesture::Idle;
                }
                hover.scroll_vel_x = 0.0;
                hover.scroll_vel_y = 0.0;
                if dir_x == 0.0 && dir_y == 0.0 {
                    hover.scroll_rem_x = 0.0;
                    hover.scroll_rem_y = 0.0;
                    return effects;
                }
                let lines_per_sec = hover_scroll_rate(hover.scroll_speed, false);
                hover.scroll_rem_x += dir_x * lines_per_sec * f64::from(dt);
                hover.scroll_rem_y += dir_y * lines_per_sec * f64::from(dt);
                let dx = hover.scroll_rem_x.trunc() as i32;
                let dy = hover.scroll_rem_y.trunc() as i32;
                hover.scroll_rem_x -= f64::from(dx);
                hover.scroll_rem_y -= f64::from(dy);

                if dx != 0 || dy != 0 {
                    effects.push(EngineEffect::Scroll {
                        dx,
                        dy,
                        smooth: false,
                        phase: ScrollPhase::None,
                    });
                }
                return effects;
            }
        }

        // 2. Normal Hover pointer movement (Space not held).
        if hover.scroll_gesture != SmoothScrollGesture::Idle {
            emit_finish_scroll_gesture(hover.scroll_gesture, &mut effects);
            hover.scroll_gesture = SmoothScrollGesture::Idle;
        }
        if hover.held.is_empty() {
            hover.hold_secs = 0.0;
            return effects;
        }
        hover.scroll_vel_x = 0.0;
        hover.scroll_vel_y = 0.0;
        hover.scroll_rem_x = 0.0;
        hover.scroll_rem_y = 0.0;

        let mut vx: f64 = 0.0;
        let mut vy: f64 = 0.0;
        if hover.held.contains(&HoverDirection::Left) {
            vx -= 1.0;
        }
        if hover.held.contains(&HoverDirection::Right) {
            vx += 1.0;
        }
        if hover.held.contains(&HoverDirection::Up) {
            vy -= 1.0;
        }
        if hover.held.contains(&HoverDirection::Down) {
            vy += 1.0;
        }
        let mag = (vx * vx + vy * vy).sqrt();
        if mag <= f64::EPSILON {
            hover.hold_secs = 0.0;
            return effects;
        }
        let base = f64::from(hover.speed_px_per_sec);
        let accel = f64::from(hover.acceleration.max(0.0));
        let eff_speed = if accel <= 1e-4 {
            base
        } else {
            let start_speed = base * 0.60;
            let max_speed = base * (1.0 + accel * 0.35);
            (start_speed + base * accel * 0.55 * f64::from(hover.hold_secs)).min(max_speed)
        };
        hover.hold_secs = (hover.hold_secs + dt).min(10.0);

        let dist = eff_speed * f64::from(dt);
        effects.push(EngineEffect::MovePointerRelative {
            dx: (vx / mag) * dist,
            dy: (vy / mag) * dist,
            dragging: hover.left_button_held,
        });
        effects
    }
}

fn emit_finish_scroll_gesture(gesture: SmoothScrollGesture, effects: &mut Vec<EngineEffect>) {
    match gesture {
        SmoothScrollGesture::Idle => {}
        SmoothScrollGesture::Active => effects.push(EngineEffect::Scroll {
            dx: 0,
            dy: 0,
            smooth: true,
            phase: ScrollPhase::Ended,
        }),
        SmoothScrollGesture::Momentum => effects.push(EngineEffect::Scroll {
            dx: 0,
            dy: 0,
            smooth: true,
            phase: ScrollPhase::MomentumEnded,
        }),
    }
}

/// Maps the Hover scroll speed slider (`0.0..=20.0`) onto a smooth two-segment exponential curve
/// anchored at the midpoint (`10.0` = medium, matching the previous max speed):
/// - `smooth == true`: points/pixels per second (`120.0` at 0 -> `4,500.0` at 10 -> `18,000.0` at 20).
/// - `smooth == false`: discrete wheel lines per second (`3.0` at 0 -> `95.0` at 10 -> `380.0` at 20).
pub fn hover_scroll_rate(scroll_speed: f32, smooth: bool) -> f64 {
    let span = f64::from(MAX_SCROLL_SPEED - MIN_SCROLL_SPEED).max(1.0);
    let t = ((f64::from(scroll_speed) - f64::from(MIN_SCROLL_SPEED)) / span).clamp(0.0, 1.0);
    let (min_rate, mid_rate, max_rate): (f64, f64, f64) = if smooth {
        (120.0, 4500.0, 18000.0)
    } else {
        (3.0, 95.0, 380.0)
    };
    if t <= 0.5 {
        let u = t * 2.0;
        min_rate * (mid_rate / min_rate).powf(u)
    } else {
        let u = (t - 0.5) * 2.0;
        mid_rate * (max_rate / mid_rate).powf(u)
    }
}

/// Converts held Hover movement directions to canonical scroll sign integers
/// (`dy > 0` up, `dy < 0` down, `dx < 0` left, `dx > 0` right).
fn hover_scroll_direction_ints(held: &BTreeSet<HoverDirection>) -> (i32, i32) {
    let mut sx = 0i32;
    let mut sy = 0i32;
    if held.contains(&HoverDirection::Left) {
        sx -= 1;
    }
    if held.contains(&HoverDirection::Right) {
        sx += 1;
    }
    if held.contains(&HoverDirection::Up) {
        sy += 1;
    }
    if held.contains(&HoverDirection::Down) {
        sy -= 1;
    }
    (sx, sy)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::keys::ModifierFamily;

    fn display() -> Rect {
        Rect::new(0.0, 0.0, 2000.0, 1200.0)
    }

    #[test]
    fn quick_mode_left_and_right_click_immediately_on_third_key() {
        let mut engine = InputEngine::new();
        let cfg = Config {
            click_mode: ClickMode::Quick,
            quick_modifier_family: ModifierFamily::Command,
            ..Config::default()
        };

        // Tap Left Command -> opens QuickLeft
        engine.on_modifier_event(ModifierKey::LeftCommand, true, 100, display(), &cfg);
        let eff = engine.on_modifier_event(ModifierKey::LeftCommand, false, 180, display(), &cfg);
        assert!(matches!(
            eff.as_slice(),
            [EngineEffect::ShowOverlay {
                session: GridSession {
                    intent: GridIntent::QuickLeft,
                    stage: GridStage::AwaitingColumn,
                    ..
                },
                ..
            }]
        ));

        // Press G, G, Q -> immediate left click at (col=4, row=14, sub=(0,0))!
        let (d1, e1) = engine.on_key_event(LogicalKey::G, true, &cfg);
        assert_eq!(d1, KeyDisposition::Consume);
        assert!(matches!(
            e1.as_slice(),
            [EngineEffect::UpdateOverlay {
                session: GridSession {
                    stage: GridStage::AwaitingRow { col: 4 },
                    ..
                }
            }]
        ));

        let (d2, e2) = engine.on_key_event(LogicalKey::G, true, &cfg);
        assert_eq!(d2, KeyDisposition::Consume);
        assert!(matches!(
            e2.as_slice(),
            [EngineEffect::UpdateOverlay {
                session: GridSession {
                    stage: GridStage::AwaitingSubCell { col: 4, row: 14 },
                    ..
                }
            }]
        ));

        let (d3, e3) = engine.on_key_event(LogicalKey::Q, true, &cfg);
        assert_eq!(d3, KeyDisposition::Consume);
        assert_eq!(engine.mode(), &AppMode::Idle);
        assert_eq!(e3.len(), 2);
        assert_eq!(e3[0], EngineEffect::HideOverlay);
        assert!(matches!(
            e3[1],
            EngineEffect::PerformAction {
                action: MouseAction::LeftClick,
                point: Some(_)
            }
        ));

        // Tap Right Command -> QuickRight -> immediate RightClick on 3rd key.
        engine.on_modifier_event(ModifierKey::RightCommand, true, 300, display(), &cfg);
        let eff_r =
            engine.on_modifier_event(ModifierKey::RightCommand, false, 360, display(), &cfg);
        assert!(matches!(
            eff_r.as_slice(),
            [EngineEffect::ShowOverlay {
                session: GridSession {
                    intent: GridIntent::QuickRight,
                    ..
                },
                ..
            }]
        ));
        engine.on_key_event(LogicalKey::A, true, &cfg);
        engine.on_key_event(LogicalKey::Q, true, &cfg);
        let (_, e_right) = engine.on_key_event(LogicalKey::Slash, true, &cfg);
        assert!(matches!(
            e_right.as_slice(),
            [
                EngineEffect::HideOverlay,
                EngineEffect::PerformAction {
                    action: MouseAction::RightClick,
                    point: Some(_)
                }
            ]
        ));
    }

    #[test]
    fn standard_mode_supports_all_actions_and_backspace_and_esc() {
        let mut engine = InputEngine::new();
        let cfg = Config::default();

        // Tap Left Command -> Standard mode
        engine.on_modifier_event(ModifierKey::LeftCommand, true, 10, display(), &cfg);
        engine.on_modifier_event(ModifierKey::LeftCommand, false, 50, display(), &cfg);

        // Select col D (2), row D (12), subcell E (2, 0)
        engine.on_key_event(LogicalKey::D, true, &cfg);
        engine.on_key_event(LogicalKey::D, true, &cfg);
        let (_, e_sub) = engine.on_key_event(LogicalKey::E, true, &cfg);
        assert!(matches!(
            e_sub.as_slice(),
            [
                EngineEffect::MovePointer { .. },
                EngineEffect::UpdateOverlay {
                    session: GridSession {
                        stage: GridStage::AwaitingAction {
                            col: 2,
                            row: 12,
                            sub_col: 2,
                            sub_row: 0
                        },
                        ..
                    }
                }
            ]
        ));

        // Backspace steps back one level at a time
        engine.on_key_event(LogicalKey::Backspace, true, &cfg);
        assert!(matches!(
            engine.mode(),
            AppMode::Grid(GridSession {
                stage: GridStage::AwaitingSubCell { col: 2, row: 12 },
                ..
            })
        ));
        engine.on_key_event(LogicalKey::Backspace, true, &cfg);
        assert!(matches!(
            engine.mode(),
            AppMode::Grid(GridSession {
                stage: GridStage::AwaitingRow { col: 2 },
                ..
            })
        ));
        engine.on_key_event(LogicalKey::Backspace, true, &cfg);
        assert!(matches!(
            engine.mode(),
            AppMode::Grid(GridSession {
                stage: GridStage::AwaitingColumn,
                ..
            })
        ));

        // Re-select and press T for triple click
        engine.on_key_event(LogicalKey::A, true, &cfg);
        engine.on_key_event(LogicalKey::Q, true, &cfg);
        engine.on_key_event(LogicalKey::Q, true, &cfg);
        let (_, e_act) = engine.on_key_event(LogicalKey::T, true, &cfg);
        assert!(matches!(
            e_act.as_slice(),
            [
                EngineEffect::HideOverlay,
                EngineEffect::PerformAction {
                    action: MouseAction::TripleClick,
                    point: Some(_)
                }
            ]
        ));
        assert_eq!(engine.mode(), &AppMode::Idle);

        // Open again and cancel with Esc
        engine.on_modifier_event(ModifierKey::LeftCommand, true, 100, display(), &cfg);
        engine.on_modifier_event(ModifierKey::LeftCommand, false, 150, display(), &cfg);
        let (_, e_esc) = engine.on_key_event(LogicalKey::Escape, true, &cfg);
        assert_eq!(e_esc, vec![EngineEffect::HideOverlay]);
        assert_eq!(engine.mode(), &AppMode::Idle);
    }

    #[test]
    fn hover_mode_moves_while_held_stops_on_release_and_clicks() {
        let mut engine = InputEngine::new();
        let cfg = Config {
            hover_acceleration: 0.0,
            ..Config::default()
        };

        // Tap Left Option -> enter Hover mode
        engine.on_modifier_event(ModifierKey::LeftOption, true, 100, display(), &cfg);
        let eff = engine.on_modifier_event(ModifierKey::LeftOption, false, 180, display(), &cfg);
        assert_eq!(eff, vec![EngineEffect::HoverStateChanged { active: true }]);

        // Hold W and Right Arrow (both WASD and Arrows work simultaneously)
        let (d_w, _) = engine.on_key_event(LogicalKey::W, true, &cfg);
        let (d_r, _) = engine.on_key_event(LogicalKey::ArrowRight, true, &cfg);
        assert_eq!(d_w, KeyDisposition::Consume);
        assert_eq!(d_r, KeyDisposition::Consume);

        // Diagonal speed is normalized
        let step = engine.tick_hover(0.05).into_iter().next().unwrap();
        if let EngineEffect::MovePointerRelative { dx, dy, dragging } = step {
            assert!(!dragging);
            assert!(dx > 0.0 && dy < 0.0);
            let dist = (dx * dx + dy * dy).sqrt();
            let expected = f64::from(cfg.hover_speed_px_per_sec) * 0.05;
            assert!((dist - expected).abs() < 1e-4);
        } else {
            panic!("expected relative move");
        }

        // Release both -> stops immediately
        engine.on_key_event(LogicalKey::W, false, &cfg);
        engine.on_key_event(LogicalKey::ArrowRight, false, &cfg);
        assert!(engine.tick_hover(0.05).is_empty());

        // G presses and releases left mouse button (click or hold-to-drag); H right-clicks.
        let (_, e_g_down) = engine.on_key_event(LogicalKey::G, true, &cfg);
        assert_eq!(
            e_g_down,
            vec![EngineEffect::SetMouseButton {
                button: MouseButton::Left,
                pressed: true
            }]
        );
        let (_, e_g_up) = engine.on_key_event(LogicalKey::G, false, &cfg);
        assert_eq!(
            e_g_up,
            vec![EngineEffect::SetMouseButton {
                button: MouseButton::Left,
                pressed: false
            }]
        );
        let (_, e_h) = engine.on_key_event(LogicalKey::H, true, &cfg);
        assert_eq!(
            e_h,
            vec![EngineEffect::PerformAction {
                action: MouseAction::RightClick,
                point: None
            }]
        );
        let (_, e_b) = engine.on_key_event(LogicalKey::B, true, &cfg);
        assert_eq!(
            e_b,
            vec![EngineEffect::PerformAction {
                action: MouseAction::MiddleClick,
                point: None
            }]
        );
        assert!(matches!(engine.mode(), AppMode::Hover(_)));

        // Tap Left Option again -> exits Hover mode
        engine.on_modifier_event(ModifierKey::LeftOption, true, 300, display(), &cfg);
        let exit = engine.on_modifier_event(ModifierKey::LeftOption, false, 350, display(), &cfg);
        assert_eq!(
            exit,
            vec![EngineEffect::HoverStateChanged { active: false }]
        );
        assert_eq!(engine.mode(), &AppMode::Idle);
    }

    #[test]
    fn hover_acceleration_ramps_while_held_and_resets_on_release() {
        let mut engine = InputEngine::new();
        let cfg = Config {
            hover_speed_px_per_sec: 600.0,
            hover_acceleration: 5.0,
            ..Config::default()
        };
        engine.toggle_hover(&cfg);
        engine.on_key_event(LogicalKey::D, true, &cfg);

        let first = match engine.tick_hover(0.05).into_iter().next().unwrap() {
            EngineEffect::MovePointerRelative { dx, .. } => dx,
            _ => panic!("expected move"),
        };
        for _ in 0..8 {
            let _ = engine.tick_hover(0.05);
        }
        let later = match engine.tick_hover(0.05).into_iter().next().unwrap() {
            EngineEffect::MovePointerRelative { dx, .. } => dx,
            _ => panic!("expected move"),
        };
        assert!(later > first * 1.5);

        // Release and press again -> resets back to initial precise speed.
        engine.on_key_event(LogicalKey::D, false, &cfg);
        engine.on_key_event(LogicalKey::D, true, &cfg);
        let restarted = match engine.tick_hover(0.05).into_iter().next().unwrap() {
            EngineEffect::MovePointerRelative { dx, .. } => dx,
            _ => panic!("expected move"),
        };
        assert!((restarted - first).abs() < 1e-4);
    }

    #[test]
    fn hover_space_plus_direction_scrolls_instant_and_smooth() {
        // 1. Instant scrolling: immediate notch on press, zero coasting on release.
        let mut engine = InputEngine::new();
        let instant_cfg = Config {
            hover_smooth_scroll: false,
            hover_scroll_speed: 6.0,
            ..Config::default()
        };
        engine.toggle_hover(&instant_cfg);
        let (d_sp, _) = engine.on_key_event(LogicalKey::Space, true, &instant_cfg);
        assert_eq!(d_sp, KeyDisposition::Consume);

        // Up bind (W) scrolls up (dy > 0) immediately without moving the pointer.
        let (_, eff_up) = engine.on_key_event(LogicalKey::W, true, &instant_cfg);
        assert_eq!(
            eff_up,
            vec![EngineEffect::Scroll {
                dx: 0,
                dy: 1,
                smooth: false,
                phase: ScrollPhase::None,
            }]
        );
        // Sustained hold continues scrolling up at the configured instant rate.
        let mut saw_instant_up = false;
        for _ in 0..8 {
            for eff in engine.tick_hover(0.08) {
                if let EngineEffect::Scroll {
                    dx: 0,
                    dy,
                    smooth: false,
                    phase: ScrollPhase::None,
                } = eff
                    && dy > 0
                {
                    saw_instant_up = true;
                }
            }
        }
        assert!(saw_instant_up);
        // Release W -> instant stop (no coasting).
        engine.on_key_event(LogicalKey::W, false, &instant_cfg);
        assert!(engine.tick_hover(0.05).is_empty());

        // Down bind (ArrowDown) scrolls down (dy < 0).
        let (_, eff_down) = engine.on_key_event(LogicalKey::ArrowDown, true, &instant_cfg);
        assert_eq!(
            eff_down,
            vec![EngineEffect::Scroll {
                dx: 0,
                dy: -1,
                smooth: false,
                phase: ScrollPhase::None,
            }]
        );
        engine.on_key_event(LogicalKey::ArrowDown, false, &instant_cfg);
        engine.on_key_event(LogicalKey::Space, false, &instant_cfg);

        // 2. Smooth scrolling: authentic Began -> Changed -> Ended -> MomentumBegan -> MomentumChanged -> MomentumEnded.
        let smooth_cfg = Config {
            hover_smooth_scroll: true,
            hover_scroll_speed: 10.0,
            ..Config::default()
        };
        engine.on_key_event(LogicalKey::Space, true, &smooth_cfg);
        engine.on_key_event(LogicalKey::S, true, &smooth_cfg);
        let mut phases = Vec::new();
        for _ in 0..12 {
            for eff in engine.tick_hover(0.016) {
                if let EngineEffect::Scroll {
                    dx: 0,
                    dy,
                    smooth: true,
                    phase,
                } = eff
                {
                    assert!(dy < 0);
                    phases.push(phase);
                }
            }
        }
        assert_eq!(phases.first(), Some(&ScrollPhase::Began));
        assert!(phases.contains(&ScrollPhase::Changed));

        // Release S while Space still held -> emits Ended, then glides with Momentum phases to MomentumEnded.
        engine.on_key_event(LogicalKey::S, false, &smooth_cfg);
        let mut coast_phases = Vec::new();
        for _ in 0..160 {
            for eff in engine.tick_hover(0.016) {
                if let EngineEffect::Scroll {
                    smooth: true,
                    phase,
                    ..
                } = eff
                {
                    coast_phases.push(phase);
                }
            }
        }
        assert_eq!(coast_phases.first(), Some(&ScrollPhase::Ended));
        assert!(coast_phases.contains(&ScrollPhase::MomentumBegan));
        assert!(coast_phases.contains(&ScrollPhase::MomentumChanged));
        assert_eq!(coast_phases.last(), Some(&ScrollPhase::MomentumEnded));
        assert!(engine.tick_hover(0.016).is_empty());

        // Exiting Hover mode mid-scroll via Esc always closes the active gesture cleanly.
        engine.on_key_event(LogicalKey::S, true, &smooth_cfg);
        for _ in 0..8 {
            let _ = engine.tick_hover(0.016);
        }
        let (_, esc_eff) = engine.on_key_event(LogicalKey::Escape, true, &smooth_cfg);
        assert_eq!(
            esc_eff,
            vec![
                EngineEffect::Scroll {
                    dx: 0,
                    dy: 0,
                    smooth: true,
                    phase: ScrollPhase::Ended,
                },
                EngineEffect::HoverStateChanged { active: false },
            ]
        );
    }

    #[test]
    fn hover_scroll_speed_curve_is_slow_at_min_and_fast_at_max() {
        let smooth_min = hover_scroll_rate(MIN_SCROLL_SPEED, true);
        let smooth_mid = hover_scroll_rate(10.0, true);
        let smooth_max = hover_scroll_rate(MAX_SCROLL_SPEED, true);
        assert!((smooth_min - 120.0).abs() < 1e-4);
        assert!((smooth_mid - 4500.0).abs() < 1e-4);
        assert!((smooth_max - 18000.0).abs() < 1e-4);

        let instant_min = hover_scroll_rate(MIN_SCROLL_SPEED, false);
        let instant_mid = hover_scroll_rate(10.0, false);
        let instant_max = hover_scroll_rate(MAX_SCROLL_SPEED, false);
        assert!((instant_min - 3.0).abs() < 1e-4);
        assert!((instant_mid - 95.0).abs() < 1e-4);
        assert!((instant_max - 380.0).abs() < 1e-4);
    }

    #[test]
    fn hover_hold_g_drags_ignores_repeat_and_releases_on_exit() {
        let mut engine = InputEngine::new();
        let cfg = Config::default();
        engine.toggle_hover(&cfg);

        // Press G -> emits Left Down once; OS auto-repeat presses are ignored.
        let (d1, e1) = engine.on_key_event(LogicalKey::G, true, &cfg);
        assert_eq!(d1, KeyDisposition::Consume);
        assert_eq!(
            e1,
            vec![EngineEffect::SetMouseButton {
                button: MouseButton::Left,
                pressed: true
            }]
        );
        let (d_rep, e_rep) = engine.on_key_event(LogicalKey::G, true, &cfg);
        assert_eq!(d_rep, KeyDisposition::Consume);
        assert!(e_rep.is_empty());

        // Move while holding G -> MovePointerRelative reports dragging = true.
        engine.on_key_event(LogicalKey::D, true, &cfg);
        assert!(matches!(
            engine.tick_hover(0.05).as_slice(),
            [EngineEffect::MovePointerRelative {
                dx,
                dy: _,
                dragging: true
            }] if *dx > 0.0
        ));

        // Release G -> emits Left Up; continued movement has dragging = false.
        let (_, e_up) = engine.on_key_event(LogicalKey::G, false, &cfg);
        assert_eq!(
            e_up,
            vec![EngineEffect::SetMouseButton {
                button: MouseButton::Left,
                pressed: false
            }]
        );
        assert!(matches!(
            engine.tick_hover(0.05).as_slice(),
            [EngineEffect::MovePointerRelative {
                dragging: false,
                ..
            }]
        ));

        // Pressing Esc while still holding G safely releases the left button before exiting.
        engine.on_key_event(LogicalKey::G, true, &cfg);
        let (_, e_esc) = engine.on_key_event(LogicalKey::Escape, true, &cfg);
        assert_eq!(
            e_esc,
            vec![
                EngineEffect::SetMouseButton {
                    button: MouseButton::Left,
                    pressed: false
                },
                EngineEffect::HoverStateChanged { active: false },
            ]
        );
        assert_eq!(engine.mode(), &AppMode::Idle);
    }

    #[test]
    fn b_middle_clicks_in_standard_mode_only_not_quick_mode() {
        let mut engine = InputEngine::new();

        // 1. Quick mode: B is NOT a middle-click override; it remains a normal row/sub-cell selection key.
        let quick_cfg = Config {
            click_mode: ClickMode::Quick,
            quick_modifier_family: ModifierFamily::Command,
            ..Config::default()
        };
        engine.on_modifier_event(ModifierKey::LeftCommand, true, 100, display(), &quick_cfg);
        engine.on_modifier_event(ModifierKey::LeftCommand, false, 150, display(), &quick_cfg);
        let (db, eb) = engine.on_key_event(LogicalKey::B, true, &quick_cfg);
        assert_eq!(db, KeyDisposition::Consume);
        assert!(eb.is_empty());
        engine.on_key_event(LogicalKey::G, true, &quick_cfg);
        engine.on_key_event(LogicalKey::B, true, &quick_cfg); // row 24
        let (_, e_click) = engine.on_key_event(LogicalKey::B, true, &quick_cfg); // sub-cell B
        assert!(matches!(
            e_click.as_slice(),
            [
                EngineEffect::HideOverlay,
                EngineEffect::PerformAction {
                    action: MouseAction::LeftClick,
                    point: Some(_),
                }
            ]
        ));
        assert_eq!(engine.mode(), &AppMode::Idle);

        // 2. Standard mode: tap Left Command -> G, G, Q -> B -> MiddleClick.
        let std_cfg = Config::default();
        engine.on_modifier_event(ModifierKey::LeftCommand, true, 200, display(), &std_cfg);
        engine.on_modifier_event(ModifierKey::LeftCommand, false, 250, display(), &std_cfg);
        engine.on_key_event(LogicalKey::G, true, &std_cfg);
        engine.on_key_event(LogicalKey::G, true, &std_cfg);
        engine.on_key_event(LogicalKey::Q, true, &std_cfg);
        let (_, e_std_mid) = engine.on_key_event(LogicalKey::B, true, &std_cfg);
        assert!(matches!(
            e_std_mid.as_slice(),
            [
                EngineEffect::HideOverlay,
                EngineEffect::PerformAction {
                    action: MouseAction::MiddleClick,
                    point: Some(_),
                }
            ]
        ));
        assert_eq!(engine.mode(), &AppMode::Idle);
    }

    #[test]
    fn cmd_c_does_not_open_grid_mode() {
        let mut engine = InputEngine::new();
        let cfg = Config::default();

        engine.on_modifier_event(ModifierKey::LeftCommand, true, 100, display(), &cfg);
        let (disp, _) = engine.on_key_event(LogicalKey::C, true, &cfg);
        assert_eq!(disp, KeyDisposition::PassThrough);
        let eff = engine.on_modifier_event(ModifierKey::LeftCommand, false, 200, display(), &cfg);
        assert!(eff.is_empty());
        assert_eq!(engine.mode(), &AppMode::Idle);
    }

    #[test]
    fn overlay_popup_delay_waits_preserves_progress_and_cancels_cleanly() {
        let mut engine = InputEngine::new();
        let cfg = Config {
            overlay_delay_ms: 400,
            fade_in_enabled: true,
            ..Config::default()
        };

        // Trigger Grid mode: enters Grid immediately, but delays visual ShowOverlay by 400 ms.
        let eff = engine.toggle_grid(GridIntent::Standard, display(), &cfg);
        assert!(eff.is_empty());
        assert!(engine.has_pending_overlay());
        assert!(matches!(engine.mode(), AppMode::Grid(_)));

        // Typing a column key during the delay advances stage without emitting UpdateOverlay.
        let (disp, e_col) = engine.on_key_event(LogicalKey::G, true, &cfg);
        assert_eq!(disp, KeyDisposition::Consume);
        assert!(e_col.is_empty());

        // Partial tick (200 ms) does not show yet.
        assert_eq!(engine.tick_overlay_delay(0.20), None);
        assert!(engine.has_pending_overlay());

        // Remaining tick (250 ms) fires ShowOverlay with the already-selected column G.
        let shown = engine.tick_overlay_delay(0.25);
        assert!(!engine.has_pending_overlay());
        assert!(matches!(
            shown,
            Some(EngineEffect::ShowOverlay {
                session: GridSession {
                    stage: GridStage::AwaitingRow { col: 4 },
                    ..
                },
                animate_fade: true
            })
        ));

        // Esc hides the now-visible overlay.
        let (_, e_esc) = engine.on_key_event(LogicalKey::Escape, true, &cfg);
        assert_eq!(e_esc, vec![EngineEffect::HideOverlay]);

        // Cancelling during the delay suppresses ShowOverlay completely.
        let eff2 = engine.toggle_grid(GridIntent::Standard, display(), &cfg);
        assert!(eff2.is_empty());
        assert_eq!(engine.tick_overlay_delay(0.10), None);
        let (_, e_cancel) = engine.on_key_event(LogicalKey::Escape, true, &cfg);
        assert!(e_cancel.is_empty());
        assert_eq!(engine.tick_overlay_delay(0.50), None);
        assert_eq!(engine.mode(), &AppMode::Idle);
    }

    #[test]
    fn hover_activation_delay_waits_and_cancels_cleanly() {
        let mut engine = InputEngine::new();
        let cfg = Config {
            hover_delay_ms: 350,
            ..Config::default()
        };

        // Tap Hover hotkey -> queued, still Idle until 350 ms elapses.
        let eff = engine.toggle_hover(&cfg);
        assert!(eff.is_empty());
        assert!(engine.has_pending_hover());
        assert_eq!(engine.mode(), &AppMode::Idle);

        // Partial tick does not activate yet.
        assert_eq!(engine.tick_hover_delay(0.20), None);
        assert!(engine.has_pending_hover());
        assert_eq!(engine.mode(), &AppMode::Idle);

        // Remaining tick activates Hover mode.
        assert_eq!(
            engine.tick_hover_delay(0.20),
            Some(EngineEffect::HoverStateChanged { active: true })
        );
        assert!(!engine.has_pending_hover());
        assert!(matches!(engine.mode(), AppMode::Hover(_)));

        // Exiting Hover mode is immediate (never delayed).
        assert_eq!(
            engine.toggle_hover(&cfg),
            vec![EngineEffect::HoverStateChanged { active: false }]
        );
        assert_eq!(engine.mode(), &AppMode::Idle);

        // Tapping Hover hotkey again during the delay cancels pending activation.
        assert!(engine.toggle_hover(&cfg).is_empty());
        assert!(engine.has_pending_hover());
        assert!(engine.toggle_hover(&cfg).is_empty());
        assert!(!engine.has_pending_hover());
        assert_eq!(engine.tick_hover_delay(0.50), None);
        assert_eq!(engine.mode(), &AppMode::Idle);

        // Pressing Esc during the delay cancels pending activation without consuming Esc.
        assert!(engine.toggle_hover(&cfg).is_empty());
        let (disp, _) = engine.on_key_event(LogicalKey::Escape, true, &cfg);
        assert_eq!(disp, KeyDisposition::PassThrough);
        assert!(!engine.has_pending_hover());
        assert_eq!(engine.tick_hover_delay(0.50), None);
    }
}

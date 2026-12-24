use std::collections::BTreeSet;

use crate::core::config::{ClickMode, Config};
use crate::core::grid::{Point, Rect, subcell_center};
use crate::core::keys::{HoverDirection, LogicalKey, ModifierKey, ModifierSide, MouseAction};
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

/// Active Hover mode state.
#[derive(Debug, Clone, PartialEq)]
pub struct HoverSession {
    pub held: BTreeSet<HoverDirection>,
    pub speed_px_per_sec: f32,
    pub acceleration: f32,
    pub hold_secs: f32,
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
    },
    PerformAction {
        action: MouseAction,
        point: Option<Point>,
    },
    HoverStateChanged {
        active: bool,
    },
}

/// Pure, deterministic state machine coordinating solo-tap detection, Grid mode, and Hover mode.
#[derive(Debug, Clone, Default)]
pub struct InputEngine {
    mode: AppMode,
    tap_detector: SoloTapDetector,
    suspended_for_capture: bool,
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
        let mut effects = Vec::new();
        match &self.mode {
            AppMode::Grid(current) if current.intent == intent => {
                self.mode = AppMode::Idle;
                effects.push(EngineEffect::HideOverlay);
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
                effects.push(EngineEffect::UpdateOverlay { session: updated });
                return effects;
            }
            AppMode::Hover(_) => {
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
        effects.push(EngineEffect::ShowOverlay {
            session,
            animate_fade: config.fade_in_enabled,
        });
        effects
    }

    /// Explicitly toggles Hover mode on or off.
    pub fn toggle_hover(&mut self, config: &Config) -> Vec<EngineEffect> {
        let mut effects = Vec::new();
        match &self.mode {
            AppMode::Hover(_) => {
                self.mode = AppMode::Idle;
                effects.push(EngineEffect::HoverStateChanged { active: false });
            }
            AppMode::Grid(_) => {
                effects.push(EngineEffect::HideOverlay);
                self.mode = AppMode::Hover(HoverSession {
                    held: BTreeSet::new(),
                    speed_px_per_sec: config.hover_speed_px_per_sec,
                    acceleration: config.hover_acceleration,
                    hold_secs: 0.0,
                });
                effects.push(EngineEffect::HoverStateChanged { active: true });
            }
            AppMode::Idle => {
                self.mode = AppMode::Hover(HoverSession {
                    held: BTreeSet::new(),
                    speed_px_per_sec: config.hover_speed_px_per_sec,
                    acceleration: config.hover_acceleration,
                    hold_secs: 0.0,
                });
                effects.push(EngineEffect::HoverStateChanged { active: true });
            }
        }
        effects
    }

    /// Cancels whichever mode is currently active and returns to Idle.
    pub fn cancel(&mut self) -> Vec<EngineEffect> {
        let mut effects = Vec::new();
        match self.mode {
            AppMode::Idle => {}
            AppMode::Grid(_) => {
                self.mode = AppMode::Idle;
                effects.push(EngineEffect::HideOverlay);
            }
            AppMode::Hover(_) => {
                self.mode = AppMode::Idle;
                effects.push(EngineEffect::HoverStateChanged { active: false });
            }
        }
        effects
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
            AppMode::Idle => (KeyDisposition::PassThrough, Vec::new()),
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
                return (
                    KeyDisposition::Consume,
                    vec![EngineEffect::UpdateOverlay { session }],
                );
            }
            return (KeyDisposition::Consume, Vec::new());
        }

        match session.stage {
            GridStage::AwaitingColumn => {
                if let Some(col) = key.as_column_index() {
                    session.stage = GridStage::AwaitingRow { col };
                    self.mode = AppMode::Grid(session);
                    return (
                        KeyDisposition::Consume,
                        vec![EngineEffect::UpdateOverlay { session }],
                    );
                }
            }
            GridStage::AwaitingRow { col } => {
                if let Some(row) = key.as_row_index() {
                    session.stage = GridStage::AwaitingSubCell { col, row };
                    self.mode = AppMode::Grid(session);
                    return (
                        KeyDisposition::Consume,
                        vec![EngineEffect::UpdateOverlay { session }],
                    );
                }
            }
            GridStage::AwaitingSubCell { col, row } => {
                if let Some((sub_col, sub_row)) = key.as_subgrid_coord()
                    && let Some(point) = subcell_center(session.display, col, row, sub_col, sub_row)
                {
                    match session.intent {
                        GridIntent::QuickLeft => {
                            self.mode = AppMode::Idle;
                            return (
                                KeyDisposition::Consume,
                                vec![
                                    EngineEffect::HideOverlay,
                                    EngineEffect::PerformAction {
                                        action: MouseAction::LeftClick,
                                        point: Some(point),
                                    },
                                ],
                            );
                        }
                        GridIntent::QuickRight => {
                            self.mode = AppMode::Idle;
                            return (
                                KeyDisposition::Consume,
                                vec![
                                    EngineEffect::HideOverlay,
                                    EngineEffect::PerformAction {
                                        action: MouseAction::RightClick,
                                        point: Some(point),
                                    },
                                ],
                            );
                        }
                        GridIntent::Standard => {
                            session.stage = GridStage::AwaitingAction {
                                col,
                                row,
                                sub_col,
                                sub_row,
                            };
                            self.mode = AppMode::Grid(session);
                            return (
                                KeyDisposition::Consume,
                                vec![
                                    EngineEffect::MovePointer { point },
                                    EngineEffect::UpdateOverlay { session },
                                ],
                            );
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
                    self.mode = AppMode::Idle;
                    return (
                        KeyDisposition::Consume,
                        vec![
                            EngineEffect::HideOverlay,
                            EngineEffect::PerformAction { action, point },
                        ],
                    );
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

        if let Some(dir) = config.hover_direction_for_key(key) {
            if let AppMode::Hover(hover) = &mut self.mode {
                hover.speed_px_per_sec = config.hover_speed_px_per_sec;
                hover.acceleration = config.hover_acceleration;
                if pressed {
                    hover.held.insert(dir);
                } else {
                    hover.held.remove(&dir);
                    if hover.held.is_empty() {
                        hover.hold_secs = 0.0;
                    }
                }
            }
            return (KeyDisposition::Consume, Vec::new());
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

    /// Advances smooth pointer movement (with optional acceleration ramp) over `dt_secs`.
    pub fn tick_hover(&mut self, dt_secs: f32) -> Option<EngineEffect> {
        let AppMode::Hover(hover) = &mut self.mode else {
            return None;
        };
        if hover.held.is_empty() || dt_secs <= 0.0 || dt_secs.is_nan() {
            hover.hold_secs = 0.0;
            return None;
        }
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
            return None;
        }
        let dt = dt_secs.min(0.1);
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
        Some(EngineEffect::MovePointerRelative {
            dx: (vx / mag) * dist,
            dy: (vy / mag) * dist,
        })
    }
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
        let step = engine.tick_hover(0.05).unwrap();
        if let EngineEffect::MovePointerRelative { dx, dy } = step {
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
        assert_eq!(engine.tick_hover(0.05), None);

        // G left-clicks, H right-clicks, staying in Hover mode
        let (_, e_g) = engine.on_key_event(LogicalKey::G, true, &cfg);
        assert_eq!(
            e_g,
            vec![EngineEffect::PerformAction {
                action: MouseAction::LeftClick,
                point: None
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

        let first = match engine.tick_hover(0.05).unwrap() {
            EngineEffect::MovePointerRelative { dx, .. } => dx,
            _ => panic!("expected move"),
        };
        for _ in 0..8 {
            let _ = engine.tick_hover(0.05);
        }
        let later = match engine.tick_hover(0.05).unwrap() {
            EngineEffect::MovePointerRelative { dx, .. } => dx,
            _ => panic!("expected move"),
        };
        assert!(later > first * 1.5);

        // Release and press again -> resets back to initial precise speed.
        engine.on_key_event(LogicalKey::D, false, &cfg);
        engine.on_key_event(LogicalKey::D, true, &cfg);
        let restarted = match engine.tick_hover(0.05).unwrap() {
            EngineEffect::MovePointerRelative { dx, .. } => dx,
            _ => panic!("expected move"),
        };
        assert!((restarted - first).abs() < 1e-4);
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
}

// Native workers and the event-tap adapter. All gesture, click priority and
// pairing decisions belong to the tested policy modules, not to this adapter.
static RUNTIME_STOP: AtomicBool = AtomicBool::new(false);
static RUNTIME_STARTED: AtomicBool = AtomicBool::new(false);
static RUNTIME_TAP: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static RUNTIME_TAP_PAUSED: AtomicBool = AtomicBool::new(false);
static RUNTIME_HANDLES: std::sync::Mutex<Vec<std::thread::JoinHandle<()>>> =
    std::sync::Mutex::new(Vec::new());
static RUNTIME_SHARED: std::sync::Mutex<Option<Shared>> = std::sync::Mutex::new(None);

fn runtime_key(keycode: u16) -> Option<crate::input::Key> {
    use crate::input::Key;
    Some(match keycode {
        0 => Key::Char('A'),
        11 => Key::Char('B'),
        8 => Key::Char('C'),
        2 => Key::Char('D'),
        14 => Key::Char('E'),
        3 => Key::Char('F'),
        5 => Key::Char('G'),
        4 => Key::Char('H'),
        34 => Key::Char('I'),
        38 => Key::Char('J'),
        40 => Key::Char('K'),
        37 => Key::Char('L'),
        46 => Key::Char('M'),
        45 => Key::Char('N'),
        31 => Key::Char('O'),
        35 => Key::Char('P'),
        12 => Key::Char('Q'),
        15 => Key::Char('R'),
        1 => Key::Char('S'),
        17 => Key::Char('T'),
        32 => Key::Char('U'),
        9 => Key::Char('V'),
        13 => Key::Char('W'),
        7 => Key::Char('X'),
        16 => Key::Char('Y'),
        6 => Key::Char('Z'),
        41 => Key::Char(';'),
        43 => Key::Char(','),
        47 => Key::Char('.'),
        44 => Key::Char('/'),
        49 => Key::Space,
        36 | 76 => Key::Enter,
        51 => Key::Backspace,
        53 => Key::Escape,
        _ => return None,
    })
}

struct TapLocal {
    gesture: super::macos_input::ModifierGesture,
    quick: super::macos_input::QuickMouse,
    hover: super::macos_input::HoverMotion,
    physical: HashSet<u16>,
    consumed: HashSet<u16>,
    epoch: u64,
    hover_key: Option<u16>,
    last_move: Instant,
}

impl TapLocal {
    fn new(epoch: u64) -> Self {
        Self {
            gesture: super::macos_input::ModifierGesture::new(),
            quick: super::macos_input::QuickMouse::new(),
            hover: super::macos_input::HoverMotion::new(),
            physical: HashSet::new(),
            consumed: HashSet::new(),
            epoch,
            hover_key: None,
            last_move: Instant::now(),
        }
    }

    fn sync(&mut self, state: &mut crate::state::SharedState) {
        if self.epoch != state.input_epoch {
            self.gesture.reset();
            self.hover.stop();
            self.hover_key = None;
            self.last_move = Instant::now();
            self.epoch = state.input_epoch;
        }
        if (!state.config.enabled
            || !state.config.hover_enabled
            || !state.hover_active
            || state.overlay.is_some())
            && (self.hover.is_moving() || self.hover_key.is_some())
        {
            self.hover.stop();
            self.hover_key = None;
        }
    }
}

fn runtime_buttons(event_type: CGEventType) -> Option<(crate::config::ClickButton, bool)> {
    use crate::config::ClickButton;
    match event_type {
        CGEventType::LeftMouseDown => Some((ClickButton::Left, true)),
        CGEventType::LeftMouseUp => Some((ClickButton::Left, false)),
        CGEventType::RightMouseDown => Some((ClickButton::Right, true)),
        CGEventType::RightMouseUp => Some((ClickButton::Right, false)),
        _ => None,
    }
}

fn runtime_pointer() -> Option<(f64, f64)> {
    pointer_location()
}

fn runtime_mouse(
    local: &mut TapLocal,
    shared: &Shared,
    event_type: CGEventType,
    _event: &CGEvent,
) -> CallbackResult {
    let (button, down) = match runtime_buttons(event_type) {
        Some(button) => button,
        None => return CallbackResult::Keep,
    };
    let mut ctx = None;
    let mut swallow = false;
    {
        let mut state = shared.lock().unwrap();
        local.sync(&mut state);
        if down {
            if state.overlay.is_none()
                && state.config.enabled
                && local.quick.pending_up().is_none()
                && super::macos_input::quick_opener_matches(
                    local.gesture.is_held(state.config.quick_hotkey),
                    state.config.enabled,
                    state.config.click_mode,
                    state.config.quick_button,
                    button,
                )
                && state.open_overlay_at(runtime_pointer(), false)
            {
                local.quick.opened(button);
                local.sync(&mut state);
                swallow = true;
                ctx = state.repaint_ctx();
            }
        } else if local.quick.consume_up(button) {
            swallow = true;
        }
        if swallow {
            ctx = state.repaint_ctx();
        }
    }
    notify_after_unlock(ctx);
    if swallow {
        CallbackResult::Drop
    } else {
        CallbackResult::Keep
    }
}

fn runtime_key_event(
    local: &mut TapLocal,
    shared: &Shared,
    keycode: u16,
    down: bool,
    repeat: bool,
) -> CallbackResult {
    use crate::input::{InputResult, Key, press_for_mode};
    use crate::state::Feedback;
    let mut ctx = None;
    let mut swallow = false;
    {
        let mut state = shared.lock().unwrap();
        local.sync(&mut state);
        if down {
            local.gesture.on_key_down(keycode, repeat);
            if repeat {
                swallow = local.consumed.contains(&keycode);
            } else if local.physical.insert(keycode) {
                let hover_on = state.config.enabled
                    && state.config.hover_enabled
                    && state.hover_active
                    && state.overlay.is_none();
                let mapped = runtime_key(keycode);
                if hover_on {
                    let direction = match mapped {
                        Some(Key::Char(letter)) => state
                            .config
                            .hover_bindings
                            .direction_for(crate::hover::HoverKey::Char(letter)),
                        _ => match keycode {
                            123 => state
                                .config
                                .hover_bindings
                                .direction_for(crate::hover::HoverKey::Left),
                            124 => state
                                .config
                                .hover_bindings
                                .direction_for(crate::hover::HoverKey::Right),
                            125 => state
                                .config
                                .hover_bindings
                                .direction_for(crate::hover::HoverKey::Down),
                            126 => state
                                .config
                                .hover_bindings
                                .direction_for(crate::hover::HoverKey::Up),
                            _ => None,
                        },
                    };
                    if let Some(direction) = direction {
                        local.consumed.insert(keycode);
                        if local.hover.press(direction).is_some() {
                            local.hover_key = Some(keycode);
                            local.last_move = Instant::now();
                        } else {
                            state.revoke_input();
                            local.sync(&mut state);
                        }
                        swallow = true;
                    } else if mapped == Some(Key::Escape) {
                        // Revocation resets Hover and input, not the physical
                        // key's ownership. Keep the dismissal Esc, its repeats
                        // and its key-up out of the focused application.
                        local.consumed.insert(keycode);
                        state.revoke_input();
                        local.sync(&mut state);
                        swallow = true;
                    }
                }
                if !swallow
                    && state.overlay.is_some()
                    && state.config.enabled
                    && let Some(key) = mapped
                {
                    swallow = true;
                    local.consumed.insert(keycode);
                    let click_mode = state.config.click_mode;
                    let quick_button = state.config.quick_button;
                    match press_for_mode(&mut state.sequence, key, click_mode, quick_button) {
                        InputResult::None => {}
                        InputResult::Updated => state.feedback = None,
                        InputResult::Rejected(message) => {
                            state.feedback = Some(Feedback {
                                message,
                                created_at: Instant::now(),
                            })
                        }
                        InputResult::Dismiss => {
                            state.dismiss_overlay();
                            local.sync(&mut state);
                        }
                        InputResult::Action(wanted) => {
                            submit_overlay_action(&mut state, wanted, |wanted, x, y, epoch| {
                                super::macos::perform_action_for_epoch(wanted, x, y, epoch)
                            });
                            if !state.overlay_is_open() {
                                local.sync(&mut state);
                            }
                        }
                    }
                }
            }
        } else {
            local.gesture.on_key_up(keycode);
            local.physical.remove(&keycode);
            if local.consumed.remove(&keycode) {
                swallow = true;
            }
            // Releasing a direction key ends only that physical hold. Motion
            // stays on until a fresh press toggles it off or another boundary
            // revokes it; the released key can then start motion again.
            if local.hover_key == Some(keycode) {
                local.hover_key = None;
            }
        }
        if state.overlay.is_some() {
            ctx = state.repaint_ctx();
        }
    }
    notify_after_unlock(ctx);
    if swallow {
        CallbackResult::Drop
    } else {
        CallbackResult::Keep
    }
}

/// Resolve a logical action against the overlay that is still open, then
/// submit it with that overlay's epoch. Nothing here sleeps or calls native
/// APIs: the injected submitter makes the queue contract testable without
/// posting an input event. An unsuccessful submission preserves the overlay,
/// selection and last recorded action so the user can retry.
fn submit_overlay_action(
    state: &mut crate::state::SharedState,
    wanted: crate::action::Action,
    submit: impl FnOnce(crate::action::Action, f64, f64, u64) -> Result<(), String>,
) {
    let resolved = state.overlay.as_ref().and_then(|session| {
        let seq = state.sequence.subcell?;
        let layout = overlay_layout(
            session.display.rect.width as f32,
            session.display.rect.height as f32,
        );
        let (x, y) = target_point(
            &session.display.rect,
            &layout,
            state.sequence.column.unwrap_or(0),
            state.sequence.row.unwrap_or(0),
            seq.0,
            seq.1,
        );
        let record = LastAction {
            action: wanted,
            coordinate: state.sequence.selection_label(),
            target: (x, y),
            display_name: session.display.name.clone(),
        };
        Some((wanted, x, y, state.input_epoch, record))
    });
    let Some((wanted, x, y, epoch, record)) = resolved else {
        state.dismiss_overlay();
        return;
    };
    // Submission happens while the overlay and its epoch are still alive.
    // Dismissing first would revoke the very action being submitted.
    match submit(wanted, x, y, epoch) {
        Ok(()) => {
            state.finish_overlay_action();
            // Only queue acceptance is known here. The worker posts later.
            state.status.last_action = Some(record);
        }
        Err(error) => {
            log::warn!("K2M action was not queued: {error}");
            state.feedback = Some(Feedback {
                message: format!("Could not queue the action: {error}"),
                created_at: Instant::now(),
            });
        }
    }
}

#[cfg(test)]
mod action_submission_tests {
    use super::submit_overlay_action;
    use crate::action::Action;
    use crate::config::{ClickButton, Config};
    use crate::grid::DisplayRect;
    use crate::state::{DisplayInfo, LastAction, SharedState};

    fn ready_state() -> SharedState {
        let mut state = SharedState::new(Config::default());
        state.status.displays = vec![DisplayInfo {
            id: 1,
            name: "Test display".into(),
            rect: DisplayRect::new(100.0, -200.0, 1600.0, 900.0),
            scale: 2.0,
            is_main: true,
            is_builtin: true,
        }];
        assert!(state.open_overlay_at(Some((300.0, 50.0)), false));
        state.quick_click = Some(ClickButton::Left);
        state.sequence.column = Some(3);
        state.sequence.row = Some(7);
        state.sequence.subcell = Some((4, 1));
        state
    }

    #[test]
    fn accepted_submission_closes_overlay_but_keeps_authorization() {
        let _epoch = crate::state::lock_test_input_epoch();
        let mut state = ready_state();
        let epoch = state.input_epoch;
        let mut seen = None;
        submit_overlay_action(
            &mut state,
            Action::RightClick,
            |action, x, y, wanted_epoch| {
                seen = Some((action, x, y, wanted_epoch));
                Ok(())
            },
        );

        let (action, x, y, wanted_epoch) = seen.expect("the ready action was submitted");
        assert_eq!(action, Action::RightClick);
        assert_eq!(wanted_epoch, epoch);
        assert!(x.is_finite() && y.is_finite());
        assert!(!state.overlay_is_open());
        assert_eq!(state.sequence, Default::default());
        assert!(state.feedback.is_none());
        assert_eq!(state.input_epoch, epoch);
        assert_eq!(state.quick_click, Some(ClickButton::Left));
        let record = state.status.last_action.as_ref().unwrap();
        assert_eq!(record.action, Action::RightClick);
        assert_eq!(record.coordinate, "F I G");
        assert_eq!(record.display_name, "Test display");
        assert_eq!(record.target, (x, y));
    }

    #[test]
    fn rejected_submission_preserves_ready_selection_for_retry() {
        let _epoch = crate::state::lock_test_input_epoch();
        let mut state = ready_state();
        let epoch = state.input_epoch;
        let previous = state.sequence;
        let prior_action = LastAction {
            action: Action::MoveOnly,
            coordinate: "Earlier".into(),
            target: (0.0, 0.0),
            display_name: "Earlier display".into(),
        };
        state.status.last_action = Some(prior_action);

        submit_overlay_action(&mut state, Action::MiddleClick, |_, _, _, _| {
            Err("busy".into())
        });
        assert!(state.overlay_is_open());
        assert_eq!(state.sequence, previous);
        assert_eq!(state.input_epoch, epoch);
        assert_eq!(state.quick_click, Some(ClickButton::Left));
        assert_eq!(
            state.status.last_action.as_ref().unwrap().coordinate,
            "Earlier"
        );
        let message = &state.feedback.as_ref().unwrap().message;
        assert!(message.contains("Could not queue the action"));
        assert!(message.contains("busy"));

        submit_overlay_action(&mut state, Action::MiddleClick, |_, _, _, _| Ok(()));
        assert!(!state.overlay_is_open());
        assert_eq!(
            state.status.last_action.as_ref().unwrap().action,
            Action::MiddleClick
        );
        assert!(state.feedback.is_none());
        assert_eq!(state.input_epoch, epoch);
    }

    #[test]
    fn submission_without_ready_target_dismisses_and_revokes() {
        let _epoch = crate::state::lock_test_input_epoch();
        let mut state = ready_state();
        let epoch = state.input_epoch;
        state.sequence.subcell = None;
        submit_overlay_action(&mut state, Action::LeftClick, |_, _, _, _| {
            panic!("an incomplete sequence must not be submitted");
        });
        assert!(!state.overlay_is_open());
        assert_ne!(state.input_epoch, epoch);
        assert_eq!(state.quick_click, None);
        assert!(state.status.last_action.is_none());
    }
}

fn runtime_flags(
    local: &mut TapLocal,
    shared: &Shared,
    keycode: u16,
    flags: u64,
) -> CallbackResult {
    let mut ctx = None;
    {
        let mut state = shared.lock().unwrap();
        local.sync(&mut state);
        if let Some(hotkey) = local.gesture.on_flags_changed(keycode, flags) {
            if state.config.enabled {
                let config = &state.config;
                if hotkey == config.hotkey {
                    state.stop_hover();
                    if state.overlay.is_some() {
                        state.dismiss_overlay();
                    } else {
                        state.open_overlay_at(runtime_pointer(), false);
                    }
                    ctx = state.repaint_ctx();
                } else if hotkey == config.hover_hotkey && config.hover_enabled {
                    if state.hover_active {
                        state.revoke_input();
                        ctx = state.repaint_ctx();
                    } else {
                        state.revoke_input();
                        state.hover_active = true;
                        local.hover.activate();
                        ctx = state.repaint_ctx();
                    }
                }
            }
            local.sync(&mut state);
        }
    }
    notify_after_unlock(ctx);
    CallbackResult::Keep
}

fn runtime_tick(local: &std::sync::Mutex<TapLocal>, shared: &Shared) {
    runtime_tick_with(
        local,
        shared,
        runtime_pointer,
        Instant::now,
        super::macos::post_hover_for_epoch,
    );
}

fn runtime_tick_with(
    local: &std::sync::Mutex<TapLocal>,
    shared: &Shared,
    pointer: impl FnOnce() -> Option<(f64, f64)>,
    now: impl Fn() -> Instant,
    post: impl FnOnce(f64, f64, u64) -> Result<(), String>,
) {
    let observed = now();
    let mut outcome: Option<(f64, f64, u64)> = None;
    {
        let mut local = local.lock().unwrap();
        let mut state = shared.lock().unwrap();
        local.sync(&mut state);
        if state.config.enabled && state.status.accessibility {
            let Some(direction) = local.hover.direction() else {
                return;
            };
            let Some((x, y)) = pointer() else {
                return;
            };
            if observed.duration_since(local.last_move) >= Duration::from_millis(16) {
                let vector = direction.vector();
                let rect = state
                    .status
                    .displays
                    .iter()
                    .find(|d| {
                        x >= d.rect.x
                            && x < d.rect.x + d.rect.width
                            && y >= d.rect.y
                            && y < d.rect.y + d.rect.height
                    })
                    .map(|d| d.rect);
                let mut nx = x + vector.0 * 3.0;
                let mut ny = y + vector.1 * 3.0;
                if let Some(rect) = rect {
                    nx = nx.clamp(rect.x, rect.x + rect.width - 1.0);
                    ny = ny.clamp(rect.y, rect.y + rect.height - 1.0);
                }
                outcome = Some((nx, ny, state.input_epoch));
            }
        }
    }
    if let Some((x, y, epoch)) = outcome {
        match post(x, y, epoch) {
            Ok(()) => {
                // Advance the pacing clock only after the guarded post was
                // accepted by our gate. Waiting on that gate is not motion;
                // failed or cancelled attempts must remain retryable. Recheck
                // the epoch so a revocation that won after posting cannot
                // carry its timestamp into a newer hover activation.
                let now = now();
                let mut local = local.lock().unwrap();
                let mut state = shared.lock().unwrap();
                local.sync(&mut state);
                if state.input_epoch == epoch
                    && state.hover_active
                    && local.hover.direction().is_some()
                {
                    local.last_move = now;
                }
            }
            Err(error) => {
                log::debug!("K2M hover move was not posted: {error}");
            }
        }
    }
}

fn runtime_callback(
    local: &std::sync::Mutex<TapLocal>,
    shared: &Shared,
    event_type: CGEventType,
    event: &CGEvent,
) -> CallbackResult {
    if matches!(
        event_type,
        CGEventType::TapDisabledByTimeout | CGEventType::TapDisabledByUserInput
    ) {
        log::warn!("K2M event tap disabled by the system");
        let trusted = accessibility_trusted();
        let ctx = {
            let mut local_ref = local.lock().unwrap();
            let mut state = shared.lock().unwrap();
            state.status.accessibility = trusted;
            state.status.tap_installed = false;
            state.status.input_paused = true;
            state.status.tap_error = Some("The system disabled the keyboard event tap. Quit and reopen Keyboard to Mouse to resume input.".to_owned());
            state.revoke_input();
            local_ref.sync(&mut state);
            RUNTIME_TAP_PAUSED.store(true, Ordering::Release);
            state.repaint_ctx()
        };
        notify_after_unlock(ctx);
        return CallbackResult::Keep;
    }
    let pid = event.get_integer_value_field(EventField::EVENT_SOURCE_UNIX_PROCESS_ID);
    let data = event.get_integer_value_field(EventField::EVENT_SOURCE_USER_DATA);
    if super::macos_input::is_synthetic_mouse_event(pid, data) {
        let mut local = local.lock().unwrap();
        let mut state = shared.lock().unwrap();
        local.sync(&mut state);
        return CallbackResult::Keep;
    }
    let mut local_ref = local.lock().unwrap();
    if matches!(
        event_type,
        CGEventType::LeftMouseDown | CGEventType::RightMouseDown | CGEventType::OtherMouseDown
    ) {
        // Hardware activity spoils a pending modifier tap without forgetting
        // which keys are still held.
        local_ref.gesture.cancel_candidate();
    }
    match event_type {
        CGEventType::LeftMouseDown
        | CGEventType::LeftMouseUp
        | CGEventType::RightMouseDown
        | CGEventType::RightMouseUp
        | CGEventType::OtherMouseDown
        | CGEventType::OtherMouseUp => runtime_mouse(&mut local_ref, shared, event_type, event),
        CGEventType::FlagsChanged => runtime_flags(
            &mut local_ref,
            shared,
            event.get_integer_value_field(EventField::KEYBOARD_EVENT_KEYCODE) as u16,
            event.get_flags().bits(),
        ),
        CGEventType::KeyDown | CGEventType::KeyUp => {
            let keycode = event.get_integer_value_field(EventField::KEYBOARD_EVENT_KEYCODE) as u16;
            let repeat = event.get_integer_value_field(EventField::KEYBOARD_EVENT_AUTOREPEAT) != 0;
            runtime_key_event(
                &mut local_ref,
                shared,
                keycode,
                matches!(event_type, CGEventType::KeyDown),
                repeat,
            )
        }
        _ => CallbackResult::Keep,
    }
}

fn runtime_status(shared: &Shared, trusted: bool, installed: bool, error: Option<String>) {
    let ctx = {
        let mut state = shared.lock().unwrap();
        if !trusted
            && (state.status.accessibility || state.hover_active || state.quick_click.is_some())
        {
            // A tap that has gone away may have missed releases. Do not let a
            // later successful installation resume its old Hover direction.
            // Revocation preserves the physical-key and pending-up ownership.
            state.revoke_input();
        }
        state.status.accessibility = trusted;
        state.status.tap_installed = installed;
        // Only a real installation clears the terminal pause. Retry failures
        // and permission polling must not overwrite the explanation while the
        // paused worker remains alive and cannot recover in this process.
        if installed {
            state.status.input_paused = false;
        }
        state.status.tap_error = error;
        state.repaint_ctx()
    };
    notify_after_unlock(ctx);
}

fn mark_runtime_shutdown(status: &mut crate::state::RuntimeStatus) {
    status.tap_installed = false;
    status.input_paused = true;
}

fn runtime_install_tap(
    shared: Shared,
    cell: std::sync::Arc<std::sync::Mutex<TapLocal>>,
) -> Result<(), String> {
    let callback_cell = cell.clone();
    let callback_shared = shared.clone();
    {
        let mut local = cell.lock().unwrap();
        let mut state = shared.lock().unwrap();
        local.sync(&mut state);
    }
    if RUNTIME_STOP.load(Ordering::Acquire) || RUNTIME_TAP_PAUSED.load(Ordering::Acquire) {
        return Ok(());
    }
    let tap = CGEventTap::new(
        CGEventTapLocation::Session,
        CGEventTapPlacement::HeadInsertEventTap,
        CGEventTapOptions::Default,
        vec![
            CGEventType::KeyDown,
            CGEventType::KeyUp,
            CGEventType::FlagsChanged,
            CGEventType::LeftMouseDown,
            CGEventType::LeftMouseUp,
            CGEventType::RightMouseDown,
            CGEventType::RightMouseUp,
            CGEventType::OtherMouseDown,
            CGEventType::OtherMouseUp,
        ],
        move |_proxy, event_type, event| {
            runtime_callback(&callback_cell, &callback_shared, event_type, event)
        },
    )
    .map_err(|_| "Could not create the keyboard event tap".to_owned())?;
    if RUNTIME_STOP.load(Ordering::Acquire) || RUNTIME_TAP_PAUSED.load(Ordering::Acquire) {
        return Ok(());
    }
    let port = tap.mach_port().as_concrete_TypeRef() as *mut c_void;
    RUNTIME_TAP.store(port, Ordering::Release);
    tap.enable();
    runtime_status(&shared, true, true, None);
    log::info!("K2M event tap installed");
    let mut next_permissions = Instant::now();
    while !RUNTIME_STOP.load(Ordering::Acquire) && !RUNTIME_TAP_PAUSED.load(Ordering::Acquire) {
        unsafe {
            CFRunLoop::run_in_mode(kCFRunLoopCommonModes, Duration::from_millis(12), false);
        }
        if Instant::now() >= next_permissions {
            next_permissions = Instant::now() + Duration::from_millis(200);
            let trusted = accessibility_trusted();
            if !trusted {
                let ctx = {
                    let mut local = cell.lock().unwrap();
                    let mut state = shared.lock().unwrap();
                    state.revoke_input();
                    local.sync(&mut state);
                    state.status.accessibility = false;
                    state.status.tap_installed = false;
                    state.status.input_paused = true;
                    state.status.tap_error = Some("Accessibility permission is required. Grant access, then quit and reopen Keyboard to Mouse to resume input.".to_owned());
                    let ctx = state.repaint_ctx();
                    RUNTIME_TAP_PAUSED.store(true, Ordering::Release);
                    ctx
                };
                notify_after_unlock(ctx);
                break;
            }
        }
        if RUNTIME_STOP.load(Ordering::Acquire) || RUNTIME_TAP_PAUSED.load(Ordering::Acquire) {
            break;
        }
        runtime_tick(&cell, &shared);
    }
    RUNTIME_TAP.store(ptr::null_mut(), Ordering::Release);
    drop(tap);
    runtime_tap_exited(&shared, &cell, &RUNTIME_STOP, &RUNTIME_TAP_PAUSED);
    Ok(())
}

// An unexpected normal exit has no release events for keys the dropped tap
// still owns. Revoke shared authorization, sync away local motion, and make
// the controller pause terminal for this worker rather than letting its retry
// loop install a fresh tap. System-disable and trust-loss pauses have already
// published their own explanation; stop and those pauses must pass through.
fn runtime_tap_exited(
    shared: &Shared,
    local: &std::sync::Mutex<TapLocal>,
    stopped: &AtomicBool,
    paused: &AtomicBool,
) {
    let ctx = {
        let mut local = local.lock().unwrap();
        let mut state = shared.lock().unwrap();
        // The input-thread pause paths publish their explanation while
        // holding this lock. Check the latch before replacing that state.
        if stopped.load(Ordering::Acquire)
            || paused
                .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
                .is_err()
        {
            return;
        }
        state.revoke_input();
        local.sync(&mut state);
        state.status.tap_installed = false;
        state.status.input_paused = true;
        state.status.tap_error = Some("The keyboard event tap stopped unexpectedly. Quit and reopen Keyboard to Mouse to resume input.".to_owned());
        state.repaint_ctx()
    };
    notify_after_unlock(ctx);
}

fn runtime_input(shared: Shared) {
    // One ownership record spans tap creation retries and replacement. A
    // failed installation does not prove that a key or button was released.
    let mut ownership: Option<std::sync::Arc<std::sync::Mutex<TapLocal>>> = None;
    while !RUNTIME_STOP.load(Ordering::Acquire) {
        if RUNTIME_TAP_PAUSED.load(Ordering::Acquire) {
            thread::sleep(Duration::from_millis(200));
            continue;
        }
        if !accessibility_trusted() {
            runtime_status(&shared, false, false, None);
            thread::sleep(Duration::from_millis(200));
            continue;
        }
        let cell = match ownership.as_ref() {
            Some(cell) => cell.clone(),
            None => {
                let epoch = {
                    let mut state = shared.lock().unwrap();
                    state.status.accessibility = true;
                    state.input_epoch
                };
                let cell = std::sync::Arc::new(std::sync::Mutex::new(TapLocal::new(epoch)));
                ownership = Some(cell.clone());
                cell
            }
        };
        if let Err(error) = runtime_install_tap(shared.clone(), cell) {
            log::warn!("{error}; retrying");
            runtime_status(&shared, true, false, Some(error));
            thread::sleep(Duration::from_millis(300));
        } else if !RUNTIME_STOP.load(Ordering::Acquire)
            && !RUNTIME_TAP_PAUSED.load(Ordering::Acquire)
        {
            thread::sleep(Duration::from_millis(200));
        }
    }
}

pub fn start(shared: Shared) {
    start_with(
        &shared,
        &RUNTIME_STARTED,
        &RUNTIME_TAP_PAUSED,
        &RUNTIME_HANDLES,
        |worker_shared| {
            let shutdown_shared = worker_shared.clone();
            let handle = thread::Builder::new()
                .name("k2m-input".to_owned())
                .spawn(move || runtime_input(worker_shared))?;
            *RUNTIME_SHARED.lock().unwrap() = Some(shutdown_shared);
            Ok(handle)
        },
    );
}

fn start_with(
    shared: &Shared,
    started: &AtomicBool,
    paused: &AtomicBool,
    handles: &std::sync::Mutex<Vec<std::thread::JoinHandle<()>>>,
    spawn: impl FnOnce(Shared) -> std::io::Result<std::thread::JoinHandle<()>>,
) {
    if started.swap(true, Ordering::AcqRel) {
        return;
    }
    paused.store(false, Ordering::Release);
    {
        let mut state = shared.lock().unwrap();
        // A new start attempt supersedes any previous failure message. If
        // spawning fails below, publish the paused state before returning.
        state.status.input_paused = false;
        state.status.tap_installed = false;
        state.status.tap_error = None;
    }
    match spawn(shared.clone()) {
        Ok(handle) => handles.lock().unwrap().push(handle),
        Err(error) => {
            started.store(false, Ordering::Release);
            paused.store(true, Ordering::Release);
            let message = format!("Could not start K2M input thread: {error}");
            let ctx = {
                let mut state = shared.lock().unwrap();
                state.status.input_paused = true;
                state.status.tap_error = Some(message.clone());
                state.repaint_ctx()
            };
            notify_after_unlock(ctx);
            log::error!("{message}");
        }
    }
}

pub fn shutdown() {
    RUNTIME_STOP.store(true, Ordering::Release);
    RUNTIME_TAP_PAUSED.store(true, Ordering::Release);
    let handles: Vec<_> = RUNTIME_HANDLES.lock().unwrap().drain(..).collect();
    for handle in handles {
        if handle.join().is_err() {
            log::warn!("K2M input worker stopped unexpectedly");
        }
    }
    let worker = ACTION_WORKER.lock().unwrap().take();
    if let Some(worker) = worker {
        worker.stopping.store(true, Ordering::Release);
        drop(worker.sender);
        if worker.handle.join().is_err() {
            log::warn!("K2M action worker stopped unexpectedly");
        }
    }
    // A worker can pass its last pause check just before STOP is published,
    // then install and publish a ready tap before noticing the stop. Join that
    // worker and finish any action already in progress first, then publish
    // the state that remains after shutdown. Preserve any terminal permission
    // error; a later start or concurrent restart is not part of this contract.
    let shared = RUNTIME_SHARED.lock().unwrap().take();
    if let Some(shared) = shared {
        let ctx = {
            let mut state = shared.lock().unwrap();
            mark_runtime_shutdown(&mut state.status);
            state.repaint_ctx()
        };
        notify_after_unlock(ctx);
    }
    RUNTIME_STARTED.store(false, Ordering::Release);
}

#[cfg(test)]
mod runtime_lifecycle_tests {
    use super::{
        CallbackResult, TapLocal, mark_runtime_shutdown, runtime_flags, runtime_key_event,
        runtime_status, runtime_tap_exited, runtime_tick_with, start_with,
    };
    use crate::config::{ClickButton, Config};
    use crate::hover::HoverDirection;
    use crate::platform::Shared;
    use crate::state::SharedState;
    use std::collections::HashSet;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread;
    use std::time::{Duration, Instant};

    fn moving_hover(base: Instant) -> (Mutex<TapLocal>, Shared) {
        let mut state = SharedState::new(Config::default());
        state.status.accessibility = true;
        state.hover_active = true;
        let epoch = state.input_epoch;
        let shared = std::sync::Arc::new(Mutex::new(state));
        let mut local = TapLocal::new(epoch);
        local.hover.activate();
        local.hover.press(HoverDirection::Right);
        local.hover_key = Some(124);
        local.last_move = base - Duration::from_millis(100);
        (Mutex::new(local), shared)
    }

    fn ready_hover() -> (Mutex<TapLocal>, Shared) {
        let mut state = SharedState::new(Config::default());
        state.status.accessibility = true;
        state.hover_active = true;
        let epoch = state.input_epoch;
        let shared = std::sync::Arc::new(Mutex::new(state));
        let mut local = TapLocal::new(epoch);
        local.hover.activate();
        (Mutex::new(local), shared)
    }

    fn key_event(
        local: &Mutex<TapLocal>,
        shared: &Shared,
        keycode: u16,
        down: bool,
        repeat: bool,
    ) -> bool {
        matches!(
            runtime_key_event(&mut local.lock().unwrap(), shared, keycode, down, repeat),
            CallbackResult::Drop
        )
    }

    #[test]
    fn injected_hover_switch_keeps_epoch_and_old_release_leaves_new_motion_alone() {
        let _epoch = crate::state::lock_test_input_epoch();
        let (local, shared) = ready_hover();
        {
            let mut local = local.lock().unwrap();
            let state = shared.lock().unwrap();
            assert!(state.hover_active);
            assert!(state.config.hover_enabled);
            assert_eq!(state.input_epoch, 0);
            local.quick.opened(ClickButton::Left);
            local.physical.extend([99, 100]);
            local.consumed.extend([99, 100, 101]);
        }
        {
            let mut state = shared.lock().unwrap();
            state.quick_click = Some(ClickButton::Left);
        }

        let before_press = Instant::now();
        assert!(key_event(&local, &shared, 2, true, false));
        let after_press = Instant::now();
        {
            let local = local.lock().unwrap();
            assert_eq!(local.epoch, 0);
            assert_eq!(local.hover.direction(), Some(HoverDirection::Right));
            assert_eq!(local.hover_key, Some(2));
            assert!(local.consumed.contains(&2));
            assert!(local.last_move >= before_press && local.last_move <= after_press);
        }
        let first_pacing = local.lock().unwrap().last_move;
        thread::sleep(Duration::from_millis(5));
        assert!(key_event(&local, &shared, 2, true, true));
        {
            let local = local.lock().unwrap();
            let state = shared.lock().unwrap();
            assert_eq!(local.last_move, first_pacing);
            assert_eq!(local.hover_key, Some(2));
            assert_eq!(local.epoch, 0);
            assert_eq!(state.input_epoch, 0);
            assert!(state.hover_active);
            assert_eq!(state.quick_click, Some(ClickButton::Left));
        }

        let before_switch = Instant::now();
        assert!(key_event(&local, &shared, 1, true, false));
        let after_switch = Instant::now();
        let switched_pacing = {
            let local = local.lock().unwrap();
            let state = shared.lock().unwrap();
            assert_eq!(local.epoch, 0);
            assert_eq!(local.hover.direction(), Some(HoverDirection::Down));
            assert_eq!(local.hover_key, Some(1));
            assert!(local.last_move >= before_switch && local.last_move <= after_switch);
            assert!(local.last_move > first_pacing);
            assert!(local.consumed.contains(&1) && local.consumed.contains(&2));
            assert_eq!(state.input_epoch, 0);
            assert!(state.hover_active);
            local.last_move
        };
        thread::sleep(Duration::from_millis(5));
        assert!(key_event(&local, &shared, 1, true, true));
        assert_eq!(local.lock().unwrap().last_move, switched_pacing);

        assert!(key_event(&local, &shared, 2, false, false));
        {
            let local = local.lock().unwrap();
            let state = shared.lock().unwrap();
            assert!(!local.physical.contains(&2));
            assert!(!local.consumed.contains(&2));
            assert_eq!(local.hover.direction(), Some(HoverDirection::Down));
            assert_eq!(local.hover_key, Some(1));
            assert_eq!(local.last_move, switched_pacing);
            assert_eq!(local.epoch, 0);
            assert_eq!(state.input_epoch, 0);
            assert!(state.hover_active);
            assert_eq!(state.quick_click, Some(ClickButton::Left));
        }
        assert!(!key_event(&local, &shared, 2, false, false));
        assert!(!key_event(&local, &shared, 2, true, true));
        assert_eq!(local.lock().unwrap().last_move, switched_pacing);
        assert_eq!(shared.lock().unwrap().input_epoch, 0);

        assert!(key_event(&local, &shared, 1, false, false));
        {
            let local = local.lock().unwrap();
            let state = shared.lock().unwrap();
            assert_eq!(state.input_epoch, 0);
            assert!(state.hover_active);
            assert!(state.config.hover_enabled);
            assert_eq!(state.quick_click, Some(ClickButton::Left));
            assert_eq!(local.epoch, 0);
            assert_eq!(local.hover.direction(), Some(HoverDirection::Down));
            assert_eq!(local.hover_key, None);
            assert_eq!(local.last_move, switched_pacing);
            assert!(!local.physical.contains(&1) && !local.physical.contains(&2));
            assert!(!local.consumed.contains(&1) && !local.consumed.contains(&2));
            let mut physical = local.physical.iter().copied().collect::<Vec<_>>();
            physical.sort_unstable();
            assert_eq!(physical, vec![99, 100]);
            let mut consumed = local.consumed.iter().copied().collect::<Vec<_>>();
            consumed.sort_unstable();
            assert_eq!(consumed, vec![99, 100, 101]);
            assert_eq!(local.quick.pending_up(), Some(ClickButton::Left));
        }
        let due = switched_pacing + Duration::from_millis(100);
        runtime_tick_with(
            &local,
            &shared,
            || Some((100.0, 200.0)),
            || due,
            |x, y, epoch| {
                assert_eq!((x, y, epoch), (100.0, 203.0, 0));
                Ok(())
            },
        );
        assert_eq!(local.lock().unwrap().last_move, due);
        thread::sleep(Duration::from_millis(5));
        assert!(!key_event(&local, &shared, 1, true, true));
        assert!(!key_event(&local, &shared, 1, false, false));
        {
            let local = local.lock().unwrap();
            let state = shared.lock().unwrap();
            assert_eq!(local.last_move, due);
            assert_eq!(local.epoch, 0);
            assert_eq!(state.input_epoch, 0);
            assert!(state.hover_active);
            assert_eq!(state.quick_click, Some(ClickButton::Left));
            assert_eq!(local.quick.pending_up(), Some(ClickButton::Left));
        }
    }

    #[test]
    fn injected_same_direction_toggle_cancels_once_and_preserves_release_obligations() {
        let _epoch = crate::state::lock_test_input_epoch();
        let (local, shared) = ready_hover();
        {
            let mut local = local.lock().unwrap();
            let mut state = shared.lock().unwrap();
            local.quick.opened(ClickButton::Left);
            state.quick_click = Some(ClickButton::Left);
            local.physical.extend([99, 100]);
            local.consumed.extend([99, 100, 101]);
        }
        assert!(key_event(&local, &shared, 2, true, false));

        let before_toggle = Instant::now();
        // The Right arrow is a second physical binding for the active direction.
        assert!(key_event(&local, &shared, 124, true, false));
        let after_toggle = Instant::now();
        {
            let local = local.lock().unwrap();
            let state = shared.lock().unwrap();
            assert_eq!(state.input_epoch, 1);
            assert!(!state.hover_active);
            assert!(state.config.hover_enabled);
            assert_eq!(state.quick_click, None);
            assert_eq!(local.epoch, 1);
            assert_eq!(local.hover.direction(), None);
            assert_eq!(local.hover_key, None);
            assert!(local.last_move >= before_toggle && local.last_move <= after_toggle);
            assert!(local.physical.contains(&2) && local.physical.contains(&124));
            assert!(local.consumed.contains(&2) && local.consumed.contains(&124));
            assert_eq!(local.quick.pending_up(), Some(ClickButton::Left));
        }
        let cancelled_pacing = local.lock().unwrap().last_move;
        thread::sleep(Duration::from_millis(5));
        assert!(key_event(&local, &shared, 124, true, true));
        assert!(key_event(&local, &shared, 2, true, true));
        {
            let local = local.lock().unwrap();
            let state = shared.lock().unwrap();
            assert_eq!(local.last_move, cancelled_pacing);
            assert_eq!(local.epoch, 1);
            assert_eq!(state.input_epoch, 1);
            assert!(!state.hover_active);
            assert_eq!(state.quick_click, None);
            assert_eq!(local.quick.pending_up(), Some(ClickButton::Left));
        }
        assert!(key_event(&local, &shared, 2, false, false));
        assert!(key_event(&local, &shared, 124, false, false));
        assert!(!key_event(&local, &shared, 124, true, true));
        assert!(!key_event(&local, &shared, 124, false, false));
        {
            let local = local.lock().unwrap();
            let state = shared.lock().unwrap();
            assert_eq!(state.input_epoch, 1);
            assert!(!state.hover_active);
            assert_eq!(state.quick_click, None);
            assert_eq!(local.last_move, cancelled_pacing);
            let mut physical = local.physical.iter().copied().collect::<Vec<_>>();
            physical.sort_unstable();
            assert_eq!(physical, vec![99, 100]);
            let mut consumed = local.consumed.iter().copied().collect::<Vec<_>>();
            consumed.sort_unstable();
            assert_eq!(consumed, vec![99, 100, 101]);
            assert_eq!(local.quick.pending_up(), Some(ClickButton::Left));
        }

        {
            let mut local = local.lock().unwrap();
            let mut state = shared.lock().unwrap();
            state.revoke_input();
            state.hover_active = true;
            local.hover.activate();
            local.sync(&mut state);
            assert_eq!(state.input_epoch, 2);
            assert_eq!(local.epoch, 2);
            assert_eq!(local.hover.direction(), None);
            assert_eq!(local.quick.pending_up(), Some(ClickButton::Left));
        }
        let before_restart = Instant::now();
        assert!(key_event(&local, &shared, 124, true, false));
        let after_restart = Instant::now();
        {
            let local = local.lock().unwrap();
            let state = shared.lock().unwrap();
            assert_eq!(state.input_epoch, 2);
            assert!(state.hover_active);
            assert_eq!(state.quick_click, None);
            assert_eq!(local.epoch, 2);
            assert_eq!(local.hover.direction(), Some(HoverDirection::Right));
            assert_eq!(local.hover_key, Some(124));
            assert!(local.last_move >= before_restart && local.last_move <= after_restart);
            assert!(local.last_move > cancelled_pacing);
            assert!(local.physical.contains(&124) && local.consumed.contains(&124));
            assert_eq!(local.quick.pending_up(), Some(ClickButton::Left));
        }
    }

    #[test]
    fn injected_driving_key_release_leaves_motion_authorized_until_fresh_press_toggles_off() {
        let _epoch = crate::state::lock_test_input_epoch();
        let (local, shared) = ready_hover();
        {
            let mut local = local.lock().unwrap();
            let mut state = shared.lock().unwrap();
            local.quick.opened(ClickButton::Left);
            state.quick_click = Some(ClickButton::Left);
            local.physical.extend([99, 100]);
            local.consumed.extend([99, 100, 101]);
        }
        assert!(key_event(&local, &shared, 2, true, false));
        let active_epoch = local.lock().unwrap().epoch;
        let active_pacing = local.lock().unwrap().last_move;
        thread::sleep(Duration::from_millis(5));

        assert!(key_event(&local, &shared, 2, false, false));
        {
            let local = local.lock().unwrap();
            let state = shared.lock().unwrap();
            assert_eq!(state.input_epoch, 0);
            assert!(state.hover_active);
            assert!(state.config.hover_enabled);
            assert_eq!(state.quick_click, Some(ClickButton::Left));
            assert_eq!(local.epoch, active_epoch);
            assert_eq!(local.hover.direction(), Some(HoverDirection::Right));
            assert_eq!(local.hover_key, None);
            assert_eq!(local.last_move, active_pacing);
            assert_eq!(local.quick.pending_up(), Some(ClickButton::Left));
            assert_eq!(
                local.physical.iter().copied().collect::<HashSet<_>>(),
                HashSet::from([99, 100])
            );
            assert_eq!(
                local.consumed.iter().copied().collect::<HashSet<_>>(),
                HashSet::from([99, 100, 101])
            );
        }
        let due = active_pacing + Duration::from_millis(100);
        runtime_tick_with(
            &local,
            &shared,
            || Some((100.0, 200.0)),
            || due,
            |x, y, epoch| {
                assert_eq!((x, y, epoch), (103.0, 200.0, active_epoch));
                Ok(())
            },
        );
        assert_eq!(local.lock().unwrap().last_move, due);

        // A late repeat of the released key cannot retrigger motion. A new
        // physical press toggles the still-active direction off and revokes.
        thread::sleep(Duration::from_millis(5));
        assert!(!key_event(&local, &shared, 2, true, true));
        {
            let local = local.lock().unwrap();
            let state = shared.lock().unwrap();
            assert_eq!(local.last_move, due);
            assert_eq!(state.input_epoch, 0);
            assert!(state.hover_active);
            assert_eq!(state.quick_click, Some(ClickButton::Left));
            assert_eq!(local.hover.direction(), Some(HoverDirection::Right));
        }
        let before_toggle = Instant::now();
        assert!(key_event(&local, &shared, 2, true, false));
        let after_toggle = Instant::now();
        {
            let local = local.lock().unwrap();
            let state = shared.lock().unwrap();
            assert_eq!(state.input_epoch, 1);
            assert!(!state.hover_active);
            assert!(state.config.hover_enabled);
            assert_eq!(state.quick_click, None);
            assert_eq!(local.epoch, state.input_epoch);
            assert_eq!(local.hover.direction(), None);
            assert_eq!(local.hover_key, None);
            assert!(local.last_move >= before_toggle && local.last_move <= after_toggle);
            assert_eq!(local.quick.pending_up(), Some(ClickButton::Left));
            assert_eq!(
                local.physical.iter().copied().collect::<HashSet<_>>(),
                HashSet::from([2, 99, 100])
            );
            assert_eq!(
                local.consumed.iter().copied().collect::<HashSet<_>>(),
                HashSet::from([2, 99, 100, 101])
            );
        }
        let cancelled_pacing = local.lock().unwrap().last_move;
        thread::sleep(Duration::from_millis(5));
        assert!(key_event(&local, &shared, 2, true, true));
        assert!(key_event(&local, &shared, 2, false, false));
        assert!(!key_event(&local, &shared, 2, false, false));
        {
            let local = local.lock().unwrap();
            let state = shared.lock().unwrap();
            assert_eq!(local.last_move, cancelled_pacing);
            assert_eq!(local.epoch, 1);
            assert_eq!(state.input_epoch, 1);
            assert!(!state.hover_active);
            assert_eq!(state.quick_click, None);
            assert_eq!(local.hover.direction(), None);
            assert_eq!(local.hover_key, None);
            assert_eq!(local.quick.pending_up(), Some(ClickButton::Left));
            assert_eq!(
                local.physical.iter().copied().collect::<HashSet<_>>(),
                HashSet::from([99, 100])
            );
            assert_eq!(
                local.consumed.iter().copied().collect::<HashSet<_>>(),
                HashSet::from([99, 100, 101])
            );
        }
        runtime_tick_with(
            &local,
            &shared,
            || panic!("revoked Hover must not query a pointer"),
            || due + Duration::from_millis(100),
            |_, _, _| panic!("revoked Hover must not request a move"),
        );
        assert_eq!(
            super::super::post_hover_for_epoch(100.0, 200.0, active_epoch),
            Err("Pointer action cancelled before native posting".into())
        );
    }

    #[test]
    fn injected_fresh_hover_modifier_activates_idle_and_old_motion_cannot_post() {
        let _epoch = crate::state::lock_test_input_epoch();
        use super::super::macos_input::LEFT_OPTION;
        const OPTION_FLAG: u64 = 0x0008_0000;

        let base = Instant::now();
        let (local, shared) = moving_hover(base);
        {
            let mut local = local.lock().unwrap();
            let mut state = shared.lock().unwrap();
            local.quick.opened(ClickButton::Left);
            state.quick_click = Some(ClickButton::Left);
            local.physical.extend([99, 100]);
            local.consumed.extend([99, 100, 101]);
        }
        let old_epoch = local.lock().unwrap().epoch;
        runtime_flags(
            &mut local.lock().unwrap(),
            &shared,
            LEFT_OPTION,
            OPTION_FLAG,
        );
        {
            let local = local.lock().unwrap();
            let state = shared.lock().unwrap();
            assert_eq!(local.hover.direction(), Some(HoverDirection::Right));
            assert_eq!(state.input_epoch, old_epoch);
        }

        // The modifier fires on its clean release. With Hover already active,
        // that release toggles it off without losing held release obligations.
        let before_cancel = Instant::now();
        assert!(matches!(
            runtime_flags(&mut local.lock().unwrap(), &shared, LEFT_OPTION, 0),
            CallbackResult::Keep
        ));
        let after_cancel = Instant::now();
        let cancelled_epoch = old_epoch.wrapping_add(1);
        {
            let local = local.lock().unwrap();
            let state = shared.lock().unwrap();
            assert_eq!(state.input_epoch, cancelled_epoch);
            assert!(!state.hover_active);
            assert!(state.config.hover_enabled);
            assert_eq!(state.quick_click, None);
            assert_eq!(local.epoch, cancelled_epoch);
            assert_eq!(local.hover.direction(), None);
            assert_eq!(local.hover_key, None);
            assert!(local.last_move >= before_cancel && local.last_move <= after_cancel);
            assert!(local.last_move > base - Duration::from_millis(100));
            assert_eq!(local.quick.pending_up(), Some(ClickButton::Left));
            assert_eq!(
                local.physical.iter().copied().collect::<HashSet<_>>(),
                HashSet::from([99, 100])
            );
            assert_eq!(
                local.consumed.iter().copied().collect::<HashSet<_>>(),
                HashSet::from([99, 100, 101])
            );
        }
        let cancelled_pacing = local.lock().unwrap().last_move;
        assert_eq!(
            super::super::post_hover_for_epoch(100.0, 200.0, old_epoch),
            Err("Pointer action cancelled before native posting".into())
        );

        // A new observed modifier press and release activates Hover again. It
        // must revoke once more and start idle with fresh pacing and no ghost
        // authorization from the previous modifier gesture.
        runtime_flags(
            &mut local.lock().unwrap(),
            &shared,
            LEFT_OPTION,
            OPTION_FLAG,
        );
        thread::sleep(Duration::from_millis(5));
        let before_activate = Instant::now();
        assert!(matches!(
            runtime_flags(&mut local.lock().unwrap(), &shared, LEFT_OPTION, 0),
            CallbackResult::Keep
        ));
        let after_activate = Instant::now();
        let active_epoch = cancelled_epoch.wrapping_add(1);
        {
            let local = local.lock().unwrap();
            let state = shared.lock().unwrap();
            assert_eq!(state.input_epoch, active_epoch);
            assert!(state.hover_active);
            assert!(state.config.hover_enabled);
            assert_eq!(state.quick_click, None);
            assert_eq!(local.epoch, active_epoch);
            assert_eq!(local.hover.direction(), None);
            assert_eq!(local.hover_key, None);
            assert!(local.last_move >= before_activate && local.last_move <= after_activate);
            assert!(local.last_move > cancelled_pacing);
            assert_eq!(local.quick.pending_up(), Some(ClickButton::Left));
            assert_eq!(
                local.physical.iter().copied().collect::<HashSet<_>>(),
                HashSet::from([99, 100])
            );
            assert_eq!(
                local.consumed.iter().copied().collect::<HashSet<_>>(),
                HashSet::from([99, 100, 101])
            );
        }
        runtime_tick_with(
            &local,
            &shared,
            || panic!("fresh Hover authorization must start without a direction"),
            || before_activate + Duration::from_millis(100),
            |_, _, _| panic!("fresh Hover authorization must not post before a direction press"),
        );
        assert_eq!(
            super::super::post_hover_for_epoch(100.0, 200.0, old_epoch),
            Err("Pointer action cancelled before native posting".into())
        );
        assert_eq!(
            super::super::post_hover_for_epoch(100.0, 200.0, cancelled_epoch),
            Err("Pointer action cancelled before native posting".into())
        );
    }

    #[test]
    fn injected_reentrant_toggle_during_hover_post_prevents_pacing_advance_and_rejects_old_epoch() {
        let _epoch = crate::state::lock_test_input_epoch();
        let base = Instant::now();
        let (local, shared) = moving_hover(base);
        runtime_tick_with(
            &local,
            &shared,
            || Some((100.0, 200.0)),
            || base,
            |x, y, epoch| {
                assert_eq!((x, y, epoch), (103.0, 200.0, 0));
                // Model cancellation arriving after this request was authorized
                // but before the tick records its acceptance.
                assert!(key_event(&local, &shared, 124, true, false));
                Ok(())
            },
        );
        {
            let local = local.lock().unwrap();
            let state = shared.lock().unwrap();
            assert_eq!(state.input_epoch, 1);
            assert!(!state.hover_active);
            assert_eq!(local.epoch, 1);
            assert_eq!(local.hover.direction(), None);
            assert_eq!(local.hover_key, None);
            assert!(local.last_move > base);
            assert_ne!(local.last_move, base);
        }
        assert_eq!(
            super::super::post_hover_for_epoch(103.0, 200.0, 0),
            Err("Pointer action cancelled before native posting".into())
        );
        assert!(!shared.lock().unwrap().hover_active);
        assert_eq!(local.lock().unwrap().hover.direction(), None);
    }

    #[test]
    fn hover_tick_ignores_ineligible_direction_without_touching_dependencies() {
        let _epoch = crate::state::lock_test_input_epoch();
        let base = Instant::now();
        let (local, shared) = moving_hover(base);
        local.lock().unwrap().hover.stop();
        runtime_tick_with(
            &local,
            &shared,
            || panic!("pointer must not be queried without a direction"),
            || base,
            |_, _, _| panic!("no motion request is eligible"),
        );
        assert_eq!(local.lock().unwrap().hover.direction(), None);
    }

    #[test]
    fn failed_hover_post_does_not_advance_pacing_and_later_due_tick_retries() {
        let _epoch = crate::state::lock_test_input_epoch();
        let base = Instant::now();
        let earlier = base - Duration::from_millis(100);
        let (local, shared) = moving_hover(base);
        runtime_tick_with(
            &local,
            &shared,
            || Some((100.0, 200.0)),
            || base,
            |x, y, epoch| {
                assert_eq!((x, y, epoch), (103.0, 200.0, 0));
                Err("injected queue rejection".into())
            },
        );
        assert_eq!(local.lock().unwrap().last_move, earlier);
        let due = base + Duration::from_millis(5);
        runtime_tick_with(
            &local,
            &shared,
            || Some((100.0, 200.0)),
            || due,
            |x, y, epoch| {
                assert_eq!((x, y, epoch), (103.0, 200.0, 0));
                Ok(())
            },
        );
        assert_eq!(local.lock().unwrap().last_move, due);
    }

    #[test]
    fn current_hover_post_advances_pacing_but_stale_epoch_does_not() {
        let _epoch = crate::state::lock_test_input_epoch();
        let base = Instant::now();
        let (local, shared) = moving_hover(base);
        let due = base + Duration::from_millis(5);
        runtime_tick_with(
            &local,
            &shared,
            || Some((100.0, 200.0)),
            || due,
            |x, y, epoch| {
                assert_eq!((x, y, epoch), (103.0, 200.0, 0));
                Ok(())
            },
        );
        assert_eq!(local.lock().unwrap().last_move, due);
        assert_eq!(
            local.lock().unwrap().hover.direction(),
            Some(HoverDirection::Right)
        );

        let later = due + Duration::from_millis(100);
        runtime_tick_with(
            &local,
            &shared,
            || Some((103.0, 200.0)),
            || later,
            |_, _, epoch| {
                shared.lock().unwrap().revoke_input();
                assert_eq!(epoch, 0);
                Ok(())
            },
        );
        let local = local.lock().unwrap();
        assert_eq!(local.hover.direction(), None);
        assert_ne!(local.last_move, later);
        assert_eq!(local.epoch, 1);
    }

    #[test]
    fn spawn_failure_rolls_back_start_and_a_later_success_clears_old_status() {
        let _epoch = crate::state::lock_test_input_epoch();
        let shared = std::sync::Arc::new(Mutex::new(SharedState::new(Config::default())));
        {
            let mut state = shared.lock().unwrap();
            state.status.input_paused = true;
            state.status.tap_installed = true;
            state.status.tap_error = Some("previous failure".into());
        }
        let started = AtomicBool::new(false);
        let paused = AtomicBool::new(true);
        let handles = Mutex::new(Vec::new());
        start_with(&shared, &started, &paused, &handles, |_| {
            drop(shared.lock().unwrap());
            Err(std::io::Error::other("injected spawn failure"))
        });
        assert!(!started.load(Ordering::Acquire));
        assert!(paused.load(Ordering::Acquire));
        assert!(handles.lock().unwrap().is_empty());
        {
            let state = shared.lock().unwrap();
            assert!(state.status.input_paused);
            assert!(!state.status.tap_installed);
            assert_eq!(
                state.status.tap_error.as_deref(),
                Some("Could not start K2M input thread: injected spawn failure")
            );
        }

        start_with(&shared, &started, &paused, &handles, |_| {
            drop(shared.lock().unwrap());
            Ok(thread::spawn(|| {}))
        });
        assert!(started.load(Ordering::Acquire));
        assert!(!paused.load(Ordering::Acquire));
        let state = shared.lock().unwrap();
        assert!(!state.status.input_paused);
        assert!(!state.status.tap_installed);
        assert_eq!(state.status.tap_error, None);
        drop(state);
        for handle in handles.lock().unwrap().drain(..) {
            handle.join().unwrap();
        }
    }

    #[test]
    fn duplicate_start_is_rejected_before_spawning_or_clearing_status() {
        let _epoch = crate::state::lock_test_input_epoch();
        let shared = std::sync::Arc::new(Mutex::new(SharedState::new(Config::default())));
        {
            let mut state = shared.lock().unwrap();
            state.status.tap_error = Some("existing worker status".into());
            state.status.tap_installed = true;
        }
        let started = AtomicBool::new(true);
        let paused = AtomicBool::new(false);
        let handles = Mutex::new(Vec::new());
        start_with(&shared, &started, &paused, &handles, |_| {
            panic!("duplicate start must not spawn")
        });
        assert!(started.load(Ordering::Acquire));
        assert!(!paused.load(Ordering::Acquire));
        assert!(handles.lock().unwrap().is_empty());
        let state = shared.lock().unwrap();
        assert!(state.status.tap_installed);
        assert_eq!(
            state.status.tap_error.as_deref(),
            Some("existing worker status")
        );
    }

    #[test]
    fn normal_tap_exit_revokes_and_requests_a_new_tap() {
        let _epoch = crate::state::lock_test_input_epoch();
        let shared = std::sync::Arc::new(Mutex::new(SharedState::new(Config::default())));
        {
            let mut state = shared.lock().unwrap();
            state.status.accessibility = true;
            state.status.tap_installed = true;
            state.status.tap_error = Some("existing diagnostic".into());
        }
        let local = Mutex::new(TapLocal::new(0));
        let stopped = AtomicBool::new(false);
        let paused = AtomicBool::new(false);
        runtime_tap_exited(&shared, &local, &stopped, &paused);
        assert!(paused.load(Ordering::Acquire));
        assert!(!stopped.load(Ordering::Acquire));
        {
            let state = shared.lock().unwrap();
            assert_eq!(state.input_epoch, 1);
            assert!(!state.status.tap_installed);
            assert!(state.status.accessibility);
            assert!(state.status.input_paused);
            assert_eq!(
                state.status.tap_error.as_deref(),
                Some(
                    "The keyboard event tap stopped unexpectedly. Quit and reopen Keyboard to Mouse to resume input."
                )
            );
        }
    }

    #[test]
    fn stopped_or_already_paused_tap_exit_leaves_installation_and_input_untouched() {
        let _epoch = crate::state::lock_test_input_epoch();
        for (is_stopped, is_paused) in [(false, true), (true, false)] {
            let shared = std::sync::Arc::new(Mutex::new(SharedState::new(Config::default())));
            let local = Mutex::new(TapLocal::new(0));
            {
                let mut local = local.lock().unwrap();
                let mut state = shared.lock().unwrap();
                state.status.accessibility = true;
                state.status.tap_installed = true;
                state.status.input_paused = false;
                state.status.tap_error = Some("existing diagnostic".into());
                state.hover_active = true;
                state.quick_click = Some(ClickButton::Left);
                local.quick.opened(ClickButton::Left);
                local.hover.activate();
                local.hover.press(HoverDirection::Right);
                local.hover_key = Some(124);
                local.physical.extend([99, 124]);
                local.consumed.extend([99, 124]);
            }
            let stopped = AtomicBool::new(is_stopped);
            let paused = AtomicBool::new(is_paused);
            runtime_tap_exited(&shared, &local, &stopped, &paused);
            assert_eq!(stopped.load(Ordering::Acquire), is_stopped);
            assert_eq!(paused.load(Ordering::Acquire), is_paused);
            let local = local.lock().unwrap();
            let state = shared.lock().unwrap();
            assert_eq!(state.input_epoch, 0);
            assert_eq!(local.epoch, 0);
            assert!(state.hover_active);
            assert_eq!(state.quick_click, Some(ClickButton::Left));
            assert!(state.status.tap_installed);
            assert!(state.status.accessibility);
            assert!(!state.status.input_paused);
            assert_eq!(
                state.status.tap_error.as_deref(),
                Some("existing diagnostic")
            );
            assert_eq!(local.hover.direction(), Some(HoverDirection::Right));
            assert_eq!(local.hover_key, Some(124));
            assert_eq!(local.quick.pending_up(), Some(ClickButton::Left));
            assert_eq!(local.physical, HashSet::from([99, 124]));
            assert_eq!(local.consumed, HashSet::from([99, 124]));
        }
    }

    #[test]
    fn unexpected_normal_tap_exit_revokes_motion_but_retains_owned_releases() {
        let _epoch = crate::state::lock_test_input_epoch();
        let base = Instant::now();
        let (local, shared) = moving_hover(base);
        {
            let mut local = local.lock().unwrap();
            let mut state = shared.lock().unwrap();
            state.status.tap_installed = true;
            state.status.tap_error = Some("existing diagnostic".into());
            state.quick_click = Some(ClickButton::Left);
            local.quick.opened(ClickButton::Left);
            local.physical.extend([99, 100, 124]);
            local.consumed.extend([99, 124]);
        }
        let old_epoch = local.lock().unwrap().epoch;
        let old_pacing = local.lock().unwrap().last_move;
        let stopped = AtomicBool::new(false);
        let paused = AtomicBool::new(false);

        runtime_tap_exited(&shared, &local, &stopped, &paused);
        let after_exit = Instant::now();
        assert!(paused.load(Ordering::Acquire));
        assert!(!stopped.load(Ordering::Acquire));
        let new_epoch = {
            let local = local.lock().unwrap();
            let state = shared.lock().unwrap();
            assert_eq!(state.input_epoch, old_epoch + 1);
            assert_eq!(local.epoch, state.input_epoch);
            assert!(!state.hover_active);
            assert_eq!(state.quick_click, None);
            assert!(state.config.enabled);
            assert!(state.config.hover_enabled);
            assert!(state.status.accessibility);
            assert!(!state.status.tap_installed);
            assert!(state.status.input_paused);
            assert_eq!(
                state.status.tap_error.as_deref(),
                Some(
                    "The keyboard event tap stopped unexpectedly. Quit and reopen Keyboard to Mouse to resume input."
                )
            );
            assert_eq!(local.hover.direction(), None);
            assert_eq!(local.hover_key, None);
            assert!(local.last_move > old_pacing);
            assert!(local.last_move <= after_exit);
            assert_eq!(local.quick.pending_up(), Some(ClickButton::Left));
            assert_eq!(local.physical, HashSet::from([99, 100, 124]));
            assert_eq!(local.consumed, HashSet::from([99, 124]));
            state.input_epoch
        };
        assert_eq!(
            super::super::post_hover_for_epoch(100.0, 200.0, old_epoch),
            Err("Pointer action cancelled before native posting".into())
        );

        // Both an automatic teardown report and pointer ticks must stay
        // inert: no new epoch, no move, and no unpublished direction.
        let observed = base + Duration::from_secs(2);
        runtime_tap_exited(&shared, &local, &stopped, &paused);
        runtime_tick_with(
            &local,
            &shared,
            || panic!("a revoked tap must not query a pointer"),
            || observed,
            |_, _, _| panic!("a revoked tap must not request a move"),
        );
        {
            let local = local.lock().unwrap();
            let state = shared.lock().unwrap();
            assert_eq!(state.input_epoch, new_epoch);
            assert_eq!(local.epoch, new_epoch);
            assert_eq!(local.hover.direction(), None);
            assert_eq!(local.quick.pending_up(), Some(ClickButton::Left));
            assert_eq!(local.physical, HashSet::from([99, 100, 124]));
            assert_eq!(local.consumed, HashSet::from([99, 124]));
        }

        // Even normal-install status claiming a fresh tap leaves the
        // controller pause set. It clears only the shared status fields.
        runtime_status(&shared, true, true, None);
        assert!(paused.load(Ordering::Acquire));
        {
            let state = shared.lock().unwrap();
            assert!(state.status.accessibility);
            assert!(state.status.tap_installed);
            assert!(!state.status.input_paused);
            assert!(state.status.tap_error.is_none());
            assert_eq!(state.input_epoch, new_epoch);
            assert!(!state.hover_active);
            assert_eq!(state.quick_click, None);
        }
        runtime_tick_with(
            &local,
            &shared,
            || panic!("status alone must not restore pointer motion"),
            || observed,
            |_, _, _| panic!("status alone must not request a move"),
        );
        assert_eq!(shared.lock().unwrap().input_epoch, new_epoch);

        // Only matching releases discharge the retained obligations. This
        // process-local seam never posts a native keyboard or mouse event.
        assert!(key_event(&local, &shared, 124, false, false));
        assert!(!key_event(&local, &shared, 100, false, false));
        assert!(key_event(&local, &shared, 99, false, false));
        {
            let local = local.lock().unwrap();
            assert!(local.physical.is_empty());
            assert!(local.consumed.is_empty());
            assert_eq!(local.quick.pending_up(), Some(ClickButton::Left));
        }
        assert!(local.lock().unwrap().quick.consume_up(ClickButton::Left));
        assert_eq!(local.lock().unwrap().quick.pending_up(), None);
        assert_eq!(shared.lock().unwrap().input_epoch, new_epoch);
        assert!(paused.load(Ordering::Acquire));
    }

    #[test]
    fn permission_loss_revokes_once_and_reauthorization_requires_fresh_input() {
        let _epoch = crate::state::lock_test_input_epoch();
        use super::super::macos_input::LEFT_OPTION;
        const OPTION_FLAG: u64 = 0x0008_0000;

        let base = Instant::now();
        let (local, shared) = moving_hover(base);
        {
            let mut local = local.lock().unwrap();
            let mut state = shared.lock().unwrap();
            local.quick.opened(ClickButton::Left);
            state.quick_click = Some(ClickButton::Left);
            local.physical.extend([99, 100]);
            local.consumed.extend([99, 100]);
            state.status.input_paused = true;
        }

        runtime_status(&shared, false, false, Some("permission lost".to_owned()));
        {
            let local = local.lock().unwrap();
            let state = shared.lock().unwrap();
            assert_eq!(state.input_epoch, 1);
            assert!(!state.hover_active);
            assert_eq!(state.quick_click, None);
            assert!(state.config.enabled);
            assert!(state.config.hover_enabled);
            assert_eq!(local.quick.pending_up(), Some(ClickButton::Left));
            assert_eq!(local.physical, HashSet::from([99, 100]));
            assert_eq!(local.consumed, HashSet::from([99, 100]));
            assert!(!state.status.accessibility);
            assert!(!state.status.tap_installed);
            assert!(state.status.input_paused);
        }

        // Repeated polling without permission must not keep advancing epochs.
        runtime_status(&shared, false, false, Some("permission lost".to_owned()));
        assert_eq!(shared.lock().unwrap().input_epoch, 1);
        let observed = base + Duration::from_secs(2);
        runtime_tick_with(
            &local,
            &shared,
            || panic!("an untrusted tap must not query a pointer"),
            || observed,
            |_, _, _| panic!("an untrusted tap must not request a move"),
        );
        {
            let local = local.lock().unwrap();
            assert_eq!(local.epoch, 1);
            assert_eq!(local.hover.direction(), None);
            assert_eq!(local.hover_key, None);
            assert_eq!(local.quick.pending_up(), Some(ClickButton::Left));
            assert_eq!(local.physical, HashSet::from([99, 100]));
        }

        runtime_status(&shared, true, true, None);
        {
            let state = shared.lock().unwrap();
            assert_eq!(state.input_epoch, 1);
            assert!(!state.hover_active);
            assert_eq!(state.quick_click, None);
            assert!(state.status.accessibility);
            assert!(state.status.tap_installed);
            assert!(!state.status.input_paused);
            assert!(state.status.tap_error.is_none());
        }
        runtime_tick_with(
            &local,
            &shared,
            || panic!("restoring trust alone must not restore pointer motion"),
            || observed,
            |_, _, _| panic!("restoring trust alone must not request a move"),
        );
        assert_eq!(shared.lock().unwrap().input_epoch, 1);

        // A fresh physical modifier gesture authorizes a new idle Hover epoch.
        // The stale physical and consumed key sets survive the transition,
        // while the old Hover direction cannot be resumed by this key press.
        runtime_flags(
            &mut local.lock().unwrap(),
            &shared,
            LEFT_OPTION,
            OPTION_FLAG,
        );
        runtime_flags(&mut local.lock().unwrap(), &shared, LEFT_OPTION, 0);
        {
            let local = local.lock().unwrap();
            let state = shared.lock().unwrap();
            assert_eq!(state.input_epoch, 2);
            assert!(state.hover_active);
            assert_eq!(local.hover.direction(), None);
            assert_eq!(local.quick.pending_up(), Some(ClickButton::Left));
        }
        assert!(key_event(&local, &shared, 2, true, false));
        let pacing = local.lock().unwrap().last_move;
        let observed = pacing + Duration::from_millis(30);
        runtime_tick_with(
            &local,
            &shared,
            || Some((103.0, 200.0)),
            || observed,
            |x, y, epoch| {
                assert_eq!((x, y, epoch), (106.0, 200.0, 2));
                Ok(())
            },
        );
        {
            let local = local.lock().unwrap();
            let state = shared.lock().unwrap();
            assert_eq!(local.last_move, observed);
            assert_eq!(local.epoch, 2);
            assert_eq!(local.hover.direction(), Some(HoverDirection::Right));
            assert!(state.hover_active);
        }

        // Losing trust after a guarded post wins before its pacing recheck.
        // The accepted move is not withdrawn by this test, and its timestamp
        // cannot contaminate the revoked epoch or the next authorized gesture.
        let observed = pacing + Duration::from_millis(100);
        runtime_tick_with(
            &local,
            &shared,
            || Some((103.0, 200.0)),
            || observed,
            |x, y, epoch| {
                assert_eq!((x, y, epoch), (106.0, 200.0, 2));
                runtime_status(&shared, false, false, Some("permission lost".to_owned()));
                Ok(())
            },
        );
        {
            let local = local.lock().unwrap();
            let state = shared.lock().unwrap();
            assert_eq!(state.input_epoch, 3);
            assert!(!state.hover_active);
            assert_eq!(local.epoch, 3);
            assert_eq!(local.hover.direction(), None);
            assert_ne!(local.last_move, observed);
            assert_eq!(local.quick.pending_up(), Some(ClickButton::Left));
            assert_eq!(local.physical, HashSet::from([99, 100, 2]));
        }
    }

    #[test]
    fn injected_hover_escape_dismissal_owns_repeats_and_key_up() {
        let _epoch = crate::state::lock_test_input_epoch();
        let (local, shared) = ready_hover();
        const ESCAPE: u16 = 53;

        assert!(key_event(&local, &shared, ESCAPE, true, false));
        let revoked_epoch = {
            let local = local.lock().unwrap();
            let state = shared.lock().unwrap();
            assert!(!state.hover_active);
            assert_eq!(state.input_epoch, 1);
            assert_eq!(local.epoch, 1);
            assert_eq!(local.hover.direction(), None);
            assert!(local.consumed.contains(&ESCAPE));
            assert!(local.physical.contains(&ESCAPE));
            local.epoch
        };

        assert!(
            key_event(&local, &shared, ESCAPE, true, true),
            "Hover Esc repeats must not leak to the focused application"
        );
        assert_eq!(
            shared.lock().unwrap().input_epoch,
            revoked_epoch,
            "a repeat must not revoke or authorize another input epoch"
        );

        assert!(
            key_event(&local, &shared, ESCAPE, false, false),
            "the matching Hover Esc release must not leak either"
        );
        {
            let local = local.lock().unwrap();
            let state = shared.lock().unwrap();
            assert!(!state.hover_active);
            assert_eq!(state.input_epoch, revoked_epoch);
            assert!(!local.consumed.contains(&ESCAPE));
            assert!(!local.physical.contains(&ESCAPE));
        }

        // Only the dismissal key was owned; another key still passes through
        // once Hover is off and no overlay needs it.
        assert!(!key_event(&local, &shared, 12, true, false));
        assert!(!key_event(&local, &shared, 12, false, false));
    }

    #[test]
    fn injected_caps_lock_flags_spoil_a_modifier_tap_through_runtime_routing() {
        use super::super::macos_input::CAPS_LOCK;
        use crate::config::Hotkey;

        let _epoch = crate::state::lock_test_input_epoch();
        const COMMAND_FLAG: u64 = 0x0010_0000;
        const CAPS_LOCK_FLAG: u64 = 0x0001_0000;
        const RIGHT_COMMAND: u16 = super::super::macos_input::RIGHT_COMMAND;

        let config = Config {
            hotkey: Hotkey::LeftCommand,
            hover_hotkey: Hotkey::RightCommand,
            hover_enabled: true,
            ..Config::default()
        };
        let mut state = SharedState::new(config);
        state.status.accessibility = true;
        let shared = std::sync::Arc::new(Mutex::new(state));
        let local = Mutex::new(TapLocal::new(0));

        runtime_flags(&mut local.lock().unwrap(), &shared, RIGHT_COMMAND, COMMAND_FLAG);
        runtime_flags(
            &mut local.lock().unwrap(),
            &shared,
            CAPS_LOCK,
            COMMAND_FLAG | CAPS_LOCK_FLAG,
        );
        runtime_flags(&mut local.lock().unwrap(), &shared, RIGHT_COMMAND, CAPS_LOCK_FLAG);
        {
            let local = local.lock().unwrap();
            let state = shared.lock().unwrap();
            assert!(!state.hover_active);
            assert_eq!(state.input_epoch, 0);
            assert_eq!(local.epoch, 0);
        }

        runtime_flags(
            &mut local.lock().unwrap(),
            &shared,
            RIGHT_COMMAND,
            COMMAND_FLAG | CAPS_LOCK_FLAG,
        );
        runtime_flags(&mut local.lock().unwrap(), &shared, RIGHT_COMMAND, CAPS_LOCK_FLAG);
        {
            let local = local.lock().unwrap();
            let state = shared.lock().unwrap();
            assert!(state.hover_active);
            assert_eq!(state.input_epoch, 1);
            assert_eq!(local.epoch, 1);
        }
    }

    #[test]
    fn shutdown_closes_a_late_ready_status_without_erasing_its_permission_error() {
        let mut status = crate::state::RuntimeStatus {
            accessibility: true,
            tap_installed: true,
            input_paused: false,
            tap_error: Some("permission lost".to_owned()),
            ..Default::default()
        };

        mark_runtime_shutdown(&mut status);

        assert!(status.accessibility);
        assert!(!status.tap_installed);
        assert!(status.input_paused);
        assert_eq!(status.tap_error.as_deref(), Some("permission lost"));
    }
}

// Native workers and the event-tap adapter. All gesture, click priority and
// pairing decisions belong to the tested policy modules, not to this adapter.
static RUNTIME_STOP: AtomicBool = AtomicBool::new(false);
static RUNTIME_STARTED: AtomicBool = AtomicBool::new(false);
static RUNTIME_TAP: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static RUNTIME_HANDLES: std::sync::Mutex<Vec<std::thread::JoinHandle<()>>> =
    std::sync::Mutex::new(Vec::new());

fn runtime_key(keycode: u16) -> Option<crate::input::Key> {
    use crate::input::Key;
    Some(match keycode {
        0 => Key::Char('A'), 11 => Key::Char('B'), 8 => Key::Char('C'),
        2 => Key::Char('D'), 14 => Key::Char('E'), 3 => Key::Char('F'),
        5 => Key::Char('G'), 4 => Key::Char('H'), 34 => Key::Char('I'),
        38 => Key::Char('J'), 40 => Key::Char('K'), 37 => Key::Char('L'),
        46 => Key::Char('M'), 45 => Key::Char('N'), 31 => Key::Char('O'),
        35 => Key::Char('P'), 12 => Key::Char('Q'), 15 => Key::Char('R'),
        1 => Key::Char('S'), 17 => Key::Char('T'), 32 => Key::Char('U'),
        9 => Key::Char('V'), 13 => Key::Char('W'), 7 => Key::Char('X'),
        16 => Key::Char('Y'), 6 => Key::Char('Z'), 41 => Key::Char(';'),
        43 => Key::Char(','), 47 => Key::Char('.'), 44 => Key::Char('/'),
        49 => Key::Space, 36 | 76 => Key::Enter, 51 => Key::Backspace,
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
            self.quick.reset();
            self.hover.stop();
            self.physical.clear();
            self.hover_key = None;
            self.last_move = Instant::now();
            self.epoch = state.input_epoch;
        }
        if !state.config.enabled
            || !state.config.hover_enabled
            || !state.hover_active
            || state.overlay.is_some()
        {
            if self.hover.is_moving() || self.hover_key.is_some() {
                self.hover.stop();
                self.hover_key = None;
            }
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

fn runtime_pointer() -> Option<(f64, f64)> { pointer_location() }

fn runtime_mouse(
    local: &mut TapLocal,
    shared: &Shared,
    event_type: CGEventType,
    event: &CGEvent,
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
                local.epoch = state.input_epoch;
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
    if swallow { CallbackResult::Drop } else { CallbackResult::Keep }
}

fn runtime_key_event(
    local: &mut TapLocal,
    shared: &Shared,
    keycode: u16,
    down: bool,
    repeat: bool,
) -> CallbackResult {
    use crate::input::{InputResult, Key, press_for_mode};
    use crate::state::{Feedback, LastAction};
    let mut ctx = None;
    let mut action = None;
    let mut swallow = false;
    {
        let mut state = shared.lock().unwrap();
        local.sync(&mut state);
        if down {
            if repeat {
                swallow = local.consumed.contains(&keycode);
            } else if local.physical.insert(keycode) {
                let hover_on = state.config.enabled && state.config.hover_enabled && state.hover_active && state.overlay.is_none();
                let mapped = runtime_key(keycode);
                if hover_on {
                    let direction = match mapped {
                        Some(Key::Char(letter)) => state.config.hover_bindings.direction_for(crate::hover::HoverKey::Char(letter)),
                        _ => match keycode {
                            123 => state.config.hover_bindings.direction_for(crate::hover::HoverKey::Left),
                            124 => state.config.hover_bindings.direction_for(crate::hover::HoverKey::Right),
                            125 => state.config.hover_bindings.direction_for(crate::hover::HoverKey::Down),
                            126 => state.config.hover_bindings.direction_for(crate::hover::HoverKey::Up),
                            _ => None,
                        },
                    };
                    if let Some(direction) = direction {
                        if local.hover.press(direction).is_some() {
                            local.hover_key = Some(keycode);
                            local.last_move = Instant::now();
                        } else if local.hover_key == Some(keycode) {
                            local.hover_key = None;
                        }
                        swallow = true;
                    } else if mapped == Some(Key::Escape) {
                        state.revoke_input();
                        local.epoch = state.input_epoch;
                        swallow = true;
                    }
                }
                if !swallow && state.overlay.is_some() && state.config.enabled {
                    if let Some(key) = mapped {
                        swallow = true;
                        local.consumed.insert(keycode);
                        let click_mode = state.config.click_mode;
                        let quick_button = state.config.quick_button;
                        match press_for_mode(&mut state.sequence, key, click_mode, quick_button) {
                            InputResult::None => {}
                            InputResult::Updated => state.feedback = None,
                            InputResult::Rejected(message) => state.feedback = Some(Feedback { message, created_at: Instant::now() }),
                            InputResult::Dismiss => {
                                state.dismiss_overlay();
                                local.epoch = state.input_epoch;
                            }
                            InputResult::Action(wanted) => {
                                if let Some(session) = state.overlay.as_ref() {
                                    let layout = overlay_layout(session.display.rect.width as f32, session.display.rect.height as f32);
                                    if let Some(seq) = state.sequence.subcell {
                                        let (x, y) = target_point(&session.display.rect, &layout, state.sequence.column.unwrap_or(0), state.sequence.row.unwrap_or(0), seq.0, seq.1);
                                        state.status.last_action = Some(LastAction {
                                            action: wanted.clone(), coordinate: state.sequence.selection_label(),
                                            target: (x, y), display_name: session.display.name.clone(),
                                        });
                                        post(&mut action, wanted, (x, y));
                                    }
                                }
                                state.dismiss_overlay();
                                local.epoch = state.input_epoch;
                            }
                        }
                    }
                }
            }
        } else {
            local.physical.remove(&keycode);
            if local.consumed.remove(&keycode) {
                swallow = true;
            }
            if local.hover_key == Some(keycode) {
                local.hover.stop();
                local.hover_key = None;
            }
        }
        if state.overlay.is_some() { ctx = state.repaint_ctx(); }
    }
    if let Some((wanted, (x, y))) = action {
        if let Err(error) = perform_action(wanted, x, y) {
            log::warn!("K2M action was not queued: {error}");
            if let Ok(mut state) = shared.lock() {
                state.feedback = Some(Feedback {
                    message: format!("Could not queue the action: {error}"),
                    created_at: Instant::now(),
                });
                ctx = state.repaint_ctx();
            }
        }
    }
    notify_after_unlock(ctx);
    if swallow { CallbackResult::Drop } else { CallbackResult::Keep }
}

fn post(action: &mut Option<(Action, (f64, f64))>, wanted: Action, point: (f64, f64)) {
    *action = Some((wanted, point));
}

fn runtime_flags(local: &mut TapLocal, shared: &Shared, keycode: u16, flags: u64) -> CallbackResult {
    let mut ctx = None;
    {
        let mut state = shared.lock().unwrap();
        local.sync(&mut state);
        if let Some(hotkey) = local.gesture.on_flags_changed(keycode, flags) {
            if state.config.enabled {
                let config = &state.config;
                if hotkey == config.hotkey {
                    state.stop_hover();
                    if state.overlay.is_some() { state.dismiss_overlay(); }
                    else { state.open_overlay_at(runtime_pointer(), false); }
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
            // A mode toggle is a native-owned boundary: reset ownership even
            // when disabled so stale holds never survive a settings change.
            local.quick.reset();
            local.hover.stop();
            local.hover_key = None;
            local.physical.clear();
            local.epoch = state.input_epoch;
        }
    }
    notify_after_unlock(ctx);
    CallbackResult::Keep
}

fn runtime_tick(local: &mut TapLocal, shared: &Shared) {
    let now = Instant::now();
    let mut outcome = None;
    {
        let mut state = shared.lock().unwrap();
        local.sync(&mut state);
        if state.config.enabled && state.status.accessibility {
            if let (Some(direction), Some((x, y))) = (local.hover.direction(), runtime_pointer()) {
                if now.duration_since(local.last_move) >= Duration::from_millis(16) {
                    let vector = direction.vector();
                    let rect = state.status.displays.iter().find(|d| x >= d.rect.x as f64 && x < (d.rect.x + d.rect.width) as f64 && y >= d.rect.y as f64 && y < (d.rect.y + d.rect.height) as f64).map(|d| d.rect);
                    let mut nx = x + vector.0 * 3.0;
                    let mut ny = y + vector.1 * 3.0;
                    if let Some(rect) = rect {
                        nx = nx.clamp(rect.x as f64, (rect.x + rect.width - 1.0) as f64);
                        ny = ny.clamp(rect.y as f64, (rect.y + rect.height - 1.0) as f64);
                    }
                    outcome = Some((nx, ny));
                    local.last_move = now;
                }
            }
        }
    }
    if let Some((x, y)) = outcome {
        if let Err(error) = post_mouse(CGEventType::MouseMoved, CGPoint::new(x, y), CGMouseButton::Left, 0, None) {
            log::debug!("K2M hover move: {error}");
        }
    }
}

fn runtime_callback(local: &std::sync::Mutex<TapLocal>, shared: &Shared, event_type: CGEventType, event: &CGEvent) -> CallbackResult {
                    if matches!(event_type, CGEventType::TapDisabledByTimeout | CGEventType::TapDisabledByUserInput) {
        log::warn!("K2M event tap disabled by the system");
        let trusted = accessibility_trusted();
        let ctx = {
            let mut state = shared.lock().unwrap();
            if trusted {
                state.status.accessibility = true;
                state.status.tap_installed = true;
                state.status.tap_error = None;
            } else {
                state.status.accessibility = false;
                state.status.tap_installed = false;
            }
            state.revoke_input();
            local.lock().unwrap().epoch = u64::MAX;
            state.repaint_ctx()
        };
        notify_after_unlock(ctx);
        let port = RUNTIME_TAP.load(Ordering::Acquire);
        if trusted && !port.is_null() && !RUNTIME_STOP.load(Ordering::Acquire) {
            unsafe { CGEventTapEnable(port, true); }
        }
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
    match event_type {
        CGEventType::LeftMouseDown | CGEventType::LeftMouseUp | CGEventType::RightMouseDown
        | CGEventType::RightMouseUp | CGEventType::OtherMouseDown | CGEventType::OtherMouseUp =>
            runtime_mouse(&mut local_ref, shared, event_type, event),
        CGEventType::FlagsChanged =>
            runtime_flags(&mut local_ref, shared, event.get_integer_value_field(EventField::KEYBOARD_EVENT_KEYCODE) as u16, event.get_flags().bits()),
        CGEventType::KeyDown | CGEventType::KeyUp => {
            let keycode = event.get_integer_value_field(EventField::KEYBOARD_EVENT_KEYCODE) as u16;
            let repeat = event.get_integer_value_field(EventField::KEYBOARD_EVENT_AUTOREPEAT) != 0;
            runtime_key_event(&mut local_ref, shared, keycode, matches!(event_type, CGEventType::KeyDown), repeat)
        }
        _ => CallbackResult::Keep,
    }
}

fn runtime_status(shared: &Shared, trusted: bool, installed: bool, error: Option<String>) {
    let ctx = {
        let mut state = shared.lock().unwrap();
        state.status.accessibility = trusted;
        state.status.tap_installed = installed;
        state.status.tap_error = error;
        state.repaint_ctx()
    };
    notify_after_unlock(ctx);
}

fn runtime_install_tap(shared: Shared, local: TapLocal) -> Result<(), String> {
    let cell = std::sync::Arc::new(std::sync::Mutex::new(local));
    let callback_cell = cell.clone();
    let callback_shared = shared.clone();
    let tap = CGEventTap::new(
        CGEventTapLocation::Session,
        CGEventTapPlacement::HeadInsertEventTap,
        CGEventTapOptions::Default,
        vec![
            CGEventType::KeyDown, CGEventType::KeyUp, CGEventType::FlagsChanged,
            CGEventType::LeftMouseDown, CGEventType::LeftMouseUp,
            CGEventType::RightMouseDown, CGEventType::RightMouseUp,
            CGEventType::OtherMouseDown, CGEventType::OtherMouseUp,
        ],
        move |_proxy, event_type, event| runtime_callback(&callback_cell, &callback_shared, event_type, event),
    ).map_err(|_| "Could not create the keyboard event tap".to_owned())?;
    if RUNTIME_STOP.load(Ordering::Acquire) { return Ok(()); }
    let port = tap.mach_port().as_concrete_TypeRef() as *mut c_void;
    RUNTIME_TAP.store(port, Ordering::Release);
    tap.enable();
    runtime_status(&shared, true, true, None);
    log::info!("K2M event tap installed");
    let mut next_permissions = Instant::now();
    while !RUNTIME_STOP.load(Ordering::Acquire) {
        unsafe { CFRunLoop::run_in_mode(kCFRunLoopCommonModes, Duration::from_millis(12), false); }
        if Instant::now() >= next_permissions {
            next_permissions = Instant::now() + Duration::from_millis(200);
            let trusted = accessibility_trusted();
            if !trusted {
                {
                    let mut state = shared.lock().unwrap();
                    state.revoke_input();
                    state.status.accessibility = false;
                    state.status.tap_installed = false;
                }
                runtime_status(&shared, false, false, Some("Accessibility permission is required".to_owned()));
                break;
            }
        }
        if RUNTIME_STOP.load(Ordering::Acquire) { break; }
        runtime_tick(&mut cell.lock().unwrap(), &shared);
    }
    RUNTIME_TAP.store(ptr::null_mut(), Ordering::Release);
    drop(tap);
    Ok(())
}

fn runtime_input(shared: Shared) {
    while !RUNTIME_STOP.load(Ordering::Acquire) {
        if !accessibility_trusted() {
            runtime_status(&shared, false, false, None);
            thread::sleep(Duration::from_millis(200));
            continue;
        }
        let epoch = {
            let mut state = shared.lock().unwrap();
            state.status.accessibility = true;
            state.input_epoch
        };
        if let Err(error) = runtime_install_tap(shared.clone(), TapLocal::new(epoch)) {
            log::warn!("{error}; retrying");
            runtime_status(&shared, true, false, Some(error));
            thread::sleep(Duration::from_millis(300));
        } else if !RUNTIME_STOP.load(Ordering::Acquire) {
            thread::sleep(Duration::from_millis(200));
        }
    }
}

pub fn start(shared: Shared) {
    if RUNTIME_STARTED.swap(true, Ordering::AcqRel) { return; }
    RUNTIME_STOP.store(false, Ordering::Release);
    let handle = thread::Builder::new().name("k2m-input".to_owned()).spawn(move || runtime_input(shared));
    match handle {
        Ok(handle) => RUNTIME_HANDLES.lock().unwrap().push(handle),
        Err(error) => {
            RUNTIME_STARTED.store(false, Ordering::Release);
            log::error!("Could not start K2M input thread: {error}");
        }
    }
}

pub fn shutdown() {
    RUNTIME_STOP.store(true, Ordering::Release);
    let handles: Vec<_> = RUNTIME_HANDLES.lock().unwrap().drain(..).collect();
    for handle in handles {
        if handle.join().is_err() { log::warn!("K2M input worker stopped unexpectedly"); }
    }
    RUNTIME_STARTED.store(false, Ordering::Release);
    let worker = ACTION_WORKER.lock().unwrap().take();
    if let Some(worker) = worker {
        worker.stopping.store(true, Ordering::Release);
        drop(worker.sender);
        if worker.handle.join().is_err() { log::warn!("K2M action worker stopped unexpectedly"); }
    }
}

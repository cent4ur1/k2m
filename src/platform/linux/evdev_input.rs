//! Linux `/dev/input/event*` (evdev) global keyboard listener and `/dev/uinput` virtual mouse/keyboard.
//! Used primarily on Wayland when the user grants `input` group / `/dev/uinput` permissions.

use std::fs::{self, OpenOptions};
use std::path::Path;
use std::sync::mpsc::Sender;
use std::thread;
use std::time::{Duration, Instant};

use evdev::uinput::{VirtualDevice, VirtualDeviceBuilder};
use evdev::{
    AbsInfo, AttributeSet, Device, EventType, InputEvent, Key, RelativeAxisType, UinputAbsSetup,
};

use crate::core::grid::{Point, Rect};
use crate::core::keys::{LogicalKey, ModifierKey, MouseAction, MouseButton};
use crate::platform::keymaps::{linux_evdev_to_logical, linux_evdev_to_modifier};

/// Honest runtime probe of Linux `/dev/input` and `/dev/uinput` device permissions.
#[derive(Debug, Clone, Copy)]
pub struct EvdevPermissions {
    pub can_read_input_devices: bool,
    pub keyboard_count: usize,
    pub can_write_uinput: bool,
}

impl EvdevPermissions {
    pub fn probe() -> Self {
        let mut readable = false;
        let mut keyboards = 0usize;

        if let Ok(entries) = fs::read_dir("/dev/input") {
            for entry in entries.flatten() {
                let name = entry.file_name();
                if !name.to_string_lossy().starts_with("event") {
                    continue;
                }
                if let Ok(dev) = Device::open(entry.path()) {
                    readable = true;
                    if dev.supported_keys().is_some_and(|keys| {
                        keys.contains(Key::KEY_A) && keys.contains(Key::KEY_SPACE)
                    }) {
                        keyboards += 1;
                    }
                }
            }
        }

        let can_write_uinput = OpenOptions::new()
            .read(true)
            .write(true)
            .open(Path::new("/dev/uinput"))
            .is_ok();

        Self {
            can_read_input_devices: readable,
            keyboard_count: keyboards,
            can_write_uinput,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub enum EvdevInputEvent {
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

/// Spawns lightweight reader threads for each readable `/dev/input/event*` keyboard or mouse device.
pub fn spawn_evdev_listeners(tx: Sender<EvdevInputEvent>) -> usize {
    let started_at = Instant::now();
    let mut count = 0usize;
    let Ok(entries) = fs::read_dir("/dev/input") else {
        return 0;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !entry.file_name().to_string_lossy().starts_with("event") {
            continue;
        }
        let Ok(mut dev) = Device::open(&path) else {
            continue;
        };
        let has_keys = dev
            .supported_keys()
            .is_some_and(|k| k.contains(Key::KEY_A) || k.contains(Key::BTN_LEFT));
        if !has_keys {
            continue;
        }
        // Skip our own virtual pointer to avoid feedback loops.
        if dev.name().is_some_and(|n| n.starts_with("Key to Mouse")) {
            continue;
        }

        let tx_clone = tx.clone();
        thread::spawn(move || {
            loop {
                match dev.fetch_events() {
                    Ok(iter) => {
                        for ev in iter {
                            if ev.event_type() != EventType::KEY {
                                continue;
                            }
                            let val = ev.value();
                            // 0 = release, 1 = press, 2 = repeat (ignore repeats for tap/trigger)
                            if val != 0 && val != 1 {
                                continue;
                            }
                            let pressed = val == 1;
                            let code = ev.code();
                            if code == Key::BTN_LEFT.code()
                                || code == Key::BTN_RIGHT.code()
                                || code == Key::BTN_MIDDLE.code()
                            {
                                if pressed {
                                    let _ = tx_clone.send(EvdevInputEvent::MouseButtonDown);
                                }
                            } else if let Some(modifier) = linux_evdev_to_modifier(code) {
                                let now_ms = started_at.elapsed().as_millis() as u64;
                                let _ = tx_clone.send(EvdevInputEvent::Modifier {
                                    key: modifier,
                                    pressed,
                                    now_ms,
                                });
                            } else {
                                let key = linux_evdev_to_logical(code);
                                let _ = tx_clone.send(EvdevInputEvent::Key { key, pressed });
                            }
                        }
                    }
                    Err(_) => {
                        thread::sleep(Duration::from_millis(200));
                    }
                }
            }
        });
        count += 1;
    }
    count
}

/// Virtual pointer device backed by `/dev/uinput` supporting both absolute (0..65535) and relative motion.
pub struct UinputPointer {
    device: VirtualDevice,
}

impl UinputPointer {
    pub fn open() -> Option<Self> {
        let mut keys = AttributeSet::<Key>::new();
        keys.insert(Key::BTN_LEFT);
        keys.insert(Key::BTN_RIGHT);
        keys.insert(Key::BTN_MIDDLE);
        keys.insert(Key::BTN_SIDE);
        keys.insert(Key::BTN_EXTRA);

        let mut rel = AttributeSet::<RelativeAxisType>::new();
        rel.insert(RelativeAxisType::REL_X);
        rel.insert(RelativeAxisType::REL_Y);
        rel.insert(RelativeAxisType::REL_WHEEL);
        rel.insert(RelativeAxisType::REL_HWHEEL);
        rel.insert(RelativeAxisType::REL_WHEEL_HI_RES);
        rel.insert(RelativeAxisType::REL_HWHEEL_HI_RES);

        let abs_info = AbsInfo::new(0, 0, 65535, 0, 0, 1);
        let abs_x = UinputAbsSetup::new(evdev::AbsoluteAxisType::ABS_X, abs_info);
        let abs_y = UinputAbsSetup::new(evdev::AbsoluteAxisType::ABS_Y, abs_info);

        let device = VirtualDeviceBuilder::new()
            .ok()?
            .name("Key to Mouse Virtual Pointer")
            .with_keys(&keys)
            .ok()?
            .with_relative_axes(&rel)
            .ok()?
            .with_absolute_axis(&abs_x)
            .ok()?
            .with_absolute_axis(&abs_y)
            .ok()?
            .build()
            .ok()?;

        Some(Self { device })
    }

    pub fn move_absolute(&mut self, point: Point, display: Rect) {
        let nx = (((point.x - display.x) / display.width.max(1.0)).clamp(0.0, 1.0) * 65535.0)
            .round() as i32;
        let ny = (((point.y - display.y) / display.height.max(1.0)).clamp(0.0, 1.0) * 65535.0)
            .round() as i32;
        let events = [
            InputEvent::new(EventType::ABSOLUTE, evdev::AbsoluteAxisType::ABS_X.0, nx),
            InputEvent::new(EventType::ABSOLUTE, evdev::AbsoluteAxisType::ABS_Y.0, ny),
        ];
        let _ = self.device.emit(&events);
    }

    pub fn move_relative(&mut self, dx: f64, dy: f64) {
        let rx = dx.round() as i32;
        let ry = dy.round() as i32;
        if rx == 0 && ry == 0 {
            return;
        }
        let events = [
            InputEvent::new(EventType::RELATIVE, RelativeAxisType::REL_X.0, rx),
            InputEvent::new(EventType::RELATIVE, RelativeAxisType::REL_Y.0, ry),
        ];
        let _ = self.device.emit(&events);
    }

    pub fn scroll(&mut self, dx: i32, dy: i32, smooth: bool) {
        let mut events = Vec::new();
        if smooth {
            if dy != 0 {
                events.push(InputEvent::new(
                    EventType::RELATIVE,
                    RelativeAxisType::REL_WHEEL_HI_RES.0,
                    dy.saturating_mul(10),
                ));
            }
            if dx != 0 {
                events.push(InputEvent::new(
                    EventType::RELATIVE,
                    RelativeAxisType::REL_HWHEEL_HI_RES.0,
                    dx.saturating_mul(10),
                ));
            }
        } else {
            if dy != 0 {
                events.push(InputEvent::new(
                    EventType::RELATIVE,
                    RelativeAxisType::REL_WHEEL.0,
                    dy,
                ));
            }
            if dx != 0 {
                events.push(InputEvent::new(
                    EventType::RELATIVE,
                    RelativeAxisType::REL_HWHEEL.0,
                    dx,
                ));
            }
        }
        if !events.is_empty() {
            let _ = self.device.emit(&events);
        }
    }

    pub fn set_button(&mut self, button: MouseButton, pressed: bool) {
        let key = match button {
            MouseButton::Left => Key::BTN_LEFT,
            MouseButton::Right => Key::BTN_RIGHT,
        };
        let _ = self.device.emit(&[InputEvent::new(
            EventType::KEY,
            key.code(),
            i32::from(pressed),
        )]);
    }

    pub fn perform_action(&mut self, action: MouseAction, point: Option<Point>, display: Rect) {
        if let Some(p) = point {
            self.move_absolute(p, display);
        }
        let (btn, count) = match action {
            MouseAction::MoveOnly => return,
            MouseAction::LeftClick => (Key::BTN_LEFT, 1),
            MouseAction::RightClick => (Key::BTN_RIGHT, 1),
            MouseAction::DoubleClick => (Key::BTN_LEFT, 2),
            MouseAction::TripleClick => (Key::BTN_LEFT, 3),
            MouseAction::MiddleClick => (Key::BTN_MIDDLE, 1),
            MouseAction::Back => (Key::BTN_SIDE, 1),
            MouseAction::Forward => (Key::BTN_EXTRA, 1),
        };
        for _ in 0..count {
            let _ = self
                .device
                .emit(&[InputEvent::new(EventType::KEY, btn.code(), 1)]);
            let _ = self
                .device
                .emit(&[InputEvent::new(EventType::KEY, btn.code(), 0)]);
        }
    }
}

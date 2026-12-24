//! Linux StatusNotifierItem (D-Bus) system tray using `ksni`.

use std::sync::mpsc::Sender;

use ksni::blocking::{Handle, TrayMethods};
use ksni::menu::StandardItem;

/// Events sent from the Linux SNI tray back to the main event loop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayCommand {
    OpenSettings,
    Quit,
}

struct K2mTray {
    tx: Sender<TrayCommand>,
    hover_active: bool,
    icon_argb: Vec<u8>,
    icon_size: i32,
}

impl ksni::Tray for K2mTray {
    fn id(&self) -> String {
        "k2m".to_string()
    }

    fn title(&self) -> String {
        if self.hover_active {
            "Key to Mouse (K2M) — Hover active".to_string()
        } else {
            "Key to Mouse (K2M)".to_string()
        }
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        if self.icon_argb.is_empty() || self.icon_size <= 0 {
            return Vec::new();
        }
        vec![ksni::Icon {
            width: self.icon_size,
            height: self.icon_size,
            data: self.icon_argb.clone(),
        }]
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        let _ = self.tx.send(TrayCommand::OpenSettings);
    }

    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        vec![
            StandardItem {
                label: "Open settings".to_string(),
                activate: Box::new(|this: &mut Self| {
                    let _ = this.tx.send(TrayCommand::OpenSettings);
                }),
                ..Default::default()
            }
            .into(),
            ksni::MenuItem::Separator,
            StandardItem {
                label: "Quit".to_string(),
                activate: Box::new(|this: &mut Self| {
                    let _ = this.tx.send(TrayCommand::Quit);
                }),
                ..Default::default()
            }
            .into(),
        ]
    }
}

pub struct LinuxTray {
    handle: Option<Handle<K2mTray>>,
}

impl LinuxTray {
    pub fn spawn(tx: Sender<TrayCommand>) -> Self {
        let (icon_size, icon_argb) = match crate::icons::decode_tray_icon() {
            Some((w, h, rgba)) if w == h => {
                // StatusNotifierItem expects network-byte-order ARGB32 pixels.
                let mut argb = Vec::with_capacity(rgba.len());
                for px in rgba.as_chunks::<4>().0 {
                    argb.push(px[3]);
                    argb.push(px[0]);
                    argb.push(px[1]);
                    argb.push(px[2]);
                }
                (w as i32, argb)
            }
            _ => (0, Vec::new()),
        };

        let tray = K2mTray {
            tx,
            hover_active: false,
            icon_argb,
            icon_size,
        };
        let handle = tray.spawn().ok();
        Self { handle }
    }

    pub fn is_available(&self) -> bool {
        self.handle.is_some()
    }

    pub fn set_hover_active(&self, active: bool) {
        if let Some(handle) = &self.handle {
            handle.update(|tray| {
                tray.hover_active = active;
            });
        }
    }
}

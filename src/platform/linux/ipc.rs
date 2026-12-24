//! Local Unix domain socket IPC so Wayland compositor shortcuts (e.g., Sway/Hyprland/GNOME/KDE)
//! can trigger Grid, Quick, Hover, or Settings without requiring `input` group access.

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::thread;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IpcCommand {
    TriggerGrid,
    TriggerQuickLeft,
    TriggerQuickRight,
    ToggleHover,
    OpenSettings,
}

impl IpcCommand {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim() {
            "grid" => Some(Self::TriggerGrid),
            "quick-left" => Some(Self::TriggerQuickLeft),
            "quick-right" => Some(Self::TriggerQuickRight),
            "hover" => Some(Self::ToggleHover),
            "settings" => Some(Self::OpenSettings),
            _ => None,
        }
    }
}

pub fn socket_path() -> PathBuf {
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    dir.join("k2m.sock")
}

/// Sends a trigger command to an already-running K2M instance.
pub fn send_trigger(cmd: &str) -> Result<(), String> {
    let path = socket_path();
    let mut stream = UnixStream::connect(&path)
        .map_err(|_| "Key to Mouse is not currently running (IPC socket not found).".to_string())?;
    writeln!(stream, "{cmd}").map_err(|e| e.to_string())
}

/// Starts a background listener on `$XDG_RUNTIME_DIR/k2m.sock` forwarding commands to `tx`.
pub fn spawn_listener(tx: Sender<IpcCommand>) -> Option<PathBuf> {
    let path = socket_path();
    let _ = fs::remove_file(&path);
    let listener = UnixListener::bind(&path).ok()?;
    let ret = path.clone();

    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut reader = BufReader::new(stream);
            let mut line = String::new();
            if reader.read_line(&mut line).is_ok()
                && let Some(cmd) = IpcCommand::parse(&line)
            {
                let _ = tx.send(cmd);
            }
        }
        let _ = fs::remove_file(path);
    });

    Some(ret)
}

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

/// Maximum size of the active log file before rotating (512 KB; 1 backup => <= 1 MB total).
pub const MAX_LOG_BYTES: u64 = 512 * 1024;

/// Strictly typed operational events. Because no arbitrary user text, keystrokes,
/// window titles, or personal paths can be passed here, the log can never record
/// typed keys or personal data.
#[derive(Debug, Clone, Copy)]
pub enum LogEvent {
    AppStarted {
        version: &'static str,
        os: &'static str,
        arch: &'static str,
    },
    BackendInitialized {
        backend: &'static str,
    },
    PermissionStatus {
        name: &'static str,
        granted: bool,
    },
    ModeChanged {
        mode: &'static str,
    },
    OverlayShown,
    OverlayHidden,
    SettingsOpened,
    SettingsHidden,
    ConfigLoaded,
    ConfigSaved,
    Warning {
        code: &'static str,
    },
    Error {
        context: &'static str,
        code: &'static str,
    },
}

impl LogEvent {
    pub fn format_line(self, epoch_secs: u64) -> String {
        match self {
            Self::AppStarted { version, os, arch } => {
                format!("[{epoch_secs}] INFO app_started version={version} os={os} arch={arch}")
            }
            Self::BackendInitialized { backend } => {
                format!("[{epoch_secs}] INFO backend_initialized backend={backend}")
            }
            Self::PermissionStatus { name, granted } => {
                format!("[{epoch_secs}] INFO permission name={name} granted={granted}")
            }
            Self::ModeChanged { mode } => {
                format!("[{epoch_secs}] INFO mode_changed mode={mode}")
            }
            Self::OverlayShown => format!("[{epoch_secs}] INFO overlay_shown"),
            Self::OverlayHidden => format!("[{epoch_secs}] INFO overlay_hidden"),
            Self::SettingsOpened => format!("[{epoch_secs}] INFO settings_opened"),
            Self::SettingsHidden => format!("[{epoch_secs}] INFO settings_hidden"),
            Self::ConfigLoaded => format!("[{epoch_secs}] INFO config_loaded"),
            Self::ConfigSaved => format!("[{epoch_secs}] INFO config_saved"),
            Self::Warning { code } => format!("[{epoch_secs}] WARN code={code}"),
            Self::Error { context, code } => {
                format!("[{epoch_secs}] ERROR context={context} code={code}")
            }
        }
    }
}

/// Local, size-limited rotating log writer. Never uploads anything automatically.
pub struct AppLogger {
    path: PathBuf,
    max_bytes: u64,
    lock: Mutex<()>,
}

impl AppLogger {
    pub fn new(path: PathBuf) -> Self {
        Self::with_max_bytes(path, MAX_LOG_BYTES)
    }

    pub fn with_max_bytes(path: PathBuf, max_bytes: u64) -> Self {
        Self {
            path,
            max_bytes,
            lock: Mutex::new(()),
        }
    }

    pub fn default_log_path() -> PathBuf {
        #[cfg(target_os = "macos")]
        {
            dirs::home_dir()
                .unwrap_or_else(|| PathBuf::from("."))
                .join("Library")
                .join("Logs")
                .join("Key to Mouse")
                .join("k2m.log")
        }
        #[cfg(target_os = "windows")]
        {
            dirs::data_local_dir()
                .unwrap_or_else(|| PathBuf::from("."))
                .join("Key to Mouse")
                .join("logs")
                .join("k2m.log")
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            dirs::state_dir()
                .or_else(dirs::data_local_dir)
                .unwrap_or_else(|| PathBuf::from("."))
                .join("k2m")
                .join("k2m.log")
        }
    }

    pub fn default_instance() -> Self {
        Self::new(Self::default_log_path())
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Ensures the log file exists on disk so "Show log file" always has a file to reveal.
    pub fn ensure_exists(&self) {
        let _guard = self.lock.lock().ok();
        if let Some(parent) = self.path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if !self.path.exists() {
            let _ = OpenOptions::new()
                .create(true)
                .append(true)
                .open(&self.path);
        }
    }

    /// Appends one sanitized event line, rotating to `k2m.log.1` if size exceeds `max_bytes`.
    pub fn log(&self, event: LogEvent) {
        let _guard = self.lock.lock().ok();
        if let Some(parent) = self.path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let line = event.format_line(secs);

        if let Ok(meta) = fs::metadata(&self.path)
            && meta.len().saturating_add(line.len() as u64 + 1) > self.max_bytes
        {
            let backup = backup_path(&self.path);
            let _ = fs::remove_file(&backup);
            let _ = fs::rename(&self.path, &backup);
        }

        if let Ok(mut file) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
        {
            let _ = writeln!(file, "{line}");
        }
    }
}

fn backup_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(".1");
    PathBuf::from(name)
}

/// Builds the GitHub issue URL with the bug report form, app version, and OS pre-filled.
pub fn build_bug_report_url(version: &str, os_description: &str) -> String {
    format!(
        "https://github.com/cent4ur1/k2m/issues/new?template=bug_report.yml&version={}&os={}",
        percent_encode(version),
        percent_encode(os_description)
    )
}

/// RFC 3986 query value percent-encoder.
pub fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        let unreserved = byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~');
        if unreserved {
            out.push(byte as char);
        } else {
            out.push('%');
            let hi = (byte >> 4) & 0x0F;
            let lo = byte & 0x0F;
            out.push(hex_char(hi));
            out.push(hex_char(lo));
        }
    }
    out
}

fn hex_char(nibble: u8) -> char {
    match nibble {
        0..=9 => (b'0' + nibble) as char,
        _ => (b'A' + (nibble - 10)) as char,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logger_rotates_and_respects_size_limit() {
        let dir = std::env::temp_dir().join("k2m_log_rotation_test");
        let path = dir.join("k2m.log");
        let _ = fs::remove_dir_all(&dir);

        let logger = AppLogger::with_max_bytes(path.clone(), 160);
        for _ in 0..10 {
            logger.log(LogEvent::ModeChanged {
                mode: "grid_standard",
            });
        }

        let current_len = fs::metadata(&path).unwrap().len();
        let backup_len = fs::metadata(backup_path(&path)).unwrap().len();
        assert!(current_len <= 160);
        assert!(backup_len <= 160);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn bug_report_url_encodes_version_and_os() {
        let url = build_bug_report_url("1.0.0", "macOS 15.2 (arm64)");
        assert!(
            url.starts_with("https://github.com/cent4ur1/k2m/issues/new?template=bug_report.yml")
        );
        assert!(url.contains("version=1.0.0"));
        assert!(url.contains("os=macOS%2015.2%20%28arm64%29"));
    }
}

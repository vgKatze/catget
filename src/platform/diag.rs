use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_STARTUP_LOG_BYTES: u64 = 256 * 1024;

pub fn log_dir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|local| PathBuf::from(local).join("taskbar-widgets"))
}

fn unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Appends a timestamped line to `%LOCALAPPDATA%\taskbar-widgets\startup.log`.
/// Auto-rotates (truncates) when the file exceeds 256 KB.
pub fn log_startup(msg: &str) {
    let Some(dir) = log_dir() else {
        return;
    };
    let _ = fs::create_dir_all(&dir);
    let path = dir.join("startup.log");

    let truncate = fs::metadata(&path)
        .map(|m| m.len() > MAX_STARTUP_LOG_BYTES)
        .unwrap_or(false);

    let file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(truncate)
        .append(!truncate)
        .open(&path);

    if let Ok(mut f) = file {
        let pid = std::process::id();
        let ts = unix_secs();
        let _ = writeln!(f, "[unix={ts} pid={pid}] {msg}");
    }
}

/// Writes an error chain to both `last-error.log` and `startup.log`.
pub fn log_error(context: &str, err: &anyhow::Error) {
    let ts = unix_secs();
    let pid = std::process::id();
    let line = format!("[unix={ts} pid={pid}] {context}: {err:#}\n");
    if let Some(dir) = log_dir() {
        let _ = fs::create_dir_all(&dir);
        let _ = fs::write(dir.join("last-error.log"), &line);
    }
    log_startup(&format!("ERROR {context}: {err:#}"));
}

use anyhow::{anyhow, Context, Result};
use std::io::{BufRead, BufReader, ErrorKind, Write};
use std::net::{Shutdown, TcpListener};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Finds the native WinUI 3 companion executable (`catget-settings.exe`).
pub fn find_settings_exe() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();

    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("catget-settings.exe"));
            candidates.push(dir.join("settings").join("catget-settings.exe"));
            // Handle running directly from target/{debug,release}/catget.exe
            if let Some(parent) = dir.parent() {
                if let Some(repo) = parent.parent() {
                    candidates.push(
                        repo.join("settings-winui")
                            .join("publish")
                            .join("catget-settings.exe"),
                    );
                    candidates.push(
                        repo.join("settings-winui")
                            .join("bin")
                            .join("x64")
                            .join("Release")
                            .join("net8.0-windows10.0.22621.0")
                            .join("win-x64")
                            .join("catget-settings.exe"),
                    );
                    candidates.push(
                        repo.join("settings-winui")
                            .join("bin")
                            .join("x64")
                            .join("Debug")
                            .join("net8.0-windows10.0.22621.0")
                            .join("win-x64")
                            .join("catget-settings.exe"),
                    );
                }
            }
        }
    }

    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(
            cwd.join("settings-winui")
                .join("publish")
                .join("catget-settings.exe"),
        );
        candidates.push(
            cwd.join("settings-winui")
                .join("bin")
                .join("x64")
                .join("Release")
                .join("net8.0-windows10.0.22621.0")
                .join("win-x64")
                .join("catget-settings.exe"),
        );
        candidates.push(
            cwd.join("settings-winui")
                .join("bin")
                .join("x64")
                .join("Debug")
                .join("net8.0-windows10.0.22621.0")
                .join("win-x64")
                .join("catget-settings.exe"),
        );
    }

    candidates.into_iter().find(|p| p.is_file())
}

fn generate_session_token() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let pid = std::process::id() as u128;
    // Simple non-zero per-session token for loopback handshake.
    let mixed = nanos ^ (pid.wrapping_mul(0x9E37_79B9_7F4A_7C15_u128)) ^ 0xA5A5_5A5A_1234_5678;
    format!("{mixed:032x}")
}

fn is_valid_auth_line(line: &str, expected_token: &str) -> bool {
    let Ok(val) = serde_json::from_str::<serde_json::Value>(line) else {
        return false;
    };
    val.get("type").and_then(|v| v.as_str()) == Some("auth")
        && val.get("token").and_then(|v| v.as_str()) == Some(expected_token)
}

/// Manages the native WinUI 3 companion process (`catget-settings.exe`) over a
/// newline-delimited JSON loopback TCP channel.
pub struct SettingsHost {
    tx: Option<Sender<String>>,
    alive: Arc<AtomicBool>,
    child: Option<Child>,
}

impl SettingsHost {
    pub fn spawn<F, C>(initial_state_json: String, on_ipc: F, on_closed: C) -> Result<Self>
    where
        F: Fn(String) + Send + 'static,
        C: Fn() + Send + 'static,
    {
        let exe_path = find_settings_exe().ok_or_else(|| {
            anyhow!(
                "Could not find catget-settings.exe. Build settings-winui/Catget.Settings.csproj first."
            )
        })?;

        let listener = TcpListener::bind("127.0.0.1:0")
            .context("Failed to bind loopback TCP listener for Settings IPC")?;
        let port = listener
            .local_addr()
            .context("Failed to read bound Settings IPC port")?
            .port();
        let token = generate_session_token();
        let pid = std::process::id();

        let child = Command::new(&exe_path)
            .arg("--port")
            .arg(port.to_string())
            .arg("--token")
            .arg(&token)
            .arg("--parent-pid")
            .arg(pid.to_string())
            .current_dir(exe_path.parent().unwrap_or_else(|| std::path::Path::new(".")))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .with_context(|| format!("Failed to spawn {}", exe_path.display()))?;

        let (tx, rx) = mpsc::channel::<String>();
        let alive = Arc::new(AtomicBool::new(true));
        let alive_thread = Arc::clone(&alive);

        thread::Builder::new()
            .name("catget-settings-ipc".to_string())
            .spawn(move || {
                let run = || -> Result<()> {
                    let (stream, _) = listener.accept().context("accept failed")?;
                    let _ = stream.set_nodelay(true);

                    let read_stream = stream.try_clone().context("clone stream")?;
                    let _ = read_stream.set_read_timeout(Some(Duration::from_secs(10)));
                    let mut reader = BufReader::new(read_stream);
                    let mut auth_line = String::new();
                    let n = reader.read_line(&mut auth_line).context("read auth line")?;
                    if n == 0 || !is_valid_auth_line(auth_line.trim(), &token) {
                        return Err(anyhow!("Invalid Settings IPC auth handshake"));
                    }
                    let _ = reader.get_ref().set_read_timeout(None);
                    crate::platform::diag::log_startup("Settings IPC client authenticated");

                    let mut writer = stream;
                    writer.write_all(initial_state_json.as_bytes())?;
                    writer.write_all(b"\n")?;
                    writer.flush()?;

                    let _ = thread::Builder::new()
                        .name("catget-settings-ipc-tx".to_string())
                        .spawn(move || {
                            while let Ok(msg) = rx.recv() {
                                if writer.write_all(msg.as_bytes()).is_err()
                                    || writer.write_all(b"\n").is_err()
                                    || writer.flush().is_err()
                                {
                                    break;
                                }
                            }
                        });

                    let mut line = String::new();
                    loop {
                        line.clear();
                        match reader.read_line(&mut line) {
                            Ok(0) => {
                                crate::platform::diag::log_startup("Settings IPC client disconnected (EOF)");
                                break;
                            }
                            Ok(_) => {
                                let trimmed = line.trim();
                                if !trimmed.is_empty() {
                                    on_ipc(trimmed.to_string());
                                }
                            }
                            Err(e)
                                if matches!(
                                    e.kind(),
                                    ErrorKind::Interrupted
                                        | ErrorKind::WouldBlock
                                        | ErrorKind::TimedOut
                                ) =>
                            {
                                continue;
                            }
                            Err(e) => {
                                crate::platform::diag::log_startup(&format!(
                                    "Settings IPC read error: {e}"
                                ));
                                break;
                            }
                        }
                    }

                    let _ = reader.get_ref().shutdown(Shutdown::Both);
                    Ok(())
                };

                if let Err(e) = run() {
                    crate::platform::diag::log_startup(&format!("Settings IPC session error: {e:#}"));
                }
                alive_thread.store(false, Ordering::SeqCst);
                on_closed();
            })
            .context("Failed to spawn Settings IPC thread")?;

        Ok(Self {
            tx: Some(tx),
            alive,
            child: Some(child),
        })
    }

    pub fn is_alive(&self) -> bool {
        self.alive.load(Ordering::SeqCst)
    }

    pub fn push_raw_json(&self, json: &str) {
        if !self.is_alive() {
            return;
        }
        if let Some(tx) = self.tx.as_ref() {
            let _ = tx.send(json.to_string());
        }
    }

    pub fn focus(&self) {
        self.push_raw_json(r#"{"type":"focus"}"#);
    }

    pub fn shutdown(&mut self) {
        if let Some(tx) = self.tx.take() {
            let _ = tx.send(r#"{"type":"shutdown"}"#.to_string());
            drop(tx);
        }
        self.alive.store(false, Ordering::SeqCst);
        if let Some(mut child) = self.child.take() {
            // Give the WinUI window a brief moment to close gracefully before terminating.
            for _ in 0..8 {
                if let Ok(Some(_)) = child.try_wait() {
                    return;
                }
                thread::sleep(Duration::from_millis(25));
            }
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Drop for SettingsHost {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpStream;

    #[test]
    fn auth_handshake_and_ndjson_roundtrip() {
        let token = generate_session_token();
        let auth_ok = format!(r#"{{"type":"auth","token":"{token}"}}"#);
        let auth_bad = r#"{"type":"auth","token":"wrong"}"#;
        assert!(is_valid_auth_line(&auth_ok, &token));
        assert!(!is_valid_auth_line(auth_bad, &token));

        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let port = listener.local_addr().expect("addr").port();
        let (got_tx, got_rx) = mpsc::channel::<String>();
        let (closed_tx, closed_rx) = mpsc::channel::<()>();

        let server_token = token.clone();
        thread::spawn(move || {
            let (stream, _) = listener.accept().expect("accept");
            let read_stream = stream.try_clone().expect("clone");
            let _ = read_stream.set_read_timeout(Some(Duration::from_secs(5)));
            let mut reader = BufReader::new(read_stream);
            let mut auth_line = String::new();
            reader.read_line(&mut auth_line).expect("read auth");
            assert!(is_valid_auth_line(auth_line.trim(), &server_token));
            let _ = reader.get_ref().set_read_timeout(None);

            let mut writer = stream;
            writer.write_all(br#"{"type":"state","payload":{}}"#).expect("write");
            writer.write_all(b"\n").expect("nl");
            writer.flush().expect("flush");

            let mut line = String::new();
            if reader.read_line(&mut line).expect("read cmd") > 0 {
                let _ = got_tx.send(line.trim().to_string());
            }
            let _ = reader.get_ref().shutdown(Shutdown::Both);
            let _ = closed_tx.send(());
        });

        let mut client = TcpStream::connect(("127.0.0.1", port)).expect("connect");
        writeln!(client, r#"{{"type":"auth","token":"{token}"}}"#).expect("send auth");
        client.flush().expect("flush auth");

        let mut client_reader = BufReader::new(client.try_clone().expect("clone client"));
        let mut init_line = String::new();
        client_reader.read_line(&mut init_line).expect("read init");
        assert!(init_line.contains(r#""type":"state""#));

        let cmd = r#"{"type":"updateConfig","patch":{"general":{"opacity":0.5}},"commit":true}"#;
        writeln!(client, "{cmd}").expect("send cmd");
        client.flush().expect("flush cmd");

        let received = got_rx.recv_timeout(Duration::from_secs(2)).expect("got cmd");
        assert_eq!(received, cmd);
        let _ = closed_rx.recv_timeout(Duration::from_secs(2)).expect("closed");
    }
}

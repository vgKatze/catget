use reqwest::StatusCode;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::mpsc;
use tracing::{debug, info, warn};

pub const GITHUB_REPO: &str = "vgKatze/catget";
const SETUP_ASSET_NAME: &str = "Catget-Setup.exe";
const LEGACY_SETUP_ASSET_NAME: &str = "TaskbarWidgets-Setup.exe";
const SHA256SUMS_ASSET_NAME: &str = "SHA256SUMS.txt";
const RELEASE_NOTES_MAX_CHARS: usize = 400;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum UpdateStatusKind {
    #[default]
    Idle,
    Checking,
    UpToDate,
    UpdateAvailable,
    Downloading,
    Installing,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateState {
    pub status: UpdateStatusKind,
    pub current_version: String,
    pub latest_version: Option<String>,
    pub release_url: Option<String>,
    pub release_notes: Option<String>,
    pub download_url: Option<String>,
    pub sha256_url: Option<String>,
    pub error: Option<String>,
    pub checked_at: Option<String>,
}

impl UpdateState {
    pub fn initial(current_version: &str) -> Self {
        Self {
            status: UpdateStatusKind::Idle,
            current_version: current_version.to_string(),
            latest_version: None,
            release_url: None,
            release_notes: None,
            download_url: None,
            sha256_url: None,
            error: None,
            checked_at: None,
        }
    }
}

#[derive(Debug, Deserialize)]
struct GitHubRelease {
    tag_name: String,
    html_url: Option<String>,
    body: Option<String>,
    #[serde(default)]
    assets: Vec<GitHubAsset>,
}

#[derive(Debug, Deserialize)]
struct GitHubAsset {
    name: String,
    browser_download_url: String,
}

enum UpdateCmd {
    CheckNow,
    InstallUpdate {
        download_url: String,
        sha256_url: Option<String>,
    },
    Shutdown,
}

#[derive(Clone)]
pub struct UpdateServiceHandle {
    tx: mpsc::UnboundedSender<UpdateCmd>,
}

impl UpdateServiceHandle {
    pub fn check_now(&self) {
        let _ = self.tx.send(UpdateCmd::CheckNow);
    }

    pub fn install_update(&self, download_url: String, sha256_url: Option<String>) {
        let _ = self.tx.send(UpdateCmd::InstallUpdate {
            download_url,
            sha256_url,
        });
    }

    pub fn shutdown(&self) {
        let _ = self.tx.send(UpdateCmd::Shutdown);
    }
}

/// Parses a version string like `"v0.2.1-beta.1"` into numeric segments `[0, 2, 1]`.
fn parse_version_segments(raw: &str) -> Option<Vec<u64>> {
    let trimmed = raw.trim();
    let no_prefix = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);
    let core = no_prefix.split(['-', '+']).next()?.trim();
    if core.is_empty() {
        return None;
    }

    let mut segments = Vec::with_capacity(4);
    for part in core.split('.') {
        if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        segments.push(part.parse::<u64>().ok()?);
    }
    Some(segments)
}

/// Returns `true` when `latest` represents a strictly newer version than `current`.
pub fn is_newer_version(current: &str, latest: &str) -> bool {
    let (Some(cur), Some(lat)) = (parse_version_segments(current), parse_version_segments(latest))
    else {
        return false;
    };

    let len = cur.len().max(lat.len());
    for idx in 0..len {
        let c = *cur.get(idx).unwrap_or(&0);
        let l = *lat.get(idx).unwrap_or(&0);
        if l != c {
            return l > c;
        }
    }
    false
}

/// Computes the lowercase hex-encoded SHA-256 digest per FIPS 180-4.
pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut state: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut padded = Vec::with_capacity(data.len() + 72);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&((data.len() as u64).wrapping_mul(8)).to_be_bytes());

    for chunk in padded.chunks_exact(64) {
        let mut w = [0u32; 64];
        for (i, word) in chunk.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            h = g; g = f; f = e; e = d.wrapping_add(temp1);
            d = c; c = b; b = a; a = temp1.wrapping_add(temp2);
        }
        for (slot, delta) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *slot = slot.wrapping_add(delta);
        }
    }
    state.iter().map(|w| format!("{w:08x}")).collect()
}

/// Extracts the lowercase 64-char SHA-256 hex digest for `filename` from a `SHA256SUMS.txt` file.
pub fn parse_sha256sums(text: &str, filename: &str) -> Option<String> {
    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.splitn(2, char::is_whitespace);
        let hash = parts.next()?.trim();
        let rest = parts.next()?.trim();
        if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            continue;
        }
        let candidate = rest.strip_prefix('*').unwrap_or(rest).trim();
        let basename = candidate.rsplit(['/', '\\']).next().unwrap_or(candidate);
        if candidate.eq_ignore_ascii_case(filename) || basename.eq_ignore_ascii_case(filename) {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

fn truncate_release_notes(raw: Option<String>) -> Option<String> {
    let text = raw?;
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut chars = trimmed.char_indices();
    if let Some((cutoff, _)) = chars.nth(RELEASE_NOTES_MAX_CHARS) {
        let short_end = trimmed[..cutoff]
            .char_indices()
            .nth(RELEASE_NOTES_MAX_CHARS.saturating_sub(3))
            .map(|(idx, _)| idx)
            .unwrap_or(cutoff);
        Some(format!("{}...", &trimmed[..short_end]))
    } else {
        Some(trimmed.to_string())
    }
}

fn format_utc_now() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hour = rem / 3_600;
    let min = (rem % 3_600) / 60;
    let sec = rem % 60;

    // Howard Hinnant's civil-from-days conversion from Unix epoch (1970-01-01).
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    format!("{year:04}-{m:02}-{d:02}T{hour:02}:{min:02}:{sec:02}Z")
}

fn format_http_error(context: &str, status: StatusCode) -> String {
    match status {
        StatusCode::NOT_FOUND => format!("{context}: no published release found (HTTP 404)"),
        StatusCode::FORBIDDEN | StatusCode::TOO_MANY_REQUESTS => {
            format!("{context}: rate limited or access denied (HTTP {})", status.as_u16())
        }
        _ => format!("{context}: HTTP {}", status.as_u16()),
    }
}

fn format_reqwest_error(context: &str, err: &reqwest::Error) -> String {
    if err.is_timeout() {
        format!("{context}: request timed out")
    } else if err.is_connect() {
        format!("{context}: network connection failed")
    } else {
        format!("{context}: {err}")
    }
}

pub fn spawn_update_service(
    rt_handle: &tokio::runtime::Handle,
    current_version: String,
    on_state: Box<dyn Fn(UpdateState) + Send + Sync + 'static>,
) -> UpdateServiceHandle {
    let (tx, mut rx) = mpsc::unbounded_channel();
    let on_state = Arc::new(on_state);
    let handle = UpdateServiceHandle { tx };

    rt_handle.spawn(async move {
        let mut state = UpdateState::initial(&current_version);
        let client = match reqwest::Client::builder()
            .timeout(Duration::from_secs(20))
            .user_agent(format!("Catget/{current_version}"))
            .build()
        {
            Ok(client) => client,
            Err(err) => {
                warn!("Failed to build update HTTP client: {err}");
                state.status = UpdateStatusKind::Error;
                state.error = Some(format!("HTTP client initialization failed: {err}"));
                on_state(state);
                return;
            }
        };

        // Delay the startup release check slightly so UI initialization finishes first.
        let mut pending_cmd: Option<UpdateCmd> = None;
        tokio::select! {
            _ = tokio::time::sleep(Duration::from_secs(2)) => {}
            cmd = rx.recv() => {
                pending_cmd = cmd;
            }
        }

        match pending_cmd {
            Some(UpdateCmd::Shutdown) => return,
            Some(UpdateCmd::CheckNow) | None => {
                perform_check(&client, &mut state, &on_state).await;
            }
            Some(UpdateCmd::InstallUpdate {
                download_url,
                sha256_url,
            }) => {
                perform_install(&client, &mut state, &on_state, &download_url, sha256_url.as_deref())
                    .await;
            }
        }

        while let Some(cmd) = rx.recv().await {
            match cmd {
                UpdateCmd::CheckNow => {
                    perform_check(&client, &mut state, &on_state).await;
                }
                UpdateCmd::InstallUpdate {
                    download_url,
                    sha256_url,
                } => {
                    perform_install(
                        &client,
                        &mut state,
                        &on_state,
                        &download_url,
                        sha256_url.as_deref(),
                    )
                    .await;
                }
                UpdateCmd::Shutdown => break,
            }
        }
    });

    handle
}

async fn perform_check(
    client: &reqwest::Client,
    state: &mut UpdateState,
    on_state: &Arc<Box<dyn Fn(UpdateState) + Send + Sync + 'static>>,
) {
    state.status = UpdateStatusKind::Checking;
    state.error = None;
    on_state(state.clone());

    let api_url = format!("https://api.github.com/repos/{GITHUB_REPO}/releases/latest");
    let resp = match client
        .get(&api_url)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .send()
        .await
    {
        Ok(resp) => resp,
        Err(err) => {
            let msg = format_reqwest_error("Update check failed", &err);
            debug!("{msg}");
            state.status = UpdateStatusKind::Error;
            state.error = Some(msg);
            state.checked_at = Some(format_utc_now());
            on_state(state.clone());
            return;
        }
    };

    if !resp.status().is_success() {
        let msg = format_http_error("Update check failed", resp.status());
        debug!("{msg}");
        state.status = UpdateStatusKind::Error;
        state.error = Some(msg);
        state.checked_at = Some(format_utc_now());
        on_state(state.clone());
        return;
    }

    let release: GitHubRelease = match resp.json().await {
        Ok(parsed) => parsed,
        Err(err) => {
            let msg = format!("Failed to parse GitHub release metadata: {err}");
            warn!("{msg}");
            state.status = UpdateStatusKind::Error;
            state.error = Some(msg);
            state.checked_at = Some(format_utc_now());
            on_state(state.clone());
            return;
        }
    };

    let clean_latest = release
        .tag_name
        .trim()
        .trim_start_matches(['v', 'V'])
        .to_string();
    let download_url = release
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case(SETUP_ASSET_NAME))
        .or_else(|| {
            release
                .assets
                .iter()
                .find(|a| a.name.eq_ignore_ascii_case(LEGACY_SETUP_ASSET_NAME))
        })
        .or_else(|| {
            release
                .assets
                .iter()
                .find(|a| a.name.to_ascii_lowercase().ends_with("-setup.exe"))
        })
        .map(|a| a.browser_download_url.clone());
    let sha256_url = release
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case(SHA256SUMS_ASSET_NAME))
        .map(|a| a.browser_download_url.clone());

    state.latest_version = Some(clean_latest);
    state.release_url = release.html_url;
    state.release_notes = truncate_release_notes(release.body);
    state.download_url = download_url;
    state.sha256_url = sha256_url;
    state.error = None;
    state.checked_at = Some(format_utc_now());

    state.status = if is_newer_version(&state.current_version, &release.tag_name) {
        info!(
            "Update available: {} -> {}",
            state.current_version, release.tag_name
        );
        UpdateStatusKind::UpdateAvailable
    } else {
        debug!("Up to date ({})", state.current_version);
        UpdateStatusKind::UpToDate
    };

    on_state(state.clone());
}

async fn perform_install(
    client: &reqwest::Client,
    state: &mut UpdateState,
    on_state: &Arc<Box<dyn Fn(UpdateState) + Send + Sync + 'static>>,
    download_url: &str,
    sha256_url: Option<&str>,
) {
    if !download_url.starts_with("https://") {
        state.status = UpdateStatusKind::Error;
        state.error = Some("Invalid installer download URL".to_string());
        on_state(state.clone());
        return;
    }

    state.status = UpdateStatusKind::Downloading;
    state.error = None;
    on_state(state.clone());

    let installer_bytes = match fetch_bytes(client, download_url, "Installer download failed", 120).await
    {
        Ok(bytes) => bytes,
        Err(msg) => {
            state.status = UpdateStatusKind::Error;
            state.error = Some(msg);
            on_state(state.clone());
            return;
        }
    };

    if let Some(sums_url) = sha256_url {
        if !sums_url.starts_with("https://") {
            state.status = UpdateStatusKind::Error;
            state.error = Some("Invalid SHA256SUMS URL".to_string());
            on_state(state.clone());
            return;
        }
        let sums_bytes =
            match fetch_bytes(client, sums_url, "Checksum download failed", 20).await {
                Ok(bytes) => bytes,
                Err(msg) => {
                    state.status = UpdateStatusKind::Error;
                    state.error = Some(msg);
                    on_state(state.clone());
                    return;
                }
            };
        let sums_text = String::from_utf8_lossy(&sums_bytes);
        let asset_name = download_url
            .rsplit('/')
            .next()
            .and_then(|s| s.split('?').next())
            .filter(|s| !s.is_empty())
            .unwrap_or(SETUP_ASSET_NAME);
        let Some(expected) = parse_sha256sums(&sums_text, asset_name)
            .or_else(|| parse_sha256sums(&sums_text, SETUP_ASSET_NAME))
            .or_else(|| parse_sha256sums(&sums_text, LEGACY_SETUP_ASSET_NAME))
        else {
            state.status = UpdateStatusKind::Error;
            state.error = Some(format!(
                "Checksum file missing entry for {asset_name}"
            ));
            on_state(state.clone());
            return;
        };
        let actual = sha256_hex(&installer_bytes);
        if actual != expected {
            state.status = UpdateStatusKind::Error;
            state.error = Some("Installer SHA-256 verification failed".to_string());
            on_state(state.clone());
            return;
        }
    }

    let setup_path = match write_temp_installer(&installer_bytes) {
        Ok(path) => path,
        Err(msg) => {
            state.status = UpdateStatusKind::Error;
            state.error = Some(msg);
            on_state(state.clone());
            return;
        }
    };

    state.status = UpdateStatusKind::Installing;
    state.error = None;
    on_state(state.clone());

    if let Err(err) = Command::new(&setup_path)
        .args(["--install", "--silent"])
        .spawn()
    {
        state.status = UpdateStatusKind::Error;
        state.error = Some(format!("Failed to launch installer: {err}"));
        on_state(state.clone());
    }
}

async fn fetch_bytes(
    client: &reqwest::Client,
    url: &str,
    context: &str,
    timeout_secs: u64,
) -> Result<Vec<u8>, String> {
    let resp = client
        .get(url)
        .timeout(Duration::from_secs(timeout_secs))
        .send()
        .await
        .map_err(|err| format_reqwest_error(context, &err))?;

    if !resp.status().is_success() {
        return Err(format_http_error(context, resp.status()));
    }

    resp.bytes()
        .await
        .map(|b| b.to_vec())
        .map_err(|err| format_reqwest_error(context, &err))
}

fn write_temp_installer(bytes: &[u8]) -> Result<PathBuf, String> {
    let unix_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let dir = std::env::temp_dir().join(format!("catget-update-{unix_secs}"));
    std::fs::create_dir_all(&dir)
        .map_err(|err| format!("Failed to create temporary update folder: {err}"))?;
    let path = dir.join(SETUP_ASSET_NAME);
    std::fs::write(&path, bytes)
        .map_err(|err| format!("Failed to write installer binary: {err}"))?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_comparison_handles_prefixes_prereleases_and_segments() {
        assert!(is_newer_version("0.2.0", "0.2.1"));
        assert!(is_newer_version("0.2.0", "v0.3.0"));
        assert!(is_newer_version("V0.2.0", "v1.0.0"));
        assert!(is_newer_version("0.2.0", "0.2.0.1"));
        assert!(is_newer_version("0.2.0-beta.1", "0.2.1-rc.1"));

        assert!(!is_newer_version("0.2.0", "0.2.0"));
        assert!(!is_newer_version("v0.2.0", "0.2.0.0"));
        assert!(!is_newer_version("0.3.0", "0.2.9"));
        assert!(!is_newer_version("0.2.0", "0.2.0-rc.1"));
        assert!(!is_newer_version("0.2.0", "invalid"));
        assert!(!is_newer_version("", "0.2.0"));
    }

    #[test]
    fn sha256_hex_matches_nist_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        // Multi-block input (>= 56 bytes) to exercise padding & multi-chunk loop.
        assert_eq!(
            sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn parse_sha256sums_extracts_matching_asset_digest() {
        let content = "\
            # Release checksums\n\
            0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef  other-file.zip\n\
            AABBCCDDEEFF00112233445566778899AABBCCDDEEFF00112233445566778899 *dist/Catget-Setup.exe\n";
        assert_eq!(
            parse_sha256sums(content, "Catget-Setup.exe"),
            Some("aabbccddeeff00112233445566778899aabbccddeeff00112233445566778899".to_string())
        );

        let plain = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  Catget-Setup.exe\n";
        assert_eq!(
            parse_sha256sums(plain, "Catget-Setup.exe"),
            Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".to_string())
        );

        // Transitional legacy asset name support
        let legacy = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  TaskbarWidgets-Setup.exe\n";
        assert_eq!(
            parse_sha256sums(legacy, LEGACY_SETUP_ASSET_NAME),
            Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".to_string())
        );

        assert_eq!(parse_sha256sums(plain, "Missing.exe"), None);
        assert_eq!(parse_sha256sums("not-a-valid-hash  Catget-Setup.exe", "Catget-Setup.exe"), None);
    }

    #[test]
    fn truncate_release_notes_respects_char_boundaries() {
        let multibyte = "é".repeat(450);
        let truncated = truncate_release_notes(Some(multibyte)).unwrap();
        assert!(truncated.ends_with("..."));
        assert!(truncated.chars().count() <= RELEASE_NOTES_MAX_CHARS);
        assert_eq!(truncate_release_notes(Some("   \n ".to_string())), None);
    }
}

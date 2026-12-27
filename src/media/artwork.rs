use crate::lyrics::lrclib::{clean_track_title, primary_artist};
use crate::platform::theme::ResolvedTheme;
use crate::ui::color_extract::{extract_music_palette, DynamicMusicPalette};
use anyhow::{Context, Result};
use serde::Deserialize;
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;
use tracing::{debug, info, warn};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICBitmapSource, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant, WICBitmapPaletteTypeCustom,
    WICDecodeMetadataCacheOnLoad,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};

const MAX_ARTWORK_DIM: u32 = 192;
const MAX_LRU_ENTRIES: usize = 32;
const MAX_DOWNLOAD_BYTES: usize = 5 * 1024 * 1024;
const ITUNES_SEARCH_URL: &str = "https://itunes.apple.com/search";
const FALLBACK_DELAY_MS: u64 = 750;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArtworkSource {
    Smtc,
    ItunesFallback,
    Cache,
}

#[derive(Debug, Clone)]
pub struct DecodedArtwork {
    pub track_key: String,
    pub width: u32,
    pub height: u32,
    pub pbgra_bytes: Vec<u8>,
    pub preview_data_url: Option<String>,
    pub dark_palette: DynamicMusicPalette,
    pub light_palette: DynamicMusicPalette,
    pub source: ArtworkSource,
}

#[derive(Debug, Clone)]
pub struct ArtworkRequest {
    pub track_key: String,
    pub title: String,
    pub artist: String,
    pub smtc_bytes: Option<Vec<u8>>,
    pub smtc_hash: u64,
}

#[derive(Debug)]
pub enum ArtworkCommand {
    Resolve(ArtworkRequest),
    Clear,
    Shutdown,
}

#[derive(Clone)]
pub struct ArtworkServiceHandle {
    tx: mpsc::UnboundedSender<ArtworkCommand>,
}

impl ArtworkServiceHandle {
    pub fn resolve(&self, req: ArtworkRequest) {
        let _ = self.tx.send(ArtworkCommand::Resolve(req));
    }

    pub fn clear(&self) {
        let _ = self.tx.send(ArtworkCommand::Clear);
    }

    pub fn shutdown(&self) {
        let _ = self.tx.send(ArtworkCommand::Shutdown);
    }
}

#[derive(Debug, Deserialize)]
struct ItunesSearchResponse {
    results: Vec<ItunesSongResult>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItunesSongResult {
    pub artist_name: Option<String>,
    pub track_name: Option<String>,
    pub artwork_url100: Option<String>,
}

pub fn select_best_itunes_artwork_url(
    results: &[ItunesSongResult],
    artist: &str,
    title: &str,
) -> Option<String> {
    let want_artist = primary_artist(artist).to_ascii_lowercase();
    let want_title = clean_track_title(title).to_ascii_lowercase();

    let best = results
        .iter()
        .filter(|r| r.artwork_url100.as_deref().map(|s| !s.is_empty()).unwrap_or(false))
        .max_by_key(|r| {
            let a = r.artist_name.as_deref().unwrap_or("").to_ascii_lowercase();
            let t = r.track_name.as_deref().unwrap_or("").to_ascii_lowercase();
            let mut score = 0i32;
            if !want_title.is_empty() && t == want_title {
                score += 4;
            } else if !want_title.is_empty() && (t.contains(&want_title) || want_title.contains(&t)) {
                score += 2;
            }
            if !want_artist.is_empty() && a == want_artist {
                score += 4;
            } else if !want_artist.is_empty() && (a.contains(&want_artist) || want_artist.contains(&a)) {
                score += 2;
            }
            score
        })?;

    best.artwork_url100
        .as_ref()
        .map(|u| u.replace("100x100bb", "300x300bb"))
}

async fn fetch_itunes_artwork(
    client: &reqwest::Client,
    artist: &str,
    title: &str,
) -> Result<Option<Vec<u8>>> {
    let clean_a = primary_artist(artist);
    let clean_t = clean_track_title(title);
    let term = format!("{clean_a} {clean_t}").trim().to_string();
    if term.is_empty() {
        return Ok(None);
    }

    let resp = client
        .get(ITUNES_SEARCH_URL)
        .query(&[
            ("term", term.as_str()),
            ("entity", "song"),
            ("limit", "5"),
        ])
        .send()
        .await
        .context("iTunes artwork search failed")?
        .error_for_status()
        .context("iTunes artwork search HTTP error")?;

    let parsed: ItunesSearchResponse = resp.json().await.context("iTunes JSON parse failed")?;
    let Some(url) = select_best_itunes_artwork_url(&parsed.results, artist, title) else {
        return Ok(None);
    };

    let img_resp = client
        .get(&url)
        .send()
        .await
        .context("iTunes artwork image download failed")?
        .error_for_status()?;
    let bytes = img_resp.bytes().await?;
    if bytes.is_empty() || bytes.len() > MAX_DOWNLOAD_BYTES {
        return Ok(None);
    }
    Ok(Some(bytes.to_vec()))
}

struct ComGuard(bool);
impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

/// Decodes arbitrary image bytes (JPEG/PNG/WEBP/etc.) via WIC off the UI thread,
/// scales proportionally to `<= max_dim`, and outputs tight PBGRA32 pixel bytes.
pub fn decode_image_to_pbgra(bytes: &[u8], max_dim: u32) -> Result<(u32, u32, Vec<u8>)> {
    let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let _com = ComGuard(hr.is_ok());

    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
                .context("CoCreateInstance(WICImagingFactory) failed")?;
        let stream = factory.CreateStream()?;
        stream.InitializeFromMemory(bytes)?;
        let decoder =
            factory.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnLoad)?;
        let frame = decoder.GetFrame(0)?;

        let mut src_w: u32 = 0;
        let mut src_h: u32 = 0;
        frame.GetSize(&mut src_w, &mut src_h)?;
        if src_w == 0 || src_h == 0 {
            anyhow::bail!("Decoded image has zero dimensions");
        }

        let (dst_w, dst_h) = if src_w > max_dim || src_h > max_dim {
            let ratio = max_dim as f32 / (src_w.max(src_h) as f32);
            (
                ((src_w as f32 * ratio).round() as u32).max(1),
                ((src_h as f32 * ratio).round() as u32).max(1),
            )
        } else {
            (src_w, src_h)
        };

        let source_for_convert: IWICBitmapSource = if dst_w != src_w || dst_h != src_h {
            let scaler = factory.CreateBitmapScaler()?;
            scaler.Initialize(&frame, dst_w, dst_h, WICBitmapInterpolationModeFant)?;
            windows::core::Interface::cast(&scaler)?
        } else {
            windows::core::Interface::cast(&frame)?
        };

        let converter = factory.CreateFormatConverter()?;
        converter.Initialize(
            &source_for_convert,
            &GUID_WICPixelFormat32bppPBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )?;

        let stride = dst_w.saturating_mul(4);
        let mut buf = vec![0u8; stride.saturating_mul(dst_h) as usize];
        converter.CopyPixels(std::ptr::null(), stride, &mut buf)?;
        Ok((dst_w, dst_h, buf))
    }
}

fn decode_and_extract(
    track_key: String,
    bytes: Vec<u8>,
    source: ArtworkSource,
) -> Result<DecodedArtwork> {
    let (w, h, pbgra) = decode_image_to_pbgra(&bytes, MAX_ARTWORK_DIM)?;
    let dark_palette = extract_music_palette(&pbgra, w, h, ResolvedTheme::Dark);
    let light_palette = extract_music_palette(&pbgra, w, h, ResolvedTheme::Light);
    let preview_data_url = encode_pbgra_thumbnail_data_url(&pbgra, w, h);
    Ok(DecodedArtwork {
        track_key,
        width: w,
        height: h,
        pbgra_bytes: pbgra,
        preview_data_url,
        dark_palette,
        light_palette,
        source,
    })
}

/// Zero-dependency 48×48 RGB PNG data-URL encoder for sending real album covers to WebView2.
pub fn encode_pbgra_thumbnail_data_url(pbgra: &[u8], src_w: u32, src_h: u32) -> Option<String> {
    let sw = src_w as usize;
    let sh = src_h as usize;
    if sw == 0 || sh == 0 || pbgra.len() < sw.saturating_mul(sh).saturating_mul(4) {
        return None;
    }
    let tw = 48usize.min(sw);
    let th = 48usize.min(sh);

    // Filter byte (0) + RGB triples per row
    let row_bytes = 1 + tw * 3;
    let mut raw = Vec::with_capacity(row_bytes * th);
    for y in 0..th {
        raw.push(0); // PNG filter None
        let sy0 = (y * sh) / th;
        let sy1 = (((y + 1) * sh) / th).max(sy0 + 1).min(sh);
        for x in 0..tw {
            let sx0 = (x * sw) / tw;
            let sx1 = (((x + 1) * sw) / tw).max(sx0 + 1).min(sw);
            let mut sum_r = 0u32;
            let mut sum_g = 0u32;
            let mut sum_b = 0u32;
            let mut count = 0u32;
            for sy in sy0..sy1 {
                let row_off = sy * sw * 4;
                for sx in sx0..sx1 {
                    let off = row_off + sx * 4;
                    let b = pbgra[off] as u32;
                    let g = pbgra[off + 1] as u32;
                    let r = pbgra[off + 2] as u32;
                    let a = pbgra[off + 3] as u32;
                    // Composite premultiplied pixel over dark neutral backdrop (#18181B)
                    let inv_a = 255 - a;
                    sum_r += (r + (24 * inv_a) / 255).min(255);
                    sum_g += (g + (24 * inv_a) / 255).min(255);
                    sum_b += (b + (27 * inv_a) / 255).min(255);
                    count += 1;
                }
            }
            let c = count.max(1);
            raw.push((sum_r / c) as u8);
            raw.push((sum_g / c) as u8);
            raw.push((sum_b / c) as u8);
        }
    }

    // Wrap raw scanlines in valid zlib stored-blocks (uncompressed DEFLATE).
    let mut zlib = Vec::with_capacity(raw.len() + 64);
    zlib.push(0x78); // CMF: deflate, 32K window
    zlib.push(0x01); // FLG: check bits valid, no dict
    let mut offset = 0usize;
    while offset < raw.len() {
        let end = (offset + 65_535).min(raw.len());
        let is_last = end == raw.len();
        let len = (end - offset) as u16;
        let nlen = !len;
        zlib.push(if is_last { 0x01 } else { 0x00 });
        zlib.extend_from_slice(&len.to_le_bytes());
        zlib.extend_from_slice(&nlen.to_le_bytes());
        zlib.extend_from_slice(&raw[offset..end]);
        offset = end;
    }
    zlib.extend_from_slice(&adler32(&raw).to_be_bytes());

    let mut png = Vec::with_capacity(zlib.len() + 64);
    png.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]); // PNG signature
    let mut ihdr = [0u8; 13];
    ihdr[0..4].copy_from_slice(&(tw as u32).to_be_bytes());
    ihdr[4..8].copy_from_slice(&(th as u32).to_be_bytes());
    ihdr[8] = 8; // bit depth
    ihdr[9] = 2; // RGB color type
    write_png_chunk(&mut png, b"IHDR", &ihdr);
    write_png_chunk(&mut png, b"IDAT", &zlib);
    write_png_chunk(&mut png, b"IEND", &[]);

    Some(format!("data:image/png;base64,{}", base64_encode(&png)))
}

fn write_png_chunk(out: &mut Vec<u8>, chunk_type: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(chunk_type);
    out.extend_from_slice(data);
    let mut crc = 0xFFFF_FFFFu32;
    for &b in chunk_type.iter().chain(data.iter()) {
        crc ^= b as u32;
        for _ in 0..8 {
            if crc & 1 != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    out.extend_from_slice(&(!crc).to_be_bytes());
}

fn adler32(data: &[u8]) -> u32 {
    let mut a: u32 = 1;
    let mut b: u32 = 0;
    for &byte in data {
        a = (a + byte as u32) % 65_521;
        b = (b + a) % 65_521;
    }
    (b << 16) | a
}

fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(((input.len() + 2) / 3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3F) as usize] as char);
        out.push(if chunk.len() > 1 { TABLE[((n >> 6) & 0x3F) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[(n & 0x3F) as usize] as char } else { '=' });
    }
    out
}

struct LruArtworkCache {
    order: VecDeque<String>,
    map: HashMap<String, Arc<DecodedArtwork>>,
}

impl LruArtworkCache {
    fn new() -> Self {
        Self {
            order: VecDeque::new(),
            map: HashMap::new(),
        }
    }

    fn get(&mut self, key: &str) -> Option<Arc<DecodedArtwork>> {
        let item = self.map.get(key)?.clone();
        self.order.retain(|k| k != key);
        self.order.push_back(key.to_string());
        Some(item)
    }

    fn insert(&mut self, key: String, val: Arc<DecodedArtwork>) {
        if self.map.contains_key(&key) {
            self.order.retain(|k| k != &key);
        } else if self.order.len() >= MAX_LRU_ENTRIES {
            if let Some(evict) = self.order.pop_front() {
                self.map.remove(&evict);
            }
        }
        self.order.push_back(key.clone());
        self.map.insert(key, val);
    }
}

pub fn spawn_artwork_service(
    rt_handle: &tokio::runtime::Handle,
    on_ready: Box<dyn Fn(Arc<DecodedArtwork>) + Send + 'static>,
) -> ArtworkServiceHandle {
    let (tx, mut rx) = mpsc::unbounded_channel();

    rt_handle.spawn(async move {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(8))
            .user_agent("taskbar-widgets/0.1")
            .build()
            .ok();

        let mut lru = LruArtworkCache::new();
        let mut generation: u64 = 0;

        let (done_tx, mut done_rx) =
            mpsc::unbounded_channel::<(u64, String, Option<Arc<DecodedArtwork>>)>();

        loop {
            tokio::select! {
                cmd = rx.recv() => match cmd {
                    Some(ArtworkCommand::Resolve(req)) => {
                        generation = generation.wrapping_add(1);
                        let my_gen = generation;

                        let norm_key = format!(
                            "{}||{}",
                            primary_artist(&req.artist).to_ascii_lowercase(),
                            clean_track_title(&req.title).to_ascii_lowercase()
                        );
                        let smtc_cache_key = if req.smtc_hash != 0 {
                            format!("{norm_key}#{:016x}", req.smtc_hash)
                        } else {
                            norm_key.clone()
                        };

                        // 1. Instant LRU cache hit when SMTC bytes match or missing
                        if let Some(cached) = lru.get(&smtc_cache_key) {
                            let mut clone_art = (*cached).clone();
                            clone_art.track_key = req.track_key;
                            clone_art.source = ArtworkSource::Cache;
                            on_ready(Arc::new(clone_art));
                            continue;
                        }

                        if let Some(bytes) = req.smtc_bytes {
                            let tk = req.track_key;
                            let out = done_tx.clone();
                            tokio::task::spawn_blocking(move || {
                                let res = decode_and_extract(tk, bytes, ArtworkSource::Smtc);
                                match res {
                                    Ok(art) => {
                                        let _ = out.send((my_gen, smtc_cache_key, Some(Arc::new(art))));
                                    }
                                    Err(e) => {
                                        warn!("Off-thread SMTC artwork decode failed: {e:#}");
                                        let _ = out.send((my_gen, smtc_cache_key, None));
                                    }
                                }
                            });
                        } else {
                            // Also check artist+title cache before hitting iTunes fallback
                            if let Some(cached) = lru.get(&norm_key) {
                                let mut clone_art = (*cached).clone();
                                clone_art.track_key = req.track_key;
                                clone_art.source = ArtworkSource::Cache;
                                on_ready(Arc::new(clone_art));
                                continue;
                            }

                            let Some(c) = client.clone() else {
                                continue;
                            };
                            let tk = req.track_key;
                            let artist = req.artist;
                            let title = req.title;
                            let out = done_tx.clone();
                            tokio::spawn(async move {
                                // Brief grace period so SMTC retry backoff arrives first if available.
                                tokio::time::sleep(Duration::from_millis(FALLBACK_DELAY_MS)).await;
                                match fetch_itunes_artwork(&c, &artist, &title).await {
                                    Ok(Some(bytes)) => {
                                        let decoded = tokio::task::spawn_blocking(move || {
                                            decode_and_extract(tk, bytes, ArtworkSource::ItunesFallback)
                                        })
                                        .await;
                                        match decoded {
                                            Ok(Ok(art)) => {
                                                let _ = out.send((my_gen, norm_key, Some(Arc::new(art))));
                                            }
                                            _ => {
                                                let _ = out.send((my_gen, norm_key, None));
                                            }
                                        }
                                    }
                                    Ok(None) => {
                                        debug!(title = %title, "No iTunes fallback artwork found");
                                    }
                                    Err(e) => {
                                        debug!(title = %title, "iTunes fallback lookup failed: {e:#}");
                                    }
                                }
                            });
                        }
                    }
                    Some(ArtworkCommand::Clear) => {
                        generation = generation.wrapping_add(1);
                    }
                    Some(ArtworkCommand::Shutdown) | None => break,
                },
                Some((res_gen, cache_key, maybe_art)) = done_rx.recv() => {
                    let Some(art) = maybe_art else {
                        continue;
                    };
                    lru.insert(cache_key.clone(), art.clone());
                    // Also index under bare artist||title key for instant cache reuse
                    if let Some((base, _)) = cache_key.split_once('#') {
                        lru.insert(base.to_string(), art.clone());
                    }
                    if res_gen != generation {
                        continue; // Discard stale artwork if user skipped track
                    }
                    info!(
                        width = art.width,
                        height = art.height,
                        source = ?art.source,
                        "Artwork decoded and palette extracted off-thread"
                    );
                    on_ready(art);
                }
            }
        }
    });

    ArtworkServiceHandle { tx }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selects_best_itunes_artwork_and_upgrades_resolution() {
        let results = vec![
            ItunesSongResult {
                artist_name: Some("Other Artist".into()),
                track_name: Some("Yellow".into()),
                artwork_url100: Some("https://is1.mzstatic.com/a/100x100bb.jpg".into()),
            },
            ItunesSongResult {
                artist_name: Some("Coldplay".into()),
                track_name: Some("Yellow".into()),
                artwork_url100: Some("https://is1.mzstatic.com/b/100x100bb.jpg".into()),
            },
        ];

        let url = select_best_itunes_artwork_url(&results, "Coldplay", "Yellow (Remastered)")
            .expect("url");
        assert_eq!(url, "https://is1.mzstatic.com/b/300x300bb.jpg");
    }

    #[test]
    fn encodes_valid_png_data_url_thumbnail() {
        let mut pbgra = vec![0u8; 64 * 64 * 4];
        for i in 0..(64 * 64) {
            pbgra[i * 4] = 220; // B
            pbgra[i * 4 + 1] = 120; // G
            pbgra[i * 4 + 2] = 40; // R
            pbgra[i * 4 + 3] = 255; // A
        }
        let data_url = encode_pbgra_thumbnail_data_url(&pbgra, 64, 64).expect("data url");
        assert!(data_url.starts_with("data:image/png;base64,iVBORw0KGgo"));
        assert!(data_url.len() > 200);
    }
}

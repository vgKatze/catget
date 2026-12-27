use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rustc-check-cfg=cfg(has_embedded_payload)");
    println!("cargo:rustc-check-cfg=cfg(has_embedded_wv2_loader)");
    println!("cargo:rerun-if-env-changed=CATGET_PAYLOAD");
    println!("cargo:rerun-if-env-changed=CATGET_WV2_LOADER");
    println!("cargo:rerun-if-env-changed=TASKBAR_WIDGETS_PAYLOAD");
    println!("cargo:rerun-if-env-changed=TASKBAR_WIDGETS_WV2_LOADER");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-changed=settings-ui/dist/index.html");

    if let Ok(loader) = env::var("CATGET_WV2_LOADER").or_else(|_| env::var("TASKBAR_WIDGETS_WV2_LOADER")) {
        let loader_path = PathBuf::from(&loader);
        if !loader_path.is_file() {
            panic!("CATGET_WV2_LOADER does not exist: {loader}");
        }
        let bytes = fs::read(&loader_path)
            .unwrap_or_else(|e| panic!("Failed to read CATGET_WV2_LOADER ({loader}): {e}"));
        if !is_pe_x64(&bytes) {
            panic!("CATGET_WV2_LOADER is not a valid x64 PE DLL: {loader}");
        }
        let hash = sha256_hex(&bytes);
        let abs = fs::canonicalize(&loader_path).unwrap_or(loader_path);
        let abs_str = abs.to_string_lossy();
        let clean = abs_str.strip_prefix(r"\\?\").unwrap_or(&abs_str);
        println!("cargo:rustc-cfg=has_embedded_wv2_loader");
        println!("cargo:rustc-env=EMBEDDED_WV2_LOADER={clean}");
        println!("cargo:rustc-env=EMBEDDED_WV2_SHA256={hash}");
        println!("cargo:rerun-if-changed={clean}");
    }

    if let Ok(payload) = env::var("CATGET_PAYLOAD").or_else(|_| env::var("TASKBAR_WIDGETS_PAYLOAD")) {
        let payload_path = PathBuf::from(&payload);
        if !payload_path.is_file() {
            panic!("CATGET_PAYLOAD does not exist: {payload}");
        }
        let bytes = fs::read(&payload_path)
            .unwrap_or_else(|e| panic!("Failed to read CATGET_PAYLOAD ({payload}): {e}"));
        if bytes.is_empty() || !is_pe_x64(&bytes) {
            panic!("CATGET_PAYLOAD is empty or not a valid x64 PE binary: {payload}");
        }
        let hash = sha256_hex(&bytes);
        let abs = fs::canonicalize(&payload_path).unwrap_or(payload_path);
        let abs_str = abs.to_string_lossy();
        // Strip Windows extended-length prefix \\?\ if present for include_bytes! compatibility
        let clean = abs_str.strip_prefix(r"\\?\").unwrap_or(&abs_str);
        println!("cargo:rustc-cfg=has_embedded_payload");
        println!("cargo:rustc-env=EMBEDDED_APP_EXE={clean}");
        println!("cargo:rustc-env=EMBEDDED_APP_SHA256={hash}");
        println!("cargo:rerun-if-changed={clean}");
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR missing"));
    let ico_path = out_dir.join("app_icon.ico");
    let rc_path = out_dir.join("app.rc");
    let res_path = out_dir.join("app_res.o");

    if let Err(e) = write_multi_res_ico(&ico_path) {
        println!("cargo:warning=Failed to generate app_icon.ico: {e}");
        return;
    }

    let pkg_ver = env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.2.0".to_string());
    let mut ver_parts = pkg_ver.split('.').map(|s| s.parse::<u32>().unwrap_or(0));
    let ver_major = ver_parts.next().unwrap_or(0);
    let ver_minor = ver_parts.next().unwrap_or(2);
    let ver_patch = ver_parts.next().unwrap_or(0);
    let ver_comma = format!("{ver_major},{ver_minor},{ver_patch},0");
    let ver_dot = format!("{ver_major}.{ver_minor}.{ver_patch}.0");

    let rc_contents = format!(
        r#"1 ICON "app_icon.ico"

1 VERSIONINFO
FILEVERSION {ver_comma}
PRODUCTVERSION {ver_comma}
FILEFLAGSMASK 0x3fL
FILEFLAGS 0x0L
FILEOS 0x40004L
FILETYPE 0x1L
FILESUBTYPE 0x0L
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904b0"
    BEGIN
      VALUE "CompanyName", "vgKatze"
      VALUE "FileDescription", "Catget"
      VALUE "FileVersion", "{ver_dot}"
      VALUE "InternalName", "catget"
      VALUE "OriginalFilename", "catget.exe"
      VALUE "ProductName", "Catget"
      VALUE "ProductVersion", "{ver_dot}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#
    );

    if let Err(e) = fs::write(&rc_path, rc_contents) {
        println!("cargo:warning=Failed to write app.rc: {e}");
        return;
    }

    let output = Command::new("windres")
        .arg("-I")
        .arg(&out_dir)
        .arg("-i")
        .arg(&rc_path)
        .arg("-O")
        .arg("coff")
        .arg("-F")
        .arg("pe-x86-64")
        .arg("-o")
        .arg(&res_path)
        .output();

    match output {
        Ok(out) if out.status.success() && res_path.is_file() => {
            let res_str = res_path.to_string_lossy();
            println!("cargo:rustc-link-arg-bin=catget={res_str}");
            println!("cargo:rustc-link-arg-bin=catget-setup={res_str}");
        }
        Ok(out) => {
            let stderr = String::from_utf8_lossy(&out.stderr);
            println!(
                "cargo:warning=windres exited with {:?}: {}",
                out.status.code(),
                stderr.trim()
            );
        }
        Err(e) => {
            println!("cargo:warning=windres not available ({e}); building without embedded icon resource");
        }
    }

    copy_webview2_loader_dll(&out_dir);
}

fn is_pe_x64(bytes: &[u8]) -> bool {
    if bytes.len() < 0x40 || &bytes[0..2] != b"MZ" {
        return false;
    }
    let pe_off = u32::from_le_bytes([bytes[0x3C], bytes[0x3D], bytes[0x3E], bytes[0x3F]]) as usize;
    if pe_off + 6 > bytes.len() {
        return false;
    }
    if &bytes[pe_off..pe_off + 4] != b"PE\0\0" {
        return false;
    }
    let machine = u16::from_le_bytes([bytes[pe_off + 4], bytes[pe_off + 5]]);
    machine == 0x8664
}

fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
        0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let bit_len = (data.len() as u64) * 8;
    let mut msg = Vec::with_capacity(data.len() + 72);
    msg.extend_from_slice(data);
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    let mut w = [0u32; 64];
    for chunk in msg.chunks_exact(64) {
        for i in 0..16 {
            w[i] = u32::from_be_bytes([chunk[i * 4], chunk[i * 4 + 1], chunk[i * 4 + 2], chunk[i * 4 + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    let mut out = String::with_capacity(64);
    for word in h {
        use std::fmt::Write;
        let _ = write!(&mut out, "{word:08x}");
    }
    out
}

fn copy_webview2_loader_dll(out_dir: &Path) {
    // out_dir is typically target/<profile>/build/<pkg>-<hash>/out or target/<profile>/build/<pkg>/<hash>/out
    let mut profile_dir: Option<PathBuf> = None;
    for anc in out_dir.ancestors() {
        if anc.file_name().and_then(|n| n.to_str()) == Some("build") {
            profile_dir = anc.parent().map(|p| p.to_path_buf());
            break;
        }
    }
    let Some(profile) = profile_dir else {
        return;
    };
    let build_root = profile.join("build");
    if let Some(loader) = find_x64_webview2_loader(&build_root) {
        if let Ok(bytes) = fs::read(&loader) {
            if !is_pe_x64(&bytes) {
                println!(
                    "cargo:warning=Skipping non-x64 WebView2Loader.dll candidate: {}",
                    loader.display()
                );
                return;
            }
        }
        for dst in [
            profile.join("WebView2Loader.dll"),
            profile.join("deps").join("WebView2Loader.dll"),
            out_dir.join("WebView2Loader.dll"),
        ] {
            if let Some(parent) = dst.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let _ = fs::copy(&loader, &dst);
        }
    }
}

fn find_x64_webview2_loader(dir: &Path) -> Option<PathBuf> {
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if let Some(found) = find_x64_webview2_loader(&path) {
                return Some(found);
            }
        } else if path.file_name().and_then(|n| n.to_str()) == Some("WebView2Loader.dll") {
            let s = path.to_string_lossy().to_ascii_lowercase();
            if s.contains("webview2-com-sys") && s.contains("x64") {
                return Some(path);
            }
        }
    }
    None
}

fn write_multi_res_ico(path: &Path) -> std::io::Result<()> {
    let sizes: [u32; 6] = [16, 32, 48, 64, 128, 256];
    let mut images: Vec<(u32, Vec<u8>)> = Vec::with_capacity(sizes.len());
    for &sz in &sizes {
        images.push((sz, build_ico_dib(sz)));
    }

    let mut buf: Vec<u8> = Vec::new();
    // ICONDIR header (6 bytes)
    buf.extend_from_slice(&0u16.to_le_bytes()); // reserved
    buf.extend_from_slice(&1u16.to_le_bytes()); // type = icon
    buf.extend_from_slice(&(images.len() as u16).to_le_bytes()); // count

    let mut offset: u32 = 6 + (images.len() as u32) * 16;
    for (sz, data) in &images {
        let dim_byte = if *sz >= 256 { 0u8 } else { *sz as u8 };
        buf.push(dim_byte); // width
        buf.push(dim_byte); // height
        buf.push(0); // color count
        buf.push(0); // reserved
        buf.extend_from_slice(&1u16.to_le_bytes()); // planes
        buf.extend_from_slice(&32u16.to_le_bytes()); // bpp
        buf.extend_from_slice(&(data.len() as u32).to_le_bytes()); // size in bytes
        buf.extend_from_slice(&offset.to_le_bytes()); // offset
        offset += data.len() as u32;
    }

    for (_, data) in images {
        buf.extend_from_slice(&data);
    }

    fs::write(path, buf)
}

fn build_ico_dib(size: u32) -> Vec<u8> {
    // 40-byte BITMAPINFOHEADER
    let mut out = Vec::with_capacity((40 + size * size * 4 + size * ((size + 31) / 32) * 4) as usize);
    out.extend_from_slice(&40u32.to_le_bytes()); // biSize
    out.extend_from_slice(&(size as i32).to_le_bytes()); // biWidth
    out.extend_from_slice(&((size * 2) as i32).to_le_bytes()); // biHeight (XOR + AND)
    out.extend_from_slice(&1u16.to_le_bytes()); // biPlanes
    out.extend_from_slice(&32u16.to_le_bytes()); // biBitCount
    out.extend_from_slice(&0u32.to_le_bytes()); // biCompression = BI_RGB
    out.extend_from_slice(&(size * size * 4).to_le_bytes()); // biSizeImage
    out.extend_from_slice(&0i32.to_le_bytes()); // biXPelsPerMeter
    out.extend_from_slice(&0i32.to_le_bytes()); // biYPelsPerMeter
    out.extend_from_slice(&0u32.to_le_bytes()); // biClrUsed
    out.extend_from_slice(&0u32.to_le_bytes()); // biClrImportant

    let ss = if size <= 32 { 2 } else { 1 };
    let inv_ss = 1.0 / (ss * ss) as f32;
    let draw_eyes = size >= 24;

    // Bottom-up BGRA rows
    for row in (0..size).rev() {
        for col in 0..size {
            let mut acc_r = 0.0f32;
            let mut acc_g = 0.0f32;
            let mut acc_b = 0.0f32;
            let mut acc_a = 0.0f32;
            for sy in 0..ss {
                for sx in 0..ss {
                    let fx = ((col as f32) + (sx as f32 + 0.5) / ss as f32) * (32.0 / size as f32);
                    let fy = ((row as f32) + (sy as f32 + 0.5) / ss as f32) * (32.0 / size as f32);
                    let [r, g, b, a] = sample_catget_icon_rgba(fx, fy, size as f32 / 32.0, draw_eyes);
                    acc_r += r * a;
                    acc_g += g * a;
                    acc_b += b * a;
                    acc_a += a;
                }
            }
            let a = (acc_a * inv_ss).clamp(0.0, 1.0);
            let (r, g, b) = if a > 0.001 {
                (
                    (acc_r * inv_ss / a).clamp(0.0, 1.0),
                    (acc_g * inv_ss / a).clamp(0.0, 1.0),
                    (acc_b * inv_ss / a).clamp(0.0, 1.0),
                )
            } else {
                (0.0, 0.0, 0.0)
            };
            let a8 = (a * 255.0).round() as u8;
            let r8 = (r * 255.0).round() as u8;
            let g8 = (g * 255.0).round() as u8;
            let b8 = (b * 255.0).round() as u8;
            out.extend_from_slice(&[b8, g8, r8, a8]);
        }
    }

    // 1-bit AND mask (row stride padded to 4 bytes)
    let mask_stride = ((size + 31) / 32) * 4;
    out.resize(out.len() + (mask_stride * size) as usize, 0u8);
    out
}

/// Samples Catget's organic minimalist obsidian-plum black cat on a rose-blush Liquid Glass squircle.
/// Coordinates `fx, fy` live in `[0, 32]`.
fn sample_catget_icon_rgba(fx: f32, fy: f32, scale: f32, draw_eyes: bool) -> [f32; 4] {
    let smin = |a: f32, b: f32, k: f32| -> f32 {
        let h = (0.5 + 0.5 * (b - a) / k).clamp(0.0, 1.0);
        b * (1.0 - h) + a * h - k * h * (1.0 - h)
    };
    let sd_ellipse = |px: f32, py: f32, cx: f32, cy: f32, rx: f32, ry: f32| -> f32 {
        let nx = (px - cx) / rx;
        let ny = (py - cy) / ry;
        let d = nx.hypot(ny);
        (d - 1.0) * rx.min(ry)
    };
    let sd_rot_capsule = |px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32, ra: f32, rb: f32| -> f32 {
        let pax = px - ax;
        let pay = py - ay;
        let bax = bx - ax;
        let bay = by - ay;
        let h = ((pax * bax + pay * bay) / (bax * bax + bay * bay)).clamp(0.0, 1.0);
        let r = ra + (rb - ra) * h;
        (pax - bax * h).hypot(pay - bay * h) - r
    };

    // Squircle SDF centered at (16, 16), half-size 14.2, corner radius 7.0
    let qx = (fx - 16.0).abs() - 7.2;
    let qy = (fy - 16.0).abs() - 7.2;
    let bg_d = (qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0)) - 7.0;
    let aa = (0.65 / scale).clamp(0.08, 0.72);
    if bg_d > aa {
        return [0.0, 0.0, 0.0, 0.0];
    }
    let edge_a = ((aa - bg_d) / (aa * 1.45)).clamp(0.0, 1.0);

    // Rose-Blush Quartz diagonal gradient (#FAD4DF -> #F2A7C0 -> #D87A9E)
    let gt = ((fx * 0.42 + fy * 0.78) / 36.0).clamp(0.0, 1.0);
    let (mut r, mut g, mut b) = if gt < 0.5 {
        let u = gt * 2.0;
        (
            0.980 + (0.949 - 0.980) * u,
            0.831 + (0.655 - 0.831) * u,
            0.875 + (0.753 - 0.875) * u,
        )
    } else {
        let u = (gt - 0.5) * 2.0;
        (
            0.949 + (0.847 - 0.949) * u,
            0.655 + (0.478 - 0.655) * u,
            0.753 + (0.620 - 0.753) * u,
        )
    };

    // Soft warm pearl radial glow behind the cat head for optical depth
    let bloom_d = ((fx - 15.2) / 13.5).hypot((fy - 11.8) / 12.0);
    let bloom_a = ((1.0 - bloom_d).clamp(0.0, 1.0)).powi(2) * 0.34;
    r = r * (1.0 - bloom_a) + 1.0 * bloom_a;
    g = g * (1.0 - bloom_a) + 0.941 * bloom_a;
    b = b * (1.0 - bloom_a) + 0.961 * bloom_a;

    // Minimalist organic cat silhouette (deep obsidian-plum #14121B)
    let mx = (fx - 16.0).abs(); // symmetric across x = 16
    let head_d = sd_ellipse(mx, fy, 0.0, 17.5, 8.6, 7.1);
    let cheek_d = sd_ellipse(mx, fy, 3.6, 18.8, 5.6, 4.9);
    let ear_d = sd_rot_capsule(mx, fy, 5.3, 13.8, 8.0, 6.8, 3.3, 1.15);
    let neck_d = sd_ellipse(mx, fy, 0.0, 27.6, 10.6, 6.6);
    let mut cat_d = smin(head_d, cheek_d, 2.2);
    cat_d = smin(cat_d, ear_d, 2.1);
    cat_d = smin(cat_d, neck_d, 2.6);

    if cat_d < aa {
        let ca = ((aa - cat_d) / (aa * 1.45)).clamp(0.0, 1.0);
        // Very subtle warm-rose subsurface sheen near top edge of silhouette
        let rim = (1.0 - (fy / 26.0).clamp(0.0, 1.0)) * 0.04;
        let cr = 0.078 + rim * 1.2;
        let cg = 0.071 + rim * 0.6;
        let cb = 0.106 + rim * 0.9;
        r = r * (1.0 - ca) + cr * ca;
        g = g * (1.0 - ca) + cg * ca;
        b = b * (1.0 - ca) + cb * ca;
    }

    // Refined almond-shaped warm pearl eyes (#FFF4F7)
    if draw_eyes {
        // Subtle gentle tilt inward for expressive minimalist feline gaze
        let ex = mx - 3.3;
        let ey = fy - 17.6;
        let cos_t = 0.978f32;
        let sin_t = 0.208f32;
        let rx = ex * cos_t - ey * sin_t;
        let ry = ex * sin_t + ey * cos_t;
        let eye_d = sd_ellipse(rx, ry, 0.0, 0.0, 1.55, 1.02);
        if eye_d < aa {
            let ea = ((aa - eye_d) / (aa * 1.35)).clamp(0.0, 1.0);
            r = r * (1.0 - ea) + 1.0 * ea;
            g = g * (1.0 - ea) + 0.957 * ea;
            b = b * (1.0 - ea) + 0.969 * ea;
        }
    }

    // Top inner Liquid Glass specular lip
    if fy > 1.8 && fy < 3.6 && fx > 8.5 && fx < 23.5 {
        let lip_x = 1.0 - ((fx - 16.0).abs() / 7.5).clamp(0.0, 1.0);
        let lip_y = 1.0 - ((fy - 2.6).abs() / 0.85).clamp(0.0, 1.0);
        let la = lip_x * lip_y * 0.42;
        r = r * (1.0 - la) + 1.0 * la;
        g = g * (1.0 - la) + 1.0 * la;
        b = b * (1.0 - la) + 1.0 * la;
    }

    // Crisp Liquid Glass outer rim highlight
    if bg_d > -1.05 {
        let top_bias = (1.0 - (fy / 32.0).clamp(0.0, 1.0)) * 0.45 + 0.55;
        let ba = ((bg_d + 1.05) / 1.05).clamp(0.0, 1.0) * 0.42 * top_bias;
        r = r * (1.0 - ba) + 1.0 * ba;
        g = g * (1.0 - ba) + 0.961 * ba;
        b = b * (1.0 - ba) + 0.973 * ba;
    }

    [r, g, b, edge_a]
}

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rustc-check-cfg=cfg(has_embedded_payload)");
    println!("cargo:rustc-check-cfg=cfg(has_embedded_settings_zip)");
    println!("cargo:rerun-if-env-changed=CATGET_PAYLOAD");
    println!("cargo:rerun-if-env-changed=CATGET_SETTINGS_ZIP");
    println!("cargo:rerun-if-env-changed=TASKBAR_WIDGETS_PAYLOAD");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-changed=assets/app-icon.ico");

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

    if let Ok(zip_env) = env::var("CATGET_SETTINGS_ZIP") {
        let zip_path = PathBuf::from(&zip_env);
        if !zip_path.is_file() {
            panic!("CATGET_SETTINGS_ZIP does not exist: {zip_env}");
        }
        let bytes = fs::read(&zip_path)
            .unwrap_or_else(|e| panic!("Failed to read CATGET_SETTINGS_ZIP ({zip_env}): {e}"));
        if bytes.len() < 1024 || &bytes[0..4] != b"PK\x03\x04" {
            panic!("CATGET_SETTINGS_ZIP is too small or not a valid ZIP archive: {zip_env}");
        }
        let hash = sha256_hex(&bytes);
        let abs = fs::canonicalize(&zip_path).unwrap_or(zip_path);
        let abs_str = abs.to_string_lossy();
        let clean = abs_str.strip_prefix(r"\\?\").unwrap_or(&abs_str);
        println!("cargo:rustc-cfg=has_embedded_settings_zip");
        println!("cargo:rustc-env=EMBEDDED_SETTINGS_ZIP={clean}");
        println!("cargo:rustc-env=EMBEDDED_SETTINGS_SHA256={hash}");
        println!("cargo:rerun-if-changed={clean}");
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR missing"));
    let ico_path = out_dir.join("app_icon.ico");
    let rc_path = out_dir.join("app.rc");
    let res_path = out_dir.join("app_res.o");

    let brand_ico = Path::new("assets").join("app-icon.ico");
    if let Err(e) = fs::copy(&brand_ico, &ico_path) {
        println!(
            "cargo:warning=Failed to copy {}: {e}",
            brand_ico.display()
        );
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

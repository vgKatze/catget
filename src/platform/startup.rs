use anyhow::{anyhow, Context, Result};
use std::path::Path;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegGetValueW, RegOpenKeyExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_SET_VALUE, REG_SZ, RRF_RT_REG_SZ,
};

const RUN_SUBKEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const RUN_VALUE_NAME: PCWSTR = w!("Catget");
const LEGACY_RUN_VALUE_NAME: PCWSTR = w!("TaskbarWidgets");

pub fn format_startup_command(exe_path: &Path) -> String {
    format!("\"{}\" --startup", exe_path.display())
}

pub fn is_startup_enabled() -> bool {
    let mut size: u32 = 0;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN_SUBKEY,
            RUN_VALUE_NAME,
            RRF_RT_REG_SZ,
            None,
            None,
            Some(&mut size),
        )
    };
    status.is_ok() && size > 0
}

pub fn set_startup_enabled(enabled: bool) -> Result<()> {
    let mut key = HKEY::default();
    let open_err =
        unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, RUN_SUBKEY, 0, KEY_SET_VALUE, &mut key) };
    if open_err.is_err() {
        return Err(anyhow!("Failed to open HKCU Run key: {open_err:?}"));
    }

    let result = if enabled {
        let exe = std::env::current_exe().context("Could not resolve current executable path")?;
        let cmd = format_startup_command(&exe);
        let wide: Vec<u16> = cmd.encode_utf16().chain(std::iter::once(0)).collect();
        let bytes = unsafe {
            std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2)
        };
        let err = unsafe { RegSetValueExW(key, RUN_VALUE_NAME, 0, REG_SZ, Some(bytes)) };
        if err.is_err() {
            Err(anyhow!("Failed to write startup registry value: {err:?}"))
        } else {
            // Remove legacy TaskbarWidgets entry so upgrading users never launch twice.
            unsafe { let _ = RegDeleteValueW(key, LEGACY_RUN_VALUE_NAME); }
            Ok(())
        }
    } else {
        unsafe { let _ = RegDeleteValueW(key, LEGACY_RUN_VALUE_NAME); }
        let err = unsafe { RegDeleteValueW(key, RUN_VALUE_NAME) };
        if err.is_ok() || err == ERROR_FILE_NOT_FOUND {
            Ok(())
        } else {
            Err(anyhow!("Failed to delete startup registry value: {err:?}"))
        }
    };

    unsafe {
        let _ = RegCloseKey(key);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_startup_exe_path() {
        let path = Path::new(r"C:\Program Files (x86)\Catget\catget.exe");
        assert_eq!(
            format_startup_command(path),
            r#""C:\Program Files (x86)\Catget\catget.exe" --startup"#
        );
    }
}

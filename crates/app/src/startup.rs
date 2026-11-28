use anyhow::{anyhow, Result};
use windows_sys::Win32::Foundation::ERROR_SUCCESS;
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ,
};

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE_NAME: &str = "leak-key";

pub fn is_startup_enabled() -> bool {
    let subkey_w = wide_z(RUN_KEY);
    let val_w = wide_z(VALUE_NAME);
    unsafe {
        let mut hkey: HKEY = 0;
        let status = RegOpenKeyExW(HKEY_CURRENT_USER, subkey_w.as_ptr(), 0, KEY_READ, &mut hkey);
        if status != ERROR_SUCCESS {
            return false;
        }
        let mut kind: u32 = 0;
        let mut size: u32 = 0;
        let q = RegQueryValueExW(
            hkey,
            val_w.as_ptr(),
            std::ptr::null(),
            &mut kind,
            std::ptr::null_mut(),
            &mut size,
        );
        RegCloseKey(hkey);
        q == ERROR_SUCCESS && size > 0
    }
}

pub fn set_startup_enabled(enable: bool) -> Result<()> {
    let exe = std::env::current_exe()?;
    set_startup_for_exe(&exe, enable)
}

pub fn set_startup_for_exe(exe_path: &std::path::Path, enable: bool) -> Result<()> {
    let subkey_w = wide_z(RUN_KEY);
    let val_w = wide_z(VALUE_NAME);
    unsafe {
        let mut hkey: HKEY = 0;
        let status = RegCreateKeyExW(
            HKEY_CURRENT_USER,
            subkey_w.as_ptr(),
            0,
            std::ptr::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            std::ptr::null(),
            &mut hkey,
            std::ptr::null_mut(),
        );
        if status != ERROR_SUCCESS {
            return Err(anyhow!("RegCreateKeyExW failed with code {status}"));
        }

        let res = if enable {
            let cmd = format!("\"{}\"", exe_path.display());
            let data = wide_z(&cmd);
            let byte_len = (data.len() * std::mem::size_of::<u16>()) as u32;
            RegSetValueExW(
                hkey,
                val_w.as_ptr(),
                0,
                REG_SZ,
                data.as_ptr() as *const u8,
                byte_len,
            )
        } else {
            let del = RegDeleteValueW(hkey, val_w.as_ptr());
            if del == 2 {
                // ERROR_FILE_NOT_FOUND: already absent
                ERROR_SUCCESS
            } else {
                del
            }
        };

        RegCloseKey(hkey);
        if res != ERROR_SUCCESS {
            return Err(anyhow!("Registry update failed with code {res}"));
        }
    }
    Ok(())
}

fn wide_z(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

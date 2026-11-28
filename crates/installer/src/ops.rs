use anyhow::{anyhow, Context, Result};
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use windows_sys::Win32::Foundation::ERROR_SUCCESS;
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegDeleteValueW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_SET_VALUE, REG_DWORD, REG_OPTION_NON_VOLATILE, REG_SZ,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\leak-key";
const APP_NAME: &str = "leak-key";

#[derive(Debug, Clone)]
pub struct InstallOptions {
    pub install_dir: PathBuf,
    pub add_start_menu: bool,
    pub add_startup: bool,
    pub add_desktop: bool,
    pub launch_after: bool,
}

impl Default for InstallOptions {
    fn default() -> Self {
        Self {
            install_dir: default_install_dir(),
            add_start_menu: true,
            add_startup: true,
            add_desktop: false,
            launch_after: true,
        }
    }
}

pub fn default_install_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from(r"C:\Users\Public"))
        .join("Programs")
        .join("leak-key")
}

pub fn start_menu_shortcut_path() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Microsoft")
        .join("Windows")
        .join("Start Menu")
        .join("Programs")
        .join("leak-key.lnk")
}

pub fn desktop_shortcut_path() -> PathBuf {
    dirs::desktop_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("leak-key.lnk")
}

pub fn is_installed(dir: &Path) -> bool {
    dir.join("leak-key.exe").exists()
}

/// Full path of a Windows system tool. A bare name would be looked up in the installer's own
/// folder first (often Downloads), letting a planted `taskkill.exe` or `powershell.exe` run.
fn system_tool(relative: &str) -> PathBuf {
    let root = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    root.join("System32").join(relative)
}

pub fn stop_running_app() {
    let _ = Command::new(system_tool("taskkill.exe"))
        .args(["/F", "/IM", "leak-key.exe"])
        .creation_flags(CREATE_NO_WINDOW)
        .output();
    std::thread::sleep(std::time::Duration::from_millis(250));
}

pub fn install(opts: &InstallOptions, payload: &[u8], register_system: bool) -> Result<PathBuf> {
    if payload.is_empty() {
        return Err(anyhow!("Khong co du lieu cai dat leak-key.exe."));
    }

    if register_system {
        stop_running_app();
    }

    fs::create_dir_all(&opts.install_dir)
        .with_context(|| format!("Khong tao duoc thu muc {}", opts.install_dir.display()))?;

    let exe_path = opts.install_dir.join("leak-key.exe");
    fs::write(&exe_path, payload)
        .with_context(|| format!("Khong ghi duoc {}", exe_path.display()))?;

    let uninst_path = opts.install_dir.join("uninstall.exe");
    if let Ok(self_exe) = std::env::current_exe() {
        if self_exe != uninst_path {
            fs::copy(&self_exe, &uninst_path)
                .with_context(|| format!("Khong tao duoc {}", uninst_path.display()))?;
        }
    }

    if register_system {
        let start_lnk = start_menu_shortcut_path();
        if opts.add_start_menu {
            create_shortcut(
                &start_lnk,
                &exe_path,
                &opts.install_dir,
                "leak-key - Bộ gõ tiếng Việt song ngữ 0ms",
            )?;
        } else {
            let _ = fs::remove_file(&start_lnk);
        }

        let desk_lnk = desktop_shortcut_path();
        if opts.add_desktop {
            create_shortcut(
                &desk_lnk,
                &exe_path,
                &opts.install_dir,
                "leak-key - Bộ gõ tiếng Việt song ngữ 0ms",
            )?;
        } else {
            let _ = fs::remove_file(&desk_lnk);
        }

        register_startup(&exe_path, opts.add_startup)?;
        register_uninstaller(&opts.install_dir, &exe_path, &uninst_path, payload.len())?;

        if opts.launch_after {
            let _ = launch_app(&exe_path);
        }
    }

    Ok(exe_path)
}

pub fn uninstall(install_dir: &Path, clean_system: bool) -> Result<()> {
    if clean_system {
        stop_running_app();
        let _ = register_startup(Path::new(""), false);
        let _ = unregister_uninstaller();
        let _ = fs::remove_file(start_menu_shortcut_path());
        let _ = fs::remove_file(desktop_shortcut_path());
    }

    let _ = fs::remove_file(install_dir.join("leak-key.exe"));

    // If uninstall.exe is running from inside install_dir, schedule delayed deletion after exit.
    let uninst = install_dir.join("uninstall.exe");
    if clean_system {
        if let Ok(self_exe) = std::env::current_exe() {
            if self_exe == uninst {
                let dir_q = install_dir.display().to_string().replace('"', "");
                let _ = Command::new(system_tool("cmd.exe"))
                    .args([
                        "/C",
                        &format!(
                            "ping 127.0.0.1 -n 2 > nul & del /f /q \"{dir_q}\\uninstall.exe\" & rmdir \"{dir_q}\""
                        ),
                    ])
                    .creation_flags(CREATE_NO_WINDOW)
                    .spawn();
                return Ok(());
            }
        }
    }

    let _ = fs::remove_file(uninst);
    let _ = fs::remove_dir(install_dir);
    Ok(())
}

pub fn launch_app(exe_path: &Path) -> Result<()> {
    Command::new(exe_path)
        .current_dir(exe_path.parent().unwrap_or_else(|| Path::new(".")))
        .spawn()
        .with_context(|| format!("Khong mo duoc {}", exe_path.display()))?;
    Ok(())
}

fn create_shortcut(lnk: &Path, target: &Path, work_dir: &Path, desc: &str) -> Result<()> {
    if let Some(parent) = lnk.parent() {
        fs::create_dir_all(parent)?;
    }
    let esc = |s: &str| s.replace('\'', "''");
    let script = format!(
        "$ws = New-Object -ComObject WScript.Shell; \
         $s = $ws.CreateShortcut('{}'); \
         $s.TargetPath = '{}'; \
         $s.WorkingDirectory = '{}'; \
         $s.IconLocation = '{},0'; \
         $s.Description = '{}'; \
         $s.Save()",
        esc(&lnk.to_string_lossy()),
        esc(&target.to_string_lossy()),
        esc(&work_dir.to_string_lossy()),
        esc(&target.to_string_lossy()),
        esc(desc),
    );
    let out = Command::new(system_tool(r"WindowsPowerShell\v1.0\powershell.exe"))
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-Command",
            &script,
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .context("Khong chay duoc PowerShell tao shortcut")?;
    if !out.status.success() {
        return Err(anyhow!(
            "Tao shortcut that bai: {}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    Ok(())
}

pub fn register_startup(exe_path: &Path, enable: bool) -> Result<()> {
    let subkey_w = wide_z(RUN_KEY);
    let val_w = wide_z(APP_NAME);
    unsafe {
        let mut hkey: HKEY = 0;
        let st = RegCreateKeyExW(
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
        if st != ERROR_SUCCESS {
            return Err(anyhow!("RegCreateKeyExW Run failed: {st}"));
        }
        let res = if enable {
            let cmd = format!("\"{}\"", exe_path.display());
            set_reg_sz(hkey, &val_w, &cmd)
        } else {
            let del = RegDeleteValueW(hkey, val_w.as_ptr());
            if del == 2 {
                ERROR_SUCCESS
            } else {
                del
            }
        };
        RegCloseKey(hkey);
        if res != ERROR_SUCCESS {
            return Err(anyhow!("Registry Run update failed: {res}"));
        }
    }
    Ok(())
}

fn register_uninstaller(
    install_dir: &Path,
    exe_path: &Path,
    uninst_path: &Path,
    payload_len: usize,
) -> Result<()> {
    let subkey_w = wide_z(UNINSTALL_KEY);
    unsafe {
        let mut hkey: HKEY = 0;
        let st = RegCreateKeyExW(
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
        if st != ERROR_SUCCESS {
            return Err(anyhow!("RegCreateKeyExW Uninstall failed: {st}"));
        }

        let uninst_cmd = format!(
            "\"{}\" --uninstall --dir \"{}\"",
            uninst_path.display(),
            install_dir.display()
        );
        let icon_loc = format!("{},0", exe_path.display());
        let size_kb = ((payload_len / 1024).max(1)) as u32;

        let _ = set_reg_sz(hkey, &wide_z("DisplayName"), "leak-key");
        let _ = set_reg_sz(hkey, &wide_z("DisplayVersion"), env!("CARGO_PKG_VERSION"));
        let _ = set_reg_sz(hkey, &wide_z("Publisher"), "leak-key");
        let _ = set_reg_sz(
            hkey,
            &wide_z("InstallLocation"),
            &install_dir.to_string_lossy(),
        );
        let _ = set_reg_sz(hkey, &wide_z("DisplayIcon"), &icon_loc);
        let _ = set_reg_sz(hkey, &wide_z("UninstallString"), &uninst_cmd);
        let _ = set_reg_sz(hkey, &wide_z("QuietUninstallString"), &uninst_cmd);
        let _ = set_reg_dword(hkey, &wide_z("EstimatedSize"), size_kb);
        let _ = set_reg_dword(hkey, &wide_z("NoModify"), 1);
        let _ = set_reg_dword(hkey, &wide_z("NoRepair"), 1);

        RegCloseKey(hkey);
    }
    Ok(())
}

fn unregister_uninstaller() -> Result<()> {
    let subkey_w = wide_z(UNINSTALL_KEY);
    unsafe {
        let st = RegDeleteTreeW(HKEY_CURRENT_USER, subkey_w.as_ptr());
        if st != ERROR_SUCCESS && st != 2 {
            return Err(anyhow!("RegDeleteTreeW failed: {st}"));
        }
    }
    Ok(())
}

unsafe fn set_reg_sz(hkey: HKEY, name_w: &[u16], value: &str) -> u32 {
    let data = wide_z(value);
    let bytes = (data.len() * std::mem::size_of::<u16>()) as u32;
    RegSetValueExW(
        hkey,
        name_w.as_ptr(),
        0,
        REG_SZ,
        data.as_ptr() as *const u8,
        bytes,
    )
}

unsafe fn set_reg_dword(hkey: HKEY, name_w: &[u16], value: u32) -> u32 {
    let bytes = value.to_le_bytes();
    RegSetValueExW(hkey, name_w.as_ptr(), 0, REG_DWORD, bytes.as_ptr(), 4)
}

fn wide_z(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn install_and_uninstall_in_isolated_temp_dir() {
        let tmp_dir = std::env::temp_dir().join("leak_key_installer_isolated_test");
        let _ = fs::remove_dir_all(&tmp_dir);

        let opts = InstallOptions {
            install_dir: tmp_dir.clone(),
            add_start_menu: false,
            add_startup: false,
            add_desktop: false,
            launch_after: false,
        };
        let fake_payload = b"MZ_FAKE_LEAK_KEY_PAYLOAD";
        let exe_path = install(&opts, fake_payload, false).unwrap();
        assert!(exe_path.exists());
        assert_eq!(fs::read(&exe_path).unwrap(), fake_payload);
        assert!(is_installed(&tmp_dir));

        uninstall(&tmp_dir, false).unwrap();
        assert!(!exe_path.exists());
        assert!(!tmp_dir.exists());
    }
}

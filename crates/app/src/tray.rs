use crate::foreground::{on_display_change, poll_foreground_window, refresh_policy_for_current};
use crate::hook::{post_hook_command, WM_APP_UPDATE_CONFIG};
use crate::native_ui::{notify_ui_refresh, open_or_focus_window};
use crate::startup::{is_startup_enabled, set_startup_enabled};
use crate::state::AppState;
use config::AppPolicy;
use engine_core::{InputMethod, ToneRule};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, OnceLock};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    CreateBitmap, CreateDIBSection, DeleteObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT,
};
use windows_sys::Win32::UI::Shell::{
    ShellExecuteW, Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO,
    NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconIndirect, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
    DestroyIcon, DestroyMenu, DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW,
    KillTimer, PostMessageW, PostQuitMessage, RegisterClassW, SetForegroundWindow, SetTimer,
    TrackPopupMenu, TranslateMessage, HICON, HMENU, ICONINFO, MF_CHECKED, MF_DISABLED, MF_GRAYED,
    MF_SEPARATOR, MF_STRING, MF_UNCHECKED, MSG, RegisterWindowMessageW, SW_SHOWNORMAL, TPM_BOTTOMALIGN, TPM_LEFTALIGN,
    WM_APP, WM_COMMAND, WM_DESTROY, WM_DISPLAYCHANGE, WM_HOTKEY, WM_LBUTTONUP, WM_NULL,
    WM_RBUTTONUP, WM_TIMER, WNDCLASSW,
};

pub const WM_APP_TRAY_REFRESH: u32 = WM_APP + 20;
const WM_TRAY_CALLBACK: u32 = WM_APP + 21;
const TRAY_ICON_ID: u32 = 1;
const TIMER_FG_SYNC: usize = 101;

const HOTKEY_TOGGLE_SESSION: i32 = 1;
const HOTKEY_TOGGLE_AUTO_APP: i32 = 2;

const CMD_OPEN_UI: usize = 1000;
const CMD_TOGGLE_SESSION: usize = 1001;
const CMD_TOGGLE_AUTO_APP: usize = 1002;
const CMD_METHOD_SIMPLE_TELEX: usize = 1010;
const CMD_METHOD_TELEX: usize = 1011;
const CMD_METHOD_VNI: usize = 1012;
const CMD_TONE_MODERN: usize = 1020;
const CMD_TONE_CLASSIC: usize = 1021;
const CMD_DEFAULT_OFF: usize = 1030;
const CMD_DEFAULT_BILINGUAL: usize = 1031;
const CMD_OPEN_CONFIG: usize = 1040;
const CMD_RELOAD_CONFIG: usize = 1041;
const CMD_TOGGLE_STARTUP: usize = 1042;
const CMD_EXIT: usize = 1099;

static TRAY_STATE: OnceLock<Arc<AppState>> = OnceLock::new();
static ICONS: OnceLock<(HICON, HICON)> = OnceLock::new();
/// Id of the broadcast message Explorer sends after it (re)starts and the taskbar is rebuilt.
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);

pub fn run_tray_loop(state: Arc<AppState>, open_ui_on_start: bool) {
    let _ = TRAY_STATE.set(state.clone());

    unsafe {
        let hinstance = GetModuleHandleW(std::ptr::null());
        let class_name = wide_z("LeakKeyTrayWindow");

        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(tray_wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinstance,
            hIcon: 0,
            hCursor: 0,
            hbrBackground: 0,
            lpszMenuName: std::ptr::null(),
            lpszClassName: class_name.as_ptr(),
        };
        RegisterClassW(&wc);

        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            wide_z("leak-key").as_ptr(),
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            hinstance,
            std::ptr::null(),
        );

        if hwnd == 0 {
            return;
        }

        if let Ok(mut guard) = state.tray_hwnd.write() {
            *guard = hwnd;
        }

        let icon_on = create_badge_icon(true);
        let icon_off = create_badge_icon(false);
        let _ = ICONS.set((icon_on, icon_off));

        TASKBAR_CREATED.store(
            RegisterWindowMessageW(wide_z("TaskbarCreated").as_ptr()),
            Ordering::Relaxed,
        );

        // Zero-overhead global hotkeys: Alt+Z (toggle) and Ctrl+Alt+Z (auto-list).
        // They can be disabled with `hotkeys_enabled = false` in config.toml when they clash.
        let hotkeys_enabled = state.config.read().map(|c| c.hotkeys_enabled).unwrap_or(true);
        let mut hotkey_warning: Option<&str> = None;
        if hotkeys_enabled {
            let ok_toggle =
                RegisterHotKey(hwnd, HOTKEY_TOGGLE_SESSION, MOD_ALT | MOD_NOREPEAT, b'Z' as u32) != 0;
            let ok_auto = RegisterHotKey(
                hwnd,
                HOTKEY_TOGGLE_AUTO_APP,
                MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
                b'Z' as u32,
            ) != 0;
            if !ok_toggle || !ok_auto {
                hotkey_warning = Some("Không đăng ký được Alt+Z / Ctrl+Alt+Z (đã bị app khác dùng). Dùng menu khay hoặc đặt hotkeys_enabled = false.");
            }
        }

        add_tray_icon(hwnd, &state);
        if let Some(msg) = hotkey_warning {
            update_tray_icon(hwnd, &state, Some(msg));
        }
        SetTimer(hwnd, TIMER_FG_SYNC, 350, None);
        if open_ui_on_start {
            open_or_focus_window(state.clone());
        }

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, 0, 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        KillTimer(hwnd, TIMER_FG_SYNC);
        UnregisterHotKey(hwnd, HOTKEY_TOGGLE_SESSION);
        UnregisterHotKey(hwnd, HOTKEY_TOGGLE_AUTO_APP);
        remove_tray_icon(hwnd);

        if let Some(&(on, off)) = ICONS.get() {
            if on != 0 {
                DestroyIcon(on);
            }
            if off != 0 {
                DestroyIcon(off);
            }
        }
        DestroyWindow(hwnd);
    }
}

unsafe extern "system" fn tray_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // Explorer restarted: the tray icon vanished with the old taskbar, so add it again.
    let taskbar_created = TASKBAR_CREATED.load(Ordering::Relaxed);
    if taskbar_created != 0 && msg == taskbar_created {
        if let Some(state) = TRAY_STATE.get() {
            add_tray_icon(hwnd, state);
        }
        return 0;
    }

    match msg {
        WM_APP_TRAY_REFRESH => {
            if let Some(state) = TRAY_STATE.get() {
                update_tray_icon(hwnd, state, None);
            }
            0
        }
        WM_TIMER => {
            if wparam == TIMER_FG_SYNC {
                if let Some(state) = TRAY_STATE.get() {
                    poll_foreground_window(state);
                }
            }
            0
        }
        WM_DISPLAYCHANGE => {
            if let Some(state) = TRAY_STATE.get() {
                on_display_change(state);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_HOTKEY => {
            if let Some(state) = TRAY_STATE.get() {
                match wparam as i32 {
                    HOTKEY_TOGGLE_SESSION => toggle_session_for_current(hwnd, state),
                    HOTKEY_TOGGLE_AUTO_APP => toggle_auto_app_for_current(hwnd, state),
                    _ => {}
                }
            }
            0
        }
        WM_TRAY_CALLBACK => {
            let event = (lparam as u32) & 0xFFFF;
            if event == WM_LBUTTONUP {
                if let Some(state) = TRAY_STATE.get() {
                    open_or_focus_window(state.clone());
                }
            } else if event == WM_RBUTTONUP {
                if let Some(state) = TRAY_STATE.get() {
                    show_context_menu(hwnd, state);
                }
            }
            0
        }
        WM_COMMAND => {
            let cmd = wparam & 0xFFFF;
            if let Some(state) = TRAY_STATE.get() {
                handle_menu_command(hwnd, state, cmd);
            }
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn toggle_session_for_current(hwnd: HWND, state: &AppState) {
    let (exe, policy) = state.current_policy();
    if exe.is_empty() {
        return;
    }
    let next = if policy.is_active() {
        AppPolicy::Off
    } else {
        AppPolicy::Bilingual
    };
    if let Ok(mut map) = state.session_overrides.write() {
        map.insert(exe.clone(), next);
    }
    refresh_policy_for_current(state);
    let label = if next.is_active() {
        format!("{exe}: BẬT Song ngữ (phiên này)")
    } else {
        format!("{exe}: TẮT (0ms pass-through)")
    };
    unsafe {
        update_tray_icon(hwnd, state, Some(&label));
    }
}

fn toggle_auto_app_for_current(hwnd: HWND, state: &AppState) {
    let (exe, _) = state.current_policy();
    if exe.is_empty() {
        return;
    }

    // Clear any session override for this app so persistent config takes effect immediately.
    if let Ok(mut map) = state.session_overrides.write() {
        map.remove(&exe);
    }

    let enabled = if let Ok(mut cfg) = state.config.write() {
        let added = cfg.toggle_app(&exe);
        let _ = state.save_config(&cfg);
        added
    } else {
        return;
    };

    refresh_policy_for_current(state);
    let msg = if enabled {
        format!("Đã thêm {exe} vào danh sách tự bật (config.toml)")
    } else {
        format!("Đã gỡ {exe} khỏi danh sách tự bật")
    };
    unsafe {
        update_tray_icon(hwnd, state, Some(&msg));
    }
}

unsafe fn handle_menu_command(hwnd: HWND, state: &AppState, cmd: usize) {
    match cmd {
        CMD_OPEN_UI => {
            if let Some(shared) = TRAY_STATE.get().cloned() {
                open_or_focus_window(shared);
            }
        }
        CMD_TOGGLE_SESSION => toggle_session_for_current(hwnd, state),
        CMD_TOGGLE_AUTO_APP => toggle_auto_app_for_current(hwnd, state),
        CMD_METHOD_SIMPLE_TELEX => set_input_method(state, InputMethod::SimpleTelex),
        CMD_METHOD_TELEX => set_input_method(state, InputMethod::Telex),
        CMD_METHOD_VNI => set_input_method(state, InputMethod::Vni),
        CMD_TONE_MODERN => set_tone_rule(state, ToneRule::Modern),
        CMD_TONE_CLASSIC => set_tone_rule(state, ToneRule::Classic),
        CMD_DEFAULT_OFF => set_default_policy(state, AppPolicy::Off),
        CMD_DEFAULT_BILINGUAL => set_default_policy(state, AppPolicy::Bilingual),
        CMD_OPEN_CONFIG => {
            let path = state.resolved_config_path();
            if !path.exists() {
                if let Ok(cfg) = state.config.read() {
                    let _ = state.save_config(&cfg);
                }
            }
            let path_w = wide_z(&path.to_string_lossy());
            let open_w = wide_z("open");
            ShellExecuteW(
                0,
                open_w.as_ptr(),
                path_w.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL as i32,
            );
        }
        CMD_RELOAD_CONFIG => {
            match state.load_config() {
                Ok(new_cfg) => {
                    if let Ok(mut guard) = state.config.write() {
                        *guard = new_cfg;
                    }
                    if let Ok(mut map) = state.session_overrides.write() {
                        map.clear();
                    }
                    post_hook_command(state, WM_APP_UPDATE_CONFIG, 0);
                    refresh_policy_for_current(state);
                    update_tray_icon(hwnd, state, Some("Đã tải lại config.toml"));
                }
                Err(_) => update_tray_icon(
                    hwnd,
                    state,
                    Some("config.toml có lỗi cú pháp, giữ nguyên cấu hình đang dùng"),
                ),
            }
        }
        CMD_TOGGLE_STARTUP => {
            let next = !is_startup_enabled();
            let _ = set_startup_enabled(next);
            notify_ui_refresh(state);
            let msg = if next {
                "Đã bật tự khởi động cùng Windows"
            } else {
                "Đã tắt tự khởi động cùng Windows"
            };
            update_tray_icon(hwnd, state, Some(msg));
        }
        CMD_EXIT => {
            PostQuitMessage(0);
        }
        _ => {}
    }
}

fn set_input_method(state: &AppState, method: InputMethod) {
    if let Ok(mut cfg) = state.config.write() {
        cfg.input_method = method;
        let _ = state.save_config(&cfg);
    }
    post_hook_command(state, WM_APP_UPDATE_CONFIG, 0);
    notify_ui_refresh(state);
}

fn set_tone_rule(state: &AppState, rule: ToneRule) {
    if let Ok(mut cfg) = state.config.write() {
        cfg.tone_rule = rule;
        let _ = state.save_config(&cfg);
    }
    post_hook_command(state, WM_APP_UPDATE_CONFIG, 0);
    notify_ui_refresh(state);
}

fn set_default_policy(state: &AppState, policy: AppPolicy) {
    if let Ok(mut cfg) = state.config.write() {
        cfg.default_policy = policy;
        let _ = state.save_config(&cfg);
    }
    if let Ok(mut map) = state.session_overrides.write() {
        map.clear();
    }
    refresh_policy_for_current(state);
}

unsafe fn show_context_menu(hwnd: HWND, state: &AppState) {
    let menu: HMENU = CreatePopupMenu();
    if menu == 0 {
        return;
    }

    let (exe, policy) = state.current_policy();
    let app_label = if exe.is_empty() {
        "(Chưa xác định app)".to_string()
    } else {
        exe.clone()
    };
    let status_text = if policy.is_active() {
        format!("App: {app_label}  [BẬT Song ngữ]")
    } else {
        format!("App: {app_label}  [TẮT - 0ms]")
    };

    let (method, tone_rule, default_policy) = state
        .config
        .read()
        .map(|c| (c.input_method, c.tone_rule, c.default_policy))
        .unwrap_or((InputMethod::SimpleTelex, ToneRule::Modern, AppPolicy::Off));

    append_item(menu, 0, &status_text, MF_STRING | MF_DISABLED | MF_GRAYED);
    append_item(menu, CMD_OPEN_UI, "Mở bảng điều khiển", MF_STRING);
    AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
    append_item(
        menu,
        CMD_TOGGLE_SESSION,
        "Bật/Tắt nhanh cho app này (Alt+Z)",
        MF_STRING | if policy.is_active() { MF_CHECKED } else { MF_UNCHECKED },
    );
    append_item(
        menu,
        CMD_TOGGLE_AUTO_APP,
        "Thêm/Gỡ app này khỏi danh sách tự động (Ctrl+Alt+Z)",
        MF_STRING,
    );
    AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());

    append_item(
        menu,
        CMD_METHOD_SIMPLE_TELEX,
        "Kiểu gõ: Simple Telex (Khuyên dùng song ngữ)",
        MF_STRING
            | if method == InputMethod::SimpleTelex {
                MF_CHECKED
            } else {
                MF_UNCHECKED
            },
    );
    append_item(
        menu,
        CMD_METHOD_TELEX,
        "Kiểu gõ: Telex truyền thống",
        MF_STRING
            | if method == InputMethod::Telex {
                MF_CHECKED
            } else {
                MF_UNCHECKED
            },
    );
    append_item(
        menu,
        CMD_METHOD_VNI,
        "Kiểu gõ: VNI",
        MF_STRING
            | if method == InputMethod::Vni {
                MF_CHECKED
            } else {
                MF_UNCHECKED
            },
    );
    AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());

    append_item(
        menu,
        CMD_TONE_MODERN,
        "Bỏ dấu mới (hòa, thủy, khỏe)",
        MF_STRING
            | if tone_rule == ToneRule::Modern {
                MF_CHECKED
            } else {
                MF_UNCHECKED
            },
    );
    append_item(
        menu,
        CMD_TONE_CLASSIC,
        "Bỏ dấu cũ (hoà, thuỷ, khoẻ)",
        MF_STRING
            | if tone_rule == ToneRule::Classic {
                MF_CHECKED
            } else {
                MF_UNCHECKED
            },
    );
    AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());

    append_item(
        menu,
        CMD_DEFAULT_OFF,
        "Mặc định: TẮT với app lạ/Game (0ms latency)",
        MF_STRING
            | if default_policy == AppPolicy::Off {
                MF_CHECKED
            } else {
                MF_UNCHECKED
            },
    );
    append_item(
        menu,
        CMD_DEFAULT_BILINGUAL,
        "Mặc định: BẬT Song ngữ toàn hệ thống",
        MF_STRING
            | if default_policy != AppPolicy::Off {
                MF_CHECKED
            } else {
                MF_UNCHECKED
            },
    );
    AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());

    append_item(menu, CMD_OPEN_CONFIG, "Mở file config.toml", MF_STRING);
    append_item(menu, CMD_RELOAD_CONFIG, "Tải lại config.toml", MF_STRING);
    append_item(
        menu,
        CMD_TOGGLE_STARTUP,
        "Khởi động cùng Windows",
        MF_STRING | if is_startup_enabled() { MF_CHECKED } else { MF_UNCHECKED },
    );
    AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
    append_item(menu, CMD_EXIT, "Thoát leak-key", MF_STRING);

    let mut pt: POINT = std::mem::zeroed();
    GetCursorPos(&mut pt);
    SetForegroundWindow(hwnd);
    TrackPopupMenu(menu, TPM_LEFTALIGN | TPM_BOTTOMALIGN, pt.x, pt.y, 0, hwnd, std::ptr::null());
    PostMessageW(hwnd, WM_NULL, 0, 0);
    DestroyMenu(menu);
}

unsafe fn append_item(menu: HMENU, id: usize, label: &str, flags: u32) {
    let w = wide_z(label);
    AppendMenuW(menu, flags, id, w.as_ptr());
}

unsafe fn add_tray_icon(hwnd: HWND, state: &AppState) {
    let nid = build_nid(hwnd, state, None, true);
    Shell_NotifyIconW(NIM_ADD, &nid);
}

unsafe fn update_tray_icon(hwnd: HWND, state: &AppState, balloon: Option<&str>) {
    let nid = build_nid(hwnd, state, balloon, false);
    Shell_NotifyIconW(NIM_MODIFY, &nid);
}

unsafe fn remove_tray_icon(hwnd: HWND) {
    let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = TRAY_ICON_ID;
    Shell_NotifyIconW(NIM_DELETE, &nid);
}

unsafe fn build_nid(
    hwnd: HWND,
    state: &AppState,
    balloon: Option<&str>,
    include_callback: bool,
) -> NOTIFYICONDATAW {
    let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = TRAY_ICON_ID;

    let (exe, policy) = state.current_policy();
    let active = policy.is_active();
    let (icon_on, icon_off) = ICONS.get().copied().unwrap_or((0, 0));
    nid.hIcon = if active { icon_on } else { icon_off };

    nid.uFlags = NIF_ICON | NIF_TIP;
    if include_callback {
        nid.uFlags |= NIF_MESSAGE;
        nid.uCallbackMessage = WM_TRAY_CALLBACK;
    }

    let tip = if exe.is_empty() {
        format!("leak-key v0.1 ({})", if active { "VI" } else { "OFF" })
    } else {
        format!(
            "leak-key: {} [{}]",
            exe,
            if active { "Song ngữ VI" } else { "TẮT - 0ms" }
        )
    };
    copy_utf16(&tip, &mut nid.szTip);

    if let Some(msg) = balloon {
        nid.uFlags |= NIF_INFO;
        nid.dwInfoFlags = NIIF_INFO;
        copy_utf16("leak-key", &mut nid.szInfoTitle);
        copy_utf16(msg, &mut nid.szInfo);
    }

    nid
}

fn copy_utf16(src: &str, dst: &mut [u16]) {
    let max = dst.len().saturating_sub(1);
    let mut i = 0;
    for unit in src.encode_utf16() {
        if i >= max {
            break;
        }
        dst[i] = unit;
        i += 1;
    }
    if !dst.is_empty() {
        dst[i] = 0;
    }
}

fn wide_z(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Generates a clean 16x16 32-bit BGRA tray icon without external icon files.
unsafe fn create_badge_icon(active: bool) -> HICON {
    const W: i32 = 16;
    const H: i32 = 16;

    // 5x7 pixel glyphs for 'V' and 'E'
    const GLYPH_V: [&str; 7] = [
        "10001",
        "10001",
        "10001",
        "10001",
        "01010",
        "01010",
        "00100",
    ];
    const GLYPH_E: [&str; 7] = [
        "11111",
        "10000",
        "10000",
        "11110",
        "10000",
        "10000",
        "11111",
    ];
    let glyph = if active { &GLYPH_V } else { &GLYPH_E };
    // BGRA colors
    let bg: [u8; 4] = if active {
        [0xE3, 0x71, 0x00, 0xFF] // leak-design accent blue (#0071E3)
    } else {
        [0x4A, 0x45, 0x3E, 0xFF] // Slate gray (#3E454A)
    };
    let fg: [u8; 4] = if active {
        [0xFF, 0xFF, 0xFF, 0xFF]
    } else {
        [0xD0, 0xD4, 0xD8, 0xFF]
    };

    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: W,
            biHeight: -H, // top-down DIB
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            biSizeImage: 0,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        },
        bmiColors: [std::mem::zeroed(); 1],
    };

    let mut bits_ptr: *mut std::ffi::c_void = std::ptr::null_mut();
    let hbm_color = CreateDIBSection(0, &bmi, DIB_RGB_COLORS, &mut bits_ptr, 0, 0);
    if hbm_color == 0 || bits_ptr.is_null() {
        return 0;
    }

    let pixels = std::slice::from_raw_parts_mut(bits_ptr as *mut u8, (W * H * 4) as usize);
    for y in 0..H {
        for x in 0..W {
            let idx = ((y * W + x) * 4) as usize;
            // Rounded 16x16 square (cut out extreme 4 corner pixels)
            let is_corner = (x == 0 || x == W - 1) && (y == 0 || y == H - 1);
            if is_corner {
                pixels[idx..idx + 4].copy_from_slice(&[0, 0, 0, 0]);
                continue;
            }
            let gx = x - 5;
            let gy = y - 4;
            let is_glyph = (0..5).contains(&gx)
                && (0..7).contains(&gy)
                && glyph[gy as usize].as_bytes()[gx as usize] == b'1';
            if is_glyph {
                pixels[idx..idx + 4].copy_from_slice(&fg);
            } else {
                pixels[idx..idx + 4].copy_from_slice(&bg);
            }
        }
    }

    let mask_bytes = [0u8; (W * H / 8) as usize];
    let hbm_mask = CreateBitmap(W, H, 1, 1, mask_bytes.as_ptr() as *const _);

    let icon_info = ICONINFO {
        fIcon: 1,
        xHotspot: 0,
        yHotspot: 0,
        hbmMask: hbm_mask,
        hbmColor: hbm_color,
    };
    let hicon = CreateIconIndirect(&icon_info);

    DeleteObject(hbm_color);
    if hbm_mask != 0 {
        DeleteObject(hbm_mask);
    }
    hicon
}

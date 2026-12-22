use crate::state::AppState;
use config::AppPolicy;
use engine_core::{Engine, EngineConfig, KeyOutput};
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread::{self, JoinHandle};
use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows_sys::Win32::System::Threading::{
    GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyState, GetKeyboardLayout, SendInput, ToUnicodeEx, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT,
    VK_ADD, VK_DECIMAL, VK_DIVIDE, VK_MULTIPLY, VK_SUBTRACT,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, VK_BACK, VK_CAPITAL, VK_CONTROL, VK_DELETE, VK_DOWN,
    VK_END, VK_ESCAPE, VK_HOME, VK_LEFT, VK_LWIN, VK_MENU, VK_NEXT, VK_NUMPAD0, VK_NUMPAD9,
    VK_OEM_1, VK_OEM_2, VK_OEM_3, VK_OEM_4, VK_OEM_5, VK_OEM_6, VK_OEM_7, VK_OEM_COMMA,
    VK_OEM_MINUS, VK_OEM_PERIOD, VK_OEM_PLUS, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_RSHIFT, VK_RWIN,
    VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetForegroundWindow, GetMessageW, GetWindowThreadProcessId,
    PeekMessageW, PostThreadMessageW,
    SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx, HHOOK, KBDLLHOOKSTRUCT,
    LLKHF_EXTENDED, LLKHF_INJECTED, MSG, PM_NOREMOVE, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_APP, WM_KEYDOWN,
    WM_KEYUP, WM_LBUTTONDOWN, WM_MBUTTONDOWN, WM_RBUTTONDOWN, WM_SYSKEYDOWN, WM_SYSKEYUP,
};

pub const WM_APP_SET_HOOK: u32 = WM_APP + 1;
pub const WM_APP_UPDATE_CONFIG: u32 = WM_APP + 2;
pub const WM_APP_RESET_ENGINE: u32 = WM_APP + 3;
pub const WM_APP_QUIT: u32 = WM_APP + 4;

pub const HOOK_DISABLE: usize = 0;
pub const HOOK_ENABLE: usize = 1;
pub const HOOK_REHOOK: usize = 2;

const EXTRA_INFO_TAG: usize = 0x4C4B_4559; // "LKEY"

static HOOK_STATE: OnceLock<Arc<AppState>> = OnceLock::new();
static QPC_FREQ: OnceLock<i64> = OnceLock::new();
static FLIP_RSHIFT_ENABLED: AtomicBool = AtomicBool::new(true);
static USE_AUTOCOMPLETE_FIX: AtomicBool = AtomicBool::new(true);

thread_local! {
    static ENGINE: RefCell<Engine> = RefCell::new(Engine::new(EngineConfig::default()));
    static KEY_DOWN: RefCell<[bool; 256]> = const { RefCell::new([false; 256]) };
    static RSHIFT_SOLO: RefCell<bool> = const { RefCell::new(false) };
}

pub fn spawn_hook_thread(state: Arc<AppState>) -> JoinHandle<()> {
    let _ = HOOK_STATE.set(state.clone());
    let mut freq: i64 = 0;
    unsafe {
        QueryPerformanceFrequency(&mut freq);
    }
    let _ = QPC_FREQ.set(freq.max(1));

    let (tx, rx) = std::sync::mpsc::channel::<u32>();

    let handle = thread::Builder::new()
        .name("leak-key-hook".to_string())
        .spawn(move || unsafe {
            SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
            let tid = GetCurrentThreadId();
            state.hook_thread_id.store(tid, Ordering::Release);

            // Ensure thread message queue exists before signaling ready.
            let mut msg: MSG = std::mem::zeroed();
            PeekMessageW(&mut msg, 0, 0, 0, PM_NOREMOVE);
            let _ = tx.send(tid);

            sync_engine_config(&state);
            let mut current_hook: HHOOK = 0;
            let mut current_mouse_hook: HHOOK = 0;

            while GetMessageW(&mut msg, 0, 0, 0) > 0 {
                match msg.message {
                    WM_APP_SET_HOOK => {
                        match msg.wParam {
                            HOOK_DISABLE => {
                                if current_hook != 0 {
                                    UnhookWindowsHookEx(current_hook);
                                    current_hook = 0;
                                }
                                if current_mouse_hook != 0 {
                                    UnhookWindowsHookEx(current_mouse_hook);
                                    current_mouse_hook = 0;
                                }
                                state.hook_active.store(false, Ordering::Release);
                                reset_engine_tls();
                            }
                            HOOK_REHOOK => {
                                if current_hook != 0 {
                                    UnhookWindowsHookEx(current_hook);
                                }
                                if current_mouse_hook != 0 {
                                    UnhookWindowsHookEx(current_mouse_hook);
                                }
                                current_hook = SetWindowsHookExW(
                                    WH_KEYBOARD_LL,
                                    Some(low_level_keyboard_proc),
                                    0,
                                    0,
                                );
                                current_mouse_hook = SetWindowsHookExW(
                                    WH_MOUSE_LL,
                                    Some(low_level_mouse_proc),
                                    0,
                                    0,
                                );
                                state
                                    .hook_active
                                    .store(current_hook != 0, Ordering::Release);
                                sync_engine_config(&state);
                                reset_engine_tls();
                            }
                            _ => {
                                // HOOK_ENABLE
                                if current_hook == 0 {
                                    current_hook = SetWindowsHookExW(
                                        WH_KEYBOARD_LL,
                                        Some(low_level_keyboard_proc),
                                        0,
                                        0,
                                    );
                                }
                                if current_mouse_hook == 0 {
                                    current_mouse_hook = SetWindowsHookExW(
                                        WH_MOUSE_LL,
                                        Some(low_level_mouse_proc),
                                        0,
                                        0,
                                    );
                                }
                                state
                                    .hook_active
                                    .store(current_hook != 0, Ordering::Release);
                                sync_engine_config(&state);
                                reset_engine_tls();
                            }
                        }
                    }
                    WM_APP_UPDATE_CONFIG => {
                        sync_engine_config(&state);
                    }
                    WM_APP_RESET_ENGINE => {
                        reset_engine_tls();
                    }
                    WM_APP_QUIT => {
                        if current_hook != 0 {
                            UnhookWindowsHookEx(current_hook);
                            current_hook = 0;
                        }
                        if current_mouse_hook != 0 {
                            UnhookWindowsHookEx(current_mouse_hook);
                            current_mouse_hook = 0;
                        }
                        state.hook_active.store(false, Ordering::Release);
                        break;
                    }
                    _ => {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
            }

            if current_hook != 0 {
                UnhookWindowsHookEx(current_hook);
                state.hook_active.store(false, Ordering::Release);
            }
            if current_mouse_hook != 0 {
                UnhookWindowsHookEx(current_mouse_hook);
            }
        })
        .expect("Failed to spawn hook thread");

    let _ = rx.recv();
    handle
}

pub fn post_hook_command(state: &AppState, msg: u32, wparam: usize) {
    let tid = state.hook_thread_id.load(Ordering::Acquire);
    if tid != 0 {
        unsafe {
            PostThreadMessageW(tid, msg, wparam, 0);
        }
    }
}

fn sync_engine_config(state: &AppState) {
    let (exe, policy) = state.current_policy();
    let eff_policy = if policy == AppPolicy::Off {
        AppPolicy::Bilingual
    } else {
        policy
    };
    if let Ok(cfg) = state.config.read() {
        FLIP_RSHIFT_ENABLED.store(cfg.flip_key_rshift, Ordering::Release);
        let use_fix = cfg.fix_autocomplete && should_use_autocomplete_fix(&exe);
        USE_AUTOCOMPLETE_FIX.store(use_fix, Ordering::Release);
        let eng_cfg = cfg.to_engine_config(eff_policy);
        ENGINE.with(|e| e.borrow_mut().set_config(eng_cfg));
    }
}

/// The fix only matters where the app itself appends a selected suggestion after the caret
/// (browser address bars, Excel cells). Elsewhere the extra insert + delete on every accented key
/// just makes the text jitter, so terminals, Word and chat/note apps skip it.
fn should_use_autocomplete_fix(exe: &str) -> bool {
    !matches!(
        exe,
        "windowsterminal.exe"
            | "cmd.exe"
            | "powershell.exe"
            | "pwsh.exe"
            | "conhost.exe"
            | "wezterm-gui.exe"
            | "alacritty.exe"
            | "mintty.exe"
            | "putty.exe"
            | "winword.exe"
            | "powerpnt.exe"
            | "code.exe"
            | "discord.exe"
            | "notepad.exe"
            | "notion.exe"
            | "obsidian.exe"
            | "slack.exe"
            | "telegram.exe"
            | "zalo.exe"
    )
}

unsafe extern "system" fn low_level_mouse_proc(
    code: i32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if code >= 0
        && matches!(
            wparam as u32,
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN
        )
    {
        RSHIFT_SOLO.with(|r| *r.borrow_mut() = false);
        ENGINE.with(|e| e.borrow_mut().reset_sentence());
    }
    CallNextHookEx(0, code, wparam, lparam)
}

fn reset_engine_tls() {
    ENGINE.with(|e| e.borrow_mut().reset_sentence());
    KEY_DOWN.with(|k| k.borrow_mut().fill(false));
    RSHIFT_SOLO.with(|r| *r.borrow_mut() = false);
}

unsafe extern "system" fn low_level_keyboard_proc(
    code: i32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if code < 0 {
        return CallNextHookEx(0, code, wparam, lparam);
    }

    let mut start_qpc: i64 = 0;
    QueryPerformanceCounter(&mut start_qpc);

    let kb = &*(lparam as *const KBDLLHOOKSTRUCT);

    // Never process injected events or our own tagged events.
    if (kb.flags & LLKHF_INJECTED) != 0 || kb.dwExtraInfo == EXTRA_INFO_TAG {
        return CallNextHookEx(0, code, wparam, lparam);
    }

    let msg = wparam as u32;
    let vk = kb.vkCode;
    let vk_idx = (vk as usize) & 0xFF;

    if msg == WM_KEYUP || msg == WM_SYSKEYUP {
        KEY_DOWN.with(|k| k.borrow_mut()[vk_idx] = false);
        if vk as u16 == VK_RSHIFT {
            let was_solo = RSHIFT_SOLO.with(|r| r.replace(false));
            if was_solo && FLIP_RSHIFT_ENABLED.load(Ordering::Acquire) {
                let output = ENGINE.with(|e| e.borrow_mut().flip_last_word());
                record_elapsed(start_qpc);
                if let KeyOutput::Replace { backspaces, text } = output {
                    send_replacement(backspaces, &text, None);
                }
            }
        }
        return CallNextHookEx(0, code, wparam, lparam);
    }

    if msg != WM_KEYDOWN && msg != WM_SYSKEYDOWN {
        return CallNextHookEx(0, code, wparam, lparam);
    }

    let is_repeat = KEY_DOWN.with(|k| {
        let mut arr = k.borrow_mut();
        let was = arr[vk_idx];
        arr[vk_idx] = true;
        was
    });

    // If Ctrl / Alt / Win is held, treat as shortcut: reset buffer and pass through.
    let ctrl = GetAsyncKeyState(VK_CONTROL as i32) < 0;
    let alt = GetAsyncKeyState(VK_MENU as i32) < 0;
    let win = GetAsyncKeyState(VK_LWIN as i32) < 0 || GetAsyncKeyState(VK_RWIN as i32) < 0;
    if ctrl || alt || win {
        RSHIFT_SOLO.with(|r| *r.borrow_mut() = false);
        ENGINE.with(|e| e.borrow_mut().reset_sentence());
        return CallNextHookEx(0, code, wparam, lparam);
    }

    let vk_u16 = vk as u16;
    if vk_u16 == VK_RSHIFT {
        RSHIFT_SOLO.with(|r| *r.borrow_mut() = !is_repeat);
        return CallNextHookEx(0, code, wparam, lparam);
    }
    RSHIFT_SOLO.with(|r| *r.borrow_mut() = false);

    // Backspace sync
    if vk_u16 == VK_BACK {
        ENGINE.with(|e| e.borrow_mut().handle_backspace());
        record_elapsed(start_qpc);
        return CallNextHookEx(0, code, wparam, lparam);
    }

    // Enter / Tab submit or leave the field: finish the last word first (`of` must not be sent as
    // `ò`), then replay the key so it arrives after the correction.
    if matches!(vk_u16, VK_RETURN | VK_TAB) && !is_repeat {
        let output = ENGINE.with(|e| e.borrow_mut().commit_before_control_key());
        record_elapsed(start_qpc);
        if let KeyOutput::Replace { backspaces, text } = output {
            let extended = (kb.flags & LLKHF_EXTENDED) != 0;
            send_replacement(backspaces, &text, Some((vk_u16, kb.scanCode as u16, extended)));
            return 1;
        }
        return CallNextHookEx(0, code, wparam, lparam);
    }

    // Navigation / sentence boundary keys
    if matches!(
        vk_u16,
        VK_RETURN
            | VK_ESCAPE
            | VK_TAB
            | VK_DELETE
            | VK_LEFT
            | VK_RIGHT
            | VK_UP
            | VK_DOWN
            | VK_HOME
            | VK_END
            | VK_PRIOR
            | VK_NEXT
    ) {
        ENGINE.with(|e| e.borrow_mut().reset_sentence());
        record_elapsed(start_qpc);
        return CallNextHookEx(0, code, wparam, lparam);
    }

    // Held-key auto-repeat for letters/space -> reset syllable and pass through.
    if is_repeat {
        ENGINE.with(|e| e.borrow_mut().interrupt_word());
        record_elapsed(start_qpc);
        return CallNextHookEx(0, code, wparam, lparam);
    }

    let shift = GetAsyncKeyState(VK_SHIFT as i32) < 0;
    let caps = (GetKeyState(VK_CAPITAL as i32) & 1) != 0;

    let Some(ch) = translate_key(vk_u16, kb.scanCode, shift, caps) else {
        // Non-character key (Shift, CapsLock, F1-F12, etc.): ignore modifier keys themselves.
        if !is_modifier_vk(vk_u16) {
            ENGINE.with(|e| e.borrow_mut().interrupt_word());
        }
        record_elapsed(start_qpc);
        return CallNextHookEx(0, code, wparam, lparam);
    };

    let output = ENGINE.with(|e| e.borrow_mut().process_char(ch));
    record_elapsed(start_qpc);

    match output {
        KeyOutput::PassThrough => CallNextHookEx(0, code, wparam, lparam),
        KeyOutput::Replace { backspaces, text } => {
            send_replacement(backspaces, &text, None);
            1 // Swallow original keystroke
        }
    }
}

fn record_elapsed(start_qpc: i64) {
    if let (Some(state), Some(&freq)) = (HOOK_STATE.get(), QPC_FREQ.get()) {
        let mut end_qpc: i64 = 0;
        unsafe {
            QueryPerformanceCounter(&mut end_qpc);
        }
        let delta = (end_qpc - start_qpc).max(0) as u64;
        let ns = (delta.saturating_mul(1_000_000_000)) / (freq as u64);
        state.record_latency_ns(ns);
    }
}

/// Deletes `backspaces` characters, types `text`, then optionally replays a control key given as
/// `(virtual key, scan code, extended)`.
unsafe fn send_replacement(backspaces: usize, text: &str, then_key: Option<(u16, u16, bool)>) {
    let use_autocomplete_fix =
        backspaces > 0 && USE_AUTOCOMPLETE_FIX.load(Ordering::Acquire);
    let extra_empty = usize::from(use_autocomplete_fix);
    let total_bs = backspaces + extra_empty;
    let utf16_len = text.encode_utf16().count();
    let mut inputs: Vec<INPUT> = Vec::with_capacity((extra_empty + total_bs + utf16_len) * 2);

    if use_autocomplete_fix {
        // Insert U+202F and erase it immediately to clear browser/search-bar inline autocomplete selection.
        inputs.push(make_unicode_input(0x202F, false));
        inputs.push(make_unicode_input(0x202F, true));
    }

    for _ in 0..total_bs {
        inputs.push(make_vk_input(VK_BACK, false));
        inputs.push(make_vk_input(VK_BACK, true));
    }

    for unit in text.encode_utf16() {
        inputs.push(make_unicode_input(unit, false));
        inputs.push(make_unicode_input(unit, true));
    }

    if let Some((vk, scan, extended)) = then_key {
        for key_up in [false, true] {
            let mut input = make_vk_input(vk, key_up);
            input.Anonymous.ki.wScan = scan;
            if extended {
                input.Anonymous.ki.dwFlags |= KEYEVENTF_EXTENDEDKEY;
            }
            inputs.push(input);
        }
    }

    if !inputs.is_empty() {
        SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            std::mem::size_of::<INPUT>() as i32,
        );
    }
}

const fn make_vk_input(vk: u16, key_up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: if key_up { KEYEVENTF_KEYUP } else { 0 },
                time: 0,
                dwExtraInfo: EXTRA_INFO_TAG,
            },
        },
    }
}

const fn make_unicode_input(unit: u16, key_up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: 0,
                wScan: unit,
                dwFlags: if key_up {
                    KEYEVENTF_UNICODE | KEYEVENTF_KEYUP
                } else {
                    KEYEVENTF_UNICODE
                },
                time: 0,
                dwExtraInfo: EXTRA_INFO_TAG,
            },
        },
    }
}

fn is_modifier_vk(vk: u16) -> bool {
    matches!(vk, 0x10..=0x14 | 0xA0..=0xA5 | 0x5B | 0x5C)
}

const LANG_EN_US: usize = 0x0409;

/// Maps a key press to the ASCII character it produces. The US layout (the common case) uses a
/// static table; any other layout is asked from Windows, so `Shift+2`, `;`, `-` etc. come out as
/// what the user actually sees on screen. Non-ASCII results (accented keys) are not typed through
/// the engine, and dead keys are left untouched (flag 0x4 keeps the keyboard state unchanged).
unsafe fn translate_key(vk: u16, scan: u32, shift: bool, caps: bool) -> Option<char> {
    let fixed_position = vk == VK_SPACE || (VK_NUMPAD0..=VK_NUMPAD9).contains(&vk);
    let fg = GetForegroundWindow();
    let thread = if fg != 0 {
        GetWindowThreadProcessId(fg, std::ptr::null_mut())
    } else {
        0
    };
    let layout = GetKeyboardLayout(thread);
    if fixed_position || layout == 0 || (layout as usize & 0xFFFF) == LANG_EN_US {
        return vk_to_ascii(vk, shift, caps);
    }

    let mut state = [0u8; 256];
    if shift {
        state[VK_SHIFT as usize] = 0x80;
    }
    if caps {
        state[VK_CAPITAL as usize] = 0x01;
    }
    let mut buf = [0u16; 4];
    let n = ToUnicodeEx(
        vk as u32,
        scan,
        state.as_ptr(),
        buf.as_mut_ptr(),
        buf.len() as i32,
        0x4,
        layout,
    );
    if n == 1 && buf[0] < 0x80 {
        char::from_u32(buf[0] as u32)
    } else {
        None
    }
}

fn vk_to_ascii(vk: u16, shift: bool, caps: bool) -> Option<char> {
    // Letters A..Z
    if (0x41..=0x5A).contains(&vk) {
        let upper = shift ^ caps;
        let base = (vk as u8) as char;
        return Some(if upper { base } else { base.to_ascii_lowercase() });
    }

    // Top-row digits 0..9
    if (0x30..=0x39).contains(&vk) {
        let d = (vk - 0x30) as usize;
        if shift {
            const SHIFTED: [char; 10] = [')', '!', '@', '#', '$', '%', '^', '&', '*', '('];
            return Some(SHIFTED[d]);
        } else {
            return Some((b'0' + d as u8) as char);
        }
    }

    // Numpad digits
    if vk >= VK_NUMPAD0 && vk <= VK_NUMPAD9 {
        return Some((b'0' + (vk - VK_NUMPAD0) as u8) as char);
    }

    if vk == VK_SPACE {
        return Some(' ');
    }

    // Numpad * + - . /
    if let Some(ch) = match vk {
        VK_MULTIPLY => Some('*'),
        VK_ADD => Some('+'),
        VK_SUBTRACT => Some('-'),
        VK_DECIMAL => Some('.'),
        VK_DIVIDE => Some('/'),
        _ => None,
    } {
        return Some(ch);
    }

    let ch = match vk {
        VK_OEM_1 => {
            if shift { ':' } else { ';' }
        }
        VK_OEM_PLUS => {
            if shift { '+' } else { '=' }
        }
        VK_OEM_COMMA => {
            if shift { '<' } else { ',' }
        }
        VK_OEM_MINUS => {
            if shift { '_' } else { '-' }
        }
        VK_OEM_PERIOD => {
            if shift { '>' } else { '.' }
        }
        VK_OEM_2 => {
            if shift { '?' } else { '/' }
        }
        VK_OEM_3 => {
            if shift { '~' } else { '`' }
        }
        VK_OEM_4 => {
            if shift { '{' } else { '[' }
        }
        VK_OEM_5 => {
            if shift { '|' } else { '\\' }
        }
        VK_OEM_6 => {
            if shift { '}' } else { ']' }
        }
        VK_OEM_7 => {
            if shift { '"' } else { '\'' }
        }
        _ => return None,
    };
    Some(ch)
}

use crate::hook::{post_hook_command, HOOK_DISABLE, HOOK_ENABLE, HOOK_REHOOK, WM_APP_SET_HOOK};
use crate::native_ui::notify_ui_refresh;
use crate::state::AppState;
use crate::tray::WM_APP_TRAY_REFRESH;
use std::path::Path;
use std::sync::atomic::{AtomicIsize, AtomicU8, Ordering};
use std::sync::{Arc, OnceLock};
use windows_sys::Win32::Foundation::{CloseHandle, HWND};
use windows_sys::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetAncestor, GetClassNameW, GetForegroundWindow, GetWindowThreadProcessId, PostMessageW,
    EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MINIMIZEEND, EVENT_SYSTEM_SWITCHEND, GA_ROOT,
    WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS,
};

static FG_STATE: OnceLock<Arc<AppState>> = OnceLock::new();
static LAST_FG_HWND: AtomicIsize = AtomicIsize::new(0);
static POST_DISPLAY_REHOOK_TICKS: AtomicU8 = AtomicU8::new(0);

pub struct ForegroundTracker {
    hooks: Vec<HWINEVENTHOOK>,
}

pub fn install_foreground_tracker(state: Arc<AppState>) -> ForegroundTracker {
    let _ = FG_STATE.set(state.clone());

    // Sync with initial foreground window immediately on startup.
    let fg = unsafe { GetForegroundWindow() };
    if fg != 0 {
        handle_foreground_change(&state, fg, false);
    }

    let mut hooks = Vec::with_capacity(2);
    unsafe {
        let fg_hook = SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            0,
            Some(win_event_proc),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        );
        if fg_hook != 0 {
            hooks.push(fg_hook);
        }

        let switch_hook = SetWinEventHook(
            EVENT_SYSTEM_SWITCHEND,
            EVENT_SYSTEM_MINIMIZEEND,
            0,
            Some(win_event_proc),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        );
        if switch_hook != 0 {
            hooks.push(switch_hook);
        }
    }
    ForegroundTracker { hooks }
}

pub fn uninstall_foreground_tracker(tracker: ForegroundTracker) {
    for hook in tracker.hooks {
        if hook != 0 {
            unsafe {
                UnhookWinEvent(hook);
            }
        }
    }
}

pub fn refresh_policy_for_current(state: &AppState) {
    refresh_policy_for_current_ex(state, false);
}

fn refresh_policy_for_current_ex(state: &AppState, rehook: bool) {
    let (_, policy) = state.current_policy();
    let ui_focused = state.ui_window_focused.load(Ordering::Acquire);
    let enable = policy.is_active() && !ui_focused;
    let cmd = if !enable {
        HOOK_DISABLE
    } else if rehook {
        HOOK_REHOOK
    } else {
        HOOK_ENABLE
    };
    post_hook_command(state, WM_APP_SET_HOOK, cmd);
    notify_tray_refresh(state);
    notify_ui_refresh(state);
}

pub fn poll_foreground_window(state: &AppState) {
    let fg = unsafe { GetForegroundWindow() };
    if fg == 0 {
        return;
    }
    let remaining = POST_DISPLAY_REHOOK_TICKS.load(Ordering::Acquire);
    if remaining == 0 && fg == LAST_FG_HWND.load(Ordering::Acquire) {
        return;
    }
    let force_rehook = if remaining > 0 {
        POST_DISPLAY_REHOOK_TICKS.store(remaining - 1, Ordering::Release);
        true
    } else {
        false
    };
    handle_foreground_change(state, fg, force_rehook);
}

pub fn on_display_change(state: &AppState) {
    LAST_FG_HWND.store(0, Ordering::Release);
    POST_DISPLAY_REHOOK_TICKS.store(4, Ordering::Release);
    poll_foreground_window(state);
}

fn notify_tray_refresh(state: &AppState) {
    if let Ok(hwnd_guard) = state.tray_hwnd.read() {
        let hwnd = *hwnd_guard;
        if hwnd != 0 {
            unsafe {
                PostMessageW(hwnd, WM_APP_TRAY_REFRESH, 0, 0);
            }
        }
    }
}

unsafe extern "system" fn win_event_proc(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    _id_object: i32,
    _id_child: i32,
    _event_thread: u32,
    _event_time: u32,
) {
    let Some(state) = FG_STATE.get() else {
        return;
    };
    let target = if event == EVENT_SYSTEM_FOREGROUND {
        hwnd
    } else {
        GetForegroundWindow()
    };
    if target == 0 {
        return;
    }
    let force_rehook = event == EVENT_SYSTEM_SWITCHEND || event == EVENT_SYSTEM_MINIMIZEEND;
    handle_foreground_change(state, target, force_rehook);
}

fn is_transient_overlay_window(hwnd: HWND) -> bool {
    if hwnd == 0 {
        return false;
    }
    let mut buf = [0u16; 128];
    let len = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    if len <= 0 {
        return false;
    }
    let class_name = String::from_utf16_lossy(&buf[..len as usize]);
    matches!(
        class_name.as_str(),
        "MultitaskingViewFrame"
            | "TaskSwitcherWnd"
            | "TaskSwitcherOverlayWnd"
            | "ForegroundStaging"
    )
}

fn handle_foreground_change(state: &AppState, hwnd: HWND, force_rehook: bool) {
    let root = unsafe {
        let ancestor = GetAncestor(hwnd, GA_ROOT);
        if ancestor != 0 {
            ancestor
        } else {
            hwnd
        }
    };
    if is_transient_overlay_window(root) || is_transient_overlay_window(hwnd) {
        return;
    }

    let Some(exe) = query_foreground_exe(root).or_else(|| query_foreground_exe(hwnd)) else {
        return;
    };

    // Ignore our own tray/settings window so control panel and menu clicks always act on the user's app.
    if exe == "leak-key.exe" {
        return;
    }

    LAST_FG_HWND.store(root, Ordering::Release);

    let exe_changed = if let Ok(mut cur) = state.current_exe.write() {
        let changed = *cur != exe;
        *cur = exe.clone();
        changed
    } else {
        false
    };
    state.record_recent_app(&exe);
    refresh_policy_for_current_ex(state, exe_changed || force_rehook);
}

pub fn query_foreground_exe(hwnd: HWND) -> Option<String> {
    unsafe {
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 {
            return None;
        }
        let proc_handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if proc_handle == 0 {
            return None;
        }

        let mut buf = [0u16; 512];
        let mut size = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(proc_handle, 0, buf.as_mut_ptr(), &mut size);
        CloseHandle(proc_handle);

        if ok == 0 || size == 0 {
            return None;
        }

        let full_path = String::from_utf16_lossy(&buf[..size as usize]);
        Path::new(&full_path)
            .file_name()
            .and_then(|s| s.to_str())
            .map(|s| s.to_ascii_lowercase())
    }
}

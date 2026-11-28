pub mod draw;
pub mod layout;
pub mod theme;

use crate::foreground::refresh_policy_for_current;
use crate::hook::{post_hook_command, WM_APP_UPDATE_CONFIG};
use crate::native_ui::draw::{paint_frame, RenderSurface};
use crate::native_ui::layout::{
    compute_layout, hit_test, FocusField, HitId, UiModel, UiSnapshot, WINDOW_H, WINDOW_W,
};
use crate::startup::{is_startup_enabled, set_startup_enabled};
use crate::state::AppState;
use config::AppPolicy;
use engine_core::{Engine, KeyOutput};
use std::sync::atomic::Ordering;
use std::sync::{Arc, OnceLock};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, GetDC, InvalidateRect, ReleaseDC, PAINTSTRUCT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_BACK, VK_ESCAPE, VK_RETURN,
};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetWindowLongPtrW, KillTimer,
    LoadCursorW, LoadIconW, PostMessageW, RegisterClassW, SetCursor, SetForegroundWindow, SetTimer,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, SystemParametersInfoW, GWLP_USERDATA, IDC_ARROW,
    IDC_HAND, IDC_IBEAM, SPI_GETWORKAREA, SWP_NOACTIVATE, SWP_NOZORDER, SW_RESTORE, SW_SHOW,
    SW_SHOWNORMAL, WA_INACTIVE, WM_ACTIVATE, WM_APP, WM_CHAR, WM_CLOSE, WM_DESTROY, WM_DPICHANGED,
    WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL,
    WM_PAINT, WM_SETCURSOR, WM_TIMER, WNDCLASSW, WS_CAPTION, WS_MINIMIZEBOX, WS_OVERLAPPED,
    WS_SYSMENU,
};

const WM_APP_UI_SYNC: u32 = WM_APP + 30;
const WM_MOUSELEAVE: u32 = 0x02A3;
const TIMER_ANIM: usize = 1;
const TIMER_CARET: usize = 2;

static CLASS_REGISTERED: OnceLock<()> = OnceLock::new();

struct WindowContext {
    state: Arc<AppState>,
    model: UiModel,
    surface: Option<RenderSurface>,
    dpi: u32,
    tracking_leave: bool,
    anim_timer_on: bool,
    caret_timer_on: bool,
}

impl WindowContext {
    fn snapshot(&self) -> UiSnapshot {
        let (current_exe, policy) = self.state.current_policy();
        let cfg = self
            .state
            .config
            .read()
            .map(|c| c.clone())
            .unwrap_or_default();
        let apps_list = if cfg.default_policy == AppPolicy::Off {
            cfg.auto_apps.clone()
        } else {
            cfg.excluded_apps.clone()
        };
        let recent_candidates = self
            .state
            .recent_apps
            .read()
            .map(|list| {
                list.iter()
                    .filter(|r| !apps_list.contains(r))
                    .take(5)
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        let (latency_count, latency_mean_us, _) = self.state.latency_stats();

        UiSnapshot {
            current_exe,
            current_active: policy.is_active(),
            hook_active: self.state.hook_active.load(Ordering::Acquire),
            default_policy: cfg.default_policy,
            input_method: cfg.input_method,
            tone_rule: cfg.tone_rule,
            bilingual_auto_restore: cfg.bilingual_auto_restore,
            auto_restore_st_words: cfg.auto_restore_st_words,
            flip_key_rshift: cfg.flip_key_rshift,
            startup_enabled: is_startup_enabled(),
            always_vietnamese: cfg.always_vietnamese,
            always_english: cfg.always_english,
            apps_list,
            recent_candidates,
            latency_count,
            latency_mean_us,
        }
    }

    fn sync_from_state(&mut self, immediate: bool) {
        let snap = self.snapshot();
        self.model
            .anim
            .sync_targets(&snap, self.model.lex_is_en, immediate);
    }

    fn ensure_anim_timer(&mut self, hwnd: HWND) {
        if !self.anim_timer_on {
            unsafe {
                SetTimer(hwnd, TIMER_ANIM, 16, None);
            }
            self.anim_timer_on = true;
        }
    }

    fn stop_anim_timer(&mut self, hwnd: HWND) {
        if self.anim_timer_on {
            unsafe {
                KillTimer(hwnd, TIMER_ANIM);
            }
            self.anim_timer_on = false;
        }
    }

    fn sync_caret_timer(&mut self, hwnd: HWND) {
        let wants = self.model.focused != FocusField::None;
        if wants && !self.caret_timer_on {
            self.model.caret_visible = true;
            unsafe {
                SetTimer(hwnd, TIMER_CARET, 530, None);
            }
            self.caret_timer_on = true;
        } else if !wants && self.caret_timer_on {
            self.model.caret_visible = false;
            unsafe {
                KillTimer(hwnd, TIMER_CARET);
            }
            self.caret_timer_on = false;
        }
    }
}

pub fn open_or_focus_window(state: Arc<AppState>) {
    if let Ok(guard) = state.ui_hwnd.read() {
        let existing = *guard;
        if existing != 0 {
            unsafe {
                ShowWindow(existing, SW_RESTORE);
                SetForegroundWindow(existing);
            }
            return;
        }
    }

    unsafe {
        let hinstance = GetModuleHandleW(std::ptr::null());
        let class_name = wide_z("LeakKeyNativeWindow");
        CLASS_REGISTERED.get_or_init(|| {
            let embedded_icon = LoadIconW(hinstance, 1 as *const u16);
            let wc = WNDCLASSW {
                style: 0,
                lpfnWndProc: Some(wnd_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinstance,
                hIcon: embedded_icon,
                hCursor: LoadCursorW(0, IDC_ARROW),
                hbrBackground: 0,
                lpszMenuName: std::ptr::null(),
                lpszClassName: class_name.as_ptr(),
            };
            RegisterClassW(&wc);
        });

        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let dpi = 96u32;
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: WINDOW_W as i32,
            bottom: WINDOW_H as i32,
        };
        AdjustWindowRectExForDpi(&mut rect, style, 0, 0, dpi);
        let win_w = rect.right - rect.left;
        let win_h = rect.bottom - rect.top;

        let mut wa: RECT = std::mem::zeroed();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut wa as *mut RECT as *mut _, 0);
        let x = (wa.right - win_w - 16).max(wa.left);
        let y = (wa.bottom - win_h - 16).max(wa.top);

        let dark_mode = state
            .config
            .read()
            .ok()
            .and_then(|c| c.ui_dark_mode)
            .unwrap_or(false);

        let mut ctx = Box::new(WindowContext {
            state: state.clone(),
            model: UiModel::new(dark_mode),
            surface: None,
            dpi,
            tracking_leave: false,
            anim_timer_on: false,
            caret_timer_on: false,
        });
        ctx.sync_from_state(true);

        let ctx_ptr = Box::into_raw(ctx);
        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            wide_z("leak-key").as_ptr(),
            style,
            x,
            y,
            win_w,
            win_h,
            0,
            0,
            hinstance,
            ctx_ptr as *const _,
        );

        if hwnd == 0 {
            let _ = Box::from_raw(ctx_ptr);
            return;
        }

        // Re-adjust for actual monitor DPI where window landed
        let actual_dpi = GetDpiForWindow(hwnd).max(96);
        let ctx_ref = &mut *(GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut WindowContext);
        ctx_ref.dpi = actual_dpi;
        if actual_dpi != 96 {
            let scale = (actual_dpi as f32) / 96.0;
            let mut r = RECT {
                left: 0,
                top: 0,
                right: (WINDOW_W * scale).round() as i32,
                bottom: (WINDOW_H * scale).round() as i32,
            };
            AdjustWindowRectExForDpi(&mut r, style, 0, 0, actual_dpi);
            let rw = r.right - r.left;
            let rh = r.bottom - r.top;
            let nx = (wa.right - rw - 16).max(wa.left);
            let ny = (wa.bottom - rh - 16).max(wa.top);
            SetWindowPos(hwnd, 0, nx, ny, rw, rh, SWP_NOZORDER | SWP_NOACTIVATE);
        }

        apply_dwm_attrs(hwnd, dark_mode);
        if let Ok(mut guard) = state.ui_hwnd.write() {
            *guard = hwnd;
        }

        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);
    }
}

pub fn notify_ui_refresh(state: &AppState) {
    if let Ok(guard) = state.ui_hwnd.read() {
        let hwnd = *guard;
        if hwnd != 0 {
            unsafe {
                PostMessageW(hwnd, WM_APP_UI_SYNC, 0, 0);
            }
        }
    }
}

pub fn close_window_if_open(state: &AppState) {
    if let Ok(guard) = state.ui_hwnd.read() {
        let hwnd = *guard;
        if hwnd != 0 {
            unsafe {
                DestroyWindow(hwnd);
            }
        }
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == windows_sys::Win32::UI::WindowsAndMessaging::WM_NCCREATE {
        let cs = &*(lparam as *const windows_sys::Win32::UI::WindowsAndMessaging::CREATESTRUCTW);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
        return 1;
    }

    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut WindowContext;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let ctx = &mut *ptr;

    match msg {
        WM_ERASEBKGND => 1,
        WM_ACTIVATE => {
            let active = (wparam & 0xFFFF) as u32 != WA_INACTIVE;
            ctx.state.ui_window_focused.store(active, Ordering::Release);
            refresh_policy_for_current(&ctx.state);
            0
        }
        WM_APP_UI_SYNC => {
            ctx.sync_from_state(false);
            ctx.ensure_anim_timer(hwnd);
            InvalidateRect(hwnd, std::ptr::null(), 0);
            0
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut client: RECT = std::mem::zeroed();
            GetClientRect(hwnd, &mut client);
            let phys_w = (client.right - client.left).max(1) as u32;
            let phys_h = (client.bottom - client.top).max(1) as u32;
            let dpi = GetDpiForWindow(hwnd).max(96);
            ctx.dpi = dpi;
            let scale = (dpi as f32) / 96.0;
            ctx.model.view_w = (phys_w as f32) / scale;
            ctx.model.view_h = (phys_h as f32) / scale;

            if ctx.surface.is_none() {
                ctx.surface = RenderSurface::new(hdc, phys_w, phys_h, dpi);
            } else if let Some(surf) = ctx.surface.as_mut() {
                surf.ensure_size(hdc, phys_w, phys_h, dpi);
            }

            let snap = ctx.snapshot();
            if let Some(surf) = ctx.surface.as_mut() {
                let layout = paint_frame(surf, hdc, &ctx.model, &snap, dpi);
                ctx.model.scroll_y = ctx.model.scroll_y.clamp(0.0, layout.max_scroll);
            }
            EndPaint(hwnd, &ps);
            0
        }
        WM_MOUSEMOVE => {
            if !ctx.tracking_leave {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                TrackMouseEvent(&mut tme);
                ctx.tracking_leave = true;
            }
            let (px, py) = client_coords(lparam, ctx.dpi);
            let snap = ctx.snapshot();
            let layout = compute_layout(&ctx.model, &snap);
            let next_hov = hit_test(&layout, px, py);
            if next_hov != ctx.model.hovered {
                ctx.model.hovered = next_hov;
                InvalidateRect(hwnd, std::ptr::null(), 0);
            }
            0
        }
        WM_MOUSELEAVE => {
            ctx.tracking_leave = false;
            if ctx.model.hovered.is_some() || ctx.model.pressed.is_some() {
                ctx.model.hovered = None;
                ctx.model.pressed = None;
                InvalidateRect(hwnd, std::ptr::null(), 0);
            }
            0
        }
        WM_SETCURSOR => {
            if (lparam & 0xFFFF) == 1 {
                let cursor_id = match ctx.model.hovered {
                    Some(h) if h.is_text_input() => IDC_IBEAM,
                    Some(h) if h.is_interactive_hand() => IDC_HAND,
                    _ => IDC_ARROW,
                };
                SetCursor(LoadCursorW(0, cursor_id));
                return 1;
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_LBUTTONDOWN => {
            let (px, py) = client_coords(lparam, ctx.dpi);
            let snap = ctx.snapshot();
            let layout = compute_layout(&ctx.model, &snap);
            ctx.model.pressed = hit_test(&layout, px, py);
            InvalidateRect(hwnd, std::ptr::null(), 0);
            0
        }
        WM_LBUTTONUP => {
            let (px, py) = client_coords(lparam, ctx.dpi);
            let snap = ctx.snapshot();
            let layout = compute_layout(&ctx.model, &snap);
            let target = hit_test(&layout, px, py);
            let was_pressed = ctx.model.pressed.take();
            if target.is_some() && target == was_pressed {
                handle_click(hwnd, ctx, target.unwrap(), &snap);
            }
            InvalidateRect(hwnd, std::ptr::null(), 0);
            0
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam >> 16) as i16) as f32 / 120.0;
            let snap = ctx.snapshot();
            let layout = compute_layout(&ctx.model, &snap);
            if layout.max_scroll > 0.0 {
                ctx.model.scroll_y = (ctx.model.scroll_y - delta * 36.0).clamp(0.0, layout.max_scroll);
                InvalidateRect(hwnd, std::ptr::null(), 0);
            }
            0
        }
        WM_KEYDOWN => {
            let vk = wparam as u16;
            if vk == VK_ESCAPE {
                if ctx.model.add_modal_open {
                    ctx.model.add_modal_open = false;
                    ctx.model.focused = FocusField::None;
                    ctx.sync_caret_timer(hwnd);
                    InvalidateRect(hwnd, std::ptr::null(), 0);
                } else if ctx.model.focused != FocusField::None {
                    ctx.model.focused = FocusField::None;
                    ctx.sync_caret_timer(hwnd);
                    InvalidateRect(hwnd, std::ptr::null(), 0);
                }
                return 0;
            }
            if vk == VK_RETURN {
                match ctx.model.focused {
                    FocusField::AddApp => submit_add_app(hwnd, ctx),
                    FocusField::LexWord => submit_lex_word(hwnd, ctx),
                    _ => {}
                }
                return 0;
            }
            if vk == VK_BACK {
                handle_backspace_in_focus(ctx);
                InvalidateRect(hwnd, std::ptr::null(), 0);
                return 0;
            }
            0
        }
        WM_CHAR => {
            let ch = std::char::from_u32(wparam as u32);
            if let Some(c) = ch {
                if !c.is_control() {
                    handle_char_in_focus(ctx, c);
                    InvalidateRect(hwnd, std::ptr::null(), 0);
                }
            }
            0
        }
        WM_TIMER => {
            match wparam {
                TIMER_ANIM => {
                    let keep_going = ctx.model.anim.step(0.016);
                    if !keep_going {
                        ctx.stop_anim_timer(hwnd);
                    }
                    InvalidateRect(hwnd, std::ptr::null(), 0);
                }
                TIMER_CARET => {
                    ctx.model.caret_visible = !ctx.model.caret_visible;
                    InvalidateRect(hwnd, std::ptr::null(), 0);
                }
                _ => {}
            }
            0
        }
        WM_DPICHANGED => {
            let new_dpi = (wparam & 0xFFFF) as u32;
            ctx.dpi = new_dpi.max(96);
            let suggested = &*(lparam as *const RECT);
            SetWindowPos(
                hwnd,
                0,
                suggested.left,
                suggested.top,
                suggested.right - suggested.left,
                suggested.bottom - suggested.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            let hdc = GetDC(hwnd);
            if let Some(surf) = ctx.surface.as_mut() {
                surf.fonts = crate::native_ui::draw::FontSet::new(ctx.dpi);
            }
            ReleaseDC(hwnd, hdc);
            InvalidateRect(hwnd, std::ptr::null(), 0);
            0
        }
        WM_CLOSE => {
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => {
            ctx.stop_anim_timer(hwnd);
            if ctx.caret_timer_on {
                KillTimer(hwnd, TIMER_CARET);
            }
            if let Ok(mut guard) = ctx.state.ui_hwnd.write() {
                *guard = 0;
            }
            ctx.state.ui_window_focused.store(false, Ordering::Release);
            refresh_policy_for_current(&ctx.state);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            drop(Box::from_raw(ptr));
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn client_coords(lparam: LPARAM, dpi: u32) -> (f32, f32) {
    let scale = (dpi as f32) / 96.0;
    let x = ((lparam & 0xFFFF) as i16) as f32 / scale;
    let y = (((lparam >> 16) & 0xFFFF) as i16) as f32 / scale;
    (x, y)
}

fn handle_click(hwnd: HWND, ctx: &mut WindowContext, hit: HitId, snap: &UiSnapshot) {
    if !hit.is_text_input() && ctx.model.focused != FocusField::None {
        ctx.model.focused = FocusField::None;
        ctx.sync_caret_timer(hwnd);
    }

    match hit {
        HitId::TopBarBg => {}
        HitId::ThemeBtn => {
            ctx.model.dark_mode = !ctx.model.dark_mode;
            apply_dwm_attrs(hwnd, ctx.model.dark_mode);
            if let Ok(mut cfg) = ctx.state.config.write() {
                cfg.ui_dark_mode = Some(ctx.model.dark_mode);
                let _ = ctx.state.save_config(&cfg);
            }
        }
        HitId::ReloadBtn => {
            if let Ok(new_cfg) = ctx.state.load_config() {
                if let Ok(mut guard) = ctx.state.config.write() {
                    *guard = new_cfg;
                }
                if let Ok(mut map) = ctx.state.session_overrides.write() {
                    map.clear();
                }
                post_hook_command(&ctx.state, WM_APP_UPDATE_CONFIG, 0);
                refresh_policy_for_current(&ctx.state);
                ctx.sync_from_state(false);
                ctx.model.anim.show_toast("Đã tải lại config.toml");
                ctx.ensure_anim_timer(hwnd);
            }
        }
        HitId::SessionSwitch => {
            if !snap.current_exe.is_empty() {
                let next = if snap.current_active {
                    AppPolicy::Off
                } else {
                    AppPolicy::Bilingual
                };
                if let Ok(mut map) = ctx.state.session_overrides.write() {
                    map.insert(snap.current_exe.clone(), next);
                }
                refresh_policy_for_current(&ctx.state);
                ctx.sync_from_state(false);
                ctx.ensure_anim_timer(hwnd);
            }
        }
        HitId::PinAppBtn => {
            if !snap.current_exe.is_empty() {
                toggle_app_persist(hwnd, ctx, &snap.current_exe);
            }
        }
        HitId::MethodSeg(method) => {
            if let Ok(mut cfg) = ctx.state.config.write() {
                cfg.input_method = method;
                let _ = ctx.state.save_config(&cfg);
            }
            post_hook_command(&ctx.state, WM_APP_UPDATE_CONFIG, 0);
            ctx.sync_from_state(false);
            update_sandbox_output(ctx);
            ctx.ensure_anim_timer(hwnd);
        }
        HitId::ToneSeg(rule) => {
            if let Ok(mut cfg) = ctx.state.config.write() {
                cfg.tone_rule = rule;
                let _ = ctx.state.save_config(&cfg);
            }
            post_hook_command(&ctx.state, WM_APP_UPDATE_CONFIG, 0);
            ctx.sync_from_state(false);
            update_sandbox_output(ctx);
            ctx.ensure_anim_timer(hwnd);
        }
        HitId::BilingualSwitch => {
            if let Ok(mut cfg) = ctx.state.config.write() {
                cfg.bilingual_auto_restore = !cfg.bilingual_auto_restore;
                let _ = ctx.state.save_config(&cfg);
            }
            post_hook_command(&ctx.state, WM_APP_UPDATE_CONFIG, 0);
            ctx.sync_from_state(false);
            update_sandbox_output(ctx);
            ctx.ensure_anim_timer(hwnd);
        }
        HitId::StWordsSwitch => {
            if let Ok(mut cfg) = ctx.state.config.write() {
                cfg.auto_restore_st_words = !cfg.auto_restore_st_words;
                let _ = ctx.state.save_config(&cfg);
            }
            post_hook_command(&ctx.state, WM_APP_UPDATE_CONFIG, 0);
            ctx.sync_from_state(false);
            update_sandbox_output(ctx);
            ctx.ensure_anim_timer(hwnd);
        }
        HitId::RShiftSwitch => {
            if let Ok(mut cfg) = ctx.state.config.write() {
                cfg.flip_key_rshift = !cfg.flip_key_rshift;
                let _ = ctx.state.save_config(&cfg);
            }
            post_hook_command(&ctx.state, WM_APP_UPDATE_CONFIG, 0);
            ctx.sync_from_state(false);
            ctx.ensure_anim_timer(hwnd);
        }
        HitId::DefaultOffSwitch => {
            if let Ok(mut cfg) = ctx.state.config.write() {
                cfg.default_policy = if cfg.default_policy == AppPolicy::Off {
                    AppPolicy::Bilingual
                } else {
                    AppPolicy::Off
                };
                let _ = ctx.state.save_config(&cfg);
            }
            if let Ok(mut map) = ctx.state.session_overrides.write() {
                map.clear();
            }
            refresh_policy_for_current(&ctx.state);
            ctx.sync_from_state(false);
            ctx.ensure_anim_timer(hwnd);
        }
        HitId::StartupSwitch => {
            let next = !snap.startup_enabled;
            if set_startup_enabled(next).is_ok() {
                ctx.sync_from_state(false);
                ctx.model.anim.show_toast(if next {
                    "Đã bật khởi động cùng Windows"
                } else {
                    "Đã tắt khởi động cùng Windows"
                });
                ctx.ensure_anim_timer(hwnd);
            }
        }
        HitId::OpenAddModalBtn => {
            ctx.model.add_modal_open = true;
            ctx.model.add_input.clear();
            ctx.model.focused = FocusField::AddApp;
            ctx.sync_caret_timer(hwnd);
        }
        HitId::RemoveApp(idx) => {
            if let Some(exe) = snap.apps_list.get(idx) {
                toggle_app_persist(hwnd, ctx, exe);
            }
        }
        HitId::AddRecentApp(idx) => {
            if let Some(exe) = snap.recent_candidates.get(idx) {
                add_app_persist(hwnd, ctx, exe);
            }
        }
        HitId::ToggleLexSection => {
            ctx.model.lex_open = !ctx.model.lex_open;
        }
        HitId::LexTypeSeg(is_en) => {
            ctx.model.lex_is_en = is_en;
            ctx.sync_from_state(false);
            ctx.ensure_anim_timer(hwnd);
        }
        HitId::LexInput => {
            ctx.model.focused = FocusField::LexWord;
            ctx.sync_caret_timer(hwnd);
        }
        HitId::LexSaveBtn => {
            submit_lex_word(hwnd, ctx);
        }
        HitId::RemoveLexVi(idx) => {
            if let Some(word) = snap.always_vietnamese.get(idx).cloned() {
                if let Ok(mut cfg) = ctx.state.config.write() {
                    cfg.always_vietnamese.retain(|w| w != &word);
                    let _ = ctx.state.save_config(&cfg);
                }
                post_hook_command(&ctx.state, WM_APP_UPDATE_CONFIG, 0);
                update_sandbox_output(ctx);
            }
        }
        HitId::RemoveLexEn(idx) => {
            if let Some(word) = snap.always_english.get(idx).cloned() {
                if let Ok(mut cfg) = ctx.state.config.write() {
                    cfg.always_english.retain(|w| w != &word);
                    let _ = ctx.state.save_config(&cfg);
                }
                post_hook_command(&ctx.state, WM_APP_UPDATE_CONFIG, 0);
                update_sandbox_output(ctx);
            }
        }
        HitId::ToggleSandboxSection => {
            ctx.model.sandbox_open = !ctx.model.sandbox_open;
        }
        HitId::SandboxInput => {
            ctx.model.focused = FocusField::Sandbox;
            ctx.sync_caret_timer(hwnd);
        }
        HitId::SandboxFlipBtn => {
            if !ctx.model.sandbox_input.is_empty() {
                ctx.model.sandbox_flipped = !ctx.model.sandbox_flipped;
                update_sandbox_output(ctx);
            }
        }
        HitId::OpenConfigLink => {
            let path = ctx.state.resolved_config_path();
            if !path.exists() {
                if let Ok(cfg) = ctx.state.config.read() {
                    let _ = ctx.state.save_config(&cfg);
                }
            }
            let open_w = wide_z("open");
            let path_w = wide_z(&path.to_string_lossy());
            unsafe {
                ShellExecuteW(
                    0,
                    open_w.as_ptr(),
                    path_w.as_ptr(),
                    std::ptr::null(),
                    std::ptr::null(),
                    SW_SHOWNORMAL as i32,
                );
            }
        }
        HitId::ModalBackdrop | HitId::ModalCloseBtn | HitId::ModalCancelBtn => {
            ctx.model.add_modal_open = false;
            ctx.model.focused = FocusField::None;
            ctx.sync_caret_timer(hwnd);
        }
        HitId::ModalInput => {
            ctx.model.focused = FocusField::AddApp;
            ctx.sync_caret_timer(hwnd);
        }
        HitId::ModalSubmitBtn => {
            submit_add_app(hwnd, ctx);
        }
    }
}

fn toggle_app_persist(hwnd: HWND, ctx: &mut WindowContext, exe: &str) {
    let normalized = normalize_exe(exe);
    if normalized.is_empty() {
        return;
    }
    if let Ok(mut map) = ctx.state.session_overrides.write() {
        map.remove(&normalized);
    }
    let added = if let Ok(mut cfg) = ctx.state.config.write() {
        let res = cfg.toggle_app(&normalized);
        let _ = ctx.state.save_config(&cfg);
        res
    } else {
        return;
    };
    refresh_policy_for_current(&ctx.state);
    ctx.sync_from_state(false);
    let msg = if added {
        format!("Đã thêm {normalized}")
    } else {
        format!("Đã gỡ {normalized}")
    };
    ctx.model.anim.show_toast(msg);
    ctx.ensure_anim_timer(hwnd);
}

fn add_app_persist(hwnd: HWND, ctx: &mut WindowContext, exe: &str) {
    let normalized = normalize_exe(exe);
    if normalized.is_empty() {
        return;
    }
    if let Ok(mut map) = ctx.state.session_overrides.write() {
        map.remove(&normalized);
    }
    if let Ok(mut cfg) = ctx.state.config.write() {
        match cfg.default_policy {
            AppPolicy::Off => {
                if !cfg.auto_apps.iter().any(|a| a == &normalized) {
                    cfg.auto_apps.push(normalized.clone());
                    cfg.normalize();
                }
            }
            AppPolicy::Bilingual | AppPolicy::Vietnamese => {
                if !cfg.excluded_apps.iter().any(|a| a == &normalized) {
                    cfg.excluded_apps.push(normalized.clone());
                    cfg.normalize();
                }
            }
        }
        let _ = ctx.state.save_config(&cfg);
    }
    refresh_policy_for_current(&ctx.state);
    ctx.sync_from_state(false);
    ctx.model.anim.show_toast(format!("Đã thêm {normalized}"));
    ctx.ensure_anim_timer(hwnd);
}

fn submit_add_app(hwnd: HWND, ctx: &mut WindowContext) {
    let raw = ctx.model.add_input.trim().to_string();
    if raw.is_empty() {
        return;
    }
    add_app_persist(hwnd, ctx, &raw);
    ctx.model.add_input.clear();
    ctx.model.add_modal_open = false;
    ctx.model.focused = FocusField::None;
    ctx.sync_caret_timer(hwnd);
}

fn submit_lex_word(hwnd: HWND, ctx: &mut WindowContext) {
    let word = ctx.model.lex_input.trim().to_ascii_lowercase();
    if word.is_empty() {
        return;
    }
    if let Ok(mut cfg) = ctx.state.config.write() {
        if ctx.model.lex_is_en {
            cfg.always_vietnamese.retain(|w| w != &word);
            if !cfg.always_english.iter().any(|w| w == &word) {
                cfg.always_english.push(word.clone());
            }
        } else {
            cfg.always_english.retain(|w| w != &word);
            if !cfg.always_vietnamese.iter().any(|w| w == &word) {
                cfg.always_vietnamese.push(word.clone());
            }
        }
        cfg.normalize();
        let _ = ctx.state.save_config(&cfg);
    }
    post_hook_command(&ctx.state, WM_APP_UPDATE_CONFIG, 0);
    ctx.model.lex_input.clear();
    update_sandbox_output(ctx);
    ctx.model.anim.show_toast(format!("Đã lưu ngoại lệ \"{word}\""));
    ctx.ensure_anim_timer(hwnd);
}

fn handle_char_in_focus(ctx: &mut WindowContext, c: char) {
    ctx.model.caret_visible = true;
    match ctx.model.focused {
        FocusField::AddApp if ctx.model.add_input.len() < 48 => ctx.model.add_input.push(c),
        FocusField::LexWord if ctx.model.lex_input.len() < 32 => ctx.model.lex_input.push(c),
        FocusField::Sandbox if ctx.model.sandbox_input.len() < 120 => {
            ctx.model.sandbox_input.push(c);
            ctx.model.sandbox_flipped = false;
            update_sandbox_output(ctx);
        }
        _ => {}
    }
}

fn handle_backspace_in_focus(ctx: &mut WindowContext) {
    ctx.model.caret_visible = true;
    match ctx.model.focused {
        FocusField::AddApp => {
            ctx.model.add_input.pop();
        }
        FocusField::LexWord => {
            ctx.model.lex_input.pop();
        }
        FocusField::Sandbox => {
            ctx.model.sandbox_input.pop();
            ctx.model.sandbox_flipped = false;
            update_sandbox_output(ctx);
        }
        FocusField::None => {}
    }
}

fn update_sandbox_output(ctx: &mut WindowContext) {
    if ctx.model.sandbox_input.is_empty() {
        ctx.model.sandbox_output.clear();
        return;
    }
    let eng_cfg = ctx
        .state
        .config
        .read()
        .map(|c| c.to_engine_config(AppPolicy::Bilingual))
        .unwrap_or_default();
    let mut eng = Engine::new(eng_cfg);
    let mut out = eng.process_str(&ctx.model.sandbox_input);
    if ctx.model.sandbox_flipped {
        if let KeyOutput::Replace { backspaces, text } = eng.flip_last_word() {
            for _ in 0..backspaces {
                out.pop();
            }
            out.push_str(&text);
        }
    }
    ctx.model.sandbox_output = out;
}

fn normalize_exe(raw: &str) -> String {
    let trimmed = raw.trim().to_ascii_lowercase();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.contains('.') {
        trimmed
    } else {
        format!("{trimmed}.exe")
    }
}

fn apply_dwm_attrs(hwnd: HWND, dark_mode: bool) {
    unsafe {
        let dark_val: i32 = if dark_mode { 1 } else { 0 };
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            &dark_val as *const i32 as *const _,
            std::mem::size_of::<i32>() as u32,
        );
        let corner_round: i32 = 2; // DWMWCP_ROUND
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            &corner_round as *const i32 as *const _,
            std::mem::size_of::<i32>() as u32,
        );
    }
}

fn wide_z(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

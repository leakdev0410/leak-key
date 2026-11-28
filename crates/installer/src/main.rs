#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ops;

use crate::ops::{
    default_install_dir, install, is_installed, launch_app, uninstall, InstallOptions,
};
use std::path::PathBuf;
use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, Stroke, Transform,
};
use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject,
    DrawTextW, EndPaint, InvalidateRect, SelectObject, SetBkMode, SetTextColor, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET,
    DEFAULT_PITCH, DIB_RGB_COLORS, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX,
    DT_SINGLELINE, DT_VCENTER, FW_MEDIUM, FW_NORMAL, FW_SEMIBOLD, HBITMAP, HDC, HFONT,
    OUT_DEFAULT_PRECIS, PAINTSTRUCT, SRCCOPY, TRANSPARENT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{
    AdjustWindowRectExForDpi, GetDpiForWindow, SetProcessDpiAwarenessContext,
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect, GetMessageW,
    GetWindowLongPtrW, KillTimer, LoadCursorW, LoadIconW, PostQuitMessage, RegisterClassW,
    SetCursor, SetForegroundWindow, SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    SystemParametersInfoW, TranslateMessage, GWLP_USERDATA, IDC_ARROW, IDC_HAND, MSG,
    SPI_GETWORKAREA, SWP_NOACTIVATE, SWP_NOZORDER, SW_SHOW, WM_CLOSE, WM_DESTROY, WM_DPICHANGED,
    WM_ERASEBKGND, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCCREATE, WM_PAINT,
    WM_SETCURSOR, WM_TIMER, WNDCLASSW, WS_CAPTION, WS_MINIMIZEBOX, WS_OVERLAPPED, WS_SYSMENU,
};

const WM_MOUSELEAVE: u32 = 0x02A3;
const TIMER_ANIM: usize = 1;
const WIN_W: f32 = 408.0;
const WIN_H: f32 = 446.0;

#[cfg(has_embedded_payload)]
const EMBEDDED_PAYLOAD: &[u8] = include_bytes!(env!("LEAK_KEY_EMBED_PATH"));
#[cfg(not(has_embedded_payload))]
const EMBEDDED_PAYLOAD: &[u8] = &[];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Ready,
    Installed,
    Uninstalled,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Hit {
    SwStartMenu,
    SwStartup,
    SwDesktop,
    BtnPrimary,
    BtnSecondary,
}

#[derive(Debug, Clone, Copy)]
struct Rect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl Rect {
    const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    fn contains(self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }

    fn inset(self, dx: f32, dy: f32) -> Self {
        Self {
            x: self.x + dx,
            y: self.y + dy,
            w: (self.w - 2.0 * dx).max(0.0),
            h: (self.h - 2.0 * dy).max(0.0),
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Spring {
    value: f32,
    velocity: f32,
    target: f32,
}

impl Spring {
    const fn new(v: f32) -> Self {
        Self {
            value: v,
            velocity: 0.0,
            target: v,
        }
    }

    fn step(&mut self, dt: f32) -> bool {
        if (self.value - self.target).abs() < 0.001 && self.velocity.abs() < 0.01 {
            self.value = self.target;
            self.velocity = 0.0;
            return false;
        }
        let dt = dt.clamp(0.001, 0.033);
        let omega = 24.0_f32;
        let zeta = 0.80_f32;
        let sub = dt * 0.5;
        for _ in 0..2 {
            let a = -omega * omega * (self.value - self.target) - 2.0 * zeta * omega * self.velocity;
            self.velocity += a * sub;
            self.value += self.velocity * sub;
        }
        true
    }
}

struct FontSet {
    dpi: u32,
    title: HFONT,
    body_med: HFONT,
    sub: HFONT,
}

impl FontSet {
    fn new(dpi: u32) -> Self {
        Self {
            dpi,
            title: make_font(dpi, 17.0, FW_SEMIBOLD as i32),
            body_med: make_font(dpi, 13.0, FW_MEDIUM as i32),
            sub: make_font(dpi, 11.5, FW_NORMAL as i32),
        }
    }
}

impl Drop for FontSet {
    fn drop(&mut self) {
        unsafe {
            for f in [self.title, self.body_med, self.sub] {
                if f != 0 {
                    DeleteObject(f);
                }
            }
        }
    }
}

fn make_font(dpi: u32, dip_px: f32, weight: i32) -> HFONT {
    let h = -((dip_px * (dpi as f32) / 96.0).round() as i32);
    let face: Vec<u16> = "Segoe UI\0".encode_utf16().collect();
    unsafe {
        CreateFontW(
            h,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            OUT_DEFAULT_PRECIS as u32,
            CLIP_DEFAULT_PRECIS as u32,
            CLEARTYPE_QUALITY as u32,
            DEFAULT_PITCH as u32,
            face.as_ptr(),
        )
    }
}

struct Surface {
    w: u32,
    h: u32,
    pixmap: Pixmap,
    mem_dc: HDC,
    dib: HBITMAP,
    bits: *mut u8,
    fonts: FontSet,
}

impl Surface {
    fn new(dc: HDC, w: u32, h: u32, dpi: u32) -> Option<Self> {
        let w = w.max(1);
        let h = h.max(1);
        let pixmap = Pixmap::new(w, h)?;
        unsafe {
            let mem_dc = CreateCompatibleDC(dc);
            if mem_dc == 0 {
                return None;
            }
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w as i32,
                    biHeight: -(h as i32),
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
            let mut ptr: *mut std::ffi::c_void = std::ptr::null_mut();
            let dib = CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut ptr, 0, 0);
            if dib == 0 || ptr.is_null() {
                DeleteDC(mem_dc);
                return None;
            }
            SelectObject(mem_dc, dib);
            Some(Self {
                w,
                h,
                pixmap,
                mem_dc,
                dib,
                bits: ptr as *mut u8,
                fonts: FontSet::new(dpi),
            })
        }
    }

    fn ensure(&mut self, dc: HDC, w: u32, h: u32, dpi: u32) {
        let w = w.max(1);
        let h = h.max(1);
        if self.w != w || self.h != h {
            if let Some(s) = Self::new(dc, w, h, dpi) {
                *self = s;
            }
        } else if self.fonts.dpi != dpi {
            self.fonts = FontSet::new(dpi);
        }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            if self.dib != 0 {
                DeleteObject(self.dib);
            }
            if self.mem_dc != 0 {
                DeleteDC(self.mem_dc);
            }
        }
    }
}

struct SetupCtx {
    opts: InstallOptions,
    already_installed: bool,
    phase: Phase,
    status_msg: String,
    installed_exe: Option<PathBuf>,
    sw_start_menu: Spring,
    sw_startup: Spring,
    sw_desktop: Spring,
    hovered: Option<Hit>,
    pressed: Option<Hit>,
    dpi: u32,
    tracking_leave: bool,
    timer_on: bool,
    surface: Option<Surface>,
}

fn main() {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }

    let args: Vec<String> = std::env::args().collect();
    let mut dir_override: Option<PathBuf> = None;
    let mut cli_install = false;
    let mut cli_uninstall = false;
    let mut no_start_menu = false;
    let mut no_startup = false;
    let mut desktop = false;
    let mut no_launch = false;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--install" => cli_install = true,
            "--uninstall" => cli_uninstall = true,
            "--no-start-menu" => no_start_menu = true,
            "--no-startup" => no_startup = true,
            "--desktop" => desktop = true,
            "--no-launch" => no_launch = true,
            "--dir" => {
                i += 1;
                if i < args.len() {
                    dir_override = Some(PathBuf::from(&args[i]));
                }
            }
            _ => {}
        }
        i += 1;
    }

    // When run as the installed `uninstall.exe`, its own folder is the install dir, even if the
    // app was installed somewhere other than the default location.
    let own_dir = std::env::current_exe().ok().and_then(|exe| {
        let is_uninstaller = exe
            .file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case("uninstall.exe"));
        exe.parent().filter(|_| is_uninstaller).map(PathBuf::from)
    });
    let install_dir = dir_override
        .or(own_dir)
        .unwrap_or_else(default_install_dir);
    if cli_uninstall {
        let _ = uninstall(&install_dir, true);
        return;
    }
    if cli_install {
        let opts = InstallOptions {
            install_dir,
            add_start_menu: !no_start_menu,
            add_startup: !no_startup,
            add_desktop: desktop,
            launch_after: !no_launch,
        };
        let _ = install(&opts, EMBEDDED_PAYLOAD, true);
        return;
    }

    run_gui(install_dir);
}

fn run_gui(install_dir: PathBuf) {
    unsafe {
        let hinstance = GetModuleHandleW(std::ptr::null());
        let cls = wide_z("LeakKeySetupWindow");
        let icon = LoadIconW(hinstance, 1 as *const u16);
        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinstance,
            hIcon: icon,
            hCursor: LoadCursorW(0, IDC_ARROW),
            hbrBackground: 0,
            lpszMenuName: std::ptr::null(),
            lpszClassName: cls.as_ptr(),
        };
        RegisterClassW(&wc);

        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let mut r = RECT {
            left: 0,
            top: 0,
            right: WIN_W as i32,
            bottom: WIN_H as i32,
        };
        AdjustWindowRectExForDpi(&mut r, style, 0, 0, 96);
        let ww = r.right - r.left;
        let wh = r.bottom - r.top;

        let mut wa: RECT = std::mem::zeroed();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut wa as *mut RECT as *mut _, 0);
        let x = wa.left + ((wa.right - wa.left - ww) / 2);
        let y = wa.top + ((wa.bottom - wa.top - wh) / 2);

        let already = is_installed(&install_dir);
        let opts = InstallOptions {
            install_dir,
            ..InstallOptions::default()
        };
        let ctx = Box::new(SetupCtx {
            sw_start_menu: Spring::new(if opts.add_start_menu { 1.0 } else { 0.0 }),
            sw_startup: Spring::new(if opts.add_startup { 1.0 } else { 0.0 }),
            sw_desktop: Spring::new(if opts.add_desktop { 1.0 } else { 0.0 }),
            opts,
            already_installed: already,
            phase: Phase::Ready,
            status_msg: String::new(),
            installed_exe: None,
            hovered: None,
            pressed: None,
            dpi: 96,
            tracking_leave: false,
            timer_on: false,
            surface: None,
        });

        let hwnd = CreateWindowExW(
            0,
            cls.as_ptr(),
            wide_z("Cài đặt leak-key").as_ptr(),
            style,
            x,
            y,
            ww,
            wh,
            0,
            0,
            hinstance,
            Box::into_raw(ctx) as *const _,
        );
        if hwnd == 0 {
            return;
        }

        let actual_dpi = GetDpiForWindow(hwnd).max(96);
        let ctx_ref = &mut *(GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut SetupCtx);
        ctx_ref.dpi = actual_dpi;
        if actual_dpi != 96 {
            let sc = actual_dpi as f32 / 96.0;
            let mut nr = RECT {
                left: 0,
                top: 0,
                right: (WIN_W * sc).round() as i32,
                bottom: (WIN_H * sc).round() as i32,
            };
            AdjustWindowRectExForDpi(&mut nr, style, 0, 0, actual_dpi);
            let nw = nr.right - nr.left;
            let nh = nr.bottom - nr.top;
            let nx = wa.left + ((wa.right - wa.left - nw) / 2);
            let ny = wa.top + ((wa.bottom - wa.top - nh) / 2);
            SetWindowPos(hwnd, 0, nx, ny, nw, nh, SWP_NOZORDER | SWP_NOACTIVATE);
        }

        let light = 0i32;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            &light as *const i32 as *const _,
            4,
        );
        let round = 2i32;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            &round as *const i32 as *const _,
            4,
        );

        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, 0, 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

struct HitLayout {
    sw_start_menu: Rect,
    sw_startup: Rect,
    sw_desktop: Rect,
    btn_primary: Rect,
    btn_secondary: Option<Rect>,
    hits: Vec<(Rect, Hit)>,
}

fn build_hits(ctx: &SetupCtx) -> HitLayout {
    let sw_x = WIN_W - 28.0 - 44.0;
    let sw_start_menu = Rect::new(sw_x, 152.0, 44.0, 26.0);
    let sw_startup = Rect::new(sw_x, 198.0, 44.0, 26.0);
    let sw_desktop = Rect::new(sw_x, 244.0, 44.0, 26.0);

    let mut hits = Vec::new();
    if ctx.phase == Phase::Ready {
        hits.push((Rect::new(28.0, 144.0, WIN_W - 56.0, 42.0), Hit::SwStartMenu));
        hits.push((Rect::new(28.0, 190.0, WIN_W - 56.0, 42.0), Hit::SwStartup));
        hits.push((Rect::new(28.0, 236.0, WIN_W - 56.0, 42.0), Hit::SwDesktop));
    }

    let show_sec = match ctx.phase {
        Phase::Ready => ctx.already_installed,
        Phase::Installed => true,
        Phase::Uninstalled | Phase::Error => false,
    };

    let (btn_primary, btn_secondary) = if show_sec {
        let p = Rect::new(WIN_W - 16.0 - 134.0, WIN_H - 54.0, 134.0, 38.0);
        let s = Rect::new(16.0, WIN_H - 54.0, 118.0, 38.0);
        hits.push((s, Hit::BtnSecondary));
        hits.push((p, Hit::BtnPrimary));
        (p, Some(s))
    } else {
        let p = Rect::new(16.0, WIN_H - 54.0, WIN_W - 32.0, 38.0);
        hits.push((p, Hit::BtnPrimary));
        (p, None)
    };

    HitLayout {
        sw_start_menu,
        sw_startup,
        sw_desktop,
        btn_primary,
        btn_secondary,
        hits,
    }
}

fn hit_at(l: &HitLayout, px: f32, py: f32) -> Option<Hit> {
    l.hits.iter().rev().find(|(r, _)| r.contains(px, py)).map(|&(_, id)| id)
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_NCCREATE {
        let cs = &*(lparam as *const windows_sys::Win32::UI::WindowsAndMessaging::CREATESTRUCTW);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
        return 1;
    }
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut SetupCtx;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let ctx = &mut *ptr;

    match msg {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut cr: RECT = std::mem::zeroed();
            GetClientRect(hwnd, &mut cr);
            let pw = (cr.right - cr.left).max(1) as u32;
            let ph = (cr.bottom - cr.top).max(1) as u32;
            let dpi = GetDpiForWindow(hwnd).max(96);
            ctx.dpi = dpi;
            let mut surf = ctx.surface.take();
            if surf.is_none() {
                surf = Surface::new(hdc, pw, ph, dpi);
            } else if let Some(s) = surf.as_mut() {
                s.ensure(hdc, pw, ph, dpi);
            }
            if let Some(s) = surf.as_mut() {
                paint(s, hdc, ctx, dpi);
            }
            ctx.surface = surf;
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
            let sc = ctx.dpi as f32 / 96.0;
            let px = ((lparam & 0xFFFF) as i16) as f32 / sc;
            let py = (((lparam >> 16) & 0xFFFF) as i16) as f32 / sc;
            let l = build_hits(ctx);
            let hov = hit_at(&l, px, py);
            if hov != ctx.hovered {
                ctx.hovered = hov;
                InvalidateRect(hwnd, std::ptr::null(), 0);
            }
            0
        }
        WM_MOUSELEAVE => {
            ctx.tracking_leave = false;
            ctx.hovered = None;
            ctx.pressed = None;
            InvalidateRect(hwnd, std::ptr::null(), 0);
            0
        }
        WM_SETCURSOR => {
            if (lparam & 0xFFFF) == 1 {
                let cur = if ctx.hovered.is_some() { IDC_HAND } else { IDC_ARROW };
                SetCursor(LoadCursorW(0, cur));
                return 1;
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_LBUTTONDOWN => {
            let sc = ctx.dpi as f32 / 96.0;
            let px = ((lparam & 0xFFFF) as i16) as f32 / sc;
            let py = (((lparam >> 16) & 0xFFFF) as i16) as f32 / sc;
            let l = build_hits(ctx);
            ctx.pressed = hit_at(&l, px, py);
            InvalidateRect(hwnd, std::ptr::null(), 0);
            0
        }
        WM_LBUTTONUP => {
            let sc = ctx.dpi as f32 / 96.0;
            let px = ((lparam & 0xFFFF) as i16) as f32 / sc;
            let py = (((lparam >> 16) & 0xFFFF) as i16) as f32 / sc;
            let l = build_hits(ctx);
            let hit = hit_at(&l, px, py);
            let was = ctx.pressed.take();
            if hit.is_some() && hit == was {
                on_click(hwnd, ctx, hit.unwrap());
            }
            InvalidateRect(hwnd, std::ptr::null(), 0);
            0
        }
        WM_TIMER => {
            if wparam == TIMER_ANIM {
                let mut moving = false;
                moving |= ctx.sw_start_menu.step(0.016);
                moving |= ctx.sw_startup.step(0.016);
                moving |= ctx.sw_desktop.step(0.016);
                if !moving {
                    KillTimer(hwnd, TIMER_ANIM);
                    ctx.timer_on = false;
                }
                InvalidateRect(hwnd, std::ptr::null(), 0);
            }
            0
        }
        WM_DPICHANGED => {
            ctx.dpi = ((wparam & 0xFFFF) as u32).max(96);
            let sug = &*(lparam as *const RECT);
            SetWindowPos(
                hwnd,
                0,
                sug.left,
                sug.top,
                sug.right - sug.left,
                sug.bottom - sug.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            InvalidateRect(hwnd, std::ptr::null(), 0);
            0
        }
        WM_CLOSE => {
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => {
            if ctx.timer_on {
                KillTimer(hwnd, TIMER_ANIM);
            }
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            drop(Box::from_raw(ptr));
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn on_click(hwnd: HWND, ctx: &mut SetupCtx, hit: Hit) {
    match hit {
        Hit::SwStartMenu => {
            ctx.opts.add_start_menu = !ctx.opts.add_start_menu;
            ctx.sw_start_menu.target = if ctx.opts.add_start_menu { 1.0 } else { 0.0 };
            if !ctx.timer_on {
                SetTimer(hwnd, TIMER_ANIM, 16, None);
                ctx.timer_on = true;
            }
        }
        Hit::SwStartup => {
            ctx.opts.add_startup = !ctx.opts.add_startup;
            ctx.sw_startup.target = if ctx.opts.add_startup { 1.0 } else { 0.0 };
            if !ctx.timer_on {
                SetTimer(hwnd, TIMER_ANIM, 16, None);
                ctx.timer_on = true;
            }
        }
        Hit::SwDesktop => {
            ctx.opts.add_desktop = !ctx.opts.add_desktop;
            ctx.sw_desktop.target = if ctx.opts.add_desktop { 1.0 } else { 0.0 };
            if !ctx.timer_on {
                SetTimer(hwnd, TIMER_ANIM, 16, None);
                ctx.timer_on = true;
            }
        }
        Hit::BtnPrimary => match ctx.phase {
            Phase::Ready => {
                let mut opts = ctx.opts.clone();
                opts.launch_after = false;
                match install(&opts, EMBEDDED_PAYLOAD, true) {
                    Ok(exe) => {
                        ctx.installed_exe = Some(exe);
                        ctx.already_installed = true;
                        ctx.phase = Phase::Installed;
                        ctx.status_msg = "Đã cài đặt vào Start Menu và cấu hình xong.".to_string();
                    }
                    Err(e) => {
                        ctx.phase = Phase::Error;
                        ctx.status_msg = format!("Lỗi: {e}");
                    }
                }
            }
            Phase::Installed => {
                if let Some(exe) = &ctx.installed_exe {
                    let _ = launch_app(exe);
                }
                DestroyWindow(hwnd);
            }
            Phase::Uninstalled | Phase::Error => {
                DestroyWindow(hwnd);
            }
        },
        Hit::BtnSecondary => match ctx.phase {
            Phase::Ready if ctx.already_installed => {
                match uninstall(&ctx.opts.install_dir, true) {
                    Ok(_) => {
                        ctx.already_installed = false;
                        ctx.phase = Phase::Uninstalled;
                        ctx.status_msg = "Đã gỡ cài đặt leak-key khỏi máy.".to_string();
                    }
                    Err(e) => {
                        ctx.phase = Phase::Error;
                        ctx.status_msg = format!("Lỗi gỡ cài đặt: {e}");
                    }
                }
            }
            Phase::Installed => {
                DestroyWindow(hwnd);
            }
            _ => {}
        },
    }
}

unsafe fn paint(s: &mut Surface, win_dc: HDC, ctx: &SetupCtx, dpi: u32) {
    let sc = dpi as f32 / 96.0;
    let l = build_hits(ctx);
    s.pixmap.fill(Color::from_rgba8(0xF5, 0xF5, 0xF7, 0xFF));

    // Hero card
    draw_card(&mut s.pixmap, Rect::new(16.0, 16.0, WIN_W - 32.0, 108.0), sc);
    draw_brand_badge(&mut s.pixmap, 32.0, 32.0, 44.0, sc);

    // Body card
    draw_card(&mut s.pixmap, Rect::new(16.0, 134.0, WIN_W - 32.0, 240.0), sc);
    if ctx.phase == Phase::Ready {
        draw_switch(&mut s.pixmap, l.sw_start_menu, ctx.sw_start_menu.value, ctx.hovered == Some(Hit::SwStartMenu), sc);
        draw_switch(&mut s.pixmap, l.sw_startup, ctx.sw_startup.value, ctx.hovered == Some(Hit::SwStartup), sc);
        draw_switch(&mut s.pixmap, l.sw_desktop, ctx.sw_desktop.value, ctx.hovered == Some(Hit::SwDesktop), sc);
        draw_hairline(&mut s.pixmap, 32.0, 290.0, WIN_W - 64.0, sc);
    }

    // Buttons
    draw_btn(
        &mut s.pixmap,
        l.btn_primary,
        true,
        ctx.hovered == Some(Hit::BtnPrimary),
        ctx.pressed == Some(Hit::BtnPrimary),
        sc,
    );
    if let Some(sec) = l.btn_secondary {
        draw_btn(
            &mut s.pixmap,
            sec,
            false,
            ctx.hovered == Some(Hit::BtnSecondary),
            ctx.pressed == Some(Hit::BtnSecondary),
            sc,
        );
    }

    // Copy RGBA -> BGRA
    let src = s.pixmap.data();
    let dst = std::slice::from_raw_parts_mut(s.bits, (s.w * s.h * 4) as usize);
    for (d, p) in dst.chunks_exact_mut(4).zip(src.chunks_exact(4)) {
        d[0] = p[2];
        d[1] = p[1];
        d[2] = p[0];
        d[3] = 255;
    }

    // Text pass
    SetBkMode(s.mem_dc, TRANSPARENT as i32);
    let text_c = rgb(0x1D, 0x1D, 0x1F);
    let muted_c = rgb(0x6E, 0x6E, 0x73);
    let link_c = rgb(0x00, 0x66, 0xCC);
    let white_c = rgb(0xFF, 0xFF, 0xFF);

    draw_txt(s.mem_dc, s.fonts.title, "leak-key v0.1", Rect::new(88.0, 32.0, 280.0, 24.0), text_c, DT_LEFT, sc);
    draw_txt(s.mem_dc, s.fonts.sub, "Bộ gõ tiếng Việt song ngữ · 0ms cho game", Rect::new(88.0, 57.0, 290.0, 18.0), muted_c, DT_LEFT, sc);
    let dir_txt = format!("Thư mục: {}", ctx.opts.install_dir.display());
    draw_txt(s.mem_dc, s.fonts.sub, &dir_txt, Rect::new(32.0, 90.0, WIN_W - 64.0, 20.0), muted_c, DT_LEFT, sc);

    match ctx.phase {
        Phase::Ready => {
            draw_row_txt(s.mem_dc, &s.fonts, 32.0, 146.0, "Thêm vào Start Menu", "Tìm và mở nhanh từ Windows Search", text_c, muted_c, sc);
            draw_row_txt(s.mem_dc, &s.fonts, 32.0, 192.0, "Khởi động cùng Windows", "Tự chạy ngầm ở khay hệ thống", text_c, muted_c, sc);
            draw_row_txt(s.mem_dc, &s.fonts, 32.0, 238.0, "Tạo lối tắt ngoài Desktop", "Đặt biểu tượng leak-key trên màn hình", text_c, muted_c, sc);
            let note = if ctx.already_installed {
                "Đã phát hiện bản cài đặt trước đó — có thể cập nhật hoặc gỡ."
            } else {
                "Cài đặt cho người dùng hiện tại, không cần quyền Admin."
            };
            draw_txt(s.mem_dc, s.fonts.sub, note, Rect::new(32.0, 306.0, WIN_W - 64.0, 24.0), muted_c, DT_LEFT, sc);
        }
        Phase::Installed => {
            draw_txt(s.mem_dc, s.fonts.title, "Cài đặt hoàn tất!", Rect::new(32.0, 188.0, WIN_W - 64.0, 26.0), text_c, DT_CENTER, sc);
            draw_txt(s.mem_dc, s.fonts.sub, &ctx.status_msg, Rect::new(32.0, 224.0, WIN_W - 64.0, 22.0), muted_c, DT_CENTER, sc);
            draw_txt(s.mem_dc, s.fonts.sub, "Có thể gỡ bất kỳ lúc nào trong Windows Settings → Apps.", Rect::new(32.0, 250.0, WIN_W - 64.0, 22.0), muted_c, DT_CENTER, sc);
        }
        Phase::Uninstalled => {
            draw_txt(s.mem_dc, s.fonts.title, "Đã gỡ cài đặt", Rect::new(32.0, 200.0, WIN_W - 64.0, 26.0), text_c, DT_CENTER, sc);
            draw_txt(s.mem_dc, s.fonts.sub, &ctx.status_msg, Rect::new(32.0, 236.0, WIN_W - 64.0, 22.0), muted_c, DT_CENTER, sc);
        }
        Phase::Error => {
            draw_txt(s.mem_dc, s.fonts.title, "Không thể hoàn tất", Rect::new(32.0, 196.0, WIN_W - 64.0, 26.0), text_c, DT_CENTER, sc);
            draw_txt(s.mem_dc, s.fonts.sub, &ctx.status_msg, Rect::new(32.0, 234.0, WIN_W - 64.0, 22.0), muted_c, DT_CENTER, sc);
        }
    }

    let p_lbl = match ctx.phase {
        Phase::Ready => {
            if ctx.already_installed {
                "Cập nhật"
            } else {
                "Cài đặt ngay"
            }
        }
        Phase::Installed => "Mở leak-key",
        Phase::Uninstalled | Phase::Error => "Đóng",
    };
    draw_txt(s.mem_dc, s.fonts.body_med, p_lbl, l.btn_primary, white_c, DT_CENTER, sc);

    if let Some(sec) = l.btn_secondary {
        let s_lbl = if ctx.phase == Phase::Ready {
            "Gỡ cài đặt"
        } else {
            "Đóng"
        };
        let sc_col = if ctx.hovered == Some(Hit::BtnSecondary) {
            white_c
        } else {
            link_c
        };
        draw_txt(s.mem_dc, s.fonts.body_med, s_lbl, sec, sc_col, DT_CENTER, sc);
    }

    BitBlt(win_dc, 0, 0, s.w as i32, s.h as i32, s.mem_dc, 0, 0, SRCCOPY);
}

const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

unsafe fn draw_row_txt(
    dc: HDC,
    f: &FontSet,
    x: f32,
    y: f32,
    title: &str,
    sub: &str,
    tc: COLORREF,
    mc: COLORREF,
    sc: f32,
) {
    draw_txt(dc, f.body_med, title, Rect::new(x, y, 270.0, 18.0), tc, DT_LEFT, sc);
    draw_txt(dc, f.sub, sub, Rect::new(x, y + 19.0, 270.0, 16.0), mc, DT_LEFT, sc);
}

unsafe fn draw_txt(dc: HDC, font: HFONT, text: &str, r: Rect, col: COLORREF, align: u32, sc: f32) {
    SelectObject(dc, font);
    SetTextColor(dc, col);
    let mut w: Vec<u16> = text.encode_utf16().collect();
    if w.is_empty() {
        return;
    }
    let mut rc = RECT {
        left: (r.x * sc).round() as i32,
        top: (r.y * sc).round() as i32,
        right: ((r.x + r.w) * sc).round() as i32,
        bottom: ((r.y + r.h) * sc).round() as i32,
    };
    DrawTextW(
        dc,
        w.as_mut_ptr(),
        w.len() as i32,
        &mut rc,
        align | DT_NOPREFIX | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
    );
}

fn draw_card(pm: &mut Pixmap, r: Rect, sc: f32) {
    fill_rr(pm, Rect::new(r.x, r.y + 2.0, r.w, r.h), 18.0, Color::from_rgba8(0, 0, 0, 11), sc);
    fill_rr(pm, r, 18.0, Color::from_rgba8(255, 255, 255, 255), sc);
    stroke_rr(pm, r, 18.0, 1.0, Color::from_rgba8(0, 0, 0, 20), sc);
}

fn draw_brand_badge(pm: &mut Pixmap, x: f32, y: f32, size: f32, sc: f32) {
    fill_rr(pm, Rect::new(x, y, size, size), size * 0.24, Color::from_rgba8(0x00, 0x71, 0xE3, 0xFF), sc);
    let mut pb = PathBuilder::new();
    pb.move_to((x + size * 0.28) * sc, (y + size * 0.34) * sc);
    pb.line_to((x + size * 0.50) * sc, (y + size * 0.74) * sc);
    pb.line_to((x + size * 0.72) * sc, (y + size * 0.34) * sc);
    if let Some(p) = pb.finish() {
        let mut paint = Paint::default();
        paint.set_color(Color::WHITE);
        paint.anti_alias = true;
        let stroke = Stroke {
            width: size * 0.125 * sc,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        pm.stroke_path(&p, &paint, &stroke, Transform::identity(), None);
    }
    let mut pb2 = PathBuilder::new();
    pb2.move_to((x + size * 0.41) * sc, (y + size * 0.21) * sc);
    pb2.line_to((x + size * 0.59) * sc, (y + size * 0.21) * sc);
    if let Some(p2) = pb2.finish() {
        let mut paint = Paint::default();
        paint.set_color(Color::from_rgba8(0xD8, 0xEC, 0xFF, 0xF5));
        paint.anti_alias = true;
        let stroke = Stroke {
            width: size * 0.085 * sc,
            line_cap: LineCap::Round,
            ..Stroke::default()
        };
        pm.stroke_path(&p2, &paint, &stroke, Transform::identity(), None);
    }
}

fn draw_switch(pm: &mut Pixmap, r: Rect, val: f32, hov: bool, sc: f32) {
    let t = val.clamp(0.0, 1.0);
    let mix = |a: u8, b: u8| ((a as f32 + (b as f32 - a as f32) * t).round().clamp(0.0, 255.0)) as u8;
    let on_col = if hov { (0x00, 0x77, 0xED) } else { (0x00, 0x71, 0xE3) };
    let col = Color::from_rgba8(mix(0xC7, on_col.0), mix(0xC7, on_col.1), mix(0xCC, on_col.2), 0xFF);
    fill_rr(pm, r, r.h * 0.5, col, sc);

    let kr = (r.h - 6.0) * 0.5;
    let travel = (r.w - 6.0 - kr * 2.0).max(0.0);
    let cx = r.x + 3.0 + kr + val * travel;
    let cy = r.y + r.h * 0.5;
    fill_circle(pm, cx, cy + 0.8, kr, Color::from_rgba8(0, 0, 0, 42), sc);
    fill_circle(pm, cx, cy, kr, Color::WHITE, sc);
}

fn draw_btn(pm: &mut Pixmap, r: Rect, primary: bool, hov: bool, pressed: bool, sc: f32) {
    let br = if pressed { r.inset(r.w * 0.02, r.h * 0.04) } else { r };
    let rad = br.h * 0.5;
    if primary {
        let c = if hov {
            Color::from_rgba8(0x00, 0x77, 0xED, 0xFF)
        } else {
            Color::from_rgba8(0x00, 0x71, 0xE3, 0xFF)
        };
        fill_rr(pm, br, rad, c, sc);
    } else if hov {
        fill_rr(pm, br, rad, Color::from_rgba8(0x00, 0x77, 0xED, 0xFF), sc);
    } else {
        stroke_rr(pm, br, rad, 1.1, Color::from_rgba8(0x00, 0x66, 0xCC, 0xFF), sc);
    }
}

fn draw_hairline(pm: &mut Pixmap, x: f32, y: f32, w: f32, sc: f32) {
    let mut pb = PathBuilder::new();
    if let Some(sr) = tiny_skia::Rect::from_xywh(x * sc, y * sc, w * sc, 1.0) {
        pb.push_rect(sr);
        if let Some(p) = pb.finish() {
            fill_path(pm, &p, Color::from_rgba8(0, 0, 0, 20));
        }
    }
}

fn fill_circle(pm: &mut Pixmap, cx: f32, cy: f32, rad: f32, col: Color, sc: f32) {
    let mut pb = PathBuilder::new();
    pb.push_circle(cx * sc, cy * sc, rad * sc);
    if let Some(p) = pb.finish() {
        fill_path(pm, &p, col);
    }
}

fn fill_rr(pm: &mut Pixmap, r: Rect, rad: f32, col: Color, sc: f32) {
    if let Some(p) = rr_path(r, rad, sc) {
        fill_path(pm, &p, col);
    }
}

fn stroke_rr(pm: &mut Pixmap, r: Rect, rad: f32, width: f32, col: Color, sc: f32) {
    if let Some(p) = rr_path(r, rad, sc) {
        let mut paint = Paint::default();
        paint.set_color(col);
        paint.anti_alias = true;
        let stroke = Stroke {
            width: width * sc,
            ..Stroke::default()
        };
        pm.stroke_path(&p, &paint, &stroke, Transform::identity(), None);
    }
}

fn fill_path(pm: &mut Pixmap, path: &Path, col: Color) {
    let mut paint = Paint::default();
    paint.set_color(col);
    paint.anti_alias = true;
    pm.fill_path(path, &paint, FillRule::Winding, Transform::identity(), None);
}

fn rr_path(r: Rect, rad: f32, sc: f32) -> Option<Path> {
    if r.w <= 0.0 || r.h <= 0.0 {
        return None;
    }
    let x = r.x * sc;
    let y = r.y * sc;
    let w = r.w * sc;
    let h = r.h * sc;
    let rad = (rad * sc).min(w * 0.5).min(h * 0.5);
    let k = rad * 0.552_284_8;
    let mut pb = PathBuilder::new();
    pb.move_to(x + rad, y);
    pb.line_to(x + w - rad, y);
    pb.cubic_to(x + w - rad + k, y, x + w, y + rad - k, x + w, y + rad);
    pb.line_to(x + w, y + h - rad);
    pb.cubic_to(x + w, y + h - rad + k, x + w - rad + k, y + h, x + w - rad, y + h);
    pb.line_to(x + rad, y + h);
    pb.cubic_to(x + rad - k, y + h, x, y + h - rad + k, x, y + h - rad);
    pb.line_to(x, y + rad);
    pb.cubic_to(x, y + rad - k, x + rad - k, y, x + rad, y);
    pb.close();
    pb.finish()
}

fn wide_z(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

use crate::native_ui::layout::{
    compute_layout, ComputedLayout, FocusField, HitId, Rect, UiModel, UiSnapshot, CARD_RADIUS,
};
use crate::native_ui::theme::{Rgba, Theme};
use config::AppPolicy;
use tiny_skia::{
    FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, Stroke, Transform,
};
use windows_sys::Win32::Foundation::{COLORREF, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject, DrawTextW,
    ExcludeClipRect, IntersectClipRect, RestoreDC, SaveDC, SelectObject, SetBkMode, SetTextColor,
    BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET,
    DEFAULT_PITCH, DIB_RGB_COLORS, DT_CALCRECT, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX,
    DT_RIGHT, DT_SINGLELINE, DT_VCENTER, DT_WORDBREAK, FW_BOLD, FW_MEDIUM, FW_NORMAL, FW_SEMIBOLD,
    HBITMAP, HDC, HFONT, OUT_DEFAULT_PRECIS, SRCCOPY, TRANSPARENT,
};

pub struct FontSet {
    pub dpi: u32,
    pub title: HFONT,
    pub heading: HFONT,
    pub body_med: HFONT,
    pub body_reg: HFONT,
    pub sub: HFONT,
    pub eyebrow: HFONT,
}

impl FontSet {
    pub fn new(dpi: u32) -> Self {
        Self {
            dpi,
            title: make_font(dpi, 15.5, FW_SEMIBOLD as i32),
            heading: make_font(dpi, 15.5, FW_SEMIBOLD as i32),
            body_med: make_font(dpi, 13.0, FW_MEDIUM as i32),
            body_reg: make_font(dpi, 13.0, FW_NORMAL as i32),
            sub: make_font(dpi, 11.5, FW_NORMAL as i32),
            eyebrow: make_font(dpi, 10.0, FW_BOLD as i32),
        }
    }
}

impl Drop for FontSet {
    fn drop(&mut self) {
        unsafe {
            for f in [
                self.title,
                self.heading,
                self.body_med,
                self.body_reg,
                self.sub,
                self.eyebrow,
            ] {
                if f != 0 {
                    DeleteObject(f);
                }
            }
        }
    }
}

fn make_font(dpi: u32, dip_px: f32, weight: i32) -> HFONT {
    // Convert DIP pixel height directly (`dpi / 96.0`) rather than points (`/ 72.0`)
    // so text never overflows layout boxes.
    let height = -((dip_px * (dpi as f32) / 96.0).round() as i32);
    let face: Vec<u16> = "Segoe UI\0".encode_utf16().collect();
    unsafe {
        CreateFontW(
            height,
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

pub struct RenderSurface {
    pub phys_w: u32,
    pub phys_h: u32,
    pub pixmap: Pixmap,
    pub mem_dc: HDC,
    pub dib: HBITMAP,
    pub dib_bits: *mut u8,
    pub fonts: FontSet,
}

impl RenderSurface {
    pub fn new(window_dc: HDC, phys_w: u32, phys_h: u32, dpi: u32) -> Option<Self> {
        let w = phys_w.max(1);
        let h = phys_h.max(1);
        let pixmap = Pixmap::new(w, h)?;

        unsafe {
            let mem_dc = CreateCompatibleDC(window_dc);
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
            let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
            let dib = CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits, 0, 0);
            if dib == 0 || bits.is_null() {
                DeleteDC(mem_dc);
                return None;
            }
            SelectObject(mem_dc, dib);

            Some(Self {
                phys_w: w,
                phys_h: h,
                pixmap,
                mem_dc,
                dib,
                dib_bits: bits as *mut u8,
                fonts: FontSet::new(dpi),
            })
        }
    }

    pub fn ensure_size(&mut self, window_dc: HDC, phys_w: u32, phys_h: u32, dpi: u32) {
        let w = phys_w.max(1);
        let h = phys_h.max(1);
        if self.phys_w != w || self.phys_h != h {
            if let Some(next) = Self::new(window_dc, w, h, dpi) {
                *self = next;
            }
        } else if self.fonts.dpi != dpi {
            self.fonts = FontSet::new(dpi);
        }
    }
}

impl Drop for RenderSurface {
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

pub fn paint_frame(
    surface: &mut RenderSurface,
    window_dc: HDC,
    model: &UiModel,
    snap: &UiSnapshot,
    dpi: u32,
) -> ComputedLayout {
    let scale = (dpi as f32) / 96.0;
    let theme = if model.dark_mode {
        Theme::dark()
    } else {
        Theme::light()
    };
    let mut layout = compute_layout(model, snap);
    let title_w = unsafe { measure_text_width_dip(surface.mem_dc, surface.fonts.title, "leak-key", scale) }
        .clamp(60.0, (layout.reload_btn.x - 60.0).max(60.0));
    layout.hdr_dot.x = 38.0 + title_w + 8.0;

    // 1. Vector pass via tiny-skia
    surface.pixmap.fill(theme.bg.to_skia());
    draw_vectors(&mut surface.pixmap, model, snap, &layout, &theme, scale);

    // 2. Copy premultiplied RGBA -> BGRA DIBSection
    let src = surface.pixmap.data();
    let byte_len = (surface.phys_w * surface.phys_h * 4) as usize;
    unsafe {
        let dst = std::slice::from_raw_parts_mut(surface.dib_bits, byte_len);
        for (d, s) in dst.chunks_exact_mut(4).zip(src.chunks_exact(4)) {
            d[0] = s[2];
            d[1] = s[1];
            d[2] = s[0];
            d[3] = 255;
        }

        // 3. GDI ClearType text pass
        SetBkMode(surface.mem_dc, TRANSPARENT as i32);
        draw_texts(
            surface.mem_dc,
            &surface.fonts,
            model,
            snap,
            &layout,
            &theme,
            scale,
            surface.phys_w as i32,
            surface.phys_h as i32,
        );

        // 4. Blit once to window DC
        BitBlt(
            window_dc,
            0,
            0,
            surface.phys_w as i32,
            surface.phys_h as i32,
            surface.mem_dc,
            0,
            0,
            SRCCOPY,
        );
    }

    layout
}

fn draw_vectors(
    pm: &mut Pixmap,
    model: &UiModel,
    snap: &UiSnapshot,
    l: &ComputedLayout,
    theme: &Theme,
    scale: f32,
) {
    // 1. Status Card
    draw_card(pm, l.status_card, theme, scale);
    draw_line(
        pm,
        l.status_card.x + 14.0,
        l.status_card.y + 72.0,
        l.status_card.w - 28.0,
        theme.hairline,
        scale,
    );
    draw_switch(
        pm,
        l.session_sw,
        model.anim.session_sw.value,
        model.hovered == Some(HitId::SessionSwitch),
        theme,
        scale,
    );
    let pin_hovered = model.hovered == Some(HitId::PinAppBtn);
    let pin_pressed = model.pressed == Some(HitId::PinAppBtn);
    draw_pill_button(
        pm,
        l.pin_btn,
        snap.current_in_list(),
        pin_hovered,
        pin_pressed,
        theme,
        scale,
    );

    // 2. Controls Card
    draw_card(pm, l.controls_card, theme, scale);
    draw_segmented(pm, l.method_seg, 3, model.anim.method_seg.value, theme, scale);
    draw_segmented(pm, l.tone_seg, 2, model.anim.tone_seg.value, theme, scale);
    draw_line(
        pm,
        l.controls_card.x + 14.0,
        l.controls_card.y + 100.0,
        l.controls_card.w - 28.0,
        theme.hairline,
        scale,
    );
    draw_switch(
        pm,
        l.bilingual_sw,
        model.anim.bilingual_sw.value,
        model.hovered == Some(HitId::BilingualSwitch),
        theme,
        scale,
    );
    draw_switch(
        pm,
        l.st_sw,
        model.anim.st_sw.value,
        model.hovered == Some(HitId::StWordsSwitch),
        theme,
        scale,
    );
    draw_switch(
        pm,
        l.rshift_sw,
        model.anim.rshift_sw.value,
        model.hovered == Some(HitId::RShiftSwitch),
        theme,
        scale,
    );
    draw_switch(
        pm,
        l.default_off_sw,
        model.anim.default_off_sw.value,
        model.hovered == Some(HitId::DefaultOffSwitch),
        theme,
        scale,
    );
    draw_switch(
        pm,
        l.startup_sw,
        model.anim.startup_sw.value,
        model.hovered == Some(HitId::StartupSwitch),
        theme,
        scale,
    );

    // 3. Apps Card
    draw_card(pm, l.apps_card, theme, scale);
    draw_pill_button(
        pm,
        l.add_app_btn,
        true,
        model.hovered == Some(HitId::OpenAddModalBtn),
        model.pressed == Some(HitId::OpenAddModalBtn),
        theme,
        scale,
    );
    draw_icon_plus(
        pm,
        l.add_app_btn.x + 12.0,
        l.add_app_btn.y + 9.0,
        10.0,
        Rgba(255, 255, 255, 255),
        scale,
    );

    for item in &l.app_items {
        fill_rounded_rect(pm, item.rect, 10.0, theme.bg, scale);
        let del_hov = model.hovered == Some(HitId::RemoveApp(item.index));
        if del_hov {
            fill_rounded_rect(pm, item.del_rect, 8.0, theme.hairline, scale);
        }
        draw_icon_close(
            pm,
            item.del_rect.x + 6.5,
            item.del_rect.y + 7.5,
            9.0,
            if del_hov { theme.text } else { theme.text_muted },
            scale,
        );
    }

    for &(rect, idx) in &l.recent_chips {
        let hov = model.hovered == Some(HitId::AddRecentApp(idx));
        fill_rounded_rect(
            pm,
            rect,
            12.0,
            if hov { theme.chip_hover_bg } else { theme.bg },
            scale,
        );
        stroke_rounded_rect(
            pm,
            rect,
            12.0,
            1.0,
            if hov { theme.link } else { theme.hairline },
            scale,
        );
    }

    // 4. Personal Lexicon Card
    draw_card(pm, l.lex_card, theme, scale);
    draw_icon_chevron(
        pm,
        l.lex_summary.x + l.lex_summary.w - 16.0,
        l.lex_summary.y + 20.0,
        model.lex_open,
        theme.text_muted,
        scale,
    );
    if model.lex_open {
        draw_segmented(
            pm,
            l.lex_type_seg,
            2,
            model.anim.lex_type_seg.value,
            theme,
            scale,
        );
        draw_text_box(
            pm,
            l.lex_input,
            model.focused == FocusField::LexWord,
            theme,
            scale,
        );
        draw_pill_button(
            pm,
            l.lex_save_btn,
            true,
            model.hovered == Some(HitId::LexSaveBtn),
            model.pressed == Some(HitId::LexSaveBtn),
            theme,
            scale,
        );
        for ch in &l.lex_vi_chips {
            fill_rounded_rect(pm, ch.rect, 12.0, theme.bg, scale);
            stroke_rounded_rect(pm, ch.rect, 12.0, 1.0, theme.hairline, scale);
            draw_icon_close(
                pm,
                ch.del_rect.x + 5.0,
                ch.del_rect.y + 7.0,
                8.0,
                theme.text_muted,
                scale,
            );
        }
        for ch in &l.lex_en_chips {
            fill_rounded_rect(pm, ch.rect, 12.0, theme.bg, scale);
            stroke_rounded_rect(pm, ch.rect, 12.0, 1.0, theme.hairline, scale);
            draw_icon_close(
                pm,
                ch.del_rect.x + 5.0,
                ch.del_rect.y + 7.0,
                8.0,
                theme.text_muted,
                scale,
            );
        }
    }

    // 5. Sandbox Card
    draw_card(pm, l.sandbox_card, theme, scale);
    draw_icon_chevron(
        pm,
        l.sandbox_summary.x + l.sandbox_summary.w - 16.0,
        l.sandbox_summary.y + 20.0,
        model.sandbox_open,
        theme.text_muted,
        scale,
    );
    if model.sandbox_open {
        draw_text_box(
            pm,
            l.sandbox_input,
            model.focused == FocusField::Sandbox,
            theme,
            scale,
        );
        draw_pill_button(
            pm,
            l.sandbox_flip_btn,
            false,
            model.hovered == Some(HitId::SandboxFlipBtn),
            model.pressed == Some(HitId::SandboxFlipBtn),
            theme,
            scale,
        );
        fill_rounded_rect(pm, l.sandbox_output, 10.0, theme.bg, scale);
    }

    // Sticky Top Bar (drawn LAST over scrolled content)
    fill_rect(pm, l.top_bar, theme.nav_bg, scale);
    draw_line(
        pm,
        0.0,
        l.top_bar.h - 1.0,
        l.top_bar.w,
        theme.hairline,
        scale,
    );
    draw_icon_keyboard(pm, 14.0, 14.0, theme.text, scale);
    let dot_color = if snap.current_active {
        theme.accent
    } else {
        theme.track_off
    };
    fill_circle(pm, l.hdr_dot.x + 4.0, l.hdr_dot.y + 4.0, 4.0, dot_color, scale);

    if model.hovered == Some(HitId::ReloadBtn) {
        fill_circle(
            pm,
            l.reload_btn.x + 18.0,
            l.reload_btn.y + 18.0,
            16.0,
            theme.hairline,
            scale,
        );
    }
    draw_icon_reload(
        pm,
        l.reload_btn.x + 10.0,
        l.reload_btn.y + 10.0,
        if model.hovered == Some(HitId::ReloadBtn) {
            theme.text
        } else {
            theme.text_muted
        },
        scale,
    );

    if model.hovered == Some(HitId::ThemeBtn) {
        fill_circle(
            pm,
            l.theme_btn.x + 18.0,
            l.theme_btn.y + 18.0,
            16.0,
            theme.hairline,
            scale,
        );
    }
    draw_icon_theme(
        pm,
        l.theme_btn.x + 10.0,
        l.theme_btn.y + 10.0,
        model.dark_mode,
        if model.hovered == Some(HitId::ThemeBtn) {
            theme.text
        } else {
            theme.text_muted
        },
        scale,
    );

    // Subtle scroll indicator on right edge
    if l.max_scroll > 1.0 {
        let track_h = (model.view_h - l.top_bar.h - 16.0).max(40.0);
        let thumb_h = ((model.view_h / (model.view_h + l.max_scroll)) * track_h).clamp(24.0, track_h);
        let frac = model.scroll_y / l.max_scroll;
        let thumb_y = l.top_bar.h + 8.0 + frac * (track_h - thumb_h);
        fill_rounded_rect(
            pm,
            Rect::new(model.view_w - 5.0, thumb_y, 3.0, thumb_h),
            1.5,
            theme.track_off,
            scale,
        );
    }

    // Modal Dialog
    if model.add_modal_open {
        fill_rect(
            pm,
            Rect::new(0.0, 0.0, model.view_w, model.view_h),
            theme.backdrop,
            scale,
        );
        fill_rounded_rect(pm, l.modal_box, CARD_RADIUS, theme.surface, scale);
        stroke_rounded_rect(pm, l.modal_box, CARD_RADIUS, 1.0, theme.hairline, scale);
        if model.hovered == Some(HitId::ModalCloseBtn) {
            fill_circle(
                pm,
                l.modal_close.x + 15.0,
                l.modal_close.y + 15.0,
                14.0,
                theme.hairline,
                scale,
            );
        }
        draw_icon_close(
            pm,
            l.modal_close.x + 9.0,
            l.modal_close.y + 9.0,
            12.0,
            theme.text_muted,
            scale,
        );
        draw_text_box(
            pm,
            l.modal_input,
            model.focused == FocusField::AddApp,
            theme,
            scale,
        );
        draw_pill_button(
            pm,
            l.modal_cancel,
            false,
            model.hovered == Some(HitId::ModalCancelBtn),
            model.pressed == Some(HitId::ModalCancelBtn),
            theme,
            scale,
        );
        draw_pill_button(
            pm,
            l.modal_submit,
            true,
            model.hovered == Some(HitId::ModalSubmitBtn),
            model.pressed == Some(HitId::ModalSubmitBtn),
            theme,
            scale,
        );
    }

    // Toast
    if let Some(tr) = l.toast_rect {
        fill_rounded_rect(pm, tr, 15.0, theme.toast_bg, scale);
    }
}

unsafe fn draw_texts(
    dc: HDC,
    fonts: &FontSet,
    model: &UiModel,
    snap: &UiSnapshot,
    l: &ComputedLayout,
    theme: &Theme,
    scale: f32,
    phys_w: i32,
    phys_h: i32,
) {
    let text_c = theme.text.to_colorref();
    let muted_c = theme.text_muted.to_colorref();
    let link_c = theme.link.to_colorref();
    let white_c = Rgba(255, 255, 255, 255).to_colorref();

    // Pass 1: Scrolled content — clipped strictly below sticky Top Bar and outside Modal box.
    let saved_dc = SaveDC(dc);
    let top_clip = (l.top_bar.h * scale).round() as i32;
    IntersectClipRect(dc, 0, top_clip, phys_w, phys_h);
    if model.add_modal_open {
        let mb = l.modal_box;
        ExcludeClipRect(
            dc,
            (mb.x * scale).round() as i32,
            (mb.y * scale).round() as i32,
            ((mb.x + mb.w) * scale).round() as i32,
            ((mb.y + mb.h) * scale).round() as i32,
        );
    }

    // 1. Status Card
    let sc = l.status_card;
    if sc.y + sc.h > l.top_bar.h {
        let sx = sc.x + 14.0;
        let sw = sc.w - 84.0;
        draw_text(dc, fonts.eyebrow, "CỬA SỔ HIỆN TẠI", Rect::new(sx, sc.y + 12.0, sw, 14.0), muted_c, DT_LEFT, scale);
        let exe_label = if snap.current_exe.is_empty() {
            "Chưa chọn ứng dụng"
        } else {
            &snap.current_exe
        };
        draw_text(dc, fonts.heading, exe_label, Rect::new(sx, sc.y + 28.0, sw, 20.0), text_c, DT_LEFT, scale);
        let sub_label = if snap.current_active {
            if snap.bilingual_auto_restore {
                "Đang bật · Song ngữ tự động"
            } else {
                "Đang bật · Thuần Việt"
            }
        } else {
            "Đang tắt · Pass-through 0.000ms"
        };
        draw_text(dc, fonts.sub, sub_label, Rect::new(sx, sc.y + 49.0, sw, 16.0), muted_c, DT_LEFT, scale);

        let hook_str = if snap.hook_active {
            if snap.latency_count > 0 {
                format!("Hook: Đang gắn · {:.2} µs/phím", snap.latency_mean_us)
            } else {
                "Hook: Đang gắn".to_string()
            }
        } else {
            "Hook: Đã gỡ (0ms)".to_string()
        };
        draw_text(dc, fonts.sub, &hook_str, Rect::new(sx, sc.y + 82.0, sc.w - 134.0, 26.0), muted_c, DT_LEFT, scale);

        let pin_label = if snap.default_policy == AppPolicy::Off {
            if snap.current_in_list() { "Đang tự bật" } else { "+ Tự bật" }
        } else if snap.current_in_list() {
            "Đang loại trừ"
        } else {
            "Loại trừ"
        };
        let pin_color = if snap.current_in_list() || model.hovered == Some(HitId::PinAppBtn) {
            white_c
        } else {
            link_c
        };
        draw_text(dc, fonts.sub, pin_label, l.pin_btn, pin_color, DT_CENTER, scale);
    }

    // 2. Controls Card
    let cc = l.controls_card;
    if cc.y + cc.h > l.top_bar.h {
        let m_w = l.method_seg.w / 3.0;
        draw_text(dc, fonts.body_med, "Simple Telex", Rect::new(l.method_seg.x, l.method_seg.y, m_w, 34.0), text_c, DT_CENTER, scale);
        draw_text(dc, fonts.body_med, "Telex", Rect::new(l.method_seg.x + m_w, l.method_seg.y, m_w, 34.0), text_c, DT_CENTER, scale);
        draw_text(dc, fonts.body_med, "VNI", Rect::new(l.method_seg.x + m_w * 2.0, l.method_seg.y, m_w, 34.0), text_c, DT_CENTER, scale);

        let t_w = l.tone_seg.w / 2.0;
        draw_text(dc, fonts.body_med, "Dấu mới (hòa)", Rect::new(l.tone_seg.x, l.tone_seg.y, t_w, 34.0), text_c, DT_CENTER, scale);
        draw_text(dc, fonts.body_med, "Dấu cũ (hoà)", Rect::new(l.tone_seg.x + t_w, l.tone_seg.y, t_w, 34.0), text_c, DT_CENTER, scale);

        let lx = cc.x + 14.0;
        let lw = cc.w - 82.0;
        let row_y0 = cc.y + 108.0;
        draw_switch_labels(dc, fonts, lx, row_y0, lw, "Song ngữ tự động", "Tự giữ từ tiếng Anh & code", text_c, muted_c, scale);
        draw_switch_labels(dc, fonts, lx, row_y0 + 44.0, lw, "Khôi phục từ đuôi -st", "rust, test, list (gõ ruts để giữ rút)", text_c, muted_c, scale);
        draw_switch_labels(dc, fonts, lx, row_y0 + 88.0, lw, "Nhấn Right Shift lật từ", "Đổi nhanh Việt ⇄ Anh (sẽ ⇄ sex)", text_c, muted_c, scale);
        draw_switch_labels(dc, fonts, lx, row_y0 + 132.0, lw, "Mặc định tắt (0ms Game)", "Chỉ bật hook với app trong danh sách", text_c, muted_c, scale);
        draw_switch_labels(dc, fonts, lx, row_y0 + 176.0, lw, "Khởi động cùng Windows", "Tự mở ở khay hệ thống khi đăng nhập", text_c, muted_c, scale);
    }

    // 3. Apps Card
    let ac = l.apps_card;
    if ac.y + ac.h > l.top_bar.h {
        let title = if snap.default_policy == AppPolicy::Off {
            "Ứng dụng tự bật"
        } else {
            "Ứng dụng loại trừ"
        };
        draw_text(dc, fonts.body_med, title, Rect::new(ac.x + 14.0, ac.y + 12.0, ac.w - 110.0, 19.0), text_c, DT_LEFT, scale);
        let cnt = format!("{} ứng dụng", snap.apps_list.len());
        draw_text(dc, fonts.sub, &cnt, Rect::new(ac.x + 14.0, ac.y + 33.0, ac.w - 110.0, 15.0), muted_c, DT_LEFT, scale);
        draw_text(dc, fonts.sub, "Thêm", Rect::new(l.add_app_btn.x + 18.0, l.add_app_btn.y, l.add_app_btn.w - 22.0, l.add_app_btn.h), white_c, DT_CENTER, scale);

        for item in &l.app_items {
            if let Some(name) = snap.apps_list.get(item.index) {
                draw_text(
                    dc,
                    fonts.sub,
                    name,
                    Rect::new(item.rect.x + 8.0, item.rect.y, item.rect.w - 30.0, item.rect.h),
                    text_c,
                    DT_LEFT,
                    scale,
                );
            }
        }
        for &(rect, idx) in &l.recent_chips {
            if let Some(name) = snap.recent_candidates.get(idx) {
                let label = format!("+ {name}");
                let c = if model.hovered == Some(HitId::AddRecentApp(idx)) {
                    link_c
                } else {
                    muted_c
                };
                draw_text(dc, fonts.sub, &label, rect, c, DT_CENTER, scale);
            }
        }
    }

    // 4. Personal Lexicon Card
    let lc = l.lex_card;
    if lc.y + lc.h > l.top_bar.h {
        draw_text(dc, fonts.body_med, "Ngoại lệ cá nhân", Rect::new(lc.x + 14.0, lc.y + 11.0, lc.w - 48.0, 22.0), text_c, DT_LEFT, scale);
        if model.lex_open {
            let lw2 = l.lex_type_seg.w / 2.0;
            draw_text(dc, fonts.sub, "Luôn là Việt", Rect::new(l.lex_type_seg.x, l.lex_type_seg.y, lw2, 32.0), text_c, DT_CENTER, scale);
            draw_text(dc, fonts.sub, "Luôn là Anh", Rect::new(l.lex_type_seg.x + lw2, l.lex_type_seg.y, lw2, 32.0), text_c, DT_CENTER, scale);
            draw_input_text(
                dc,
                fonts.body_reg,
                l.lex_input,
                &model.lex_input,
                "Từ gốc (vd: rust, sex)",
                model.focused == FocusField::LexWord,
                model.caret_visible,
                text_c,
                muted_c,
                scale,
            );
            draw_text(dc, fonts.sub, "Lưu", l.lex_save_btn, white_c, DT_CENTER, scale);

            let vi_hdr = format!("Luôn là Việt: {}", snap.always_vietnamese.len());
            draw_text(dc, fonts.sub, &vi_hdr, Rect::new(lc.x + 14.0, l.lex_vi_label_y, 200.0, 15.0), muted_c, DT_LEFT, scale);
            for ch in &l.lex_vi_chips {
                if let Some(w) = snap.always_vietnamese.get(ch.index) {
                    draw_text(dc, fonts.sub, w, Rect::new(ch.rect.x + 8.0, ch.rect.y, ch.rect.w - 24.0, ch.rect.h), text_c, DT_LEFT, scale);
                }
            }

            let en_hdr = format!("Luôn là Anh: {}", snap.always_english.len());
            draw_text(dc, fonts.sub, &en_hdr, Rect::new(lc.x + 14.0, l.lex_en_label_y, 200.0, 15.0), muted_c, DT_LEFT, scale);
            for ch in &l.lex_en_chips {
                if let Some(w) = snap.always_english.get(ch.index) {
                    draw_text(dc, fonts.sub, w, Rect::new(ch.rect.x + 8.0, ch.rect.y, ch.rect.w - 24.0, ch.rect.h), text_c, DT_LEFT, scale);
                }
            }
        }
    }

    // 5. Sandbox Card
    let sbc = l.sandbox_card;
    if sbc.y + sbc.h > l.top_bar.h {
        draw_text(dc, fonts.body_med, "Thử gõ nhanh", Rect::new(sbc.x + 14.0, sbc.y + 11.0, sbc.w - 48.0, 22.0), text_c, DT_LEFT, scale);
        if model.sandbox_open {
            draw_input_text(
                dc,
                fonts.body_reg,
                l.sandbox_input,
                &model.sandbox_input,
                "tooi sex fix bug...",
                model.focused == FocusField::Sandbox,
                model.caret_visible,
                text_c,
                muted_c,
                scale,
            );
            let flip_c = if model.hovered == Some(HitId::SandboxFlipBtn) {
                white_c
            } else {
                link_c
            };
            draw_text(dc, fonts.sub, "Lật từ", l.sandbox_flip_btn, flip_c, DT_CENTER, scale);
            let out_txt = if model.sandbox_output.is_empty() {
                "Gõ thử Telex/VNI để kiểm tra..."
            } else {
                &model.sandbox_output
            };
            let out_c = if model.sandbox_output.is_empty() {
                muted_c
            } else {
                text_c
            };
            draw_text(
                dc,
                fonts.body_reg,
                out_txt,
                l.sandbox_output.inset(10.0, 6.0),
                out_c,
                DT_LEFT | DT_WORDBREAK,
                scale,
            );
        }
    }

    // 6. Footer
    let fr = l.footer_rect;
    if fr.y + fr.h > l.top_bar.h {
        draw_text(dc, fonts.sub, "Alt+Z Bật · RShift Lật · Ctrl+Alt+Z Lưu", Rect::new(fr.x + 2.0, fr.y, fr.w - 104.0, fr.h), muted_c, DT_LEFT, scale);
        draw_text(dc, fonts.sub, "Mở config.toml", l.open_cfg_link, link_c, DT_RIGHT, scale);
    }

    RestoreDC(dc, saved_dc);

    // Pass 2: Sticky Top Bar + Modal + Toast (unclipped by scroll area)
    let saved_top = SaveDC(dc);
    if model.add_modal_open {
        let mb = l.modal_box;
        ExcludeClipRect(
            dc,
            (mb.x * scale).round() as i32,
            (mb.y * scale).round() as i32,
            ((mb.x + mb.w) * scale).round() as i32,
            ((mb.y + mb.h) * scale).round() as i32,
        );
    }
    draw_text(
        dc,
        fonts.title,
        "leak-key",
        Rect::new(38.0, 0.0, (l.reload_btn.x - 56.0).max(120.0), l.top_bar.h),
        text_c,
        DT_LEFT,
        scale,
    );
    RestoreDC(dc, saved_top);

    // Modal text
    if model.add_modal_open {
        draw_text(
            dc,
            fonts.heading,
            "Thêm ứng dụng",
            Rect::new(l.modal_box.x + 16.0, l.modal_box.y + 14.0, l.modal_box.w - 60.0, 22.0),
            text_c,
            DT_LEFT,
            scale,
        );
        draw_input_text(
            dc,
            fonts.body_reg,
            l.modal_input,
            &model.add_input,
            "Ví dụ: code.exe hoặc notion.exe",
            model.focused == FocusField::AddApp,
            model.caret_visible,
            text_c,
            muted_c,
            scale,
        );
        let cancel_c = if model.hovered == Some(HitId::ModalCancelBtn) {
            white_c
        } else {
            link_c
        };
        draw_text(dc, fonts.sub, "Hủy", l.modal_cancel, cancel_c, DT_CENTER, scale);
        draw_text(dc, fonts.sub, "Thêm", l.modal_submit, white_c, DT_CENTER, scale);
    }

    // Toast text
    if let (Some(tr), Some(msg)) = (l.toast_rect, model.anim.toast_text.as_deref()) {
        let tc = theme.toast_fg.to_colorref();
        draw_text(dc, fonts.sub, msg, tr, tc, DT_CENTER, scale);
    }
}

unsafe fn draw_switch_labels(
    dc: HDC,
    fonts: &FontSet,
    x: f32,
    y: f32,
    w: f32,
    title: &str,
    sub: &str,
    text_c: COLORREF,
    muted_c: COLORREF,
    scale: f32,
) {
    draw_text(dc, fonts.body_med, title, Rect::new(x, y + 3.0, w, 18.0), text_c, DT_LEFT, scale);
    draw_text(dc, fonts.sub, sub, Rect::new(x, y + 22.0, w, 15.0), muted_c, DT_LEFT, scale);
}

unsafe fn draw_input_text(
    dc: HDC,
    font: HFONT,
    rect: Rect,
    value: &str,
    placeholder: &str,
    focused: bool,
    caret_visible: bool,
    text_c: COLORREF,
    muted_c: COLORREF,
    scale: f32,
) {
    let inner = rect.inset(10.0, 0.0);
    if value.is_empty() {
        let display = if focused && caret_visible { "|" } else { placeholder };
        let color = if focused && caret_visible { text_c } else { muted_c };
        draw_text(dc, font, display, inner, color, DT_LEFT, scale);
    } else if focused && caret_visible {
        let with_caret = format!("{value}|");
        draw_text(dc, font, &with_caret, inner, text_c, DT_LEFT, scale);
    } else {
        draw_text(dc, font, value, inner, text_c, DT_LEFT, scale);
    }
}

unsafe fn draw_text(
    dc: HDC,
    font: HFONT,
    text: &str,
    rect: Rect,
    color: COLORREF,
    align: u32,
    scale: f32,
) {
    if rect.w <= 0.0 || rect.h <= 0.0 {
        return;
    }
    SelectObject(dc, font);
    SetTextColor(dc, color);
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    if wide.is_empty() {
        return;
    }
    let mut r = RECT {
        left: (rect.x * scale).round() as i32,
        top: (rect.y * scale).round() as i32,
        right: ((rect.x + rect.w) * scale).round() as i32,
        bottom: ((rect.y + rect.h) * scale).round() as i32,
    };
    let flags = align | DT_NOPREFIX | DT_END_ELLIPSIS | if (align & DT_WORDBREAK) == 0 {
        DT_SINGLELINE | DT_VCENTER
    } else {
        0
    };
    DrawTextW(dc, wide.as_mut_ptr(), wide.len() as i32, &mut r, flags);
}

unsafe fn measure_text_width_dip(dc: HDC, font: HFONT, text: &str, scale: f32) -> f32 {
    SelectObject(dc, font);
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    if wide.is_empty() {
        return 0.0;
    }
    let mut r = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    DrawTextW(
        dc,
        wide.as_mut_ptr(),
        wide.len() as i32,
        &mut r,
        DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX,
    );
    (r.right - r.left) as f32 / scale.max(0.5)
}

// --- tiny-skia vector primitives ---

fn draw_card(pm: &mut Pixmap, rect: Rect, theme: &Theme, scale: f32) {
    if theme.shadow.3 > 0 {
        let sh = Rect::new(rect.x, rect.y + 2.0, rect.w, rect.h);
        fill_rounded_rect(pm, sh, CARD_RADIUS, theme.shadow, scale);
    }
    fill_rounded_rect(pm, rect, CARD_RADIUS, theme.surface, scale);
    stroke_rounded_rect(pm, rect, CARD_RADIUS, 1.0, theme.hairline, scale);
}

fn draw_pill_button(
    pm: &mut Pixmap,
    rect: Rect,
    primary: bool,
    hovered: bool,
    pressed: bool,
    theme: &Theme,
    scale: f32,
) {
    let r = if pressed { rect.inset(rect.w * 0.02, rect.h * 0.04) } else { rect };
    let radius = r.h * 0.5;
    if primary {
        let bg = if hovered { theme.accent_hover } else { theme.accent };
        fill_rounded_rect(pm, r, radius, bg, scale);
    } else if hovered {
        fill_rounded_rect(pm, r, radius, theme.accent_hover, scale);
    } else {
        stroke_rounded_rect(pm, r, radius, 1.1, theme.link, scale);
    }
}

fn draw_switch(
    pm: &mut Pixmap,
    rect: Rect,
    progress: f32,
    hovered: bool,
    theme: &Theme,
    scale: f32,
) {
    let t = progress.clamp(0.0, 1.0);
    let track_c = Rgba::lerp(
        theme.track_off,
        if hovered { theme.accent_hover } else { theme.accent },
        t,
    );
    fill_rounded_rect(pm, rect, rect.h * 0.5, track_c, scale);

    let knob_r = (rect.h - 6.0) * 0.5;
    let travel = (rect.w - 6.0 - knob_r * 2.0).max(0.0);
    let cx = rect.x + 3.0 + knob_r + progress * travel;
    let cy = rect.y + rect.h * 0.5;
    fill_circle(pm, cx, cy + 0.8, knob_r, Rgba(0, 0, 0, 42), scale);
    fill_circle(pm, cx, cy, knob_r, Rgba(255, 255, 255, 255), scale);
}

fn draw_segmented(
    pm: &mut Pixmap,
    rect: Rect,
    count: usize,
    pos: f32,
    theme: &Theme,
    scale: f32,
) {
    fill_rounded_rect(pm, rect, 10.0, theme.seg_bg, scale);
    let seg_w = (rect.w - 4.0) / (count.max(1) as f32);
    let thumb = Rect::new(rect.x + 2.0 + pos * seg_w, rect.y + 2.0, seg_w, rect.h - 4.0);
    fill_rounded_rect(
        pm,
        Rect::new(thumb.x, thumb.y + 0.8, thumb.w, thumb.h),
        8.0,
        Rgba(0, 0, 0, if theme.dark { 0 } else { 24 }),
        scale,
    );
    fill_rounded_rect(pm, thumb, 8.0, theme.seg_thumb, scale);
}

fn draw_text_box(pm: &mut Pixmap, rect: Rect, focused: bool, theme: &Theme, scale: f32) {
    fill_rounded_rect(pm, rect, 10.0, theme.bg, scale);
    if focused {
        stroke_rounded_rect(pm, rect, 10.0, 1.6, theme.accent, scale);
    } else {
        stroke_rounded_rect(pm, rect, 10.0, 1.0, theme.hairline, scale);
    }
}

fn fill_rect(pm: &mut Pixmap, r: Rect, color: Rgba, scale: f32) {
    let mut pb = PathBuilder::new();
    if let Some(sr) = tiny_skia::Rect::from_xywh(r.x * scale, r.y * scale, r.w * scale, r.h * scale) {
        pb.push_rect(sr);
        if let Some(path) = pb.finish() {
            fill_path(pm, &path, color);
        }
    }
}

fn draw_line(pm: &mut Pixmap, x: f32, y: f32, w: f32, color: Rgba, scale: f32) {
    fill_rect(pm, Rect::new(x, y, w, 1.0 / scale.max(1.0)), color, scale);
}

fn fill_circle(pm: &mut Pixmap, cx: f32, cy: f32, radius: f32, color: Rgba, scale: f32) {
    let mut pb = PathBuilder::new();
    pb.push_circle(cx * scale, cy * scale, radius * scale);
    if let Some(path) = pb.finish() {
        fill_path(pm, &path, color);
    }
}

fn fill_rounded_rect(pm: &mut Pixmap, r: Rect, radius: f32, color: Rgba, scale: f32) {
    if let Some(path) = build_rounded_rect_path(r, radius, scale) {
        fill_path(pm, &path, color);
    }
}

fn stroke_rounded_rect(pm: &mut Pixmap, r: Rect, radius: f32, width: f32, color: Rgba, scale: f32) {
    if let Some(path) = build_rounded_rect_path(r, radius, scale) {
        let mut paint = Paint::default();
        paint.set_color(color.to_skia());
        paint.anti_alias = true;
        let stroke = Stroke {
            width: width * scale,
            ..Stroke::default()
        };
        pm.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }
}

fn fill_path(pm: &mut Pixmap, path: &Path, color: Rgba) {
    let mut paint = Paint::default();
    paint.set_color(color.to_skia());
    paint.anti_alias = true;
    pm.fill_path(path, &paint, FillRule::Winding, Transform::identity(), None);
}

fn build_rounded_rect_path(r: Rect, radius: f32, scale: f32) -> Option<Path> {
    if r.w <= 0.0 || r.h <= 0.0 {
        return None;
    }
    let x = r.x * scale;
    let y = r.y * scale;
    let w = r.w * scale;
    let h = r.h * scale;
    let rad = (radius * scale).min(w * 0.5).min(h * 0.5);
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

fn stroke_icon_path(pm: &mut Pixmap, path: &Path, color: Rgba, width: f32, scale: f32) {
    let mut paint = Paint::default();
    paint.set_color(color.to_skia());
    paint.anti_alias = true;
    let stroke = Stroke {
        width: width * scale,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    };
    pm.stroke_path(path, &paint, &stroke, Transform::identity(), None);
}

fn draw_icon_keyboard(pm: &mut Pixmap, x: f32, y: f32, color: Rgba, scale: f32) {
    stroke_rounded_rect(pm, Rect::new(x, y + 2.0, 17.0, 12.0), 3.0, 1.5, color, scale);
    let mut pb = PathBuilder::new();
    for kx in [x + 4.0, x + 8.5, x + 13.0] {
        pb.move_to(kx * scale, (y + 6.2) * scale);
        pb.line_to((kx + 0.5) * scale, (y + 6.2) * scale);
    }
    pb.move_to((x + 4.5) * scale, (y + 10.2) * scale);
    pb.line_to((x + 12.5) * scale, (y + 10.2) * scale);
    if let Some(p) = pb.finish() {
        stroke_icon_path(pm, &p, color, 1.5, scale);
    }
}

fn draw_icon_plus(pm: &mut Pixmap, x: f32, y: f32, size: f32, color: Rgba, scale: f32) {
    let mut pb = PathBuilder::new();
    let mid = size * 0.5;
    pb.move_to((x + mid) * scale, y * scale);
    pb.line_to((x + mid) * scale, (y + size) * scale);
    pb.move_to(x * scale, (y + mid) * scale);
    pb.line_to((x + size) * scale, (y + mid) * scale);
    if let Some(p) = pb.finish() {
        stroke_icon_path(pm, &p, color, 1.8, scale);
    }
}

fn draw_icon_close(pm: &mut Pixmap, x: f32, y: f32, size: f32, color: Rgba, scale: f32) {
    let mut pb = PathBuilder::new();
    pb.move_to(x * scale, y * scale);
    pb.line_to((x + size) * scale, (y + size) * scale);
    pb.move_to((x + size) * scale, y * scale);
    pb.line_to(x * scale, (y + size) * scale);
    if let Some(p) = pb.finish() {
        stroke_icon_path(pm, &p, color, 1.6, scale);
    }
}

fn draw_icon_chevron(pm: &mut Pixmap, x: f32, y: f32, open: bool, color: Rgba, scale: f32) {
    let mut pb = PathBuilder::new();
    if open {
        pb.move_to((x - 4.0) * scale, (y + 2.5) * scale);
        pb.line_to(x * scale, (y - 1.5) * scale);
        pb.line_to((x + 4.0) * scale, (y + 2.5) * scale);
    } else {
        pb.move_to((x - 4.0) * scale, (y - 1.5) * scale);
        pb.line_to(x * scale, (y + 2.5) * scale);
        pb.line_to((x + 4.0) * scale, (y - 1.5) * scale);
    }
    if let Some(p) = pb.finish() {
        stroke_icon_path(pm, &p, color, 1.6, scale);
    }
}

fn draw_icon_reload(pm: &mut Pixmap, x: f32, y: f32, color: Rgba, scale: f32) {
    let mut pb = PathBuilder::new();
    let cx = x + 8.0;
    let cy = y + 8.0;
    pb.move_to((cx - 5.0) * scale, (cy - 1.0) * scale);
    pb.cubic_to(
        (cx - 5.0) * scale,
        (cy - 6.0) * scale,
        (cx + 4.0) * scale,
        (cy - 6.5) * scale,
        (cx + 5.0) * scale,
        (cy - 1.5) * scale,
    );
    pb.move_to((cx + 5.0) * scale, (cy + 1.5) * scale);
    pb.cubic_to(
        (cx + 4.5) * scale,
        (cy + 6.0) * scale,
        (cx - 4.0) * scale,
        (cy + 6.5) * scale,
        (cx - 5.0) * scale,
        (cy + 2.0) * scale,
    );
    // Arrow head top-right
    pb.move_to((cx + 2.5) * scale, (cy - 1.5) * scale);
    pb.line_to((cx + 5.3) * scale, (cy - 1.2) * scale);
    pb.line_to((cx + 5.5) * scale, (cy - 4.0) * scale);
    if let Some(p) = pb.finish() {
        stroke_icon_path(pm, &p, color, 1.5, scale);
    }
}

fn draw_icon_theme(pm: &mut Pixmap, x: f32, y: f32, dark: bool, color: Rgba, scale: f32) {
    let cx = x + 8.0;
    let cy = y + 8.0;
    if dark {
        // Sun icon when in dark mode (click to switch to light)
        let mut pb = PathBuilder::new();
        pb.push_circle(cx * scale, cy * scale, 3.2 * scale);
        for (dx, dy) in [
            (0.0, -6.0),
            (0.0, 6.0),
            (-6.0, 0.0),
            (6.0, 0.0),
            (-4.2, -4.2),
            (4.2, 4.2),
            (-4.2, 4.2),
            (4.2, -4.2),
        ] {
            pb.move_to((cx + dx * 0.72) * scale, (cy + dy * 0.72) * scale);
            pb.line_to((cx + dx) * scale, (cy + dy) * scale);
        }
        if let Some(p) = pb.finish() {
            stroke_icon_path(pm, &p, color, 1.4, scale);
        }
    } else {
        // Moon crescent when in light mode (click to switch to dark)
        let mut pb = PathBuilder::new();
        pb.move_to((cx + 1.5) * scale, (cy - 5.5) * scale);
        pb.cubic_to(
            (cx - 5.5) * scale,
            (cy - 5.0) * scale,
            (cx - 6.0) * scale,
            (cy + 4.8) * scale,
            (cx + 1.8) * scale,
            (cy + 5.4) * scale,
        );
        pb.cubic_to(
            (cx + 4.2) * scale,
            (cy + 5.5) * scale,
            (cx + 5.8) * scale,
            (cy + 3.6) * scale,
            (cx + 5.2) * scale,
            (cy + 2.0) * scale,
        );
        pb.cubic_to(
            (cx + 1.0) * scale,
            (cy + 3.2) * scale,
            (cx - 1.5) * scale,
            (cy - 1.2) * scale,
            (cx + 1.5) * scale,
            (cy - 5.5) * scale,
        );
        if let Some(p) = pb.finish() {
            stroke_icon_path(pm, &p, color, 1.4, scale);
        }
    }
}

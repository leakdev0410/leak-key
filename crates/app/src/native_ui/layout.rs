use crate::native_ui::theme::Spring;
use config::AppPolicy;
use engine_core::{InputMethod, ToneRule};

pub const WINDOW_W: f32 = 408.0;
pub const WINDOW_H: f32 = 640.0;
pub const TOP_BAR_H: f32 = 44.0;
pub const CARD_RADIUS: f32 = 18.0;
pub const PAD: f32 = 12.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn contains(self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }

    pub fn inset(self, dx: f32, dy: f32) -> Self {
        Self {
            x: self.x + dx,
            y: self.y + dy,
            w: (self.w - 2.0 * dx).max(0.0),
            h: (self.h - 2.0 * dy).max(0.0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusField {
    None,
    AddApp,
    LexWord,
    Sandbox,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitId {
    TopBarBg,
    ReloadBtn,
    ThemeBtn,
    SessionSwitch,
    PinAppBtn,
    MethodSeg(InputMethod),
    ToneSeg(ToneRule),
    BilingualSwitch,
    StWordsSwitch,
    RShiftSwitch,
    DefaultOffSwitch,
    StartupSwitch,
    OpenAddModalBtn,
    RemoveApp(usize),
    AddRecentApp(usize),
    ToggleLexSection,
    LexTypeSeg(bool),
    LexInput,
    LexSaveBtn,
    RemoveLexVi(usize),
    RemoveLexEn(usize),
    ToggleSandboxSection,
    SandboxInput,
    SandboxFlipBtn,
    OpenConfigLink,
    ModalBackdrop,
    ModalCloseBtn,
    ModalInput,
    ModalCancelBtn,
    ModalSubmitBtn,
}

impl HitId {
    pub fn is_text_input(self) -> bool {
        matches!(self, HitId::ModalInput | HitId::LexInput | HitId::SandboxInput)
    }

    pub fn is_interactive_hand(self) -> bool {
        !self.is_text_input() && !matches!(self, HitId::ModalBackdrop | HitId::TopBarBg)
    }
}

#[derive(Debug, Clone)]
pub struct UiSnapshot {
    pub current_exe: String,
    pub current_active: bool,
    pub hook_active: bool,
    pub default_policy: AppPolicy,
    pub input_method: InputMethod,
    pub tone_rule: ToneRule,
    pub bilingual_auto_restore: bool,
    pub auto_restore_st_words: bool,
    pub flip_key_rshift: bool,
    pub startup_enabled: bool,
    pub always_vietnamese: Vec<String>,
    pub always_english: Vec<String>,
    pub apps_list: Vec<String>,
    pub recent_candidates: Vec<String>,
    pub latency_count: u64,
    pub latency_mean_us: f64,
}

impl UiSnapshot {
    pub fn method_index(&self) -> f32 {
        match self.input_method {
            InputMethod::SimpleTelex => 0.0,
            InputMethod::Telex => 1.0,
            InputMethod::Vni => 2.0,
        }
    }

    pub fn tone_index(&self) -> f32 {
        match self.tone_rule {
            ToneRule::Modern => 0.0,
            ToneRule::Classic => 1.0,
        }
    }

    pub fn current_in_list(&self) -> bool {
        !self.current_exe.is_empty() && self.apps_list.iter().any(|a| a == &self.current_exe)
    }
}

#[derive(Debug, Clone)]
pub struct UiAnimState {
    pub session_sw: Spring,
    pub bilingual_sw: Spring,
    pub st_sw: Spring,
    pub rshift_sw: Spring,
    pub default_off_sw: Spring,
    pub startup_sw: Spring,
    pub method_seg: Spring,
    pub tone_seg: Spring,
    pub lex_type_seg: Spring,
    pub toast_text: Option<String>,
    pub toast_ttl: f32,
}

impl Default for UiAnimState {
    fn default() -> Self {
        Self {
            session_sw: Spring::new(0.0),
            bilingual_sw: Spring::new(1.0),
            st_sw: Spring::new(1.0),
            rshift_sw: Spring::new(1.0),
            default_off_sw: Spring::new(1.0),
            startup_sw: Spring::new(0.0),
            method_seg: Spring::new(0.0),
            tone_seg: Spring::new(0.0),
            lex_type_seg: Spring::new(0.0),
            toast_text: None,
            toast_ttl: 0.0,
        }
    }
}

impl UiAnimState {
    pub fn sync_targets(&mut self, snap: &UiSnapshot, lex_is_en: bool, immediate: bool) {
        let s_val = if snap.current_active { 1.0 } else { 0.0 };
        let b_val = if snap.bilingual_auto_restore { 1.0 } else { 0.0 };
        let st_val = if snap.auto_restore_st_words { 1.0 } else { 0.0 };
        let rs_val = if snap.flip_key_rshift { 1.0 } else { 0.0 };
        let df_val = if snap.default_policy == AppPolicy::Off {
            1.0
        } else {
            0.0
        };
        let su_val = if snap.startup_enabled { 1.0 } else { 0.0 };
        let m_val = snap.method_index();
        let t_val = snap.tone_index();
        let lx_val = if lex_is_en { 1.0 } else { 0.0 };

        if immediate {
            self.session_sw.set_immediate(s_val);
            self.bilingual_sw.set_immediate(b_val);
            self.st_sw.set_immediate(st_val);
            self.rshift_sw.set_immediate(rs_val);
            self.default_off_sw.set_immediate(df_val);
            self.startup_sw.set_immediate(su_val);
            self.method_seg.set_immediate(m_val);
            self.tone_seg.set_immediate(t_val);
            self.lex_type_seg.set_immediate(lx_val);
        } else {
            self.session_sw.set_target(s_val);
            self.bilingual_sw.set_target(b_val);
            self.st_sw.set_target(st_val);
            self.rshift_sw.set_target(rs_val);
            self.default_off_sw.set_target(df_val);
            self.startup_sw.set_target(su_val);
            self.method_seg.set_target(m_val);
            self.tone_seg.set_target(t_val);
            self.lex_type_seg.set_target(lx_val);
        }
    }

    pub fn show_toast(&mut self, msg: impl Into<String>) {
        self.toast_text = Some(msg.into());
        self.toast_ttl = 2.2;
    }

    pub fn step(&mut self, dt: f32) -> bool {
        let mut active = false;
        active |= self.session_sw.step(dt);
        active |= self.bilingual_sw.step(dt);
        active |= self.st_sw.step(dt);
        active |= self.rshift_sw.step(dt);
        active |= self.default_off_sw.step(dt);
        active |= self.startup_sw.step(dt);
        active |= self.method_seg.step(dt);
        active |= self.tone_seg.step(dt);
        active |= self.lex_type_seg.step(dt);

        if self.toast_text.is_some() {
            self.toast_ttl -= dt;
            if self.toast_ttl <= 0.0 {
                self.toast_text = None;
                self.toast_ttl = 0.0;
            } else {
                active = true;
            }
        }
        active
    }
}

#[derive(Debug, Clone)]
pub struct UiModel {
    pub view_w: f32,
    pub view_h: f32,
    pub scroll_y: f32,
    pub lex_open: bool,
    pub sandbox_open: bool,
    pub add_modal_open: bool,
    pub add_input: String,
    pub lex_input: String,
    pub lex_is_en: bool,
    pub sandbox_input: String,
    pub sandbox_output: String,
    pub sandbox_flipped: bool,
    pub focused: FocusField,
    pub caret_visible: bool,
    pub hovered: Option<HitId>,
    pub pressed: Option<HitId>,
    pub dark_mode: bool,
    pub anim: UiAnimState,
}

impl UiModel {
    pub fn new(dark_mode: bool) -> Self {
        Self {
            view_w: WINDOW_W,
            view_h: WINDOW_H,
            scroll_y: 0.0,
            lex_open: false,
            sandbox_open: false,
            add_modal_open: false,
            add_input: String::new(),
            lex_input: String::new(),
            lex_is_en: false,
            sandbox_input: String::new(),
            sandbox_output: String::new(),
            sandbox_flipped: false,
            focused: FocusField::None,
            caret_visible: true,
            hovered: None,
            pressed: None,
            dark_mode,
            anim: UiAnimState::default(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct AppItemLayout {
    pub rect: Rect,
    pub del_rect: Rect,
    pub index: usize,
}

#[derive(Debug, Clone)]
pub struct LexChipLayout {
    pub rect: Rect,
    pub del_rect: Rect,
    pub index: usize,
}

#[derive(Debug, Clone)]
pub struct ComputedLayout {
    pub top_bar: Rect,
    pub hdr_dot: Rect,
    pub reload_btn: Rect,
    pub theme_btn: Rect,

    pub status_card: Rect,
    pub session_sw: Rect,
    pub pin_btn: Rect,

    pub controls_card: Rect,
    pub method_seg: Rect,
    pub tone_seg: Rect,
    pub bilingual_sw: Rect,
    pub st_sw: Rect,
    pub rshift_sw: Rect,
    pub default_off_sw: Rect,
    pub startup_sw: Rect,

    pub apps_card: Rect,
    pub add_app_btn: Rect,
    pub app_items: Vec<AppItemLayout>,
    pub recent_chips: Vec<(Rect, usize)>,

    pub lex_card: Rect,
    pub lex_summary: Rect,
    pub lex_type_seg: Rect,
    pub lex_input: Rect,
    pub lex_save_btn: Rect,
    pub lex_vi_label_y: f32,
    pub lex_vi_chips: Vec<LexChipLayout>,
    pub lex_en_label_y: f32,
    pub lex_en_chips: Vec<LexChipLayout>,

    pub sandbox_card: Rect,
    pub sandbox_summary: Rect,
    pub sandbox_input: Rect,
    pub sandbox_flip_btn: Rect,
    pub sandbox_output: Rect,

    pub footer_rect: Rect,
    pub open_cfg_link: Rect,

    pub modal_box: Rect,
    pub modal_close: Rect,
    pub modal_input: Rect,
    pub modal_cancel: Rect,
    pub modal_submit: Rect,

    pub toast_rect: Option<Rect>,
    pub max_scroll: f32,
    pub hit_rects: Vec<(Rect, HitId)>,
}

pub fn compute_layout(model: &UiModel, snap: &UiSnapshot) -> ComputedLayout {
    let vw = model.view_w.max(320.0);
    let vh = model.view_h.max(320.0);
    let card_x = PAD;
    let card_w = vw - PAD * 2.0;
    let inner_x = card_x + 14.0;
    let inner_w = card_w - 28.0;

    // First pass: measure total content height to clamp scroll_y accurately.
    let status_h = 120.0;
    let controls_h = 340.0;

    let app_rows = (snap.apps_list.len() + 1) / 2;
    let apps_grid_h = if app_rows == 0 {
        0.0
    } else {
        (app_rows as f32) * 36.0 - 6.0
    };
    let recent_rows_h = layout_chip_rows(&snap.recent_candidates, inner_w, 0.0, 0.0, true).1;
    let apps_h = 58.0
        + apps_grid_h
        + if recent_rows_h > 0.0 {
            10.0 + recent_rows_h
        } else {
            0.0
        }
        + 14.0;

    let lex_vi_h = layout_lex_chips(&snap.always_vietnamese, inner_w, 0.0, 0.0).1;
    let lex_en_h = layout_lex_chips(&snap.always_english, inner_w, 0.0, 0.0).1;
    let lex_h = if model.lex_open {
        152.0 + lex_vi_h.max(22.0) + 10.0 + 20.0 + lex_en_h.max(22.0) + 14.0
    } else {
        44.0
    };

    let sandbox_h = if model.sandbox_open { 150.0 } else { 44.0 };
    let footer_h = 28.0;

    let total_content_h =
        TOP_BAR_H + 10.0 + status_h + 10.0 + controls_h + 10.0 + apps_h + 10.0 + lex_h + 10.0 + sandbox_h + 10.0 + footer_h + 14.0;
    let max_scroll = (total_content_h - vh).max(0.0);
    let scroll_y = model.scroll_y.clamp(0.0, max_scroll);

    // Sticky top bar
    let top_bar = Rect::new(0.0, 0.0, vw, TOP_BAR_H);
    let hdr_dot = Rect::new(116.0, 18.0, 8.0, 8.0);
    let theme_btn = Rect::new(vw - 44.0, 4.0, 36.0, 36.0);
    let reload_btn = Rect::new(vw - 82.0, 4.0, 36.0, 36.0);

    let mut hit_rects: Vec<(Rect, HitId)> = Vec::with_capacity(64);
    let mut y = TOP_BAR_H + 10.0 - scroll_y;

    // 1. Status Card
    let status_card = Rect::new(card_x, y, card_w, status_h);
    let session_sw = Rect::new(inner_x + inner_w - 44.0, y + 24.0, 44.0, 26.0);
    let pin_btn = Rect::new(inner_x + inner_w - 102.0, y + 81.0, 102.0, 28.0);
    hit_rects.push((session_sw.inset(-4.0, -8.0), HitId::SessionSwitch));
    hit_rects.push((pin_btn, HitId::PinAppBtn));
    y += status_h + 10.0;

    // 2. Controls Card
    let controls_card = Rect::new(card_x, y, card_w, controls_h);
    let method_seg = Rect::new(inner_x, y + 14.0, inner_w, 34.0);
    let seg_w3 = (inner_w - 4.0) / 3.0;
    hit_rects.push((Rect::new(method_seg.x + 2.0, method_seg.y, seg_w3, 34.0), HitId::MethodSeg(InputMethod::SimpleTelex)));
    hit_rects.push((Rect::new(method_seg.x + 2.0 + seg_w3, method_seg.y, seg_w3, 34.0), HitId::MethodSeg(InputMethod::Telex)));
    hit_rects.push((Rect::new(method_seg.x + 2.0 + seg_w3 * 2.0, method_seg.y, seg_w3, 34.0), HitId::MethodSeg(InputMethod::Vni)));

    let tone_seg = Rect::new(inner_x, y + 56.0, inner_w, 34.0);
    let seg_w2 = (inner_w - 4.0) / 2.0;
    hit_rects.push((Rect::new(tone_seg.x + 2.0, tone_seg.y, seg_w2, 34.0), HitId::ToneSeg(ToneRule::Modern)));
    hit_rects.push((Rect::new(tone_seg.x + 2.0 + seg_w2, tone_seg.y, seg_w2, 34.0), HitId::ToneSeg(ToneRule::Classic)));

    let sw_x = inner_x + inner_w - 44.0;
    let row_y0 = y + 108.0;
    let bilingual_sw = Rect::new(sw_x, row_y0 + 8.0, 44.0, 26.0);
    let st_sw = Rect::new(sw_x, row_y0 + 44.0 + 8.0, 44.0, 26.0);
    let rshift_sw = Rect::new(sw_x, row_y0 + 88.0 + 8.0, 44.0, 26.0);
    let default_off_sw = Rect::new(sw_x, row_y0 + 132.0 + 8.0, 44.0, 26.0);
    let startup_sw = Rect::new(sw_x, row_y0 + 176.0 + 8.0, 44.0, 26.0);

    hit_rects.push((Rect::new(inner_x, row_y0, inner_w, 42.0), HitId::BilingualSwitch));
    hit_rects.push((Rect::new(inner_x, row_y0 + 44.0, inner_w, 42.0), HitId::StWordsSwitch));
    hit_rects.push((Rect::new(inner_x, row_y0 + 88.0, inner_w, 42.0), HitId::RShiftSwitch));
    hit_rects.push((Rect::new(inner_x, row_y0 + 132.0, inner_w, 42.0), HitId::DefaultOffSwitch));
    hit_rects.push((Rect::new(inner_x, row_y0 + 176.0, inner_w, 42.0), HitId::StartupSwitch));
    y += controls_h + 10.0;

    // 3. Apps Card
    let apps_card = Rect::new(card_x, y, card_w, apps_h);
    let add_app_btn = Rect::new(inner_x + inner_w - 76.0, y + 15.0, 76.0, 28.0);
    hit_rects.push((add_app_btn, HitId::OpenAddModalBtn));

    let mut app_items = Vec::with_capacity(snap.apps_list.len());
    let mut cy = y + 58.0;
    if app_rows > 0 {
        let col_gap = 6.0;
        let col_w = (inner_w - col_gap) / 2.0;
        for (idx, _) in snap.apps_list.iter().enumerate() {
            let row = idx / 2;
            let col = idx % 2;
            let ix = inner_x + (col as f32) * (col_w + col_gap);
            let iy = cy + (row as f32) * 36.0;
            let rect = Rect::new(ix, iy, col_w, 30.0);
            let del_rect = Rect::new(ix + col_w - 24.0, iy + 3.0, 22.0, 24.0);
            hit_rects.push((del_rect, HitId::RemoveApp(idx)));
            app_items.push(AppItemLayout {
                rect,
                del_rect,
                index: idx,
            });
        }
        cy += apps_grid_h;
    }

    let mut recent_chips = Vec::new();
    if !snap.recent_candidates.is_empty() {
        cy += 10.0;
        let (chips, _) = layout_chip_rows(&snap.recent_candidates, inner_w, inner_x, cy, true);
        for (idx, r) in chips.into_iter().enumerate() {
            hit_rects.push((r, HitId::AddRecentApp(idx)));
            recent_chips.push((r, idx));
        }
    }
    y += apps_h + 10.0;

    // 4. Personal Lexicon Card (collapsible)
    let lex_card = Rect::new(card_x, y, card_w, lex_h);
    let lex_summary = Rect::new(inner_x, y + 2.0, inner_w, 40.0);
    hit_rects.push((lex_summary, HitId::ToggleLexSection));

    let lex_type_seg = Rect::new(inner_x, y + 48.0, inner_w, 32.0);
    let lex_input = Rect::new(inner_x, y + 88.0, inner_w - 68.0, 34.0);
    let lex_save_btn = Rect::new(inner_x + inner_w - 60.0, y + 88.0, 60.0, 34.0);
    let lex_vi_label_y = y + 132.0;
    let (lex_vi_chips, actual_vi_h) = layout_lex_chips(
        &snap.always_vietnamese,
        inner_w,
        inner_x,
        lex_vi_label_y + 20.0,
    );
    let lex_en_label_y = lex_vi_label_y + 20.0 + actual_vi_h.max(22.0) + 10.0;
    let (lex_en_chips, _) = layout_lex_chips(
        &snap.always_english,
        inner_w,
        inner_x,
        lex_en_label_y + 20.0,
    );

    if model.lex_open {
        let lw2 = (inner_w - 4.0) / 2.0;
        hit_rects.push((Rect::new(lex_type_seg.x + 2.0, lex_type_seg.y, lw2, 32.0), HitId::LexTypeSeg(false)));
        hit_rects.push((Rect::new(lex_type_seg.x + 2.0 + lw2, lex_type_seg.y, lw2, 32.0), HitId::LexTypeSeg(true)));
        hit_rects.push((lex_input, HitId::LexInput));
        hit_rects.push((lex_save_btn, HitId::LexSaveBtn));
        for ch in &lex_vi_chips {
            hit_rects.push((ch.del_rect, HitId::RemoveLexVi(ch.index)));
        }
        for ch in &lex_en_chips {
            hit_rects.push((ch.del_rect, HitId::RemoveLexEn(ch.index)));
        }
    }
    y += lex_h + 10.0;

    // 5. Live Typing Sandbox Card (collapsible)
    let sandbox_card = Rect::new(card_x, y, card_w, sandbox_h);
    let sandbox_summary = Rect::new(inner_x, y + 2.0, inner_w, 40.0);
    hit_rects.push((sandbox_summary, HitId::ToggleSandboxSection));
    let sandbox_input = Rect::new(inner_x, y + 48.0, inner_w - 72.0, 34.0);
    let sandbox_flip_btn = Rect::new(inner_x + inner_w - 64.0, y + 48.0, 64.0, 34.0);
    let sandbox_output = Rect::new(inner_x, y + 90.0, inner_w, 46.0);
    if model.sandbox_open {
        hit_rects.push((sandbox_input, HitId::SandboxInput));
        hit_rects.push((sandbox_flip_btn, HitId::SandboxFlipBtn));
    }
    y += sandbox_h + 10.0;

    // 6. Footer
    let footer_rect = Rect::new(card_x, y, card_w, footer_h);
    let open_cfg_link = Rect::new(card_x + card_w - 98.0, y, 98.0, 26.0);
    hit_rects.push((open_cfg_link, HitId::OpenConfigLink));

    // Sticky top bar blocks clicks to scrolled content beneath it!
    hit_rects.push((top_bar, HitId::TopBarBg));
    hit_rects.push((reload_btn, HitId::ReloadBtn));
    hit_rects.push((theme_btn, HitId::ThemeBtn));

    // Modal overlay (captures everything when open)
    let modal_w = (vw - 36.0).min(340.0);
    let modal_h = 154.0;
    let modal_box = Rect::new((vw - modal_w) * 0.5, (vh - modal_h) * 0.44, modal_w, modal_h);
    let modal_close = Rect::new(modal_box.x + modal_w - 40.0, modal_box.y + 10.0, 30.0, 30.0);
    let modal_input = Rect::new(modal_box.x + 16.0, modal_box.y + 52.0, modal_w - 32.0, 36.0);
    let modal_submit = Rect::new(modal_box.x + modal_w - 92.0, modal_box.y + 104.0, 76.0, 32.0);
    let modal_cancel = Rect::new(modal_submit.x - 80.0, modal_box.y + 104.0, 72.0, 32.0);

    if model.add_modal_open {
        hit_rects.push((Rect::new(0.0, 0.0, vw, vh), HitId::ModalBackdrop));
        hit_rects.push((modal_close, HitId::ModalCloseBtn));
        hit_rects.push((modal_input, HitId::ModalInput));
        hit_rects.push((modal_cancel, HitId::ModalCancelBtn));
        hit_rects.push((modal_submit, HitId::ModalSubmitBtn));
    }

    let toast_rect = model.anim.toast_text.as_ref().map(|t| {
        let tw = ((t.chars().count() as f32) * 6.5 + 28.0).clamp(120.0, vw - 32.0);
        Rect::new((vw - tw) * 0.5, vh - 44.0, tw, 30.0)
    });

    ComputedLayout {
        top_bar,
        hdr_dot,
        reload_btn,
        theme_btn,
        status_card,
        session_sw,
        pin_btn,
        controls_card,
        method_seg,
        tone_seg,
        bilingual_sw,
        st_sw,
        rshift_sw,
        default_off_sw,
        startup_sw,
        apps_card,
        add_app_btn,
        app_items,
        recent_chips,
        lex_card,
        lex_summary,
        lex_type_seg,
        lex_input,
        lex_save_btn,
        lex_vi_label_y,
        lex_vi_chips,
        lex_en_label_y,
        lex_en_chips,
        sandbox_card,
        sandbox_summary,
        sandbox_input,
        sandbox_flip_btn,
        sandbox_output,
        footer_rect,
        open_cfg_link,
        modal_box,
        modal_close,
        modal_input,
        modal_cancel,
        modal_submit,
        toast_rect,
        max_scroll,
        hit_rects,
    }
}

pub fn hit_test(layout: &ComputedLayout, px: f32, py: f32) -> Option<HitId> {
    for &(rect, id) in layout.hit_rects.iter().rev() {
        if rect.contains(px, py) {
            return Some(id);
        }
    }
    None
}

fn layout_chip_rows(
    items: &[String],
    max_w: f32,
    start_x: f32,
    start_y: f32,
    prefix_plus: bool,
) -> (Vec<Rect>, f32) {
    if items.is_empty() {
        return (Vec::new(), 0.0);
    }
    let mut rects = Vec::with_capacity(items.len());
    let mut cx = start_x;
    let mut cy = start_y;
    let row_h = 24.0;
    let gap = 6.0;

    for item in items {
        let chars = item.chars().count() + if prefix_plus { 2 } else { 0 };
        let w = ((chars as f32) * 6.5 + 18.0).min(max_w);
        if cx > start_x && (cx - start_x + w) > max_w {
            cx = start_x;
            cy += row_h + gap;
        }
        rects.push(Rect::new(cx, cy, w, row_h));
        cx += w + gap;
    }

    (rects, (cy - start_y) + row_h)
}

fn layout_lex_chips(items: &[String], max_w: f32, start_x: f32, start_y: f32) -> (Vec<LexChipLayout>, f32) {
    if items.is_empty() {
        return (Vec::new(), 0.0);
    }
    let mut out = Vec::with_capacity(items.len());
    let mut cx = start_x;
    let mut cy = start_y;
    let row_h = 24.0;
    let gap = 6.0;

    for (idx, word) in items.iter().enumerate() {
        let w = ((word.chars().count() as f32) * 6.8 + 30.0).min(max_w);
        if cx > start_x && (cx - start_x + w) > max_w {
            cx = start_x;
            cy += row_h + gap;
        }
        let rect = Rect::new(cx, cy, w, row_h);
        let del_rect = Rect::new(cx + w - 20.0, cy + 1.0, 18.0, 22.0);
        out.push(LexChipLayout {
            rect,
            del_rect,
            index: idx,
        });
        cx += w + gap;
    }

    (out, (cy - start_y) + row_h)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_snap() -> UiSnapshot {
        UiSnapshot {
            current_exe: "chrome.exe".to_string(),
            current_active: true,
            hook_active: true,
            default_policy: AppPolicy::Off,
            input_method: InputMethod::SimpleTelex,
            tone_rule: ToneRule::Modern,
            bilingual_auto_restore: true,
            auto_restore_st_words: true,
            flip_key_rshift: true,
            startup_enabled: false,
            always_vietnamese: vec!["sẽ".to_string()],
            always_english: vec!["rust".to_string()],
            apps_list: vec![
                "chrome.exe".to_string(),
                "discord.exe".to_string(),
                "zalo.exe".to_string(),
            ],
            recent_candidates: vec!["code.exe".to_string()],
            latency_count: 100,
            latency_mean_us: 0.25,
        }
    }

    #[test]
    fn layout_cards_do_not_overlap_and_hit_testing_works() {
        let snap = sample_snap();
        let mut model = UiModel::new(false);
        let layout = compute_layout(&model, &snap);

        assert!(layout.status_card.y >= layout.top_bar.y + layout.top_bar.h);
        assert!(layout.controls_card.y >= layout.status_card.y + layout.status_card.h);
        assert!(layout.apps_card.y >= layout.controls_card.y + layout.controls_card.h);
        assert!(layout.lex_card.y >= layout.apps_card.y + layout.apps_card.h);
        assert!(layout.sandbox_card.y >= layout.lex_card.y + layout.lex_card.h);

        // Hit-test Telex segment
        let tx = layout.method_seg.x + layout.method_seg.w * 0.5;
        let ty = layout.method_seg.y + layout.method_seg.h * 0.5;
        assert_eq!(hit_test(&layout, tx, ty), Some(HitId::MethodSeg(InputMethod::Telex)));

        // Modal captures hits over background controls
        model.add_modal_open = true;
        let modal_layout = compute_layout(&model, &snap);
        assert_eq!(hit_test(&modal_layout, tx, ty), Some(HitId::ModalBackdrop));
        let sub_x = modal_layout.modal_submit.x + 10.0;
        let sub_y = modal_layout.modal_submit.y + 10.0;
        assert_eq!(hit_test(&modal_layout, sub_x, sub_y), Some(HitId::ModalSubmitBtn));

        // Scrolled content beneath sticky top bar must be blocked by TopBarBg
        model.add_modal_open = false;
        model.scroll_y = 80.0;
        let scrolled = compute_layout(&model, &snap);
        assert_eq!(hit_test(&scrolled, 200.0, 20.0), Some(HitId::TopBarBg));
    }
}

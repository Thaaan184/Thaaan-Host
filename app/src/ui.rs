//! Pure-Rust 2-Pane Studio Workspace UI (`style.ai.id`-inspired Obsidian / Light palette)
//! with floating capsule top header, channel rail, segmented routing pills, searchable 2-column
//! plugin browser, and 4-step bilingual Guided Onboarding.

use crate::i18n::{tr, Lang};
use crate::renderer::{
    draw_icon_check, draw_icon_chevron_down, draw_icon_chevron_up, draw_icon_close,
    draw_icon_folder, draw_icon_moon, draw_icon_plus, draw_icon_search, draw_icon_sliders,
    draw_icon_sun, draw_rgba_icon, draw_soft_shadow, draw_top_specular, fill_circle, fill_rect,
    fill_rect_alpha, fill_rounded_rect, fill_rounded_rect_alpha, stroke_rounded_rect_alpha,
    FontFace, Renderer, Rgb,
};
use asio_insert::AsioStatusSnapshot;
use plugin_host::{HostConfig, PluginDescriptor, PluginFormat};
use tiny_skia::Pixmap;
use vm_bridge::VmStatusSnapshot;

#[derive(Clone, Copy)]
struct ThemePalette {
    dark: bool,
    canvas: Rgb,
    surface: Rgb,
    elevated: Rgb,
    recessed: Rgb,
    hover: Rgb,
    pill_active: Rgb,
    border_subtle: (Rgb, u8),
    border_strong: (Rgb, u8),
    border_selected: (Rgb, u8),
    divider: (Rgb, u8),
    specular_alpha: u8,
    shadow_alpha: u8,
    text_primary: Rgb,
    text_secondary: Rgb,
    text_muted: Rgb,
    cta_bg: Rgb,
    cta_fg: Rgb,
    cta_hover: Rgb,
    ok_bg: (Rgb, u8),
    ok_fg: Rgb,
    ok_dot: Rgb,
    sky_bg: (Rgb, u8),
    sky_fg: Rgb,
    amber_bg: (Rgb, u8),
    amber_fg: Rgb,
    amber_dot: Rgb,
    clip_bg: (Rgb, u8),
    clip_fg: Rgb,
    clip_dot: Rgb,
    backdrop: (Rgb, u8),
}

const DARK: ThemePalette = ThemePalette {
    dark: true,
    canvas: Rgb(0x09, 0x09, 0x0B),
    surface: Rgb(0x11, 0x11, 0x15),
    elevated: Rgb(0x19, 0x19, 0x20),
    recessed: Rgb(0x0C, 0x0C, 0x0F),
    hover: Rgb(0x1F, 0x1F, 0x27),
    pill_active: Rgb(0x28, 0x28, 0x33),
    border_subtle: (Rgb(0xFF, 0xFF, 0xFF), 20),
    border_strong: (Rgb(0xFF, 0xFF, 0xFF), 46),
    border_selected: (Rgb(0xFF, 0xFF, 0xFF), 92),
    divider: (Rgb(0xFF, 0xFF, 0xFF), 18),
    specular_alpha: 24,
    shadow_alpha: 48,
    text_primary: Rgb(0xFA, 0xFA, 0xFA),
    text_secondary: Rgb(0xA1, 0xA1, 0xAA),
    text_muted: Rgb(0x71, 0x71, 0x7A),
    cta_bg: Rgb(0xFF, 0xFF, 0xFF),
    cta_fg: Rgb(0x09, 0x09, 0x0B),
    cta_hover: Rgb(0xE4, 0xE4, 0xE7),
    ok_bg: (Rgb(0x22, 0xC5, 0x5E), 36),
    ok_fg: Rgb(0x4A, 0xDE, 0x80),
    ok_dot: Rgb(0x22, 0xC5, 0x5E),
    sky_bg: (Rgb(0x38, 0xBD, 0xF8), 34),
    sky_fg: Rgb(0x38, 0xBD, 0xF8),
    amber_bg: (Rgb(0xF5, 0x9E, 0x0B), 36),
    amber_fg: Rgb(0xFB, 0xBF, 0x24),
    amber_dot: Rgb(0xF5, 0x9E, 0x0B),
    clip_bg: (Rgb(0xEF, 0x44, 0x44), 40),
    clip_fg: Rgb(0xFC, 0xA5, 0xA5),
    clip_dot: Rgb(0xEF, 0x44, 0x44),
    backdrop: (Rgb(0x00, 0x00, 0x00), 185),
};

const LIGHT: ThemePalette = ThemePalette {
    dark: false,
    canvas: Rgb(0xF4, 0xF5, 0xF8),
    surface: Rgb(0xFF, 0xFF, 0xFF),
    elevated: Rgb(0xFF, 0xFF, 0xFF),
    recessed: Rgb(0xEC, 0xEF, 0xF4),
    hover: Rgb(0xE9, 0xEC, 0xF2),
    pill_active: Rgb(0xFF, 0xFF, 0xFF),
    border_subtle: (Rgb(0x0F, 0x17, 0x2A), 22),
    border_strong: (Rgb(0x0F, 0x17, 0x2A), 50),
    border_selected: (Rgb(0x09, 0x09, 0x0B), 88),
    divider: (Rgb(0x0F, 0x17, 0x2A), 18),
    specular_alpha: 0,
    shadow_alpha: 16,
    text_primary: Rgb(0x09, 0x09, 0x0B),
    text_secondary: Rgb(0x47, 0x55, 0x69),
    text_muted: Rgb(0x64, 0x74, 0x8B),
    cta_bg: Rgb(0x09, 0x09, 0x0B),
    cta_fg: Rgb(0xFF, 0xFF, 0xFF),
    cta_hover: Rgb(0x27, 0x27, 0x2A),
    ok_bg: (Rgb(0x16, 0xA3, 0x4A), 28),
    ok_fg: Rgb(0x15, 0x80, 0x3D),
    ok_dot: Rgb(0x16, 0xA3, 0x4A),
    sky_bg: (Rgb(0x02, 0x84, 0xC7), 26),
    sky_fg: Rgb(0x03, 0x69, 0xA1),
    amber_bg: (Rgb(0xD9, 0x77, 0x06), 28),
    amber_fg: Rgb(0xB4, 0x53, 0x09),
    amber_dot: Rgb(0xD9, 0x77, 0x06),
    clip_bg: (Rgb(0xDC, 0x26, 0x26), 26),
    clip_fg: Rgb(0xB9, 0x1C, 0x1C),
    clip_dot: Rgb(0xDC, 0x26, 0x26),
    backdrop: (Rgb(0x0F, 0x17, 0x2A), 108),
};

const STRIP_CHANNELS: [&str; 3] = ["1-2", "3-4", "5-6"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowserFilter {
    All,
    Vst3,
    Vst2,
}

#[derive(Debug, Clone)]
pub struct HitRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub action: UiAction,
}

impl HitRect {
    #[inline]
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UiAction {
    ReconnectAsio,
    LaunchVm,
    ToggleTheme,
    ToggleAutostart,
    OpenSetup,
    ScanPlugins,
    ToggleBypassAll,
    SelectStrip(usize),
    ToggleVmField { strip: usize, field: &'static str, next: bool },
    ToggleStripSleep { strip: usize, next: bool },
    ToggleSlotBypass { strip: usize, slot_id: String, next: bool },
    OpenSlotUi { strip: usize, slot_id: String },
    MoveSlot { strip: usize, slot_id: String, delta: i32 },
    RemoveSlot { strip: usize, slot_id: String },
    ToggleBrowser { strip: usize },
    SetBrowserFilter(BrowserFilter),
    FocusBrowserInput,
    AddPlugin { strip: usize, plugin_idx: usize },
    ToggleFoldersDrawer,
    CloseFoldersDrawer,
    FocusFolderInput,
    AddFolder,
    RemoveFolder(String),
    // Setup / Onboarding Modal actions
    CloseModal,
    SetLang(Lang),
    WizardStep(u8),
    WizardLaunchVm,
    WizardRecheck,
    WizardToggleStrip(usize),
    WizardAutoConnect,
    WizardOpenVst3Folder,
    WizardFinish,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Ok,
    Err,
}

#[derive(Debug, Clone)]
pub struct IntegrationSnapshot {
    pub vm_installed: bool,
    pub driver_registered: bool,
    pub vm_running: bool,
    pub vm_type: String,
    pub insert_supported: bool,
    pub asio_connected: bool,
    pub conflicting_host: Option<String>,
    pub has_thaaan_amp: bool,
    pub vst3_dir: String,
}

impl Default for IntegrationSnapshot {
    fn default() -> Self {
        Self {
            vm_installed: false,
            driver_registered: false,
            vm_running: false,
            vm_type: String::new(),
            insert_supported: true,
            asio_connected: false,
            conflicting_host: None,
            has_thaaan_amp: false,
            vst3_dir: String::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextFocus {
    None,
    BrowserSearch,
    FolderPath,
}

pub struct UiState {
    pub lang: Lang,
    pub dark_mode: bool,
    pub selected_strip: usize,
    pub asio: AsioStatusSnapshot,
    pub vm: VmStatusSnapshot,
    pub rack: HostConfig,
    pub sleeping: [bool; 3],
    pub autostart_enabled: bool,
    pub scanned_plugins: Vec<PluginDescriptor>,
    pub scanning: bool,

    // Embedded 32x32 brand mark RGBA
    pub icon_rgba: Vec<u8>,
    pub icon_w: u32,
    pub icon_h: u32,

    // Interactive state
    pub hover_pos: (f32, f32),
    pub open_browser_strip: Option<usize>,
    pub browser_query: String,
    pub browser_filter: BrowserFilter,
    pub browser_scroll: f32,
    pub folders_open: bool,
    pub folder_input: String,
    pub text_focus: TextFocus,
    pub strip_scroll: [f32; 3],

    // 4-step Guided Onboarding & Setup Modal
    pub modal_open: bool,
    pub wizard_step: u8,
    pub integration: IntegrationSnapshot,
    pub wizard_strip_checks: [bool; 3],
    pub wizard_checks_initialized: bool,
    pub wizard_connecting: bool,
    pub wizard_result: Option<(String, ToastKind)>,

    // Smoothed meter visuals
    pub meter_in: [f32; 3],
    pub meter_out: [f32; 3],
    pub peak_in: [f32; 3],
    pub peak_out: [f32; 3],

    // Toast
    pub toast: Option<(String, ToastKind, f32)>,

    // Hit map for last rendered frame (in logical pixels)
    pub hits: Vec<HitRect>,
}

impl UiState {
    pub fn new(
        lang: Lang,
        dark_mode: bool,
        asio: AsioStatusSnapshot,
        vm: VmStatusSnapshot,
        rack: HostConfig,
        icon_rgba: Vec<u8>,
        icon_w: u32,
        icon_h: u32,
    ) -> Self {
        Self {
            lang,
            dark_mode,
            selected_strip: 0,
            asio,
            vm,
            rack,
            sleeping: [false; 3],
            autostart_enabled: false,
            scanned_plugins: Vec::new(),
            scanning: false,
            icon_rgba,
            icon_w,
            icon_h,
            hover_pos: (-1.0, -1.0),
            open_browser_strip: None,
            browser_query: String::new(),
            browser_filter: BrowserFilter::All,
            browser_scroll: 0.0,
            folders_open: false,
            folder_input: String::new(),
            text_focus: TextFocus::None,
            strip_scroll: [0.0; 3],
            modal_open: false,
            wizard_step: 1,
            integration: IntegrationSnapshot::default(),
            wizard_strip_checks: [true, true, false],
            wizard_checks_initialized: false,
            wizard_connecting: false,
            wizard_result: None,
            meter_in: [0.0; 3],
            meter_out: [0.0; 3],
            peak_in: [0.0; 3],
            peak_out: [0.0; 3],
            toast: None,
            hits: Vec::with_capacity(80),
        }
    }

    pub fn show_toast(&mut self, msg: impl Into<String>, kind: ToastKind, secs: f32) {
        self.toast = Some((msg.into(), kind, secs));
    }

    pub fn sync_wizard_recommendations(&mut self) {
        if self.wizard_checks_initialized {
            return;
        }
        for i in 0..3 {
            let s = &self.vm.strips[i];
            let has_plugins = !self.rack.strips[i].plugins.is_empty();
            self.wizard_strip_checks[i] = s.insert_on || !s.device_name.is_empty() || has_plugins;
        }
        self.wizard_checks_initialized = true;
    }

    pub fn tick_animation(&mut self, dt_sec: f32) -> bool {
        let mut animating = false;
        let decay_fast = 0.86f32.powf(dt_sec * 60.0);
        let decay_hold = 0.985f32.powf(dt_sec * 60.0);
        for i in 0..3 {
            let ip = self.asio.in_peaks[i][0].max(self.asio.in_peaks[i][1]);
            let op = self.asio.out_peaks[i][0].max(self.asio.out_peaks[i][1]);
            if ip > self.meter_in[i] {
                self.meter_in[i] = ip;
            } else {
                self.meter_in[i] *= decay_fast;
            }
            if op > self.meter_out[i] {
                self.meter_out[i] = op;
            } else {
                self.meter_out[i] *= decay_fast;
            }
            if ip > self.peak_in[i] {
                self.peak_in[i] = ip;
            } else {
                self.peak_in[i] *= decay_hold;
            }
            if op > self.peak_out[i] {
                self.peak_out[i] = op;
            } else {
                self.peak_out[i] *= decay_hold;
            }
            if self.peak_in[i] < 0.001 {
                self.peak_in[i] = 0.0;
                self.meter_in[i] = 0.0;
            } else {
                animating = true;
            }
            if self.peak_out[i] < 0.001 {
                self.peak_out[i] = 0.0;
                self.meter_out[i] = 0.0;
            } else {
                animating = true;
            }
        }
        if let Some((_, _, rem)) = &mut self.toast {
            *rem -= dt_sec;
            if *rem <= 0.0 {
                self.toast = None;
            } else {
                animating = true;
            }
        }
        animating
    }

    pub fn hit_test(&self, lx: f32, ly: f32) -> Option<UiAction> {
        for h in self.hits.iter().rev() {
            if h.contains(lx, ly) {
                return Some(h.action.clone());
            }
        }
        None
    }

    pub fn matching_plugins(&self) -> Vec<(usize, &PluginDescriptor)> {
        let q = self.browser_query.trim().to_ascii_lowercase();
        self.scanned_plugins
            .iter()
            .enumerate()
            .filter(|(_, p)| {
                let fmt_ok = match self.browser_filter {
                    BrowserFilter::All => true,
                    BrowserFilter::Vst3 => p.format == PluginFormat::Vst3,
                    BrowserFilter::Vst2 => p.format == PluginFormat::Vst2,
                };
                if !fmt_ok {
                    return false;
                }
                q.is_empty()
                    || p.name.to_ascii_lowercase().contains(&q)
                    || p.vendor.to_ascii_lowercase().contains(&q)
            })
            .collect()
    }
}

fn lin_to_db(lin: f32) -> f32 {
    if lin <= 0.0001 {
        -60.0
    } else {
        (20.0 * lin.log10()).clamp(-60.0, 6.0)
    }
}

fn db_to_norm(db: f32) -> f32 {
    ((db + 60.0) / 60.0).clamp(0.0, 1.0)
}

fn fmt_db(lin: f32) -> String {
    if lin <= 0.001 {
        "--".to_string()
    } else {
        let db = lin_to_db(lin);
        if db > 0.0 {
            format!("+{db:.1}")
        } else {
            format!("{db:.1}")
        }
    }
}

fn strip_display_label(index: usize, raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || (trimmed.to_ascii_lowercase().starts_with("strip")
            && trimmed.chars().any(|c| c.is_ascii_digit()))
    {
        format!("Input {}", index + 1)
    } else {
        trimmed.to_string()
    }
}

struct DrawCtx<'a> {
    pixmap: &'a mut Pixmap,
    ren: &'a mut Renderer,
    scale: f32,
    hits: &'a mut Vec<HitRect>,
    hover: (f32, f32),
    modal_blocks: bool,
}

impl<'a> DrawCtx<'a> {
    #[inline]
    fn s(&self, v: f32) -> f32 {
        v * self.scale
    }

    fn hovered(&self, x: f32, y: f32, w: f32, h: f32) -> bool {
        if self.modal_blocks {
            return false;
        }
        let (hx, hy) = self.hover;
        hx >= x && hx <= x + w && hy >= y && hy <= y + h
    }

    fn push_hit(&mut self, x: f32, y: f32, w: f32, h: f32, action: UiAction) {
        if !self.modal_blocks {
            self.hits.push(HitRect { x, y, w, h, action });
        }
    }

    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: Rgb) {
        fill_rect(self.pixmap, self.s(x), self.s(y), self.s(w), self.s(h), color);
    }

    fn rect_a(&mut self, x: f32, y: f32, w: f32, h: f32, color: Rgb, alpha: u8) {
        fill_rect_alpha(
            self.pixmap,
            self.s(x),
            self.s(y),
            self.s(w),
            self.s(h),
            color,
            alpha,
        );
    }

    fn rrect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, color: Rgb) {
        fill_rounded_rect(
            self.pixmap,
            self.s(x),
            self.s(y),
            self.s(w),
            self.s(h),
            self.s(r),
            color,
        );
    }

    fn rrect_a(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, pair: (Rgb, u8)) {
        fill_rounded_rect_alpha(
            self.pixmap,
            self.s(x),
            self.s(y),
            self.s(w),
            self.s(h),
            self.s(r),
            pair.0,
            pair.1,
        );
    }

    fn srrect_a(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, sw: f32, pair: (Rgb, u8)) {
        stroke_rounded_rect_alpha(
            self.pixmap,
            self.s(x),
            self.s(y),
            self.s(w),
            self.s(h),
            self.s(r),
            self.s(sw),
            pair.0,
            pair.1,
        );
    }

    fn specular(&mut self, x: f32, y: f32, w: f32, r: f32, alpha: u8) {
        draw_top_specular(self.pixmap, self.s(x), self.s(y), self.s(w), self.s(r), alpha);
    }

    fn shadow(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, max_alpha: u8) {
        draw_soft_shadow(
            self.pixmap,
            self.s(x),
            self.s(y),
            self.s(w),
            self.s(h),
            self.s(r),
            max_alpha,
        );
    }

    fn circle(&mut self, cx: f32, cy: f32, r: f32, color: Rgb) {
        fill_circle(self.pixmap, self.s(cx), self.s(cy), self.s(r), color);
    }

    fn icon_rgba(&mut self, x: f32, y: f32, w: f32, h: f32, rgba: &[u8], sw: u32, sh: u32) {
        draw_rgba_icon(
            self.pixmap,
            self.s(x),
            self.s(y),
            self.s(w),
            self.s(h),
            rgba,
            sw,
            sh,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn text(
        &mut self,
        face: FontFace,
        size: f32,
        x: f32,
        rect_y: f32,
        rect_h: f32,
        text: &str,
        color: Rgb,
        max_w: Option<f32>,
    ) {
        self.ren.draw_text_centered_y(
            self.pixmap,
            face,
            self.s(size),
            self.s(x),
            self.s(rect_y),
            self.s(rect_h),
            text,
            color,
            0.0,
            max_w.map(|m| self.s(m)),
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn text_tracked(
        &mut self,
        face: FontFace,
        size: f32,
        x: f32,
        rect_y: f32,
        rect_h: f32,
        text: &str,
        color: Rgb,
        tracking: f32,
        max_w: Option<f32>,
    ) {
        self.ren.draw_text_centered_y(
            self.pixmap,
            face,
            self.s(size),
            self.s(x),
            self.s(rect_y),
            self.s(rect_h),
            text,
            color,
            self.s(tracking),
            max_w.map(|m| self.s(m)),
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn text_center(
        &mut self,
        face: FontFace,
        size: f32,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        text: &str,
        color: Rgb,
    ) {
        self.ren.draw_text_centered(
            self.pixmap,
            face,
            self.s(size),
            self.s(x),
            self.s(y),
            self.s(w),
            self.s(h),
            text,
            color,
            0.0,
        );
    }

    fn measure(&mut self, face: FontFace, size: f32, text: &str) -> f32 {
        self.ren.measure_text(face, self.s(size), text) / self.scale.max(0.5)
    }

    fn measure_tracked(&mut self, face: FontFace, size: f32, text: &str, tracking: f32) -> f32 {
        self.ren
            .measure_text_tracked(face, self.s(size), text, self.s(tracking))
            / self.scale.max(0.5)
    }
}

pub fn render_ui(
    pixmap: &mut Pixmap,
    ren: &mut Renderer,
    state: &mut UiState,
    scale: f32,
) {
    let lw = pixmap.width() as f32 / scale.max(0.5);
    let lh = pixmap.height() as f32 / scale.max(0.5);
    let pal = if state.dark_mode { DARK } else { LIGHT };
    let t = tr(state.lang);
    let sel = state.selected_strip.min(2);

    state.hits.clear();
    let mut hits = std::mem::take(&mut state.hits);

    let mut ctx = DrawCtx {
        pixmap,
        ren,
        scale,
        hits: &mut hits,
        hover: state.hover_pos,
        modal_blocks: state.modal_open,
    };

    // Matte obsidian / crisp slate canvas
    ctx.rect(0.0, 0.0, lw, lh, pal.canvas);

    // ------------------------------------------------------------------
    // Floating Capsule Top Header (62px)
    // ------------------------------------------------------------------
    let pad_x = 16.0;
    let hdr_h = 62.0;

    // Right action pills
    let pill_h = 34.0;
    let pill_y = 14.0;
    let bypass_lbl = if state.rack.bypass_all { t.bypassed } else { t.bypass };
    let scan_lbl = if state.scanning { t.scanning } else { t.scan };

    let setup_tw = ctx.measure(FontFace::SemiBold, 11.5, t.setup);
    let bw_setup = (setup_tw + 28.0).max(66.0);
    let bypass_tw = ctx.measure(FontFace::SemiBold, 11.5, bypass_lbl);
    let bw_bypass = (bypass_tw + 24.0).max(64.0);
    let scan_tw = ctx.measure(FontFace::SemiBold, 11.5, scan_lbl);
    let bw_scan = (scan_tw + 24.0).max(56.0);
    let start_tw = ctx.measure(FontFace::SemiBold, 11.5, t.startup);
    let bw_start = (start_tw + 32.0).max(76.0);

    let mut rx = lw - pad_x;

    // Primary CTA pill: Setup (Solid white on dark / solid black on light)
    rx -= bw_setup;
    let hov_su = ctx.hovered(rx, pill_y, bw_setup, pill_h);
    let needs_attn = !state.vm.connected || !state.asio.connected;
    ctx.rrect(rx, pill_y, bw_setup, pill_h, 17.0, if hov_su { pal.cta_hover } else { pal.cta_bg });
    ctx.text_center(FontFace::SemiBold, 11.5, rx, pill_y, bw_setup, pill_h, t.setup, pal.cta_fg);
    if needs_attn {
        ctx.circle(rx + bw_setup - 8.0, pill_y + 8.0, 3.5, pal.amber_dot);
    }
    ctx.push_hit(rx, pill_y, bw_setup, pill_h, UiAction::OpenSetup);

    // Secondary pill: Bypass
    rx -= bw_bypass + 8.0;
    let hov_bp = ctx.hovered(rx, pill_y, bw_bypass, pill_h);
    if state.rack.bypass_all {
        ctx.rrect_a(rx, pill_y, bw_bypass, pill_h, 17.0, pal.clip_bg);
        ctx.srrect_a(rx, pill_y, bw_bypass, pill_h, 17.0, 1.0, (pal.clip_dot, 110));
    } else {
        ctx.rrect(rx, pill_y, bw_bypass, pill_h, 17.0, if hov_bp { pal.hover } else { pal.surface });
        ctx.srrect_a(
            rx,
            pill_y,
            bw_bypass,
            pill_h,
            17.0,
            1.0,
            if hov_bp { pal.border_strong } else { pal.border_subtle },
        );
    }
    ctx.text_center(
        FontFace::SemiBold,
        11.5,
        rx,
        pill_y,
        bw_bypass,
        pill_h,
        bypass_lbl,
        if state.rack.bypass_all { pal.clip_fg } else { pal.text_primary },
    );
    ctx.push_hit(rx, pill_y, bw_bypass, pill_h, UiAction::ToggleBypassAll);

    // Secondary pill: Scan
    rx -= bw_scan + 8.0;
    let hov_sc = ctx.hovered(rx, pill_y, bw_scan, pill_h);
    ctx.rrect(rx, pill_y, bw_scan, pill_h, 17.0, if hov_sc { pal.hover } else { pal.surface });
    ctx.srrect_a(
        rx,
        pill_y,
        bw_scan,
        pill_h,
        17.0,
        1.0,
        if hov_sc { pal.border_strong } else { pal.border_subtle },
    );
    ctx.text_center(FontFace::SemiBold, 11.5, rx, pill_y, bw_scan, pill_h, scan_lbl, pal.text_primary);
    if !state.scanning {
        ctx.push_hit(rx, pill_y, bw_scan, pill_h, UiAction::ScanPlugins);
    }

    // Secondary pill: Startup (centered dot + label)
    rx -= bw_start + 8.0;
    let hov_st = ctx.hovered(rx, pill_y, bw_start, pill_h);
    ctx.rrect(rx, pill_y, bw_start, pill_h, 17.0, if hov_st { pal.hover } else { pal.surface });
    ctx.srrect_a(
        rx,
        pill_y,
        bw_start,
        pill_h,
        17.0,
        1.0,
        if state.autostart_enabled || hov_st {
            pal.border_strong
        } else {
            pal.border_subtle
        },
    );
    let st_content_w = 6.0 + 6.0 + start_tw;
    let st_cx = rx + (bw_start - st_content_w) * 0.5;
    ctx.circle(
        st_cx + 3.0,
        pill_y + pill_h * 0.5,
        3.0,
        if state.autostart_enabled { pal.ok_dot } else { pal.text_muted },
    );
    ctx.text(
        FontFace::SemiBold,
        11.5,
        st_cx + 12.0,
        pill_y,
        pill_h,
        t.startup,
        pal.text_primary,
        Some(start_tw + 4.0),
    );
    ctx.push_hit(rx, pill_y, bw_start, pill_h, UiAction::ToggleAutostart);

    // Left floating capsule pill: [Icon Thaaan Host | ASIO | VM | Theme Toggle]
    let cap_x = pad_x;
    let cap_y = 12.0;
    let cap_h = 38.0;
    let max_cap_w = (rx - cap_x - 14.0).max(260.0);

    let asio_txt = if state.asio.connected {
        let khz = if state.asio.sample_rate % 1000 == 0 {
            format!("{}kHz", state.asio.sample_rate / 1000)
        } else {
            format!("{:.1}kHz", state.asio.sample_rate as f32 / 1000.0)
        };
        if state.asio.xrun_count > 0 {
            format!(
                "{khz} \u{00b7} {} \u{00b7} {:.1}% \u{00b7} {}xr",
                state.asio.buffer_size, state.asio.cpu_load_pct, state.asio.xrun_count
            )
        } else {
            format!(
                "{khz} \u{00b7} {} \u{00b7} {:.1}%",
                state.asio.buffer_size, state.asio.cpu_load_pct
            )
        }
    } else if !state.vm.connected {
        t.waiting_vm.to_string()
    } else {
        t.asio_off.to_string()
    };
    let vm_txt = if state.vm.connected {
        state.vm.vm_type.clone()
    } else {
        t.vm_off.to_string()
    };

    let brand_w = 12.0 + 18.0 + 8.0 + ctx.measure_tracked(FontFace::Bold, 13.0, "Thaaan Host", -0.25) + 12.0;
    let asio_w = 12.0 + 6.0 + 7.0 + ctx.measure(FontFace::Mono, 10.5, &asio_txt) + 12.0;
    let vm_w = 12.0 + 6.0 + 7.0 + ctx.measure(FontFace::Mono, 10.5, &vm_txt) + 12.0;
    let theme_slot_w = 62.0;
    let desired_cap_w = brand_w + 1.0 + asio_w + 1.0 + vm_w + 1.0 + theme_slot_w;
    let cap_w = desired_cap_w.min(max_cap_w);
    let compact_cap = desired_cap_w > max_cap_w;

    ctx.shadow(cap_x, cap_y, cap_w, cap_h, 19.0, pal.shadow_alpha);
    ctx.rrect(cap_x, cap_y, cap_w, cap_h, 19.0, pal.elevated);
    ctx.srrect_a(cap_x, cap_y, cap_w, cap_h, 19.0, 1.0, pal.border_subtle);
    ctx.specular(cap_x, cap_y, cap_w, 19.0, pal.specular_alpha);

    let mut cx = cap_x;
    if !state.icon_rgba.is_empty() {
        ctx.icon_rgba(cx + 12.0, cap_y + 10.0, 18.0, 18.0, &state.icon_rgba, state.icon_w, state.icon_h);
    }
    ctx.text_tracked(
        FontFace::Bold,
        13.0,
        cx + 38.0,
        cap_y,
        cap_h,
        "Thaaan Host",
        pal.text_primary,
        -0.25,
        Some(brand_w - 42.0),
    );
    cx += brand_w;
    ctx.rect_a(cx, cap_y + 10.0, 1.0, 18.0, pal.divider.0, pal.divider.1);
    cx += 1.0;

    let actual_asio_w = if compact_cap {
        (cap_w - brand_w - theme_slot_w - 2.0 - vm_w.min(72.0)).max(60.0)
    } else {
        asio_w
    };
    if ctx.hovered(cx, cap_y + 3.0, actual_asio_w, cap_h - 6.0) {
        ctx.rrect(cx + 2.0, cap_y + 4.0, actual_asio_w - 4.0, cap_h - 8.0, 15.0, pal.hover);
    }
    let a_dot = if state.asio.connected {
        pal.ok_dot
    } else if !state.vm.connected {
        pal.amber_dot
    } else {
        pal.clip_dot
    };
    ctx.circle(cx + 15.0, cap_y + cap_h * 0.5, 3.0, a_dot);
    ctx.text(
        FontFace::Mono,
        10.5,
        cx + 25.0,
        cap_y,
        cap_h,
        &asio_txt,
        if state.asio.connected { pal.text_primary } else { pal.text_secondary },
        Some((actual_asio_w - 30.0).max(20.0)),
    );
    ctx.push_hit(cx, cap_y, actual_asio_w, cap_h, UiAction::ReconnectAsio);
    cx += actual_asio_w;
    ctx.rect_a(cx, cap_y + 10.0, 1.0, 18.0, pal.divider.0, pal.divider.1);
    cx += 1.0;

    let actual_vm_w = (cap_x + cap_w - theme_slot_w - 1.0 - cx).max(40.0);
    if ctx.hovered(cx, cap_y + 3.0, actual_vm_w, cap_h - 6.0) {
        ctx.rrect(cx + 2.0, cap_y + 4.0, actual_vm_w - 4.0, cap_h - 8.0, 15.0, pal.hover);
    }
    ctx.circle(
        cx + 14.0,
        cap_y + cap_h * 0.5,
        3.0,
        if state.vm.connected { pal.ok_dot } else { pal.clip_dot },
    );
    ctx.text(
        FontFace::Mono,
        10.5,
        cx + 24.0,
        cap_y,
        cap_h,
        &vm_txt,
        if state.vm.connected { pal.text_primary } else { pal.text_secondary },
        Some((actual_vm_w - 28.0).max(16.0)),
    );
    ctx.push_hit(cx, cap_y, actual_vm_w, cap_h, UiAction::LaunchVm);

    // Theme toggle divider + Sun/Moon capsule
    let th_div_x = cap_x + cap_w - theme_slot_w - 1.0;
    ctx.rect_a(th_div_x, cap_y + 10.0, 1.0, 18.0, pal.divider.0, pal.divider.1);
    let tg_w = 48.0;
    let tg_h = 24.0;
    let tg_x = th_div_x + 8.0;
    let tg_y = cap_y + (cap_h - tg_h) * 0.5;
    ctx.rrect(tg_x, tg_y, tg_w, tg_h, 12.0, pal.recessed);
    ctx.srrect_a(tg_x, tg_y, tg_w, tg_h, 12.0, 1.0, pal.border_subtle);
    let active_cx = if state.dark_mode { tg_x + 36.0 } else { tg_x + 12.0 };
    ctx.circle(active_cx, tg_y + tg_h * 0.5, 9.5, if pal.dark { pal.pill_active } else { pal.surface });
    let s = ctx.scale;
    let sun_col = if state.dark_mode { pal.text_secondary } else { pal.text_primary };
    let moon_col = if state.dark_mode { pal.text_primary } else { pal.text_secondary };
    draw_icon_sun(ctx.pixmap, (tg_x + 12.0) * s, (tg_y + 12.0) * s, 11.5 * s, sun_col);
    draw_icon_moon(ctx.pixmap, (tg_x + 36.0) * s, (tg_y + 12.0) * s, 11.0 * s, moon_col);
    ctx.push_hit(tg_x - 2.0, tg_y - 4.0, tg_w + 4.0, tg_h + 8.0, UiAction::ToggleTheme);

    // ------------------------------------------------------------------
    // Minimal Footer (34px)
    // ------------------------------------------------------------------
    let footer_h = 34.0;
    let footer_y = lh - footer_h;
    ctx.rect_a(0.0, footer_y, lw, 1.0, pal.divider.0, pal.divider.1);

    let f_lbl = format!("{} ({})", t.folders_prefix, state.rack.custom_scan_dirs.len());
    let f_tw = ctx.measure(FontFace::SemiBold, 10.5, &f_lbl);
    let fw = 12.0 + 13.0 + 6.0 + f_tw + 12.0;
    let fy = footer_y + 5.0;
    let hov_f = ctx.hovered(pad_x, fy, fw, 24.0);
    if state.folders_open || hov_f {
        ctx.rrect(pad_x, fy, fw, 24.0, 12.0, pal.surface);
        ctx.srrect_a(pad_x, fy, fw, 24.0, 12.0, 1.0, pal.border_subtle);
    }
    let f_col = if state.folders_open || hov_f {
        pal.text_primary
    } else {
        pal.text_secondary
    };
    let s = ctx.scale;
    draw_icon_folder(ctx.pixmap, (pad_x + 15.0) * s, (fy + 12.0) * s, 12.0 * s, f_col);
    ctx.text(FontFace::SemiBold, 10.5, pad_x + 26.0, fy, 24.0, &f_lbl, f_col, None);
    ctx.push_hit(pad_x, fy, fw, 24.0, UiAction::ToggleFoldersDrawer);

    // Right footer: plugins count + quick ID|EN toggle pill
    let p_word = if state.scanned_plugins.len() == 1 {
        t.plugin_singular
    } else {
        t.plugins_word
    };
    let pcount = format!("{} {p_word}", state.scanned_plugins.len());
    let pw = ctx.measure(FontFace::Mono, 10.0, &pcount);
    ctx.text(FontFace::Mono, 10.0, lw - pad_x - pw, footer_y, footer_h, &pcount, pal.text_muted, None);

    let lpill_w = 54.0;
    let lpill_x = lw - pad_x - pw - 12.0 - lpill_w;
    let lpill_y = footer_y + 6.0;
    ctx.rrect(lpill_x, lpill_y, lpill_w, 22.0, 11.0, pal.recessed);
    ctx.srrect_a(lpill_x, lpill_y, lpill_w, 22.0, 11.0, 1.0, pal.border_subtle);
    for (li, (lbl, lv)) in [("ID", Lang::Id), ("EN", Lang::En)].iter().enumerate() {
        let px = lpill_x + 2.0 + li as f32 * 25.0;
        let act = state.lang == *lv;
        if act {
            ctx.rrect(px, lpill_y + 2.0, 25.0, 18.0, 9.0, pal.pill_active);
        }
        ctx.text_center(
            FontFace::Mono,
            9.5,
            px,
            lpill_y + 2.0,
            25.0,
            18.0,
            lbl,
            if act { pal.text_primary } else { pal.text_muted },
        );
        ctx.push_hit(px, lpill_y, 25.0, 22.0, UiAction::SetLang(*lv));
    }

    // ------------------------------------------------------------------
    // 2-Pane Studio Workspace Body
    // ------------------------------------------------------------------
    let body_y = hdr_h;
    let body_h = (footer_y - 12.0 - body_y).max(300.0);
    let rail_w = 256.0;
    let pane_gap = 14.0;
    let card_gap = 10.0;
    let card_h = (body_h - card_gap * 2.0) / 3.0;

    // LEFT CHANNEL RAIL (3 stacked channel overview cards)
    for i in 0..3 {
        let cx = pad_x;
        let cy = body_y + (card_h + card_gap) * i as f32;
        let is_sel = i == sel;
        let hov_card = ctx.hovered(cx, cy, rail_w, card_h);
        let vm_strip = &state.vm.strips[i];
        let rack_strip = &state.rack.strips[i];
        let sleeping = state.sleeping[i] && rack_strip.auto_sleep && !rack_strip.plugins.is_empty();

        if is_sel {
            ctx.shadow(cx, cy, rail_w, card_h, 14.0, (pal.shadow_alpha as f32 * 0.72) as u8);
            ctx.rrect(cx, cy, rail_w, card_h, 14.0, pal.elevated);
            ctx.srrect_a(cx, cy, rail_w, card_h, 14.0, 1.25, pal.border_selected);
            ctx.specular(cx, cy, rail_w, 14.0, pal.specular_alpha.saturating_add(12));
        } else {
            ctx.rrect(cx, cy, rail_w, card_h, 14.0, if hov_card { pal.hover } else { pal.surface });
            ctx.srrect_a(
                cx,
                cy,
                rail_w,
                card_h,
                14.0,
                1.0,
                if hov_card { pal.border_strong } else { pal.border_subtle },
            );
        }

        let ix = cx + 14.0;
        let iw = rail_w - 28.0;

        // Card Row 1: channel badge + label + monochrome INSERT pill
        let r1_y = cy + 13.0;
        ctx.rrect(ix, r1_y + 3.0, 28.0, 18.0, 5.0, pal.recessed);
        ctx.srrect_a(ix, r1_y + 3.0, 28.0, 18.0, 5.0, 1.0, pal.border_subtle);
        ctx.text_center(FontFace::Mono, 9.5, ix, r1_y + 3.0, 28.0, 18.0, STRIP_CHANNELS[i], pal.text_muted);

        let ins_tw = ctx.measure(FontFace::SemiBold, 9.5, t.insert);
        let ins_w = (ins_tw + 26.0).max(66.0);
        let ins_x = ix + iw - ins_w;
        let lbl = strip_display_label(i, &vm_strip.label);
        ctx.text_tracked(
            FontFace::SemiBold,
            13.5,
            ix + 36.0,
            r1_y,
            24.0,
            &lbl,
            pal.text_primary,
            -0.15,
            Some((ins_x - (ix + 42.0)).max(30.0)),
        );

        let hov_ins = state.vm.connected && ctx.hovered(ins_x, r1_y, ins_w, 24.0);
        if vm_strip.insert_on {
            ctx.rrect(
                ins_x,
                r1_y,
                ins_w,
                24.0,
                12.0,
                if hov_ins { pal.cta_hover } else { pal.cta_bg },
            );
        } else {
            ctx.rrect(
                ins_x,
                r1_y,
                ins_w,
                24.0,
                12.0,
                if hov_ins { pal.pill_active } else { pal.recessed },
            );
            ctx.srrect_a(ins_x, r1_y, ins_w, 24.0, 12.0, 1.0, pal.border_subtle);
        }
        let ins_cw = 6.0 + 5.0 + ins_tw;
        let ins_cx = ins_x + (ins_w - ins_cw) * 0.5;
        ctx.circle(
            ins_cx + 3.0,
            r1_y + 12.0,
            2.8,
            if vm_strip.insert_on { pal.ok_dot } else { pal.text_muted },
        );
        ctx.text(
            FontFace::SemiBold,
            9.5,
            ins_cx + 11.0,
            r1_y,
            24.0,
            t.insert,
            if vm_strip.insert_on { pal.cta_fg } else { pal.text_secondary },
            None,
        );

        // Selecting the card works anywhere except directly on the INSERT pill.
        ctx.push_hit(cx, cy, rail_w, card_h, UiAction::SelectStrip(i));
        if state.vm.connected {
            ctx.push_hit(
                ins_x,
                r1_y,
                ins_w,
                24.0,
                UiAction::ToggleVmField {
                    strip: i,
                    field: "insert",
                    next: !vm_strip.insert_on,
                },
            );
        }

        // Card Row 2: slim pill stereo meters (IN / OUT)
        let m_y = cy + (card_h * 0.5 - 11.0).max(44.0);
        let m_bar_x = ix + 28.0;
        let m_db_w = 34.0;
        let m_bar_w = (iw - 28.0 - m_db_w - 6.0).max(50.0);
        for (row, (lbl_m, level, hold)) in [
            ("IN", state.meter_in[i], state.peak_in[i]),
            ("OUT", state.meter_out[i], state.peak_out[i]),
        ]
        .iter()
        .enumerate()
        {
            let ry = m_y + row as f32 * 14.0;
            ctx.text(FontFace::Mono, 9.0, ix, ry, 10.0, lbl_m, pal.text_muted, None);
            ctx.rrect(m_bar_x, ry + 2.0, m_bar_w, 6.0, 3.0, pal.recessed);
            let fill_w = db_to_norm(lin_to_db(*level)) * m_bar_w;
            if fill_w > 1.0 {
                let col = if *level >= 0.94 {
                    pal.clip_dot
                } else if *level >= 0.5 {
                    pal.amber_dot
                } else {
                    pal.ok_dot
                };
                ctx.rrect(m_bar_x, ry + 2.0, fill_w.max(6.0).min(m_bar_w), 6.0, 3.0, col);
            }
            let hnorm = db_to_norm(lin_to_db(*hold));
            if hnorm > 0.03 {
                let hx = (m_bar_x + hnorm * m_bar_w).min(m_bar_x + m_bar_w - 2.0);
                ctx.rrect(hx, ry + 1.5, 2.0, 7.0, 1.0, if *hold >= 0.94 { pal.clip_dot } else { pal.text_primary });
            }
            let db_str = if row == 1 && sleeping {
                t.sleeping_state.to_string()
            } else {
                fmt_db(*hold)
            };
            let dw = ctx.measure(FontFace::Mono, 9.0, &db_str);
            ctx.text(
                FontFace::Mono,
                9.0,
                ix + iw - dw,
                ry,
                10.0,
                &db_str,
                if row == 1 && sleeping { pal.amber_fg } else { pal.text_muted },
                None,
            );
        }

        // Card Row 3: plugin count chip + active routing micro-chips
        let r3_y = cy + card_h - 30.0;
        let pc = rack_strip.plugins.len();
        let cnt_txt = if pc == 0 {
            t.empty_short.to_string()
        } else if pc == 1 {
            format!("1 {}", t.plugin_singular)
        } else {
            format!("{pc} {}", t.plugins_word)
        };
        let cw = ctx.measure(FontFace::Mono, 9.5, &cnt_txt) + 12.0;
        ctx.rrect(ix, r3_y, cw, 18.0, 5.0, pal.recessed);
        ctx.text_center(
            FontFace::Mono,
            9.5,
            ix,
            r3_y,
            cw,
            18.0,
            &cnt_txt,
            if pc == 0 { pal.text_muted } else { pal.text_secondary },
        );

        let mut mx = ix + iw;
        let draw_micro = |ctx: &mut DrawCtx<'_>, mx: &mut f32, txt: &str, bg: (Rgb, u8), fg: Rgb| {
            let w = ctx.measure(FontFace::Mono, 8.5, txt) + 10.0;
            *mx -= w;
            ctx.rrect_a(*mx, r3_y, w, 18.0, 5.0, bg);
            ctx.text_center(FontFace::Mono, 8.5, *mx, r3_y, w, 18.0, txt, fg);
            *mx -= 4.0;
        };
        if sleeping {
            draw_micro(&mut ctx, &mut mx, "SLEEP", pal.amber_bg, pal.amber_fg);
        }
        if vm_strip.mute {
            draw_micro(&mut ctx, &mut mx, "MUTE", pal.clip_bg, pal.clip_fg);
        }
        if vm_strip.b1 {
            draw_micro(&mut ctx, &mut mx, "B1", pal.ok_bg, pal.ok_fg);
        }
        if vm_strip.a1 {
            draw_micro(&mut ctx, &mut mx, "A1", pal.ok_bg, pal.ok_fg);
        }
    }

    // ------------------------------------------------------------------
    // RIGHT ACTIVE WORKSPACE PANE
    // ------------------------------------------------------------------
    let wx = pad_x + rail_w + pane_gap;
    let wy = body_y;
    let ww = (lw - wx - pad_x).max(320.0);
    let wh = body_h;

    ctx.shadow(wx, wy, ww, wh, 14.0, (pal.shadow_alpha as f32 * 0.55) as u8);
    ctx.rrect(wx, wy, ww, wh, 14.0, pal.surface);
    ctx.srrect_a(wx, wy, ww, wh, 14.0, 1.0, pal.border_subtle);
    ctx.specular(wx, wy, ww, 14.0, pal.specular_alpha);

    let rx = wx + 20.0;
    let rw = ww - 40.0;
    let mut ry = wy + 18.0;

    let vm_strip = &state.vm.strips[sel];
    let rack_strip = &state.rack.strips[sel];
    let is_sleeping = state.sleeping[sel];
    let auto_sleep_on = rack_strip.auto_sleep;

    // Header: Large channel title + CH badge + device subtitle + segmented routing capsule
    let seg_labels = ["MONO", "A1", "B1", "MUTE", t.sleep_toggle];
    let seg_ws: Vec<f32> = seg_labels
        .iter()
        .map(|s_lbl| (ctx.measure(FontFace::SemiBold, 10.0, s_lbl) + 18.0).max(40.0))
        .collect();
    let seg_bar_w: f32 = seg_ws.iter().sum::<f32>() + 6.0;
    let seg_bar_h = 32.0;
    let seg_bar_x = rx + rw - seg_bar_w;
    let seg_bar_y = ry + 6.0;

    let active_lbl = strip_display_label(sel, &vm_strip.label);
    let title_max_w = (seg_bar_x - rx - 66.0).max(80.0);
    let title_w = ctx
        .measure_tracked(FontFace::Bold, 19.0, &active_lbl, -0.35)
        .min(title_max_w);
    ctx.text_tracked(
        FontFace::Bold,
        19.0,
        rx,
        ry,
        24.0,
        &active_lbl,
        pal.text_primary,
        -0.35,
        Some(title_max_w),
    );
    let ch_badge = format!("CH {}", STRIP_CHANNELS[sel]);
    let ch_bw = ctx.measure(FontFace::Mono, 9.5, &ch_badge) + 12.0;
    ctx.rrect(rx + title_w + 10.0, ry + 3.0, ch_bw, 18.0, 5.0, pal.recessed);
    ctx.srrect_a(rx + title_w + 10.0, ry + 3.0, ch_bw, 18.0, 5.0, 1.0, pal.border_subtle);
    ctx.text_center(FontFace::Mono, 9.5, rx + title_w + 10.0, ry + 3.0, ch_bw, 18.0, &ch_badge, pal.text_muted);

    if !vm_strip.device_name.is_empty() {
        ctx.text(
            FontFace::Regular,
            11.0,
            rx,
            ry + 25.0,
            18.0,
            &vm_strip.device_name,
            pal.text_muted,
            Some((seg_bar_x - rx - 14.0).max(100.0)),
        );
    } else {
        ctx.text(
            FontFace::Regular,
            11.0,
            rx,
            ry + 25.0,
            18.0,
            if vm_strip.insert_on { t.insert_active_sub } else { t.insert_bypassed_sub },
            pal.text_muted,
            Some((seg_bar_x - rx - 14.0).max(100.0)),
        );
    }

    // Style.ai.id Segmented Routing Capsule: MONO | A1 | B1 | MUTE | SLEEP
    ctx.rrect(seg_bar_x, seg_bar_y, seg_bar_w, seg_bar_h, 16.0, pal.recessed);
    ctx.srrect_a(seg_bar_x, seg_bar_y, seg_bar_w, seg_bar_h, 16.0, 1.0, pal.border_subtle);
    let mut sx = seg_bar_x + 3.0;
    let sy_in = seg_bar_y + 3.0;
    let sh_in = 26.0;
    let vm_defs: [(&'static str, bool, bool); 4] = [
        ("mono", vm_strip.mono, false),
        ("a1", vm_strip.a1, false),
        ("b1", vm_strip.b1, false),
        ("mute", vm_strip.mute, true),
    ];
    for (si, (field, on, is_mute)) in vm_defs.iter().enumerate() {
        let w = seg_ws[si];
        let hov = state.vm.connected && ctx.hovered(sx, sy_in, w, sh_in);
        if *on {
            ctx.rrect_a(sx, sy_in, w, sh_in, 13.0, if *is_mute { pal.clip_bg } else { pal.ok_bg });
        } else if hov {
            ctx.rrect(sx, sy_in, w, sh_in, 13.0, pal.hover);
        }
        let fg = if !state.vm.connected {
            pal.text_muted
        } else if *on {
            if *is_mute { pal.clip_fg } else { pal.ok_fg }
        } else if hov {
            pal.text_primary
        } else {
            pal.text_secondary
        };
        ctx.text_center(FontFace::SemiBold, 10.0, sx, sy_in, w, sh_in, seg_labels[si], fg);
        if state.vm.connected {
            ctx.push_hit(
                sx,
                sy_in,
                w,
                sh_in,
                UiAction::ToggleVmField {
                    strip: sel,
                    field,
                    next: !on,
                },
            );
        }
        sx += w;
    }
    let sl_w = seg_ws[4];
    let hov_sl = ctx.hovered(sx, sy_in, sl_w, sh_in);
    if auto_sleep_on {
        ctx.rrect_a(sx, sy_in, sl_w, sh_in, 13.0, pal.amber_bg);
    } else if hov_sl {
        ctx.rrect(sx, sy_in, sl_w, sh_in, 13.0, pal.hover);
    }
    ctx.text_center(
        FontFace::SemiBold,
        10.0,
        sx,
        sy_in,
        sl_w,
        sh_in,
        seg_labels[4],
        if auto_sleep_on { pal.amber_fg } else { pal.text_muted },
    );
    ctx.push_hit(
        sx,
        sy_in,
        sl_w,
        sh_in,
        UiAction::ToggleStripSleep {
            strip: sel,
            next: !auto_sleep_on,
        },
    );

    ry += 54.0;

    // Precision Stereo Meter Bar
    let mb_h = 48.0;
    ctx.rrect(rx, ry, rw, mb_h, 10.0, pal.recessed);
    ctx.srrect_a(rx, ry, rw, mb_h, 10.0, 1.0, pal.border_subtle);
    let m_bar_x = rx + 44.0;
    let m_db_w = 48.0;
    let m_bar_w = (rw - 44.0 - m_db_w - 14.0).max(80.0);
    for (row, (lbl_m, level, hold)) in [
        ("IN", state.meter_in[sel], state.peak_in[sel]),
        ("OUT", state.meter_out[sel], state.peak_out[sel]),
    ]
    .iter()
    .enumerate()
    {
        let mr_y = ry + 9.0 + row as f32 * 19.0;
        ctx.text(FontFace::Mono, 9.5, rx + 14.0, mr_y, 11.0, lbl_m, pal.text_secondary, None);
        ctx.rrect_a(m_bar_x, mr_y + 2.0, m_bar_w, 7.0, 3.5, pal.border_subtle);
        let fill_w = db_to_norm(lin_to_db(*level)) * m_bar_w;
        let green_end = db_to_norm(-6.0) * m_bar_w;
        let amber_end = db_to_norm(-0.5) * m_bar_w;
        if fill_w > 1.0 {
            ctx.rrect(
                m_bar_x,
                mr_y + 2.0,
                fill_w.min(green_end).max(5.0),
                7.0,
                3.5,
                pal.ok_dot,
            );
            if fill_w > green_end {
                ctx.rrect(
                    m_bar_x + green_end,
                    mr_y + 2.0,
                    (fill_w - green_end).min(amber_end - green_end),
                    7.0,
                    2.0,
                    pal.amber_dot,
                );
            }
            if fill_w > amber_end {
                ctx.rrect(
                    m_bar_x + amber_end,
                    mr_y + 2.0,
                    fill_w - amber_end,
                    7.0,
                    2.0,
                    pal.clip_dot,
                );
            }
        }
        for tick in [-24.0f32, -12.0, -6.0] {
            let tx = m_bar_x + db_to_norm(tick) * m_bar_w;
            ctx.rect_a(tx, mr_y + 2.0, 1.0, 7.0, pal.divider.0, 38);
        }
        let hnorm = db_to_norm(lin_to_db(*hold));
        if hnorm > 0.02 {
            let hx = (m_bar_x + hnorm * m_bar_w).min(m_bar_x + m_bar_w - 2.0);
            ctx.rrect(hx, mr_y + 1.0, 2.0, 9.0, 1.0, if *hold >= 0.96 { pal.clip_dot } else { pal.text_primary });
        }
        let sleeping_here = row == 1 && is_sleeping && auto_sleep_on && !rack_strip.plugins.is_empty();
        let db_str = if sleeping_here {
            t.sleeping_state.to_string()
        } else {
            fmt_db(*hold)
        };
        let dw = ctx.measure(FontFace::Mono, 9.5, &db_str);
        ctx.text(
            FontFace::Mono,
            9.5,
            rx + rw - 14.0 - dw,
            mr_y,
            11.0,
            &db_str,
            if sleeping_here { pal.amber_fg } else { pal.text_secondary },
            None,
        );
    }

    ry += mb_h + 16.0;

    // Chain Toolbar: "Plugin Chain [N]"   [+ Add Plugin]
    let browser_open = state.open_browser_strip == Some(sel);
    ctx.text_tracked(FontFace::SemiBold, 13.0, rx, ry, 28.0, t.chain_heading, pal.text_primary, -0.15, None);
    let ch_tw = ctx.measure_tracked(FontFace::SemiBold, 13.0, t.chain_heading, -0.15);
    let cnt_str = rack_strip.plugins.len().to_string();
    let badge_w = (ctx.measure(FontFace::Mono, 10.0, &cnt_str) + 12.0).max(20.0);
    ctx.rrect(rx + ch_tw + 8.0, ry + 5.0, badge_w, 18.0, 9.0, pal.recessed);
    ctx.srrect_a(rx + ch_tw + 8.0, ry + 5.0, badge_w, 18.0, 9.0, 1.0, pal.border_subtle);
    ctx.text_center(FontFace::Mono, 10.0, rx + ch_tw + 8.0, ry + 5.0, badge_w, 18.0, &cnt_str, pal.text_secondary);

    let show_toolbar_add = browser_open || !rack_strip.plugins.is_empty();
    if show_toolbar_add {
        let add_lbl = if browser_open { t.close } else { t.add_plugin };
        let add_tw = ctx.measure(FontFace::SemiBold, 11.0, add_lbl);
        let add_w = 12.0 + 11.0 + 6.0 + add_tw + 14.0;
        let add_x = rx + rw - add_w;
        let hov_add = ctx.hovered(add_x, ry, add_w, 28.0);
        if browser_open {
            ctx.rrect(add_x, ry, add_w, 28.0, 14.0, if hov_add { pal.cta_hover } else { pal.cta_bg });
        } else {
            ctx.rrect(add_x, ry, add_w, 28.0, 14.0, if hov_add { pal.hover } else { pal.recessed });
            ctx.srrect_a(
                add_x,
                ry,
                add_w,
                28.0,
                14.0,
                1.0,
                if hov_add { pal.border_strong } else { pal.border_subtle },
            );
        }
        let add_fg = if browser_open { pal.cta_fg } else { pal.text_primary };
        let s = ctx.scale;
        if browser_open {
            draw_icon_close(ctx.pixmap, (add_x + 16.0) * s, (ry + 14.0) * s, 10.5 * s, add_fg);
        } else {
            draw_icon_plus(ctx.pixmap, (add_x + 16.0) * s, (ry + 14.0) * s, 11.0 * s, add_fg);
        }
        ctx.text(FontFace::SemiBold, 11.0, add_x + 26.0, ry, 28.0, add_lbl, add_fg, None);
        ctx.push_hit(add_x, ry, add_w, 28.0, UiAction::ToggleBrowser { strip: sel });
    }

    ry += 38.0;

    // Body area: either Inline 2-Column Plugin Browser OR Single-Row Plugin Cards
    let list_h = (wy + wh - 18.0 - ry).max(120.0);

    if browser_open {
        ctx.rrect(rx, ry, rw, list_h, 10.0, pal.recessed);
        ctx.srrect_a(rx, ry, rw, list_h, 10.0, 1.0, pal.border_strong);

        // Top toolbar inside browser: Search field + Segmented Format Filter (All | VST3 | VST2)
        let pad_b = 10.0;
        let top_by = ry + pad_b;
        let cnt_all = state.scanned_plugins.len();
        let cnt_v3 = state
            .scanned_plugins
            .iter()
            .filter(|p| p.format == PluginFormat::Vst3)
            .count();
        let cnt_v2 = cnt_all.saturating_sub(cnt_v3);

        let f_defs: [(BrowserFilter, &str, usize); 3] = [
            (BrowserFilter::All, t.filter_all, cnt_all),
            (BrowserFilter::Vst3, "VST3", cnt_v3),
            (BrowserFilter::Vst2, "VST2", cnt_v2),
        ];
        let f_ws: Vec<f32> = f_defs
            .iter()
            .map(|(_, l, n)| {
                let lw_t = ctx.measure(FontFace::SemiBold, 10.0, l);
                let nw_t = ctx.measure(FontFace::Mono, 9.0, &n.to_string());
                lw_t + 6.0 + nw_t + 20.0
            })
            .collect();
        let fbar_w: f32 = f_ws.iter().sum::<f32>() + 5.0;
        let fbar_x = rx + rw - pad_b - fbar_w;
        ctx.rrect(fbar_x, top_by, fbar_w, 30.0, 15.0, pal.canvas);
        ctx.srrect_a(fbar_x, top_by, fbar_w, 30.0, 15.0, 1.0, pal.border_subtle);

        let mut fx = fbar_x + 2.5;
        for (fi, (fv, flbl, fcnt)) in f_defs.iter().enumerate() {
            let w = f_ws[fi];
            let active = state.browser_filter == *fv;
            let hov = ctx.hovered(fx, top_by + 2.5, w, 25.0);
            if active {
                ctx.rrect(fx, top_by + 2.5, w, 25.0, 12.5, pal.pill_active);
            } else if hov {
                ctx.rrect(fx, top_by + 2.5, w, 25.0, 12.5, pal.hover);
            }
            let l_tw = ctx.measure(FontFace::SemiBold, 10.0, flbl);
            let n_str = fcnt.to_string();
            let n_tw = ctx.measure(FontFace::Mono, 9.0, &n_str);
            let cx_start = fx + (w - (l_tw + 6.0 + n_tw)) * 0.5;
            ctx.text(
                FontFace::SemiBold,
                10.0,
                cx_start,
                top_by + 2.5,
                25.0,
                flbl,
                if active { pal.text_primary } else { pal.text_secondary },
                None,
            );
            ctx.text(
                FontFace::Mono,
                9.0,
                cx_start + l_tw + 6.0,
                top_by + 2.5,
                25.0,
                &n_str,
                if active { pal.text_secondary } else { pal.text_muted },
                None,
            );
            ctx.push_hit(fx, top_by, w, 30.0, UiAction::SetBrowserFilter(*fv));
            fx += w;
        }

        // Search input box
        let sbx = rx + pad_b;
        let sbw = (fbar_x - sbx - 10.0).max(120.0);
        ctx.rrect(sbx, top_by, sbw, 30.0, 8.0, pal.canvas);
        ctx.srrect_a(
            sbx,
            top_by,
            sbw,
            30.0,
            8.0,
            1.0,
            if state.text_focus == TextFocus::BrowserSearch {
                pal.border_strong
            } else {
                pal.border_subtle
            },
        );
        let s = ctx.scale;
        draw_icon_search(ctx.pixmap, (sbx + 14.0) * s, (top_by + 15.0) * s, 12.5 * s, pal.text_muted);
        let q_disp = if state.browser_query.is_empty() {
            t.filter_placeholder
        } else {
            &state.browser_query
        };
        ctx.text(
            FontFace::Regular,
            11.0,
            sbx + 28.0,
            top_by,
            30.0,
            q_disp,
            if state.browser_query.is_empty() { pal.text_muted } else { pal.text_primary },
            Some(sbw - 38.0),
        );
        if state.text_focus == TextFocus::BrowserSearch {
            let qw = if state.browser_query.is_empty() {
                0.0
            } else {
                ctx.measure(FontFace::Regular, 11.0, &state.browser_query)
            };
            let caret_x = (sbx + 29.0 + qw).min(sbx + sbw - 10.0);
            ctx.rect(caret_x, top_by + 8.0, 1.2, 14.0, pal.text_primary);
        }
        ctx.push_hit(sbx, top_by, sbw, 30.0, UiAction::FocusBrowserInput);

        // 2-column scrollable plugin grid
        let matches: Vec<(usize, String, PluginFormat)> = state
            .matching_plugins()
            .into_iter()
            .map(|(oi, p)| (oi, p.name.clone(), p.format))
            .collect();
        let grid_y = top_by + 40.0;
        let grid_h = (ry + list_h - pad_b - grid_y).max(40.0);
        if matches.is_empty() {
            ctx.text_center(
                FontFace::Regular,
                11.5,
                rx + pad_b,
                grid_y,
                rw - pad_b * 2.0,
                grid_h,
                if state.scanned_plugins.is_empty() { t.run_scan_first } else { t.no_match },
                pal.text_muted,
            );
        } else {
            let col_gap = 8.0;
            let row_gap = 8.0;
            let item_h = 36.0;
            let col_w = (rw - pad_b * 2.0 - col_gap) * 0.5;
            let total_rows = (matches.len() + 1) / 2;
            let max_scroll = ((total_rows as f32 * (item_h + row_gap) - row_gap) - grid_h).max(0.0);
            state.browser_scroll = state.browser_scroll.clamp(0.0, max_scroll);
            let start_row = (state.browser_scroll / (item_h + row_gap)).floor() as usize;
            let visible_rows = (grid_h / (item_h + row_gap)).ceil() as usize + 1;

            for r_off in 0..visible_rows {
                let row_idx = start_row + r_off;
                let iy = grid_y + (row_idx as f32 * (item_h + row_gap)) - state.browser_scroll;
                if iy + item_h < grid_y || iy > grid_y + grid_h {
                    continue;
                }
                if iy + item_h > ry + list_h - 4.0 {
                    break;
                }
                for col in 0..2 {
                    let Some((orig_i, name, fmt)) = matches.get(row_idx * 2 + col) else {
                        break;
                    };
                    let ix = rx + pad_b + col as f32 * (col_w + col_gap);
                    let hov = ctx.hovered(ix, iy, col_w, item_h);
                    ctx.rrect(ix, iy, col_w, item_h, 8.0, if hov { pal.hover } else { pal.surface });
                    ctx.srrect_a(
                        ix,
                        iy,
                        col_w,
                        item_h,
                        8.0,
                        1.0,
                        if hov { pal.border_strong } else { pal.border_subtle },
                    );
                    let is_v3 = *fmt == PluginFormat::Vst3;
                    let ft = if is_v3 { "VST3" } else { "VST2" };
                    let badge_w = 34.0;
                    let bx = ix + col_w - badge_w - 8.0;
                    if is_v3 {
                        ctx.rrect_a(bx, iy + 9.0, badge_w, 18.0, 5.0, pal.sky_bg);
                    } else {
                        ctx.rrect(bx, iy + 9.0, badge_w, 18.0, 5.0, pal.recessed);
                    }
                    ctx.text_center(
                        FontFace::Mono,
                        8.5,
                        bx,
                        iy + 9.0,
                        badge_w,
                        18.0,
                        ft,
                        if is_v3 { pal.sky_fg } else { pal.text_muted },
                    );
                    ctx.text(
                        FontFace::SemiBold,
                        11.5,
                        ix + 11.0,
                        iy,
                        item_h,
                        name,
                        pal.text_primary,
                        Some((bx - ix - 18.0).max(40.0)),
                    );
                    ctx.push_hit(
                        ix,
                        iy,
                        col_w,
                        item_h,
                        UiAction::AddPlugin {
                            strip: sel,
                            plugin_idx: *orig_i,
                        },
                    );
                }
            }
        }
    } else if rack_strip.plugins.is_empty() {
        // Honest calm empty state with direct CTA
        ctx.rrect(rx, ry, rw, list_h, 12.0, pal.recessed);
        ctx.srrect_a(rx, ry, rw, list_h, 12.0, 1.0, pal.border_subtle);
        let mid_y = ry + list_h * 0.5;
        ctx.text_center(FontFace::Regular, 12.0, rx, mid_y - 28.0, rw, 20.0, t.no_plugins, pal.text_secondary);
        let e_lbl = t.add_plugin;
        let e_tw = ctx.measure(FontFace::SemiBold, 11.5, e_lbl);
        let e_bw = 14.0 + 11.0 + 6.0 + e_tw + 16.0;
        let e_bx = rx + (rw - e_bw) * 0.5;
        let e_by = mid_y + 2.0;
        let hov_e = ctx.hovered(e_bx, e_by, e_bw, 32.0);
        ctx.rrect(e_bx, e_by, e_bw, 32.0, 16.0, if hov_e { pal.cta_hover } else { pal.cta_bg });
        let s = ctx.scale;
        draw_icon_plus(ctx.pixmap, (e_bx + 18.0) * s, (e_by + 16.0) * s, 11.0 * s, pal.cta_fg);
        ctx.text(FontFace::SemiBold, 11.5, e_bx + 29.0, e_by, 32.0, e_lbl, pal.cta_fg, None);
        ctx.push_hit(e_bx, e_by, e_bw, 32.0, UiAction::ToggleBrowser { strip: sel });
    } else {
        // Single-row sleek plugin chain cards (50px height, 8px gap)
        let total = rack_strip.plugins.len();
        let row_h = 50.0;
        let row_gap = 8.0;
        let max_scroll = ((total as f32 * (row_h + row_gap) - row_gap) - list_h).max(0.0);
        state.strip_scroll[sel] = state.strip_scroll[sel].clamp(0.0, max_scroll);
        let mut sy_slot = ry - state.strip_scroll[sel];

        for (idx, slot) in rack_strip.plugins.iter().enumerate() {
            if sy_slot + row_h >= ry && sy_slot <= ry + list_h {
                let vis_top = sy_slot.max(ry);
                let vis_bot = (sy_slot + row_h).min(ry + list_h);
                if vis_bot - vis_top >= 26.0 {
                    ctx.rrect(rx, sy_slot, rw, row_h, 10.0, pal.recessed);
                    ctx.srrect_a(
                        rx,
                        sy_slot,
                        rw,
                        row_h,
                        10.0,
                        1.0,
                        if slot.bypassed { pal.border_subtle } else { pal.border_strong },
                    );

                    // Bypass LED toggle (28x28 hit area)
                    ctx.circle(
                        rx + 20.0,
                        sy_slot + row_h * 0.5,
                        4.5,
                        if slot.bypassed { pal.text_muted } else { pal.amber_dot },
                    );
                    ctx.push_hit(
                        rx + 6.0,
                        sy_slot + 11.0,
                        28.0,
                        28.0,
                        UiAction::ToggleSlotBypass {
                            strip: sel,
                            slot_id: slot.id.clone(),
                            next: !slot.bypassed,
                        },
                    );

                    // Right-side controls (Delete, optional Up/Down, Open UI)
                    let del_x = rx + rw - 38.0;
                    let hov_del = ctx.hovered(del_x, sy_slot + 11.0, 28.0, 28.0);
                    if hov_del {
                        ctx.rrect_a(del_x, sy_slot + 11.0, 28.0, 28.0, 8.0, pal.clip_bg);
                    }
                    let s = ctx.scale;
                    draw_icon_close(
                        ctx.pixmap,
                        (del_x + 14.0) * s,
                        (sy_slot + 25.0) * s,
                        11.5 * s,
                        if hov_del { pal.clip_fg } else { pal.text_secondary },
                    );
                    ctx.push_hit(
                        del_x,
                        sy_slot + 11.0,
                        28.0,
                        28.0,
                        UiAction::RemoveSlot {
                            strip: sel,
                            slot_id: slot.id.clone(),
                        },
                    );

                    let mut ctrl_left = del_x;
                    if total > 1 {
                        let dn_x = del_x - 30.0;
                        let up_x = dn_x - 28.0;
                        let hov_dn = idx + 1 < total && ctx.hovered(dn_x, sy_slot + 11.0, 26.0, 28.0);
                        let hov_up = idx > 0 && ctx.hovered(up_x, sy_slot + 11.0, 26.0, 28.0);
                        if hov_dn {
                            ctx.rrect(dn_x, sy_slot + 11.0, 26.0, 28.0, 7.0, pal.hover);
                        }
                        if hov_up {
                            ctx.rrect(up_x, sy_slot + 11.0, 26.0, 28.0, 7.0, pal.hover);
                        }
                        draw_icon_chevron_up(
                            ctx.pixmap,
                            (up_x + 13.0) * s,
                            (sy_slot + 25.0) * s,
                            11.5 * s,
                            if idx == 0 { pal.text_muted } else { pal.text_secondary },
                        );
                        draw_icon_chevron_down(
                            ctx.pixmap,
                            (dn_x + 13.0) * s,
                            (sy_slot + 25.0) * s,
                            11.5 * s,
                            if idx + 1 == total { pal.text_muted } else { pal.text_secondary },
                        );
                        if idx > 0 {
                            ctx.push_hit(
                                up_x,
                                sy_slot + 11.0,
                                26.0,
                                28.0,
                                UiAction::MoveSlot {
                                    strip: sel,
                                    slot_id: slot.id.clone(),
                                    delta: -1,
                                },
                            );
                        }
                        if idx + 1 < total {
                            ctx.push_hit(
                                dn_x,
                                sy_slot + 11.0,
                                26.0,
                                28.0,
                                UiAction::MoveSlot {
                                    strip: sel,
                                    slot_id: slot.id.clone(),
                                    delta: 1,
                                },
                            );
                        }
                        ctrl_left = up_x;
                    }

                    // Open UI pill button
                    let ui_tw = ctx.measure(FontFace::SemiBold, 10.5, t.open_ui);
                    let ui_w = 10.0 + 12.0 + 6.0 + ui_tw + 12.0;
                    let ui_x = ctrl_left - ui_w - 8.0;
                    let hov_ui = ctx.hovered(ui_x, sy_slot + 11.0, ui_w, 28.0);
                    ctx.rrect(ui_x, sy_slot + 11.0, ui_w, 28.0, 14.0, if hov_ui { pal.hover } else { pal.surface });
                    ctx.srrect_a(
                        ui_x,
                        sy_slot + 11.0,
                        ui_w,
                        28.0,
                        14.0,
                        1.0,
                        if hov_ui { pal.border_strong } else { pal.border_subtle },
                    );
                    draw_icon_sliders(
                        ctx.pixmap,
                        (ui_x + 15.0) * s,
                        (sy_slot + 25.0) * s,
                        11.5 * s,
                        if hov_ui { pal.text_primary } else { pal.text_secondary },
                    );
                    ctx.text(
                        FontFace::SemiBold,
                        10.5,
                        ui_x + 26.0,
                        sy_slot + 11.0,
                        28.0,
                        t.open_ui,
                        pal.text_primary,
                        None,
                    );
                    ctx.push_hit(
                        ui_x,
                        sy_slot + 11.0,
                        ui_w,
                        28.0,
                        UiAction::OpenSlotUi {
                            strip: sel,
                            slot_id: slot.id.clone(),
                        },
                    );

                    // Format pill badge + Plugin name
                    let is_v3 = slot.format == PluginFormat::Vst3;
                    let fmt_txt = if is_v3 { "VST3" } else { "VST2" };
                    let fmt_w = 38.0;
                    let fmt_x = ui_x - fmt_w - 10.0;
                    if is_v3 {
                        ctx.rrect_a(fmt_x, sy_slot + 16.0, fmt_w, 18.0, 5.0, pal.sky_bg);
                    } else {
                        ctx.rrect(fmt_x, sy_slot + 16.0, fmt_w, 18.0, 5.0, pal.surface);
                        ctx.srrect_a(fmt_x, sy_slot + 16.0, fmt_w, 18.0, 5.0, 1.0, pal.border_subtle);
                    }
                    ctx.text_center(
                        FontFace::Mono,
                        9.0,
                        fmt_x,
                        sy_slot + 16.0,
                        fmt_w,
                        18.0,
                        fmt_txt,
                        if is_v3 { pal.sky_fg } else { pal.text_muted },
                    );

                    ctx.text(
                        FontFace::SemiBold,
                        13.0,
                        rx + 36.0,
                        sy_slot,
                        row_h,
                        &slot.name,
                        if slot.bypassed { pal.text_muted } else { pal.text_primary },
                        Some((fmt_x - (rx + 46.0)).max(60.0)),
                    );
                }
            }
            sy_slot += row_h + row_gap;
        }
    }

    // ------------------------------------------------------------------
    // Floating Folders Drawer
    // ------------------------------------------------------------------
    if state.folders_open {
        let dw = (lw - 32.0).min(450.0);
        let dirs = state.rack.custom_scan_dirs.clone();
        let rows_h = if dirs.is_empty() { 34.0 } else { (dirs.len().min(5) as f32) * 30.0 };
        let dh = 88.0 + rows_h;
        let dx = pad_x;
        let dy = footer_y - 10.0 - dh;

        ctx.shadow(dx, dy, dw, dh, 12.0, pal.shadow_alpha);
        ctx.rrect(dx, dy, dw, dh, 12.0, pal.elevated);
        ctx.srrect_a(dx, dy, dw, dh, 12.0, 1.0, pal.border_strong);
        ctx.specular(dx, dy, dw, 12.0, pal.specular_alpha);
        ctx.text(FontFace::SemiBold, 12.0, dx + 14.0, dy + 8.0, 24.0, t.plugin_folders, pal.text_primary, None);

        let cx_btn = dx + dw - 34.0;
        let s = ctx.scale;
        if ctx.hovered(cx_btn, dy + 8.0, 24.0, 24.0) {
            ctx.rrect(cx_btn, dy + 8.0, 24.0, 24.0, 7.0, pal.hover);
        }
        draw_icon_close(ctx.pixmap, (cx_btn + 12.0) * s, (dy + 20.0) * s, 11.0 * s, pal.text_secondary);
        ctx.push_hit(cx_btn, dy + 8.0, 24.0, 24.0, UiAction::CloseFoldersDrawer);

        let mut dry = dy + 38.0;
        if dirs.is_empty() {
            ctx.text_center(
                FontFace::Regular,
                11.0,
                dx + 14.0,
                dry,
                dw - 28.0,
                30.0,
                t.default_paths_only,
                pal.text_muted,
            );
        } else {
            for dir in dirs.iter().take(5) {
                ctx.rrect(dx + 14.0, dry, dw - 28.0, 25.0, 6.0, pal.recessed);
                ctx.srrect_a(dx + 14.0, dry, dw - 28.0, 25.0, 6.0, 1.0, pal.border_subtle);
                ctx.text(
                    FontFace::Mono,
                    10.0,
                    dx + 22.0,
                    dry,
                    25.0,
                    dir,
                    pal.text_secondary,
                    Some(dw - 68.0),
                );
                let rem_x = dx + dw - 39.0;
                let hov_r = ctx.hovered(rem_x, dry + 1.5, 22.0, 22.0);
                if hov_r {
                    ctx.rrect_a(rem_x, dry + 1.5, 22.0, 22.0, 5.0, pal.clip_bg);
                }
                draw_icon_close(
                    ctx.pixmap,
                    (rem_x + 11.0) * s,
                    (dry + 12.5) * s,
                    9.5 * s,
                    if hov_r { pal.clip_fg } else { pal.text_muted },
                );
                ctx.push_hit(rem_x, dry, 22.0, 25.0, UiAction::RemoveFolder(dir.clone()));
                dry += 30.0;
            }
        }

        let in_y = dy + dh - 40.0;
        let add_w = 68.0;
        let in_w = dw - 28.0 - add_w - 8.0;
        ctx.rrect(dx + 14.0, in_y, in_w, 28.0, 8.0, pal.canvas);
        ctx.srrect_a(
            dx + 14.0,
            in_y,
            in_w,
            28.0,
            8.0,
            1.0,
            if state.text_focus == TextFocus::FolderPath {
                pal.border_strong
            } else {
                pal.border_subtle
            },
        );
        let f_txt = if state.folder_input.is_empty() {
            "D:\\VST"
        } else {
            &state.folder_input
        };
        ctx.text(
            FontFace::Mono,
            10.5,
            dx + 22.0,
            in_y,
            28.0,
            f_txt,
            if state.folder_input.is_empty() { pal.text_muted } else { pal.text_primary },
            Some(in_w - 16.0),
        );
        ctx.push_hit(dx + 14.0, in_y, in_w, 28.0, UiAction::FocusFolderInput);

        let ax = dx + 14.0 + in_w + 8.0;
        let hov_ad = ctx.hovered(ax, in_y, add_w, 28.0);
        ctx.rrect(ax, in_y, add_w, 28.0, 14.0, if hov_ad { pal.cta_hover } else { pal.cta_bg });
        ctx.text_center(FontFace::SemiBold, 11.0, ax, in_y, add_w, 28.0, t.add, pal.cta_fg);
        ctx.push_hit(ax, in_y, add_w, 28.0, UiAction::AddFolder);
    }

    // ------------------------------------------------------------------
    // 4-Step Bilingual Guided Onboarding & Setup Modal
    // ------------------------------------------------------------------
    if state.modal_open {
        ctx.rect_a(0.0, 0.0, lw, lh, pal.backdrop.0, pal.backdrop.1);
        ctx.modal_blocks = false;

        let mw = (lw - 36.0).min(540.0);
        let mh = (lh - 36.0).min(410.0);
        let mx = (lw - mw) * 0.5;
        let my = (lh - mh) * 0.5;

        ctx.shadow(mx, my, mw, mh, 16.0, pal.shadow_alpha);
        ctx.rrect(mx, my, mw, mh, 16.0, pal.elevated);
        ctx.srrect_a(mx, my, mw, mh, 16.0, 1.0, pal.border_strong);
        ctx.specular(mx, my, mw, 16.0, pal.specular_alpha);

        // Modal Header
        ctx.rect_a(mx, my + 48.0, mw, 1.0, pal.divider.0, pal.divider.1);
        ctx.text_tracked(FontFace::Bold, 14.0, mx + 20.0, my, 48.0, t.guide_title, pal.text_primary, -0.2, None);
        let title_w = ctx.measure_tracked(FontFace::Bold, 14.0, t.guide_title, -0.2);
        let step_tag = format!("{} {}/4", t.step_of, state.wizard_step);
        ctx.text(FontFace::Mono, 10.0, mx + 20.0 + title_w + 10.0, my, 48.0, &step_tag, pal.text_muted, None);

        let close_x = mx + mw - 42.0;
        let s = ctx.scale;
        if ctx.hovered(close_x, my + 11.0, 26.0, 26.0) {
            ctx.rrect(close_x, my + 11.0, 26.0, 26.0, 8.0, pal.hover);
        }
        draw_icon_close(ctx.pixmap, (close_x + 13.0) * s, (my + 24.0) * s, 11.5 * s, pal.text_secondary);
        ctx.push_hit(close_x, my + 11.0, 26.0, 26.0, UiAction::CloseModal);

        let lp_x = close_x - 66.0;
        let lp_y = my + 12.0;
        ctx.rrect(lp_x, lp_y, 56.0, 24.0, 12.0, pal.recessed);
        ctx.srrect_a(lp_x, lp_y, 56.0, 24.0, 12.0, 1.0, pal.border_subtle);
        for (li, (lbl, lv)) in [("ID", Lang::Id), ("EN", Lang::En)].iter().enumerate() {
            let px = lp_x + 2.0 + li as f32 * 26.0;
            let active = state.lang == *lv;
            if active {
                ctx.rrect(px, lp_y + 2.0, 26.0, 20.0, 10.0, pal.pill_active);
            }
            ctx.text_center(
                FontFace::Mono,
                9.5,
                px,
                lp_y + 2.0,
                26.0,
                20.0,
                lbl,
                if active { pal.text_primary } else { pal.text_muted },
            );
            ctx.push_hit(px, lp_y, 26.0, 24.0, UiAction::SetLang(*lv));
        }

        // Progress bar (4 pill segments)
        for p in 1..=4u8 {
            let seg_w = (mw - 40.0 - 18.0) / 4.0;
            let px = mx + 20.0 + (seg_w + 6.0) * (p - 1) as f32;
            if p <= state.wizard_step {
                ctx.rrect(px, my + 58.0, seg_w, 3.0, 1.5, pal.cta_bg);
            } else {
                ctx.rrect_a(px, my + 58.0, seg_w, 3.0, 1.5, pal.border_subtle);
            }
        }

        let bx = mx + 20.0;
        let bw = mw - 40.0;
        let mut by = my + 74.0;

        match state.wizard_step {
            1 => {
                ctx.text_tracked(FontFace::Bold, 17.0, bx, by, 24.0, t.s1_heading, pal.text_primary, -0.3, Some(bw));
                by += 28.0;
                ctx.text(FontFace::Regular, 11.5, bx, by, 18.0, t.s1_body, pal.text_secondary, Some(bw));
                by += 46.0;

                let card_w = (bw - 12.0) * 0.5;
                let card_h = 104.0;
                for (ci, (title, sub, lang_val)) in [
                    ("Bahasa Indonesia", "Panduan santai & mudah diikuti", Lang::Id),
                    ("English", "Plain, step-by-step setup guide", Lang::En),
                ]
                .iter()
                .enumerate()
                {
                    let cx = bx + (card_w + 12.0) * ci as f32;
                    let active = state.lang == *lang_val;
                    let hov = ctx.hovered(cx, by, card_w, card_h);
                    ctx.rrect(
                        cx,
                        by,
                        card_w,
                        card_h,
                        12.0,
                        if active { pal.pill_active } else if hov { pal.hover } else { pal.recessed },
                    );
                    ctx.srrect_a(
                        cx,
                        by,
                        card_w,
                        card_h,
                        12.0,
                        if active { 1.5 } else { 1.0 },
                        if active {
                            (pal.cta_bg, 220)
                        } else if hov {
                            pal.border_strong
                        } else {
                            pal.border_subtle
                        },
                    );
                    ctx.text(FontFace::SemiBold, 14.0, cx + 18.0, by + 26.0, 22.0, title, pal.text_primary, Some(card_w - 36.0));
                    ctx.text(FontFace::Regular, 11.0, cx + 18.0, by + 54.0, 20.0, sub, pal.text_secondary, Some(card_w - 36.0));
                    ctx.push_hit(cx, by, card_w, card_h, UiAction::SetLang(*lang_val));
                }
            }
            2 => {
                ctx.text_tracked(FontFace::Bold, 17.0, bx, by, 24.0, t.s2_heading, pal.text_primary, -0.3, Some(bw));
                by += 28.0;
                #[cfg(windows)]
                let desc = t.s2_body_win;
                #[cfg(not(windows))]
                let desc = t.s2_body_linux;
                ctx.text(FontFace::Regular, 11.5, bx, by, 18.0, desc, pal.text_secondary, Some(bw));
                by += 36.0;

                let (vm_detail, vm_badge, vm_bg, vm_fg) =
                    if !state.integration.vm_installed || !state.integration.driver_registered {
                        (t.s2_vm_missing, "MISSING", pal.clip_bg, pal.clip_fg)
                    } else if !state.integration.vm_running {
                        (t.s2_vm_stopped, "STOPPED", pal.amber_bg, pal.amber_fg)
                    } else if !state.integration.insert_supported {
                        (t.s2_vm_standard, "STANDARD", pal.clip_bg, pal.clip_fg)
                    } else {
                        (t.s2_vm_ready, "READY", pal.ok_bg, pal.ok_fg)
                    };
                let vm_title = if state.integration.vm_type.is_empty() {
                    "Voicemeeter / Audio".to_string()
                } else {
                    format!("Audio ({})", state.integration.vm_type)
                };
                draw_modal_row(&mut ctx, pal, bx, by, bw, 58.0, &vm_title, vm_detail, vm_badge, vm_bg, vm_fg);
                by += 68.0;

                let (a_detail, a_badge, a_bg, a_fg) = if state.integration.asio_connected {
                    (t.s2_asio_ok.to_string(), "OK", pal.ok_bg, pal.ok_fg)
                } else if let Some(ref host) = state.integration.conflicting_host {
                    (format!("{}{}{}", t.s2_conflict_prefix, host, t.s2_conflict_suffix), "BUSY", pal.clip_bg, pal.clip_fg)
                } else {
                    (t.s2_asio_wait.to_string(), "WAIT", pal.amber_bg, pal.amber_fg)
                };
                draw_modal_row(&mut ctx, pal, bx, by, bw, 58.0, "Audio Link", &a_detail, a_badge, a_bg, a_fg);
                by += 70.0;

                let b1w = ctx.measure(FontFace::SemiBold, 11.0, t.s2_open_vm) + 26.0;
                let b2w = ctx.measure(FontFace::SemiBold, 11.0, t.s2_recheck) + 26.0;
                ctx.rrect(bx, by, b1w, 30.0, 15.0, if ctx.hovered(bx, by, b1w, 30.0) { pal.hover } else { pal.recessed });
                ctx.srrect_a(bx, by, b1w, 30.0, 15.0, 1.0, pal.border_strong);
                ctx.text_center(FontFace::SemiBold, 11.0, bx, by, b1w, 30.0, t.s2_open_vm, pal.text_primary);
                ctx.push_hit(bx, by, b1w, 30.0, UiAction::WizardLaunchVm);

                let rx_btn = bx + b1w + 8.0;
                ctx.rrect(rx_btn, by, b2w, 30.0, 15.0, if ctx.hovered(rx_btn, by, b2w, 30.0) { pal.hover } else { pal.recessed });
                ctx.srrect_a(rx_btn, by, b2w, 30.0, 15.0, 1.0, pal.border_subtle);
                ctx.text_center(FontFace::SemiBold, 11.0, rx_btn, by, b2w, 30.0, t.s2_recheck, pal.text_primary);
                ctx.push_hit(rx_btn, by, b2w, 30.0, UiAction::WizardRecheck);
            }
            3 => {
                ctx.text_tracked(FontFace::Bold, 17.0, bx, by, 24.0, t.s3_heading, pal.text_primary, -0.3, Some(bw));
                by += 28.0;
                ctx.text(FontFace::Regular, 11.5, bx, by, 18.0, t.s3_body, pal.text_secondary, Some(bw));
                by += 32.0;

                for i in 0..3 {
                    let st = &state.vm.strips[i];
                    let checked = state.wizard_strip_checks[i];
                    let hov = ctx.hovered(bx, by, bw, 46.0);
                    ctx.rrect(bx, by, bw, 46.0, 10.0, if hov { pal.hover } else { pal.recessed });
                    ctx.srrect_a(
                        bx,
                        by,
                        bw,
                        46.0,
                        10.0,
                        1.0,
                        if checked {
                            (pal.cta_bg, 200)
                        } else if hov {
                            pal.border_strong
                        } else {
                            pal.border_subtle
                        },
                    );
                    ctx.rrect(bx + 12.0, by + 14.0, 18.0, 18.0, 5.0, if checked { pal.cta_bg } else { pal.canvas });
                    ctx.srrect_a(
                        bx + 12.0,
                        by + 14.0,
                        18.0,
                        18.0,
                        5.0,
                        1.0,
                        if checked { (pal.cta_bg, 255) } else { pal.border_strong },
                    );
                    if checked {
                        draw_icon_check(ctx.pixmap, (bx + 21.0) * s, (by + 23.0) * s, 12.0 * s, pal.cta_fg);
                    }
                    ctx.text(FontFace::Mono, 10.0, bx + 40.0, by, 46.0, STRIP_CHANNELS[i], pal.text_muted, None);
                    let lbl = strip_display_label(i, &st.label);
                    let dev = if st.device_name.is_empty() { t.s3_no_device } else { &st.device_name };
                    ctx.text(FontFace::SemiBold, 12.0, bx + 76.0, by + 6.0, 18.0, &lbl, pal.text_primary, Some(bw - 150.0));
                    ctx.text(FontFace::Mono, 9.5, bx + 76.0, by + 24.0, 16.0, dev, pal.text_muted, Some(bw - 150.0));
                    let st_lbl = if st.insert_on { t.s4_on } else { t.s4_off };
                    let sbw = ctx.measure(FontFace::Mono, 9.0, st_lbl) + 14.0;
                    ctx.rrect_a(
                        bx + bw - sbw - 12.0,
                        by + 13.0,
                        sbw,
                        20.0,
                        6.0,
                        if st.insert_on { pal.ok_bg } else { pal.amber_bg },
                    );
                    ctx.text_center(
                        FontFace::Mono,
                        9.0,
                        bx + bw - sbw - 12.0,
                        by + 13.0,
                        sbw,
                        20.0,
                        st_lbl,
                        if st.insert_on { pal.ok_fg } else { pal.amber_fg },
                    );
                    ctx.push_hit(bx, by, bw, 46.0, UiAction::WizardToggleStrip(i));
                    by += 52.0;
                }

                ctx.text(FontFace::Regular, 10.0, bx, by + 2.0, 16.0, t.s3_safety, pal.text_secondary, Some(bw));
                by += 26.0;

                let c_lbl = if state.wizard_connecting { t.s3_connecting } else { t.s3_connect_btn };
                let cw = (ctx.measure(FontFace::SemiBold, 11.0, c_lbl) + 30.0).max(170.0);
                let dis = state.wizard_connecting || !state.integration.insert_supported;
                ctx.rrect(bx, by, cw, 32.0, 16.0, if dis { pal.recessed } else { pal.cta_bg });
                ctx.text_center(FontFace::SemiBold, 11.0, bx, by, cw, 32.0, c_lbl, if dis { pal.text_muted } else { pal.cta_fg });
                if !dis {
                    ctx.push_hit(bx, by, cw, 32.0, UiAction::WizardAutoConnect);
                }

                if let Some((ref msg, kind)) = state.wizard_result {
                    let col = match kind {
                        ToastKind::Ok => pal.ok_fg,
                        ToastKind::Err => pal.clip_fg,
                        ToastKind::Info => pal.text_secondary,
                    };
                    ctx.text(FontFace::Mono, 10.0, bx + cw + 12.0, by, 32.0, msg, col, Some((bw - cw - 14.0).max(60.0)));
                }
            }
            _ => {
                ctx.text_tracked(FontFace::Bold, 17.0, bx, by, 24.0, t.s4_heading, pal.text_primary, -0.3, Some(bw));
                by += 28.0;
                ctx.text(FontFace::Regular, 11.5, bx, by, 18.0, t.s4_body, pal.text_secondary, Some(bw));
                by += 36.0;

                let amp_msg = if state.integration.vst3_dir.is_empty() {
                    if state.integration.has_thaaan_amp { t.s4_amp_found.to_string() } else { t.s4_amp_missing.to_string() }
                } else if state.integration.has_thaaan_amp {
                    format!("{} ({})", t.s4_amp_found, state.integration.vst3_dir)
                } else {
                    format!("{} ({})", t.s4_amp_missing, state.integration.vst3_dir)
                };
                draw_modal_row(
                    &mut ctx,
                    pal,
                    bx,
                    by,
                    bw,
                    60.0,
                    t.s4_vst_folder,
                    &amp_msg,
                    if state.integration.has_thaaan_amp { "OK" } else { "VST3" },
                    if state.integration.has_thaaan_amp { pal.ok_bg } else { pal.amber_bg },
                    if state.integration.has_thaaan_amp { pal.ok_fg } else { pal.amber_fg },
                );
                by += 68.0;

                let obw = ctx.measure(FontFace::SemiBold, 11.0, t.s4_open_folder) + 26.0;
                let rbw = ctx.measure(FontFace::SemiBold, 11.0, t.s4_rescan) + 26.0;
                ctx.rrect(bx, by, obw, 30.0, 15.0, if ctx.hovered(bx, by, obw, 30.0) { pal.hover } else { pal.recessed });
                ctx.srrect_a(bx, by, obw, 30.0, 15.0, 1.0, pal.border_strong);
                ctx.text_center(FontFace::SemiBold, 11.0, bx, by, obw, 30.0, t.s4_open_folder, pal.text_primary);
                ctx.push_hit(bx, by, obw, 30.0, UiAction::WizardOpenVst3Folder);

                let rx_btn = bx + obw + 8.0;
                ctx.rrect(rx_btn, by, rbw, 30.0, 15.0, if ctx.hovered(rx_btn, by, rbw, 30.0) { pal.hover } else { pal.recessed });
                ctx.srrect_a(rx_btn, by, rbw, 30.0, 15.0, 1.0, pal.border_subtle);
                ctx.text_center(FontFace::SemiBold, 11.0, rx_btn, by, rbw, 30.0, t.s4_rescan, pal.text_primary);
                ctx.push_hit(rx_btn, by, rbw, 30.0, UiAction::ScanPlugins);
                by += 44.0;

                let hov_su = ctx.hovered(bx, by, bw, 58.0);
                ctx.rrect(bx, by, bw, 58.0, 10.0, if hov_su { pal.hover } else { pal.recessed });
                ctx.srrect_a(
                    bx,
                    by,
                    bw,
                    58.0,
                    10.0,
                    1.0,
                    if state.autostart_enabled {
                        (pal.ok_dot, 160)
                    } else if hov_su {
                        pal.border_strong
                    } else {
                        pal.border_subtle
                    },
                );
                ctx.text(FontFace::SemiBold, 12.0, bx + 14.0, by + 10.0, 18.0, t.s4_startup_label, pal.text_primary, Some(bw - 88.0));
                ctx.text(FontFace::Regular, 10.5, bx + 14.0, by + 30.0, 16.0, t.s4_startup_desc, pal.text_secondary, Some(bw - 88.0));
                let st_pill = if state.autostart_enabled { t.s4_on } else { t.s4_off };
                let spw = ctx.measure(FontFace::Mono, 9.5, st_pill) + 14.0;
                ctx.rrect_a(
                    bx + bw - spw - 14.0,
                    by + 19.0,
                    spw,
                    20.0,
                    6.0,
                    if state.autostart_enabled { pal.ok_bg } else { (pal.surface, 255) },
                );
                ctx.text_center(
                    FontFace::Mono,
                    9.5,
                    bx + bw - spw - 14.0,
                    by + 19.0,
                    spw,
                    20.0,
                    st_pill,
                    if state.autostart_enabled { pal.ok_fg } else { pal.text_muted },
                );
                ctx.push_hit(bx, by, bw, 58.0, UiAction::ToggleAutostart);
            }
        }

        // Modal Footer
        let mfy = my + mh - 52.0;
        ctx.rect_a(mx, mfy, mw, 1.0, pal.divider.0, pal.divider.1);

        if state.wizard_step > 1 {
            let bw_back = (ctx.measure(FontFace::SemiBold, 11.0, t.back) + 28.0).max(78.0);
            let hov = ctx.hovered(mx + 20.0, mfy + 10.0, bw_back, 32.0);
            ctx.rrect(mx + 20.0, mfy + 10.0, bw_back, 32.0, 16.0, if hov { pal.hover } else { pal.recessed });
            ctx.srrect_a(mx + 20.0, mfy + 10.0, bw_back, 32.0, 16.0, 1.0, pal.border_subtle);
            ctx.text_center(FontFace::SemiBold, 11.0, mx + 20.0, mfy + 10.0, bw_back, 32.0, t.back, pal.text_primary);
            ctx.push_hit(mx + 20.0, mfy + 10.0, bw_back, 32.0, UiAction::WizardStep(state.wizard_step - 1));
        }

        if state.wizard_step < 4 {
            let nw = (ctx.measure(FontFace::SemiBold, 11.0, t.next) + 32.0).max(92.0);
            let nx = mx + mw - 20.0 - nw;
            let hov = ctx.hovered(nx, mfy + 10.0, nw, 32.0);
            ctx.rrect(nx, mfy + 10.0, nw, 32.0, 16.0, if hov { pal.cta_hover } else { pal.cta_bg });
            ctx.text_center(FontFace::SemiBold, 11.0, nx, mfy + 10.0, nw, 32.0, t.next, pal.cta_fg);
            ctx.push_hit(nx, mfy + 10.0, nw, 32.0, UiAction::WizardStep(state.wizard_step + 1));
        } else {
            let fw_btn = (ctx.measure(FontFace::SemiBold, 11.0, t.finish_btn) + 32.0).max(146.0);
            let fx = mx + mw - 20.0 - fw_btn;
            let hov = ctx.hovered(fx, mfy + 10.0, fw_btn, 32.0);
            ctx.rrect(fx, mfy + 10.0, fw_btn, 32.0, 16.0, if hov { pal.cta_hover } else { pal.cta_bg });
            ctx.text_center(FontFace::SemiBold, 11.0, fx, mfy + 10.0, fw_btn, 32.0, t.finish_btn, pal.cta_fg);
            ctx.push_hit(fx, mfy + 10.0, fw_btn, 32.0, UiAction::WizardFinish);
        }
    }

    // ------------------------------------------------------------------
    // Floating Toast
    // ------------------------------------------------------------------
    if let Some((ref msg, kind, _)) = state.toast {
        let tw = (ctx.measure(FontFace::SemiBold, 11.0, msg) + 28.0).min(lw - 32.0);
        let th = 30.0;
        let tx = lw - pad_x - tw;
        let ty = footer_y - 10.0 - th;
        let (bg, fg) = match kind {
            ToastKind::Ok => (pal.ok_bg, pal.ok_fg),
            ToastKind::Err => (pal.clip_bg, pal.clip_fg),
            ToastKind::Info => ((pal.elevated, 255), pal.text_primary),
        };
        ctx.shadow(tx, ty, tw, th, 15.0, pal.shadow_alpha);
        ctx.rrect(tx, ty, tw, th, 15.0, pal.elevated);
        if !matches!(kind, ToastKind::Info) {
            ctx.rrect_a(tx, ty, tw, th, 15.0, bg);
        }
        ctx.srrect_a(tx, ty, tw, th, 15.0, 1.0, pal.border_strong);
        ctx.text(FontFace::SemiBold, 11.0, tx + 14.0, ty, th, msg, fg, Some(tw - 24.0));
    }

    state.hits = hits;
}

#[allow(clippy::too_many_arguments)]
fn draw_modal_row(
    ctx: &mut DrawCtx<'_>,
    pal: ThemePalette,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    title: &str,
    detail: &str,
    badge: &str,
    badge_bg: (Rgb, u8),
    badge_fg: Rgb,
) {
    ctx.rrect(x, y, w, h, 10.0, pal.recessed);
    ctx.srrect_a(x, y, w, h, 10.0, 1.0, pal.border_subtle);
    let bw = ctx.measure(FontFace::Mono, 9.0, badge) + 14.0;
    ctx.rrect_a(x + w - bw - 12.0, y + (h - 20.0) * 0.5, bw, 20.0, 6.0, badge_bg);
    ctx.text_center(FontFace::Mono, 9.0, x + w - bw - 12.0, y + (h - 20.0) * 0.5, bw, 20.0, badge, badge_fg);
    ctx.text(FontFace::SemiBold, 12.0, x + 14.0, y + 10.0, 18.0, title, pal.text_primary, Some(w - bw - 40.0));
    ctx.text(FontFace::Regular, 10.5, x + 14.0, y + 30.0, 16.0, detail, pal.text_secondary, Some(w - bw - 40.0));
}

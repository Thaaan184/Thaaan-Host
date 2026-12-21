//! Pure-Rust Industrial Hardware Rack UI (`DESIGN.md` 1:1) with 4-step bilingual Guided Onboarding.

use crate::i18n::{tr, Lang};
use crate::renderer::{
    fill_circle, fill_rect, fill_rect_alpha, fill_rounded_rect, stroke_line, stroke_rounded_rect,
    FontFace, Renderer, Rgb,
};
use asio_insert::AsioStatusSnapshot;
use plugin_host::{HostConfig, PluginDescriptor, PluginFormat};
use tiny_skia::Pixmap;
use vm_bridge::VmStatusSnapshot;

// Exact DESIGN.md palette tokens
const BG_CANVAS: Rgb = Rgb(0x14, 0x15, 0x17);
const BG_SURFACE: Rgb = Rgb(0x1D, 0x1F, 0x23);
const BG_RECESSED: Rgb = Rgb(0x10, 0x11, 0x13);
const BG_HOVER: Rgb = Rgb(0x25, 0x28, 0x2E);
const BORDER_SUBTLE: Rgb = Rgb(0x2C, 0x30, 0x37);
const BORDER_STRONG: Rgb = Rgb(0x3E, 0x44, 0x4F);
const TEXT_PRIMARY: Rgb = Rgb(0xEA, 0xEC, 0xEF);
const TEXT_SECONDARY: Rgb = Rgb(0x9A, 0xA1, 0xAC);
const TEXT_MUTED: Rgb = Rgb(0x85, 0x8D, 0x9B);
const ACCENT_AMBER: Rgb = Rgb(0xE5, 0x95, 0x38);
const ACCENT_AMBER_BORDER: Rgb = Rgb(0xF0, 0xB1, 0x66);
const ACCENT_AMBER_TEXT_SOFT: Rgb = Rgb(0xF5, 0xC0, 0x7D);
const ACCENT_AMBER_DIM: Rgb = Rgb(0x33, 0x24, 0x13);
const SIGNAL_OK: Rgb = Rgb(0x2F, 0xB3, 0x6D);
const SIGNAL_OK_DIM: Rgb = Rgb(0x16, 0x2C, 0x20);
const SIGNAL_OK_TEXT: Rgb = Rgb(0xA8, 0xEF, 0xC8);
const SIGNAL_CLIP: Rgb = Rgb(0xE5, 0x48, 0x4D);
const SIGNAL_CLIP_DIM: Rgb = Rgb(0x38, 0x19, 0x1B);
const SIGNAL_CLIP_TEXT: Rgb = Rgb(0xFF, 0xB8, 0xBA);
const VST3_TEXT: Rgb = Rgb(0xE8, 0xB1, 0x6E);
const DIVIDER_SLOT: Rgb = Rgb(0x1E, 0x20, 0x25);
const STRIP_CHANNELS: [&str; 3] = ["1-2", "3-4", "5-6"];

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
    ToggleAutostart,
    OpenSetup,
    ScanPlugins,
    ToggleBypassAll,
    ToggleVmField { strip: usize, field: &'static str, next: bool },
    ToggleStripSleep { strip: usize, next: bool },
    ToggleSlotBypass { strip: usize, slot_id: String, next: bool },
    OpenSlotUi { strip: usize, slot_id: String },
    MoveSlot { strip: usize, slot_id: String, delta: i32 },
    RemoveSlot { strip: usize, slot_id: String },
    ToggleBrowser { strip: usize },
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
    pub asio: AsioStatusSnapshot,
    pub vm: VmStatusSnapshot,
    pub rack: HostConfig,
    pub sleeping: [bool; 3],
    pub autostart_enabled: bool,
    pub scanned_plugins: Vec<PluginDescriptor>,
    pub scanning: bool,

    // Interactive state
    pub hover_pos: (f32, f32),
    pub open_browser_strip: Option<usize>,
    pub browser_query: String,
    pub browser_scroll: f32,
    pub folders_open: bool,
    pub folder_input: String,
    pub text_focus: TextFocus,
    pub strip_scroll: [f32; 3],

    // 4-step Guided Onboarding & Setup Modal
    pub modal_open: bool,
    pub wizard_step: u8, // 1=Language, 2=Audio check, 3=Connect inserts, 4=Plugins & startup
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
    pub toast: Option<(String, ToastKind, f32)>, // (msg, kind, remaining_sec)

    // Hit map for last rendered frame (in logical pixels)
    pub hits: Vec<HitRect>,
}

impl UiState {
    pub fn new(
        lang: Lang,
        asio: AsioStatusSnapshot,
        vm: VmStatusSnapshot,
        rack: HostConfig,
    ) -> Self {
        Self {
            lang,
            asio,
            vm,
            rack,
            sleeping: [false; 3],
            autostart_enabled: false,
            scanned_plugins: Vec::new(),
            scanning: false,
            hover_pos: (-1.0, -1.0),
            open_browser_strip: None,
            browser_query: String::new(),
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
            hits: Vec::with_capacity(64),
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

    /// Updates smoothed meters & toast timer. Returns `true` if another animation frame is needed.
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
        // Iterate in reverse paint order so overlays (modal/drawer) always win.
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
                q.is_empty()
                    || p.name.to_ascii_lowercase().contains(&q)
                    || matches!(
                        (q.as_str(), p.format),
                        ("vst2", PluginFormat::Vst2) | ("vst3", PluginFormat::Vst3)
                    )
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

    fn rect_alpha(&mut self, x: f32, y: f32, w: f32, h: f32, color: Rgb, alpha: u8) {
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

    fn srrect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, sw: f32, color: Rgb) {
        stroke_rounded_rect(
            self.pixmap,
            self.s(x),
            self.s(y),
            self.s(w),
            self.s(h),
            self.s(r),
            self.s(sw),
            color,
        );
    }

    fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, w: f32, color: Rgb) {
        stroke_line(
            self.pixmap,
            self.s(x0),
            self.s(y0),
            self.s(x1),
            self.s(y1),
            self.s(w),
            color,
        );
    }

    fn circle(&mut self, cx: f32, cy: f32, r: f32, color: Rgb) {
        fill_circle(self.pixmap, self.s(cx), self.s(cy), self.s(r), color);
    }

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
            max_w.map(|m| self.s(m)),
        );
    }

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
        );
    }

    fn measure(&mut self, face: FontFace, size: f32, text: &str) -> f32 {
        self.ren.measure_text(face, self.s(size), text) / self.scale.max(0.5)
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
    let t = tr(state.lang);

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

    // Canvas background
    ctx.rect(0.0, 0.0, lw, lh, BG_CANVAS);

    // ------------------------------------------------------------------
    // Topbar (44px)
    // ------------------------------------------------------------------
    let topbar_h = 44.0;
    ctx.rect(0.0, 0.0, lw, topbar_h, BG_SURFACE);
    ctx.rect(0.0, topbar_h - 1.0, lw, 1.0, BORDER_SUBTLE);

    ctx.text(FontFace::Bold, 13.0, 14.0, 0.0, topbar_h, "Thaaan Host", TEXT_PRIMARY, Some(130.0));

    // Topbar right buttons
    let btn_h = 26.0;
    let btn_y = (topbar_h - btn_h) * 0.5;
    let bypass_lbl = if state.rack.bypass_all { t.bypassed } else { t.bypass };
    let scan_lbl = if state.scanning { t.scanning } else { t.scan };

    let bw_bypass = (ctx.measure(FontFace::Bold, 11.0, bypass_lbl) + 20.0).max(58.0);
    let bw_scan = (ctx.measure(FontFace::Bold, 11.0, scan_lbl) + 20.0).max(48.0);
    let bw_setup = (ctx.measure(FontFace::Bold, 11.0, t.setup) + 20.0).max(52.0);
    let start_tw = ctx.measure(FontFace::Bold, 11.0, t.startup);
    let bw_start = (start_tw + 28.0).max(66.0);

    let mut bx = lw - 14.0;
    bx -= bw_bypass;
    let hov_bp = ctx.hovered(bx, btn_y, bw_bypass, btn_h);
    let bp_bg = if state.rack.bypass_all {
        SIGNAL_CLIP_DIM
    } else if hov_bp {
        BG_HOVER
    } else {
        BG_RECESSED
    };
    let bp_bd = if state.rack.bypass_all {
        SIGNAL_CLIP
    } else if hov_bp {
        BORDER_STRONG
    } else {
        BORDER_SUBTLE
    };
    let bp_fg = if state.rack.bypass_all {
        Rgb(0xFF, 0xC2, 0xC4)
    } else {
        TEXT_PRIMARY
    };
    ctx.rrect(bx, btn_y, bw_bypass, btn_h, 4.0, bp_bg);
    ctx.srrect(bx, btn_y, bw_bypass, btn_h, 4.0, 1.0, bp_bd);
    ctx.text_center(FontFace::Bold, 11.0, bx, btn_y, bw_bypass, btn_h, bypass_lbl, bp_fg);
    ctx.push_hit(bx, btn_y, bw_bypass, btn_h, UiAction::ToggleBypassAll);

    bx -= bw_scan + 6.0;
    let hov_sc = ctx.hovered(bx, btn_y, bw_scan, btn_h);
    ctx.rrect(bx, btn_y, bw_scan, btn_h, 4.0, if hov_sc { BG_HOVER } else { BG_RECESSED });
    ctx.srrect(bx, btn_y, bw_scan, btn_h, 4.0, 1.0, if hov_sc { BORDER_STRONG } else { BORDER_SUBTLE });
    ctx.text_center(FontFace::Bold, 11.0, bx, btn_y, bw_scan, btn_h, scan_lbl, TEXT_PRIMARY);
    if !state.scanning {
        ctx.push_hit(bx, btn_y, bw_scan, btn_h, UiAction::ScanPlugins);
    }

    bx -= bw_setup + 6.0;
    let needs_attn = !state.vm.connected || !state.asio.connected;
    let hov_su = ctx.hovered(bx, btn_y, bw_setup, btn_h);
    ctx.rrect(bx, btn_y, bw_setup, btn_h, 4.0, if hov_su { BG_HOVER } else { BG_RECESSED });
    ctx.srrect(
        bx,
        btn_y,
        bw_setup,
        btn_h,
        4.0,
        1.0,
        if needs_attn {
            ACCENT_AMBER
        } else if hov_su {
            BORDER_STRONG
        } else {
            BORDER_SUBTLE
        },
    );
    ctx.text_center(
        FontFace::Bold,
        11.0,
        bx,
        btn_y,
        bw_setup,
        btn_h,
        t.setup,
        if needs_attn { ACCENT_AMBER_TEXT_SOFT } else { TEXT_PRIMARY },
    );
    ctx.push_hit(bx, btn_y, bw_setup, btn_h, UiAction::OpenSetup);

    bx -= bw_start + 6.0;
    let hov_st = ctx.hovered(bx, btn_y, bw_start, btn_h);
    ctx.rrect(bx, btn_y, bw_start, btn_h, 4.0, if hov_st { BG_HOVER } else { BG_RECESSED });
    ctx.srrect(
        bx,
        btn_y,
        bw_start,
        btn_h,
        4.0,
        1.0,
        if state.autostart_enabled || hov_st {
            BORDER_STRONG
        } else {
            BORDER_SUBTLE
        },
    );
    let content_w = 6.0 + 5.0 + start_tw;
    let content_x = bx + (bw_start - content_w) * 0.5;
    ctx.circle(
        content_x + 3.0,
        btn_y + btn_h * 0.5,
        3.0,
        if state.autostart_enabled { SIGNAL_OK } else { TEXT_MUTED },
    );
    ctx.text(
        FontFace::Bold,
        11.0,
        content_x + 11.0,
        btn_y,
        btn_h,
        t.startup,
        TEXT_PRIMARY,
        Some(start_tw + 4.0),
    );
    ctx.push_hit(bx, btn_y, bw_start, btn_h, UiAction::ToggleAutostart);

    // Unified Telemetry pill in center of topbar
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

    let tw_asio = ctx.measure(FontFace::Mono, 11.0, &asio_txt) + 26.0;
    let tw_vm = ctx.measure(FontFace::Mono, 11.0, &vm_txt) + 26.0;
    let tel_w = (tw_asio + 1.0 + tw_vm).min((bx - 135.0).max(120.0));
    let tel_x = ((lw - tel_w) * 0.5).clamp(118.0, (bx - tel_w - 10.0).max(118.0));

    if tel_w >= 140.0 {
        ctx.rrect(tel_x, btn_y, tel_w, btn_h, 4.0, BG_RECESSED);
        ctx.srrect(tel_x, btn_y, tel_w, btn_h, 4.0, 1.0, BORDER_SUBTLE);

        let a_dot = if state.asio.connected {
            SIGNAL_OK
        } else if !state.vm.connected {
            ACCENT_AMBER
        } else {
            SIGNAL_CLIP
        };
        if ctx.hovered(tel_x, btn_y, tw_asio, btn_h) {
            ctx.rrect(tel_x + 1.0, btn_y + 1.0, tw_asio - 1.0, btn_h - 2.0, 3.0, BG_HOVER);
        }
        ctx.circle(tel_x + 11.0, btn_y + btn_h * 0.5, 3.0, a_dot);
        ctx.text(
            FontFace::Mono,
            11.0,
            tel_x + 20.0,
            btn_y,
            btn_h,
            &asio_txt,
            if state.asio.connected { TEXT_PRIMARY } else { TEXT_SECONDARY },
            Some(tw_asio - 24.0),
        );
        ctx.push_hit(tel_x, btn_y, tw_asio, btn_h, UiAction::ReconnectAsio);

        let sep_x = tel_x + tw_asio;
        ctx.rect(sep_x, btn_y + 6.0, 1.0, 14.0, BORDER_SUBTLE);

        let vm_x = sep_x + 1.0;
        let vm_w = (tel_w - tw_asio - 1.0).max(40.0);
        if ctx.hovered(vm_x, btn_y, vm_w, btn_h) {
            ctx.rrect(vm_x, btn_y + 1.0, vm_w - 1.0, btn_h - 2.0, 3.0, BG_HOVER);
        }
        ctx.circle(
            vm_x + 10.0,
            btn_y + btn_h * 0.5,
            3.0,
            if state.vm.connected { SIGNAL_OK } else { SIGNAL_CLIP },
        );
        ctx.text(
            FontFace::Mono,
            11.0,
            vm_x + 19.0,
            btn_y,
            btn_h,
            &vm_txt,
            if state.vm.connected { TEXT_PRIMARY } else { TEXT_SECONDARY },
            Some(vm_w - 22.0),
        );
        ctx.push_hit(vm_x, btn_y, vm_w, btn_h, UiAction::LaunchVm);
    }

    // ------------------------------------------------------------------
    // Footer (32px)
    // ------------------------------------------------------------------
    let footer_h = 32.0;
    let footer_y = lh - footer_h;
    ctx.rect(0.0, footer_y, lw, footer_h, BG_SURFACE);
    ctx.rect(0.0, footer_y, lw, 1.0, BORDER_SUBTLE);

    let f_lbl = format!("{} ({})", t.folders_prefix, state.rack.custom_scan_dirs.len());
    let fw = ctx.measure(FontFace::Mono, 11.0, &f_lbl) + 14.0;
    let hov_f = ctx.hovered(14.0, footer_y + 4.0, fw, 24.0);
    if state.folders_open || hov_f {
        ctx.rrect(14.0, footer_y + 4.0, fw, 24.0, 4.0, BG_RECESSED);
        ctx.srrect(14.0, footer_y + 4.0, fw, 24.0, 4.0, 1.0, BORDER_SUBTLE);
    }
    ctx.text_center(
        FontFace::Mono,
        11.0,
        14.0,
        footer_y + 4.0,
        fw,
        24.0,
        &f_lbl,
        if state.folders_open || hov_f { TEXT_PRIMARY } else { TEXT_SECONDARY },
    );
    ctx.push_hit(14.0, footer_y + 4.0, fw, 24.0, UiAction::ToggleFoldersDrawer);

    let pcount = format!("{} {}", state.scanned_plugins.len(), t.plugins_word);
    let pw = ctx.measure(FontFace::Mono, 10.0, &pcount);
    ctx.text(FontFace::Mono, 10.0, lw - 14.0 - pw, footer_y, footer_h, &pcount, TEXT_SECONDARY, None);

    // ------------------------------------------------------------------
    // 3-Strip Hardware Rack Grid
    // ------------------------------------------------------------------
    let pad_x = 14.0;
    let pad_y = 12.0;
    let gap = 10.0;
    let grid_y = topbar_h + pad_y;
    let grid_h = (footer_y - pad_y - grid_y).max(160.0);
    let strip_w = ((lw - pad_x * 2.0 - gap * 2.0) / 3.0).max(220.0);

    for i in 0..3 {
        let sx = pad_x + (strip_w + gap) * i as f32;
        let sy = grid_y;
        let vm_strip = &state.vm.strips[i];
        let rack_strip = &state.rack.strips[i];
        let is_sleeping = state.sleeping[i];
        let auto_sleep_on = rack_strip.auto_sleep;

        ctx.rrect(sx, sy, strip_w, grid_h, 6.0, BG_SURFACE);
        ctx.srrect(sx, sy, strip_w, grid_h, 6.0, 1.0, BORDER_SUBTLE);

        let ix = sx + 12.0;
        let iw = strip_w - 24.0;
        let mut cy = sy + 12.0;

        // Strip header: channel coord + label + INSERT amber focal button
        let ch_txt = STRIP_CHANNELS[i];
        let ch_w = ctx.measure(FontFace::Mono, 10.0, ch_txt);
        ctx.text(FontFace::Mono, 10.0, ix, cy, 26.0, ch_txt, TEXT_MUTED, None);

        let ins_w = (ctx.measure(FontFace::Bold, 10.0, t.insert) + 28.0).max(70.0);
        let ins_x = ix + iw - ins_w;
        let lbl = strip_display_label(i, &vm_strip.label);
        ctx.text(
            FontFace::Bold,
            13.0,
            ix + ch_w + 7.0,
            cy,
            26.0,
            &lbl,
            TEXT_PRIMARY,
            Some((ins_x - (ix + ch_w + 15.0)).max(40.0)),
        );

        let hov_ins = state.vm.connected && ctx.hovered(ins_x, cy, ins_w, 26.0);
        let ins_bg = if vm_strip.insert_on {
            ACCENT_AMBER
        } else if hov_ins {
            BG_HOVER
        } else {
            BG_RECESSED
        };
        let ins_bd = if vm_strip.insert_on {
            ACCENT_AMBER_BORDER
        } else if hov_ins {
            BORDER_STRONG
        } else {
            BORDER_SUBTLE
        };
        let ins_fg = if vm_strip.insert_on {
            BG_CANVAS
        } else if state.vm.connected {
            TEXT_SECONDARY
        } else {
            TEXT_MUTED
        };
        ctx.rrect(ins_x, cy, ins_w, 26.0, 4.0, ins_bg);
        ctx.srrect(ins_x, cy, ins_w, 26.0, 4.0, 1.0, ins_bd);
        ctx.circle(
            ins_x + 11.0,
            cy + 13.0,
            3.0,
            if vm_strip.insert_on { BG_CANVAS } else { TEXT_MUTED },
        );
        ctx.text(FontFace::Bold, 10.0, ins_x + 19.0, cy, 26.0, t.insert, ins_fg, None);
        if state.vm.connected {
            ctx.push_hit(
                ins_x,
                cy,
                ins_w,
                26.0,
                UiAction::ToggleVmField {
                    strip: i,
                    field: "insert",
                    next: !vm_strip.insert_on,
                },
            );
        }

        cy += 35.0;

        // Unified segmented routing bar: MONO | A1 | B1 | MUTE | SLEEP (per-strip toggle!)
        let seg_h = 24.0;
        let seg_w = iw / 5.0;
        ctx.rrect(ix, cy, iw, seg_h, 4.0, BG_RECESSED);
        ctx.srrect(ix, cy, iw, seg_h, 4.0, 1.0, BORDER_SUBTLE);

        let vm_segs: [(&str, &'static str, bool, bool); 4] = [
            ("MONO", "mono", vm_strip.mono, false),
            ("A1", "a1", vm_strip.a1, false),
            ("B1", "b1", vm_strip.b1, false),
            ("MUTE", "mute", vm_strip.mute, true),
        ];
        for (si, (label, field, on, is_mute)) in vm_segs.iter().enumerate() {
            let rx = ix + seg_w * si as f32;
            let hov = state.vm.connected && ctx.hovered(rx, cy, seg_w, seg_h);
            if *on {
                ctx.rect(
                    rx + 1.0,
                    cy + 1.0,
                    seg_w - 1.0,
                    seg_h - 2.0,
                    if *is_mute { SIGNAL_CLIP_DIM } else { SIGNAL_OK_DIM },
                );
            } else if hov {
                ctx.rect(rx + 1.0, cy + 1.0, seg_w - 1.0, seg_h - 2.0, BG_HOVER);
            }
            let fg = if !state.vm.connected {
                TEXT_MUTED
            } else if *on {
                if *is_mute { SIGNAL_CLIP_TEXT } else { SIGNAL_OK_TEXT }
            } else if hov {
                TEXT_PRIMARY
            } else {
                TEXT_SECONDARY
            };
            ctx.text_center(FontFace::Mono, 9.5, rx, cy, seg_w, seg_h, label, fg);
            ctx.rect(rx + seg_w, cy + 1.0, 1.0, seg_h - 2.0, BORDER_SUBTLE);
            if state.vm.connected {
                ctx.push_hit(
                    rx,
                    cy,
                    seg_w,
                    seg_h,
                    UiAction::ToggleVmField {
                        strip: i,
                        field,
                        next: !on,
                    },
                );
            }
        }

        // Segment 5: per-strip Auto-Sleep DSP toggle
        let sl_x = ix + seg_w * 4.0;
        let hov_sl = ctx.hovered(sl_x, cy, seg_w, seg_h);
        if auto_sleep_on {
            ctx.rrect(sl_x + 1.0, cy + 1.0, seg_w - 2.0, seg_h - 2.0, 2.0, ACCENT_AMBER_DIM);
        } else if hov_sl {
            ctx.rrect(sl_x + 1.0, cy + 1.0, seg_w - 2.0, seg_h - 2.0, 2.0, BG_HOVER);
        }
        ctx.text_center(
            FontFace::Mono,
            9.5,
            sl_x,
            cy,
            seg_w,
            seg_h,
            t.sleep_toggle,
            if auto_sleep_on { ACCENT_AMBER_TEXT_SOFT } else { TEXT_MUTED },
        );
        ctx.push_hit(
            sl_x,
            cy,
            seg_w,
            seg_h,
            UiAction::ToggleStripSleep {
                strip: i,
                next: !auto_sleep_on,
            },
        );

        cy += seg_h + 9.0;

        // Flush signal meters (IN / OUT) with hairline borders
        ctx.rect(ix, cy, iw, 1.0, BORDER_SUBTLE);
        let m_bar_x = ix + 30.0;
        let m_db_w = 38.0;
        let m_bar_w = (iw - 30.0 - m_db_w - 4.0).max(40.0);

        for (row, (lbl_m, level, hold)) in [
            ("IN", state.meter_in[i], state.peak_in[i]),
            ("OUT", state.meter_out[i], state.peak_out[i]),
        ]
        .iter()
        .enumerate()
        {
            let ry = cy + 7.0 + row as f32 * 14.0;
            ctx.text(FontFace::Mono, 10.0, ix, ry, 10.0, lbl_m, TEXT_SECONDARY, None);
            ctx.rect(m_bar_x, ry, m_bar_w, 10.0, BG_RECESSED);

            let fill_w = db_to_norm(lin_to_db(*level)) * m_bar_w;
            let green_end = db_to_norm(-6.0) * m_bar_w;
            let amber_end = db_to_norm(-0.5) * m_bar_w;
            if fill_w > 0.0 {
                let gw = fill_w.min(green_end);
                ctx.rect(m_bar_x, ry + 1.0, gw, 8.0, SIGNAL_OK);
                if fill_w > green_end {
                    let aw = (fill_w - green_end).min(amber_end - green_end);
                    ctx.rect(m_bar_x + green_end, ry + 1.0, aw, 8.0, ACCENT_AMBER);
                }
                if fill_w > amber_end {
                    ctx.rect(m_bar_x + amber_end, ry + 1.0, fill_w - amber_end, 8.0, SIGNAL_CLIP);
                }
            }
            for tick in [-24.0f32, -12.0, -6.0] {
                let tx = m_bar_x + db_to_norm(tick) * m_bar_w;
                ctx.rect(tx, ry, 1.0, 10.0, BORDER_SUBTLE);
            }
            let hnorm = db_to_norm(lin_to_db(*hold));
            if hnorm > 0.02 {
                let hx = (m_bar_x + hnorm * m_bar_w).min(m_bar_x + m_bar_w - 2.0);
                ctx.rect(hx, ry, 2.0, 10.0, if *hold >= 0.96 { SIGNAL_CLIP } else { TEXT_PRIMARY });
            }

            let db_str = if row == 1 && is_sleeping && auto_sleep_on && !rack_strip.plugins.is_empty() {
                t.sleeping_state.to_string()
            } else {
                fmt_db(*hold)
            };
            let db_col = if row == 1 && is_sleeping && auto_sleep_on && !rack_strip.plugins.is_empty() {
                ACCENT_AMBER_TEXT_SOFT
            } else {
                TEXT_SECONDARY
            };
            let dw = ctx.measure(FontFace::Mono, 9.5, &db_str);
            ctx.text(FontFace::Mono, 9.5, ix + iw - dw, ry, 10.0, &db_str, db_col, None);
        }

        cy += 38.0;
        ctx.rect(ix, cy, iw, 1.0, BORDER_SUBTLE);
        cy += 9.0;

        // Bottom Add Plugin wrap + optional inline browser
        let browser_open = state.open_browser_strip == Some(i);
        let browser_h = if browser_open { 148.0 } else { 0.0 };
        let add_btn_h = 26.0;
        let add_area_h = add_btn_h + if browser_open { 6.0 + browser_h } else { 0.0 };
        let add_btn_y = sy + grid_h - 12.0 - add_area_h;

        // Plugin slots list region
        let slots_bottom = add_btn_y - 8.0;
        let slots_h = (slots_bottom - cy).max(40.0);
        if rack_strip.plugins.is_empty() {
            ctx.text_center(
                FontFace::Regular,
                11.0,
                ix,
                cy,
                iw,
                slots_h.min(68.0),
                t.no_plugins,
                TEXT_MUTED,
            );
        } else {
            let total = rack_strip.plugins.len();
            let card_h = 62.0;
            let card_gap = 7.0;
            let max_scroll = ((total as f32 * (card_h + card_gap) - card_gap) - slots_h).max(0.0);
            state.strip_scroll[i] = state.strip_scroll[i].clamp(0.0, max_scroll);
            let mut slot_y = cy - state.strip_scroll[i];

            for (idx, slot) in rack_strip.plugins.iter().enumerate() {
                if slot_y + card_h >= cy && slot_y <= slots_bottom {
                    let vis_y = slot_y.max(cy);
                    let vis_h = (slot_y + card_h).min(slots_bottom) - vis_y;
                    if vis_h >= 18.0 {
                        ctx.rrect(ix, slot_y, iw, card_h, 4.0, BG_RECESSED);
                        ctx.srrect(
                            ix,
                            slot_y,
                            iw,
                            card_h,
                            4.0,
                            1.0,
                            if slot.bypassed { BORDER_STRONG } else { BORDER_SUBTLE },
                        );

                        // LED bypass toggle
                        ctx.circle(
                            ix + 14.0,
                            slot_y + 18.0,
                            4.0,
                            if slot.bypassed { TEXT_MUTED } else { ACCENT_AMBER },
                        );
                        ctx.push_hit(
                            ix + 2.0,
                            slot_y + 4.0,
                            26.0,
                            28.0,
                            UiAction::ToggleSlotBypass {
                                strip: i,
                                slot_id: slot.id.clone(),
                                next: !slot.bypassed,
                            },
                        );

                        // Format tag on right
                        let fmt_txt = match slot.format {
                            PluginFormat::Vst2 => "VST2",
                            PluginFormat::Vst3 => "VST3",
                        };
                        let fw = ctx.measure(FontFace::Mono, 10.0, fmt_txt);
                        ctx.text(
                            FontFace::Mono,
                            10.0,
                            ix + iw - fw - 8.0,
                            slot_y + 4.0,
                            28.0,
                            fmt_txt,
                            if slot.format == PluginFormat::Vst3 { VST3_TEXT } else { TEXT_MUTED },
                            None,
                        );

                        // Plugin name
                        ctx.text(
                            FontFace::Bold,
                            12.0,
                            ix + 29.0,
                            slot_y + 4.0,
                            28.0,
                            &slot.name,
                            if slot.bypassed { TEXT_MUTED } else { TEXT_PRIMARY },
                            Some((iw - 29.0 - fw - 16.0).max(40.0)),
                        );

                        // Divider
                        ctx.rect(ix + 1.0, slot_y + 34.0, iw - 2.0, 1.0, DIVIDER_SLOT);

                        // Actions row: UI | (optional ↑ ↓) | ×
                        let ay = slot_y + 36.0;
                        let ah = 24.0;
                        let del_x = ix + iw - 28.0;
                        let ui_right = if total > 1 { del_x - 52.0 } else { del_x - 4.0 };
                        let ui_w = (ui_right - (ix + 4.0)).max(36.0);

                        if ctx.hovered(ix + 4.0, ay, ui_w, ah) {
                            ctx.rrect(ix + 4.0, ay, ui_w, ah, 3.0, BG_HOVER);
                        }
                        ctx.text(
                            FontFace::Bold,
                            10.0,
                            ix + 12.0,
                            ay,
                            ah,
                            "UI",
                            if ctx.hovered(ix + 4.0, ay, ui_w, ah) {
                                TEXT_PRIMARY
                            } else {
                                TEXT_SECONDARY
                            },
                            None,
                        );
                        ctx.push_hit(
                            ix + 4.0,
                            ay,
                            ui_w,
                            ah,
                            UiAction::OpenSlotUi {
                                strip: i,
                                slot_id: slot.id.clone(),
                            },
                        );

                        if total > 1 {
                            let up_x = del_x - 50.0;
                            let dn_x = del_x - 25.0;
                            if idx > 0 && ctx.hovered(up_x, ay, 24.0, ah) {
                                ctx.rrect(up_x, ay, 24.0, ah, 3.0, BG_HOVER);
                            }
                            ctx.text_center(
                                FontFace::Mono,
                                11.0,
                                up_x,
                                ay,
                                24.0,
                                ah,
                                "\u{2191}",
                                if idx == 0 { TEXT_MUTED } else { TEXT_SECONDARY },
                            );
                            if idx > 0 {
                                ctx.push_hit(
                                    up_x,
                                    ay,
                                    24.0,
                                    ah,
                                    UiAction::MoveSlot {
                                        strip: i,
                                        slot_id: slot.id.clone(),
                                        delta: -1,
                                    },
                                );
                            }

                            if idx + 1 < total && ctx.hovered(dn_x, ay, 24.0, ah) {
                                ctx.rrect(dn_x, ay, 24.0, ah, 3.0, BG_HOVER);
                            }
                            ctx.text_center(
                                FontFace::Mono,
                                11.0,
                                dn_x,
                                ay,
                                24.0,
                                ah,
                                "\u{2193}",
                                if idx + 1 == total { TEXT_MUTED } else { TEXT_SECONDARY },
                            );
                            if idx + 1 < total {
                                ctx.push_hit(
                                    dn_x,
                                    ay,
                                    24.0,
                                    ah,
                                    UiAction::MoveSlot {
                                        strip: i,
                                        slot_id: slot.id.clone(),
                                        delta: 1,
                                    },
                                );
                            }
                        }

                        let hov_del = ctx.hovered(del_x, ay, 24.0, ah);
                        if hov_del {
                            ctx.rrect(del_x, ay, 24.0, ah, 3.0, SIGNAL_CLIP_DIM);
                        }
                        ctx.text_center(
                            FontFace::Regular,
                            13.0,
                            del_x,
                            ay,
                            24.0,
                            ah,
                            "\u{00d7}",
                            if hov_del { SIGNAL_CLIP_TEXT } else { TEXT_SECONDARY },
                        );
                        ctx.push_hit(
                            del_x,
                            ay,
                            24.0,
                            ah,
                            UiAction::RemoveSlot {
                                strip: i,
                                slot_id: slot.id.clone(),
                            },
                        );
                    }
                }
                slot_y += card_h + card_gap;
            }
        }

        // + Plugin / Close button
        let hov_add = ctx.hovered(ix, add_btn_y, iw, add_btn_h);
        ctx.rrect(
            ix,
            add_btn_y,
            iw,
            add_btn_h,
            4.0,
            if browser_open || hov_add { BG_RECESSED } else { BG_SURFACE },
        );
        ctx.srrect(
            ix,
            add_btn_y,
            iw,
            add_btn_h,
            4.0,
            1.0,
            if browser_open || hov_add { BORDER_STRONG } else { BORDER_SUBTLE },
        );
        ctx.text_center(
            FontFace::Bold,
            11.0,
            ix,
            add_btn_y,
            iw,
            add_btn_h,
            if browser_open { t.close } else { t.add_plugin },
            if browser_open || hov_add { TEXT_PRIMARY } else { TEXT_SECONDARY },
        );
        ctx.push_hit(ix, add_btn_y, iw, add_btn_h, UiAction::ToggleBrowser { strip: i });

        // Inline plugin search browser
        if browser_open {
            let py = add_btn_y + add_btn_h + 6.0;
            ctx.rrect(ix, py, iw, browser_h, 4.0, BG_RECESSED);
            ctx.srrect(ix, py, iw, browser_h, 4.0, 1.0, BORDER_STRONG);

            // Search box
            let sbx = ix + 6.0;
            let sby = py + 6.0;
            let sbw = iw - 12.0;
            ctx.rrect(sbx, sby, sbw, 26.0, 4.0, BG_CANVAS);
            ctx.srrect(
                sbx,
                sby,
                sbw,
                26.0,
                4.0,
                1.0,
                if state.text_focus == TextFocus::BrowserSearch {
                    ACCENT_AMBER
                } else {
                    BORDER_SUBTLE
                },
            );
            let q_disp = if state.browser_query.is_empty() {
                t.filter_placeholder
            } else {
                &state.browser_query
            };
            ctx.text(
                FontFace::Mono,
                10.5,
                sbx + 8.0,
                sby,
                26.0,
                q_disp,
                if state.browser_query.is_empty() { TEXT_MUTED } else { TEXT_PRIMARY },
                Some(sbw - 16.0),
            );
            ctx.push_hit(sbx, sby, sbw, 26.0, UiAction::FocusBrowserInput);

            let matches: Vec<(usize, String, PluginFormat)> = state
                .matching_plugins()
                .into_iter()
                .map(|(orig_i, p)| (orig_i, p.name.clone(), p.format))
                .collect();
            let list_y = sby + 31.0;
            let list_h = browser_h - 43.0;
            if matches.is_empty() {
                ctx.text_center(
                    FontFace::Regular,
                    10.5,
                    sbx,
                    list_y,
                    sbw,
                    list_h,
                    if state.scanned_plugins.is_empty() { t.run_scan_first } else { t.no_match },
                    TEXT_MUTED,
                );
            } else {
                let row_h = 24.0;
                let max_b_scroll = ((matches.len() as f32 * row_h) - list_h).max(0.0);
                state.browser_scroll = state.browser_scroll.clamp(0.0, max_b_scroll);
                let start_idx = (state.browser_scroll / row_h).floor() as usize;
                let visible_rows = (list_h / row_h).ceil() as usize + 1;
                for (row_offset, (orig_i, name, fmt)) in
                    matches.iter().skip(start_idx).take(visible_rows).enumerate()
                {
                    let ry = list_y + row_offset as f32 * row_h;
                    if ry + row_h > py + browser_h - 4.0 {
                        break;
                    }
                    let hov = ctx.hovered(sbx, ry, sbw, row_h);
                    if hov {
                        ctx.rrect(sbx, ry, sbw, row_h, 3.0, BG_HOVER);
                    }
                    let ft = match fmt {
                        PluginFormat::Vst2 => "VST2",
                        PluginFormat::Vst3 => "VST3",
                    };
                    let ftw = ctx.measure(FontFace::Mono, 9.5, ft);
                    ctx.text(
                        FontFace::Regular,
                        10.5,
                        sbx + 7.0,
                        ry,
                        row_h,
                        name,
                        TEXT_PRIMARY,
                        Some((sbw - ftw - 22.0).max(40.0)),
                    );
                    ctx.text(
                        FontFace::Mono,
                        9.5,
                        sbx + sbw - ftw - 7.0,
                        ry,
                        row_h,
                        ft,
                        if *fmt == PluginFormat::Vst3 { VST3_TEXT } else { TEXT_MUTED },
                        None,
                    );
                    ctx.push_hit(
                        sbx,
                        ry,
                        sbw,
                        row_h,
                        UiAction::AddPlugin {
                            strip: i,
                            plugin_idx: *orig_i,
                        },
                    );
                }
            }
        }
    }

    // ------------------------------------------------------------------
    // Floating Folders Drawer (CLS = 0)
    // ------------------------------------------------------------------
    if state.folders_open {
        let dw = (lw - 28.0).min(440.0);
        let dirs = state.rack.custom_scan_dirs.clone();
        let rows_h = if dirs.is_empty() { 34.0 } else { (dirs.len().min(5) as f32) * 28.0 };
        let dh = 84.0 + rows_h;
        let dx = 14.0;
        let dy = footer_y - 8.0 - dh;

        ctx.rrect(dx, dy, dw, dh, 6.0, BG_SURFACE);
        ctx.srrect(dx, dy, dw, dh, 6.0, 1.0, BORDER_STRONG);
        ctx.text(FontFace::Bold, 11.0, dx + 10.0, dy + 8.0, 22.0, t.plugin_folders, TEXT_PRIMARY, None);

        let cx = dx + dw - 30.0;
        if ctx.hovered(cx, dy + 7.0, 22.0, 22.0) {
            ctx.rrect(cx, dy + 7.0, 22.0, 22.0, 4.0, BG_HOVER);
        }
        ctx.text_center(FontFace::Regular, 14.0, cx, dy + 7.0, 22.0, 22.0, "\u{00d7}", TEXT_SECONDARY);
        ctx.push_hit(cx, dy + 7.0, 22.0, 22.0, UiAction::CloseFoldersDrawer);

        let mut ry = dy + 34.0;
        if dirs.is_empty() {
            ctx.text_center(
                FontFace::Regular,
                10.5,
                dx + 10.0,
                ry,
                dw - 20.0,
                30.0,
                t.default_paths_only,
                TEXT_MUTED,
            );
        } else {
            for dir in dirs.iter().take(5) {
                ctx.rrect(dx + 10.0, ry, dw - 20.0, 24.0, 4.0, BG_RECESSED);
                ctx.srrect(dx + 10.0, ry, dw - 20.0, 24.0, 4.0, 1.0, BORDER_SUBTLE);
                ctx.text(
                    FontFace::Mono,
                    10.0,
                    dx + 16.0,
                    ry,
                    24.0,
                    dir,
                    TEXT_SECONDARY,
                    Some(dw - 60.0),
                );
                let rx = dx + dw - 34.0;
                if ctx.hovered(rx, ry + 1.0, 22.0, 22.0) {
                    ctx.rrect(rx, ry + 1.0, 22.0, 22.0, 3.0, SIGNAL_CLIP_DIM);
                }
                ctx.text_center(FontFace::Regular, 12.0, rx, ry, 22.0, 24.0, "\u{00d7}", TEXT_SECONDARY);
                ctx.push_hit(rx, ry, 22.0, 24.0, UiAction::RemoveFolder(dir.clone()));
                ry += 28.0;
            }
        }

        let in_y = dy + dh - 36.0;
        let add_w = 60.0;
        let in_w = dw - 20.0 - add_w - 6.0;
        ctx.rrect(dx + 10.0, in_y, in_w, 26.0, 4.0, BG_CANVAS);
        ctx.srrect(
            dx + 10.0,
            in_y,
            in_w,
            26.0,
            4.0,
            1.0,
            if state.text_focus == TextFocus::FolderPath {
                ACCENT_AMBER
            } else {
                BORDER_SUBTLE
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
            dx + 18.0,
            in_y,
            26.0,
            f_txt,
            if state.folder_input.is_empty() { TEXT_MUTED } else { TEXT_PRIMARY },
            Some(in_w - 16.0),
        );
        ctx.push_hit(dx + 10.0, in_y, in_w, 26.0, UiAction::FocusFolderInput);

        let ax = dx + 10.0 + in_w + 6.0;
        let hov_ad = ctx.hovered(ax, in_y, add_w, 26.0);
        ctx.rrect(ax, in_y, add_w, 26.0, 4.0, if hov_ad { BG_HOVER } else { BG_RECESSED });
        ctx.srrect(ax, in_y, add_w, 26.0, 4.0, 1.0, BORDER_STRONG);
        ctx.text_center(FontFace::Bold, 10.5, ax, in_y, add_w, 26.0, t.add, TEXT_PRIMARY);
        ctx.push_hit(ax, in_y, add_w, 26.0, UiAction::AddFolder);
    }

    // ------------------------------------------------------------------
    // 4-Step Bilingual Guided Onboarding & Setup Modal
    // ------------------------------------------------------------------
    if state.modal_open {
        // Backdrop dims everything beneath; unlock hits exclusively for modal.
        ctx.rect_alpha(0.0, 0.0, lw, lh, Rgb(0x0A, 0x0B, 0x0D), 192);
        ctx.modal_blocks = false;

        let mw = (lw - 32.0).min(520.0);
        let mh = (lh - 44.0).min(392.0);
        let mx = (lw - mw) * 0.5;
        let my = (lh - mh) * 0.5;

        ctx.rrect(mx, my, mw, mh, 8.0, BG_SURFACE);
        ctx.srrect(mx, my, mw, mh, 8.0, 1.0, BORDER_STRONG);

        // Modal Header
        ctx.rect(mx, my + 42.0, mw, 1.0, BORDER_SUBTLE);
        ctx.text(FontFace::Bold, 13.0, mx + 16.0, my, 42.0, t.guide_title, TEXT_PRIMARY, None);

        let step_tag = format!("{} {}/4", t.step_of, state.wizard_step);
        let title_w = ctx.measure(FontFace::Bold, 13.0, t.guide_title);
        ctx.text(FontFace::Mono, 10.0, mx + 16.0 + title_w + 10.0, my, 42.0, &step_tag, TEXT_MUTED, None);

        // Quick language switch pills in modal header (ID | EN)
        let close_x = mx + mw - 36.0;
        let pill_y = my + 10.0;
        let en_x = close_x - 38.0;
        let id_x = en_x - 34.0;
        for (px, lbl, lang_val) in [(id_x, "ID", Lang::Id), (en_x, "EN", Lang::En)] {
            let active = state.lang == lang_val;
            ctx.rrect(px, pill_y, 30.0, 22.0, 3.0, if active { ACCENT_AMBER_DIM } else { BG_RECESSED });
            ctx.srrect(
                px,
                pill_y,
                30.0,
                22.0,
                3.0,
                1.0,
                if active { ACCENT_AMBER } else { BORDER_SUBTLE },
            );
            ctx.text_center(
                FontFace::Mono,
                10.0,
                px,
                pill_y,
                30.0,
                22.0,
                lbl,
                if active { ACCENT_AMBER_TEXT_SOFT } else { TEXT_SECONDARY },
            );
            ctx.push_hit(px, pill_y, 30.0, 22.0, UiAction::SetLang(lang_val));
        }

        if ctx.hovered(close_x, my + 8.0, 26.0, 26.0) {
            ctx.rrect(close_x, my + 8.0, 26.0, 26.0, 4.0, BG_HOVER);
        }
        ctx.text_center(FontFace::Regular, 15.0, close_x, my + 8.0, 26.0, 26.0, "\u{00d7}", TEXT_SECONDARY);
        ctx.push_hit(close_x, my + 8.0, 26.0, 26.0, UiAction::CloseModal);

        // Progress dots bar
        for p in 1..=4u8 {
            let seg_w = (mw - 32.0 - 18.0) / 4.0;
            let px = mx + 16.0 + (seg_w + 6.0) * (p - 1) as f32;
            ctx.rrect(
                px,
                my + 52.0,
                seg_w,
                3.0,
                1.5,
                if p <= state.wizard_step { ACCENT_AMBER } else { BORDER_SUBTLE },
            );
        }

        let bx = mx + 16.0;
        let bw = mw - 32.0;
        let mut by = my + 68.0;

        match state.wizard_step {
            1 => {
                // Step 1: Language Picker
                ctx.text(FontFace::Bold, 15.0, bx, by, 24.0, t.s1_heading, TEXT_PRIMARY, Some(bw));
                by += 26.0;
                ctx.text(FontFace::Regular, 11.0, bx, by, 18.0, t.s1_body, TEXT_SECONDARY, Some(bw));
                by += 44.0;

                let card_w = (bw - 12.0) * 0.5;
                let card_h = 96.0;
                for (ci, (title, sub, lang_val)) in [
                    ("Bahasa Indonesia", "Panduan santai & mudah dimengerti", Lang::Id),
                    ("English", "Plain, step-by-step setup guide", Lang::En),
                ]
                .iter()
                .enumerate()
                {
                    let cx = bx + (card_w + 12.0) * ci as f32;
                    let active = state.lang == *lang_val;
                    let hov = ctx.hovered(cx, by, card_w, card_h);
                    ctx.rrect(cx, by, card_w, card_h, 6.0, if active { ACCENT_AMBER_DIM } else { BG_RECESSED });
                    ctx.srrect(
                        cx,
                        by,
                        card_w,
                        card_h,
                        6.0,
                        if active { 2.0 } else { 1.0 },
                        if active {
                            ACCENT_AMBER
                        } else if hov {
                            BORDER_STRONG
                        } else {
                            BORDER_SUBTLE
                        },
                    );
                    ctx.text(FontFace::Bold, 13.5, cx + 16.0, by + 22.0, 24.0, title, TEXT_PRIMARY, Some(card_w - 32.0));
                    ctx.text(FontFace::Regular, 10.5, cx + 16.0, by + 50.0, 22.0, sub, TEXT_SECONDARY, Some(card_w - 32.0));
                    ctx.push_hit(cx, by, card_w, card_h, UiAction::SetLang(*lang_val));
                }
            }
            2 => {
                // Step 2: Check Audio Engine
                ctx.text(FontFace::Bold, 15.0, bx, by, 24.0, t.s2_heading, TEXT_PRIMARY, Some(bw));
                by += 26.0;
                #[cfg(windows)]
                let desc = t.s2_body_win;
                #[cfg(not(windows))]
                let desc = t.s2_body_linux;
                ctx.text(FontFace::Regular, 11.0, bx, by, 18.0, desc, TEXT_SECONDARY, Some(bw));
                by += 36.0;

                // Row 1: Voicemeeter / PipeWire status
                let (vm_detail, vm_badge, vm_col) = if !state.integration.vm_installed || !state.integration.driver_registered {
                    (t.s2_vm_missing, "MISSING", SIGNAL_CLIP_TEXT)
                } else if !state.integration.vm_running {
                    (t.s2_vm_stopped, "STOPPED", ACCENT_AMBER_TEXT_SOFT)
                } else if !state.integration.insert_supported {
                    (t.s2_vm_standard, "STANDARD", SIGNAL_CLIP_TEXT)
                } else {
                    (t.s2_vm_ready, "READY", SIGNAL_OK_TEXT)
                };
                let vm_title = if state.integration.vm_type.is_empty() {
                    "Voicemeeter / Audio".to_string()
                } else {
                    format!("Audio ({})", state.integration.vm_type)
                };
                draw_modal_row(&mut ctx, bx, by, bw, 56.0, &vm_title, vm_detail, vm_badge, vm_col);
                by += 66.0;

                // Row 2: Insert ASIO / Conflict
                let (a_detail, a_badge, a_col) = if state.integration.asio_connected {
                    (t.s2_asio_ok.to_string(), "OK", SIGNAL_OK_TEXT)
                } else if let Some(ref host) = state.integration.conflicting_host {
                    (format!("{}{}{}", t.s2_conflict_prefix, host, t.s2_conflict_suffix), "BUSY", SIGNAL_CLIP_TEXT)
                } else {
                    (t.s2_asio_wait.to_string(), "WAIT", ACCENT_AMBER_TEXT_SOFT)
                };
                draw_modal_row(&mut ctx, bx, by, bw, 56.0, "Audio Link", &a_detail, a_badge, a_col);
                by += 68.0;

                // Action buttons row
                let b1w = ctx.measure(FontFace::Bold, 11.0, t.s2_open_vm) + 22.0;
                let b2w = ctx.measure(FontFace::Bold, 11.0, t.s2_recheck) + 22.0;
                ctx.rrect(bx, by, b1w, 28.0, 4.0, if ctx.hovered(bx, by, b1w, 28.0) { BG_HOVER } else { BG_RECESSED });
                ctx.srrect(bx, by, b1w, 28.0, 4.0, 1.0, BORDER_STRONG);
                ctx.text_center(FontFace::Bold, 11.0, bx, by, b1w, 28.0, t.s2_open_vm, TEXT_PRIMARY);
                ctx.push_hit(bx, by, b1w, 28.0, UiAction::WizardLaunchVm);

                let rx = bx + b1w + 8.0;
                ctx.rrect(rx, by, b2w, 28.0, 4.0, if ctx.hovered(rx, by, b2w, 28.0) { BG_HOVER } else { BG_RECESSED });
                ctx.srrect(rx, by, b2w, 28.0, 4.0, 1.0, BORDER_SUBTLE);
                ctx.text_center(FontFace::Bold, 11.0, rx, by, b2w, 28.0, t.s2_recheck, TEXT_PRIMARY);
                ctx.push_hit(rx, by, b2w, 28.0, UiAction::WizardRecheck);
            }
            3 => {
                // Step 3: Select active strips + 1-click Auto-Connect
                ctx.text(FontFace::Bold, 15.0, bx, by, 24.0, t.s3_heading, TEXT_PRIMARY, Some(bw));
                by += 26.0;
                ctx.text(FontFace::Regular, 11.0, bx, by, 18.0, t.s3_body, TEXT_SECONDARY, Some(bw));
                by += 32.0;

                for i in 0..3 {
                    let s = &state.vm.strips[i];
                    let checked = state.wizard_strip_checks[i];
                    let hov = ctx.hovered(bx, by, bw, 46.0);
                    ctx.rrect(bx, by, bw, 46.0, 4.0, BG_RECESSED);
                    ctx.srrect(
                        bx,
                        by,
                        bw,
                        46.0,
                        4.0,
                        1.0,
                        if checked {
                            ACCENT_AMBER
                        } else if hov {
                            BORDER_STRONG
                        } else {
                            BORDER_SUBTLE
                        },
                    );

                    // Checkbox
                    ctx.rrect(bx + 12.0, by + 15.0, 16.0, 16.0, 3.0, if checked { ACCENT_AMBER } else { BG_CANVAS });
                    ctx.srrect(bx + 12.0, by + 15.0, 16.0, 16.0, 3.0, 1.0, if checked { ACCENT_AMBER_BORDER } else { BORDER_STRONG });
                    if checked {
                        ctx.line(bx + 15.0, by + 23.0, bx + 18.5, by + 26.5, 2.0, BG_CANVAS);
                        ctx.line(bx + 18.5, by + 26.5, bx + 25.0, by + 19.0, 2.0, BG_CANVAS);
                    }

                    ctx.text(FontFace::Mono, 10.0, bx + 38.0, by, 46.0, STRIP_CHANNELS[i], TEXT_SECONDARY, None);
                    let lbl = strip_display_label(i, &s.label);
                    let dev = if s.device_name.is_empty() {
                        t.s3_no_device
                    } else {
                        &s.device_name
                    };
                    ctx.text(FontFace::Bold, 11.5, bx + 74.0, by + 6.0, 18.0, &lbl, TEXT_PRIMARY, Some(bw - 140.0));
                    ctx.text(FontFace::Mono, 10.0, bx + 74.0, by + 24.0, 16.0, dev, TEXT_MUTED, Some(bw - 140.0));

                    ctx.text(
                        FontFace::Mono,
                        10.0,
                        bx + bw - 40.0,
                        by,
                        46.0,
                        if s.insert_on { t.s4_on } else { t.s4_off },
                        if s.insert_on { SIGNAL_OK_TEXT } else { ACCENT_AMBER_TEXT_SOFT },
                        None,
                    );
                    ctx.push_hit(bx, by, bw, 46.0, UiAction::WizardToggleStrip(i));
                    by += 52.0;
                }

                // Safety note
                ctx.text(FontFace::Regular, 10.0, bx, by + 2.0, 16.0, t.s3_safety, TEXT_SECONDARY, Some(bw));
                by += 26.0;

                // Primary Auto-Connect button
                let c_lbl = if state.wizard_connecting { t.s3_connecting } else { t.s3_connect_btn };
                let cw = (ctx.measure(FontFace::Bold, 11.0, c_lbl) + 28.0).max(165.0);
                let dis = state.wizard_connecting || !state.integration.insert_supported;
                ctx.rrect(bx, by, cw, 30.0, 4.0, if dis { ACCENT_AMBER_DIM } else { ACCENT_AMBER });
                ctx.srrect(bx, by, cw, 30.0, 4.0, 1.0, if dis { BORDER_SUBTLE } else { ACCENT_AMBER_BORDER });
                ctx.text_center(FontFace::Bold, 11.0, bx, by, cw, 30.0, c_lbl, if dis { TEXT_MUTED } else { BG_CANVAS });
                if !dis {
                    ctx.push_hit(bx, by, cw, 30.0, UiAction::WizardAutoConnect);
                }

                if let Some((ref msg, kind)) = state.wizard_result {
                    let col = match kind {
                        ToastKind::Ok => SIGNAL_OK_TEXT,
                        ToastKind::Err => SIGNAL_CLIP_TEXT,
                        ToastKind::Info => TEXT_SECONDARY,
                    };
                    ctx.text(FontFace::Mono, 10.0, bx + cw + 12.0, by, 30.0, msg, col, Some((bw - cw - 14.0).max(60.0)));
                }
            }
            _ => {
                // Step 4: Plugins & Startup
                ctx.text(FontFace::Bold, 15.0, bx, by, 24.0, t.s4_heading, TEXT_PRIMARY, Some(bw));
                by += 26.0;
                ctx.text(FontFace::Regular, 11.0, bx, by, 18.0, t.s4_body, TEXT_SECONDARY, Some(bw));
                by += 36.0;

                // VST3 folder card
                let amp_msg = if state.integration.vst3_dir.is_empty() {
                    if state.integration.has_thaaan_amp { t.s4_amp_found.to_string() } else { t.s4_amp_missing.to_string() }
                } else if state.integration.has_thaaan_amp {
                    format!("{} ({})", t.s4_amp_found, state.integration.vst3_dir)
                } else {
                    format!("{} ({})", t.s4_amp_missing, state.integration.vst3_dir)
                };
                draw_modal_row(
                    &mut ctx,
                    bx,
                    by,
                    bw,
                    60.0,
                    t.s4_vst_folder,
                    &amp_msg,
                    if state.integration.has_thaaan_amp { "OK" } else { "VST3" },
                    if state.integration.has_thaaan_amp { SIGNAL_OK_TEXT } else { ACCENT_AMBER_TEXT_SOFT },
                );
                by += 68.0;

                let obw = ctx.measure(FontFace::Bold, 11.0, t.s4_open_folder) + 22.0;
                let rbw = ctx.measure(FontFace::Bold, 11.0, t.s4_rescan) + 22.0;
                ctx.rrect(bx, by, obw, 28.0, 4.0, if ctx.hovered(bx, by, obw, 28.0) { BG_HOVER } else { BG_RECESSED });
                ctx.srrect(bx, by, obw, 28.0, 4.0, 1.0, BORDER_STRONG);
                ctx.text_center(FontFace::Bold, 11.0, bx, by, obw, 28.0, t.s4_open_folder, TEXT_PRIMARY);
                ctx.push_hit(bx, by, obw, 28.0, UiAction::WizardOpenVst3Folder);

                let rx = bx + obw + 8.0;
                ctx.rrect(rx, by, rbw, 28.0, 4.0, if ctx.hovered(rx, by, rbw, 28.0) { BG_HOVER } else { BG_RECESSED });
                ctx.srrect(rx, by, rbw, 28.0, 4.0, 1.0, BORDER_SUBTLE);
                ctx.text_center(FontFace::Bold, 11.0, rx, by, rbw, 28.0, t.s4_rescan, TEXT_PRIMARY);
                ctx.push_hit(rx, by, rbw, 28.0, UiAction::ScanPlugins);
                by += 44.0;

                // Startup toggle card
                let hov_su = ctx.hovered(bx, by, bw, 56.0);
                ctx.rrect(bx, by, bw, 56.0, 4.0, BG_RECESSED);
                ctx.srrect(
                    bx,
                    by,
                    bw,
                    56.0,
                    4.0,
                    1.0,
                    if state.autostart_enabled {
                        SIGNAL_OK
                    } else if hov_su {
                        BORDER_STRONG
                    } else {
                        BORDER_SUBTLE
                    },
                );
                ctx.text(FontFace::Bold, 11.5, bx + 12.0, by + 10.0, 18.0, t.s4_startup_label, TEXT_PRIMARY, Some(bw - 84.0));
                ctx.text(FontFace::Regular, 10.0, bx + 12.0, by + 30.0, 16.0, t.s4_startup_desc, TEXT_SECONDARY, Some(bw - 84.0));
                let st_pill = if state.autostart_enabled { t.s4_on } else { t.s4_off };
                ctx.text(
                    FontFace::Mono,
                    10.5,
                    bx + bw - 54.0,
                    by,
                    56.0,
                    st_pill,
                    if state.autostart_enabled { SIGNAL_OK_TEXT } else { TEXT_MUTED },
                    None,
                );
                ctx.push_hit(bx, by, bw, 56.0, UiAction::ToggleAutostart);
            }
        }

        // Modal Footer
        let mfy = my + mh - 46.0;
        ctx.rect(mx, mfy, mw, 1.0, BORDER_SUBTLE);

        if state.wizard_step > 1 {
            let bw_back = (ctx.measure(FontFace::Bold, 11.0, t.back) + 24.0).max(74.0);
            let hov = ctx.hovered(mx + 16.0, mfy + 9.0, bw_back, 28.0);
            ctx.rrect(mx + 16.0, mfy + 9.0, bw_back, 28.0, 4.0, if hov { BG_HOVER } else { BG_RECESSED });
            ctx.srrect(mx + 16.0, mfy + 9.0, bw_back, 28.0, 4.0, 1.0, BORDER_SUBTLE);
            ctx.text_center(FontFace::Bold, 11.0, mx + 16.0, mfy + 9.0, bw_back, 28.0, t.back, TEXT_PRIMARY);
            ctx.push_hit(mx + 16.0, mfy + 9.0, bw_back, 28.0, UiAction::WizardStep(state.wizard_step - 1));
        }

        if state.wizard_step < 4 {
            let nw = (ctx.measure(FontFace::Bold, 11.0, t.next) + 28.0).max(88.0);
            let nx = mx + mw - 16.0 - nw;
            ctx.rrect(nx, mfy + 9.0, nw, 28.0, 4.0, ACCENT_AMBER);
            ctx.srrect(nx, mfy + 9.0, nw, 28.0, 4.0, 1.0, ACCENT_AMBER_BORDER);
            ctx.text_center(FontFace::Bold, 11.0, nx, mfy + 9.0, nw, 28.0, t.next, BG_CANVAS);
            ctx.push_hit(nx, mfy + 9.0, nw, 28.0, UiAction::WizardStep(state.wizard_step + 1));
        } else {
            let fw_btn = (ctx.measure(FontFace::Bold, 11.0, t.finish_btn) + 28.0).max(142.0);
            let fx = mx + mw - 16.0 - fw_btn;
            ctx.rrect(fx, mfy + 9.0, fw_btn, 28.0, 4.0, ACCENT_AMBER);
            ctx.srrect(fx, mfy + 9.0, fw_btn, 28.0, 4.0, 1.0, ACCENT_AMBER_BORDER);
            ctx.text_center(FontFace::Bold, 11.0, fx, mfy + 9.0, fw_btn, 28.0, t.finish_btn, BG_CANVAS);
            ctx.push_hit(fx, mfy + 9.0, fw_btn, 28.0, UiAction::WizardFinish);
        }
    }

    // ------------------------------------------------------------------
    // Floating Toast (CLS = 0)
    // ------------------------------------------------------------------
    if let Some((ref msg, kind, _)) = state.toast {
        let tw = (ctx.measure(FontFace::Regular, 11.0, msg) + 22.0).min(lw - 28.0);
        let th = 28.0;
        let tx = lw - 14.0 - tw;
        let ty = footer_y - 8.0 - th;
        let (bg, bd, fg) = match kind {
            ToastKind::Ok => (SIGNAL_OK_DIM, SIGNAL_OK, Rgb(0xC9, 0xF2, 0xDB)),
            ToastKind::Err => (SIGNAL_CLIP_DIM, SIGNAL_CLIP, Rgb(0xFF, 0xD0, 0xD2)),
            ToastKind::Info => (BG_SURFACE, BORDER_STRONG, TEXT_PRIMARY),
        };
        ctx.rrect(tx, ty, tw, th, 4.0, bg);
        ctx.srrect(tx, ty, tw, th, 4.0, 1.0, bd);
        ctx.text(FontFace::Regular, 11.0, tx + 11.0, ty, th, msg, fg, Some(tw - 20.0));
    }

    state.hits = hits;
}

#[allow(clippy::too_many_arguments)]
fn draw_modal_row(
    ctx: &mut DrawCtx<'_>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    title: &str,
    detail: &str,
    badge: &str,
    badge_col: Rgb,
) {
    ctx.rrect(x, y, w, h, 4.0, BG_RECESSED);
    ctx.srrect(x, y, w, h, 4.0, 1.0, BORDER_SUBTLE);
    let bw = ctx.measure(FontFace::Mono, 10.0, badge) + 4.0;
    ctx.text(FontFace::Bold, 11.5, x + 12.0, y + 9.0, 18.0, title, TEXT_PRIMARY, Some(w - bw - 30.0));
    ctx.text(FontFace::Regular, 10.5, x + 12.0, y + 29.0, 18.0, detail, TEXT_SECONDARY, Some(w - bw - 30.0));
    ctx.text(FontFace::Mono, 10.0, x + w - bw - 10.0, y, h, badge, badge_col, None);
}

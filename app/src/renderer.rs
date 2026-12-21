//! Pure-Rust HiDPI 2D renderer using `tiny-skia` + `ab_glyph` with kerning,
//! cap-height centering, gamma-corrected text blending, soft shadows, and crisp vector icons.

use ab_glyph::{Font, FontArc, GlyphId, ScaleFont};
use std::collections::HashMap;
use std::sync::OnceLock;
use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, Rect, Stroke, Transform,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FontFace {
    Regular,
    SemiBold,
    Bold,
    Mono,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    pub fn to_color(self) -> Color {
        Color::from_rgba8(self.0, self.1, self.2, 255)
    }

    pub fn to_alpha(self, a: u8) -> Color {
        Color::from_rgba8(self.0, self.1, self.2, a)
    }

    #[inline]
    pub fn luma(self) -> u32 {
        (self.0 as u32 * 77 + self.1 as u32 * 150 + self.2 as u32 * 29) >> 8
    }
}

fn light_on_dark_lut() -> &'static [u8; 256] {
    static LUT: OnceLock<[u8; 256]> = OnceLock::new();
    LUT.get_or_init(|| {
        let mut t = [0u8; 256];
        for (i, slot) in t.iter_mut().enumerate() {
            *slot = ((i as f32 / 255.0).powf(0.76) * 255.0).round() as u8;
        }
        t
    })
}

fn dark_on_light_lut() -> &'static [u8; 256] {
    static LUT: OnceLock<[u8; 256]> = OnceLock::new();
    LUT.get_or_init(|| {
        let mut t = [0u8; 256];
        for (i, slot) in t.iter_mut().enumerate() {
            *slot = ((i as f32 / 255.0).powf(0.92) * 255.0).round() as u8;
        }
        t
    })
}

struct CachedGlyph {
    width: i32,
    height: i32,
    left: i32,
    top: i32,
    advance: f32,
    coverage: Vec<u8>,
}

pub struct Renderer {
    font_reg: Option<FontArc>,
    font_semibold: Option<FontArc>,
    font_bold: Option<FontArc>,
    font_mono: Option<FontArc>,
    cap_ratios: [f32; 4],
    glyph_cache: HashMap<(FontFace, u16, GlyphId), CachedGlyph>,
}

fn load_first_font(paths: &[&str]) -> Option<FontArc> {
    for p in paths {
        if let Ok(bytes) = std::fs::read(p) {
            if let Ok(font) = FontArc::try_from_vec(bytes) {
                return Some(font);
            }
        }
    }
    None
}

fn measure_cap_ratio(font: Option<&FontArc>) -> f32 {
    let Some(f) = font else {
        return 0.70;
    };
    let probe = 100.0;
    let g = f.glyph_id('H').with_scale(probe);
    if let Some(outlined) = f.outline_glyph(g) {
        let bb = outlined.px_bounds();
        let h = (-bb.min.y).max(bb.height());
        if h > 30.0 && h < 95.0 {
            return h / probe;
        }
    }
    let scaled = f.as_scaled(probe);
    (scaled.ascent() * 0.68 / probe).clamp(0.55, 0.85)
}

impl Renderer {
    pub fn new() -> Self {
        #[cfg(windows)]
        let (reg_paths, sb_paths, bold_paths, mono_paths) = (
            &[r"C:\Windows\Fonts\segoeui.ttf", r"C:\Windows\Fonts\arial.ttf"][..],
            &[r"C:\Windows\Fonts\seguisb.ttf", r"C:\Windows\Fonts\segoeuib.ttf"][..],
            &[r"C:\Windows\Fonts\segoeuib.ttf", r"C:\Windows\Fonts\arialbd.ttf"][..],
            &[
                r"C:\Windows\Fonts\CascadiaMono.ttf",
                r"C:\Windows\Fonts\consola.ttf",
                r"C:\Windows\Fonts\cour.ttf",
            ][..],
        );

        #[cfg(not(windows))]
        let (reg_paths, sb_paths, bold_paths, mono_paths) = (
            &[
                "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
                "/usr/share/fonts/TTF/DejaVuSans.ttf",
                "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
            ][..],
            &[
                "/usr/share/fonts/truetype/noto/NotoSans-Medium.ttf",
                "/usr/share/fonts/truetype/noto/NotoSans-SemiBold.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
                "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
            ][..],
            &[
                "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
                "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
                "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
            ][..],
            &[
                "/usr/share/fonts/truetype/noto/NotoSansMono-Regular.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
                "/usr/share/fonts/TTF/DejaVuSansMono.ttf",
                "/usr/share/fonts/truetype/liberation/LiberationMono-Regular.ttf",
            ][..],
        );

        let font_reg = load_first_font(reg_paths);
        let font_semibold = load_first_font(sb_paths).or_else(|| font_reg.clone());
        let font_bold = load_first_font(bold_paths).or_else(|| font_semibold.clone());
        let font_mono = load_first_font(mono_paths).or_else(|| font_reg.clone());

        let cap_ratios = [
            measure_cap_ratio(font_reg.as_ref()),
            measure_cap_ratio(font_semibold.as_ref()),
            measure_cap_ratio(font_bold.as_ref()),
            measure_cap_ratio(font_mono.as_ref()),
        ];

        Self {
            font_reg,
            font_semibold,
            font_bold,
            font_mono,
            cap_ratios,
            glyph_cache: HashMap::with_capacity(512),
        }
    }

    pub fn release_glyph_cache(&mut self) {
        self.glyph_cache.clear();
        self.glyph_cache.shrink_to_fit();
    }

    fn font(&self, face: FontFace) -> Option<&FontArc> {
        match face {
            FontFace::Regular => self.font_reg.as_ref(),
            FontFace::SemiBold => self
                .font_semibold
                .as_ref()
                .or(self.font_bold.as_ref())
                .or(self.font_reg.as_ref()),
            FontFace::Bold => self.font_bold.as_ref().or(self.font_reg.as_ref()),
            FontFace::Mono => self.font_mono.as_ref().or(self.font_reg.as_ref()),
        }
    }

    #[inline]
    fn cap_height(&self, face: FontFace, size_px: f32) -> f32 {
        let idx = match face {
            FontFace::Regular => 0,
            FontFace::SemiBold => 1,
            FontFace::Bold => 2,
            FontFace::Mono => 3,
        };
        self.cap_ratios[idx] * size_px
    }

    fn get_or_rasterize(&mut self, face: FontFace, size_px: f32, ch: char) -> Option<&CachedGlyph> {
        let font = self.font(face)?.clone();
        let size_key = (size_px.max(6.0) * 2.0).round() as u16;
        let real_px = (size_key as f32) * 0.5;
        let gid = font.glyph_id(ch);
        let key = (face, size_key, gid);
        if !self.glyph_cache.contains_key(&key) {
            let scaled = font.as_scaled(real_px);
            let advance = scaled.h_advance(gid);
            let glyph = gid.with_scale(real_px);
            let entry = if let Some(outlined) = font.outline_glyph(glyph) {
                let bb = outlined.px_bounds();
                let w = (bb.width().ceil() as i32).max(0);
                let h = (bb.height().ceil() as i32).max(0);
                let mut coverage = vec![0u8; (w * h) as usize];
                outlined.draw(|gx, gy, c| {
                    let idx = (gy as i32 * w + gx as i32) as usize;
                    if idx < coverage.len() {
                        coverage[idx] = (c.clamp(0.0, 1.0) * 255.0).round() as u8;
                    }
                });
                CachedGlyph {
                    width: w,
                    height: h,
                    left: bb.min.x.round() as i32,
                    top: bb.min.y.round() as i32,
                    advance,
                    coverage,
                }
            } else {
                CachedGlyph {
                    width: 0,
                    height: 0,
                    left: 0,
                    top: 0,
                    advance,
                    coverage: Vec::new(),
                }
            };
            self.glyph_cache.insert(key, entry);
        }
        self.glyph_cache.get(&key)
    }

    pub fn measure_text_tracked(
        &mut self,
        face: FontFace,
        size_px: f32,
        text: &str,
        tracking_px: f32,
    ) -> f32 {
        let Some(font) = self.font(face) else {
            return 0.0;
        };
        let real_px = ((size_px.max(6.0) * 2.0).round() * 0.5).max(6.0);
        let scaled = font.as_scaled(real_px);
        let mut w = 0.0f32;
        let mut prev: Option<GlyphId> = None;
        for ch in text.chars() {
            let gid = font.glyph_id(ch);
            if let Some(p) = prev {
                w += scaled.kern(p, gid) + tracking_px;
            }
            w += scaled.h_advance(gid);
            prev = Some(gid);
        }
        w
    }

    pub fn measure_text(&mut self, face: FontFace, size_px: f32, text: &str) -> f32 {
        self.measure_text_tracked(face, size_px, text, 0.0)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_text_tracked(
        &mut self,
        pixmap: &mut Pixmap,
        face: FontFace,
        size_px: f32,
        x: f32,
        baseline_y: f32,
        text: &str,
        color: Rgb,
        tracking_px: f32,
        max_width: Option<f32>,
    ) {
        if text.is_empty() {
            return;
        }
        let clipped_text = if let Some(max_w) = max_width {
            if self.measure_text_tracked(face, size_px, text, tracking_px) <= max_w {
                text.to_string()
            } else {
                let ell = "...";
                let ell_w = self.measure_text_tracked(face, size_px, ell, tracking_px);
                if ell_w >= max_w {
                    return;
                }
                let mut acc = String::new();
                for ch in text.chars() {
                    let mut cand = acc.clone();
                    cand.push(ch);
                    if self.measure_text_tracked(face, size_px, &cand, tracking_px) + ell_w > max_w
                    {
                        break;
                    }
                    acc.push(ch);
                }
                acc.push_str(ell);
                acc
            }
        } else {
            text.to_string()
        };

        let Some(font_arc) = self.font(face).cloned() else {
            return;
        };
        let real_px = ((size_px.max(6.0) * 2.0).round() * 0.5).max(6.0);
        let scaled = font_arc.as_scaled(real_px);
        let lut = if color.luma() > 128 {
            light_on_dark_lut()
        } else {
            dark_on_light_lut()
        };

        let pw = pixmap.width() as i32;
        let ph = pixmap.height() as i32;
        let mut cursor_x = x;
        let mut prev_gid: Option<GlyphId> = None;

        for ch in clipped_text.chars() {
            let gid = font_arc.glyph_id(ch);
            if let Some(p) = prev_gid {
                cursor_x += scaled.kern(p, gid) + tracking_px;
            }
            let Some(g) = self.get_or_rasterize(face, size_px, ch) else {
                prev_gid = Some(gid);
                continue;
            };
            let gx0 = cursor_x.round() as i32 + g.left;
            let gy0 = baseline_y.round() as i32 + g.top;
            let data = pixmap.data_mut();
            let cr = color.0 as u32;
            let cg = color.1 as u32;
            let cb = color.2 as u32;

            for ry in 0..g.height {
                let dy = gy0 + ry;
                if dy < 0 || dy >= ph {
                    continue;
                }
                let row_off = (dy * pw) as usize;
                let g_off = (ry * g.width) as usize;
                for rx in 0..g.width {
                    let dx = gx0 + rx;
                    if dx < 0 || dx >= pw {
                        continue;
                    }
                    let raw_a = g.coverage[g_off + rx as usize] as usize;
                    if raw_a == 0 {
                        continue;
                    }
                    let a = lut[raw_a] as u32;
                    let inv = 255 - a;
                    let idx = (row_off + dx as usize) * 4;
                    data[idx] = ((cr * a + data[idx] as u32 * inv + 127) / 255) as u8;
                    data[idx + 1] = ((cg * a + data[idx + 1] as u32 * inv + 127) / 255) as u8;
                    data[idx + 2] = ((cb * a + data[idx + 2] as u32 * inv + 127) / 255) as u8;
                    data[idx + 3] = 255;
                }
            }
            cursor_x += g.advance;
            prev_gid = Some(gid);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_text_centered_y(
        &mut self,
        pixmap: &mut Pixmap,
        face: FontFace,
        size_px: f32,
        x: f32,
        rect_y: f32,
        rect_h: f32,
        text: &str,
        color: Rgb,
        tracking_px: f32,
        max_width: Option<f32>,
    ) {
        let cap_h = self.cap_height(face, size_px);
        let baseline = rect_y + (rect_h + cap_h) * 0.5;
        self.draw_text_tracked(
            pixmap,
            face,
            size_px,
            x,
            baseline,
            text,
            color,
            tracking_px,
            max_width,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_text_centered(
        &mut self,
        pixmap: &mut Pixmap,
        face: FontFace,
        size_px: f32,
        rect_x: f32,
        rect_y: f32,
        rect_w: f32,
        rect_h: f32,
        text: &str,
        color: Rgb,
        tracking_px: f32,
    ) {
        let tw = self.measure_text_tracked(face, size_px, text, tracking_px);
        let x = (rect_x + (rect_w - tw) * 0.5).max(rect_x + 2.0);
        let cap_h = self.cap_height(face, size_px);
        let baseline = rect_y + (rect_h + cap_h) * 0.5;
        self.draw_text_tracked(
            pixmap,
            face,
            size_px,
            x,
            baseline,
            text,
            color,
            tracking_px,
            Some((rect_w - 4.0).max(0.0)),
        );
    }
}

pub fn rounded_rect_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Path> {
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let rr = r.min(w * 0.5).min(h * 0.5).max(0.0);
    if rr < 0.5 {
        return Rect::from_xywh(x, y, w, h).map(|rc| {
            let mut pb = PathBuilder::new();
            pb.push_rect(rc);
            pb.finish()
        })?;
    }
    let k = rr * 0.552_284_8;
    let mut pb = PathBuilder::new();
    pb.move_to(x + rr, y);
    pb.line_to(x + w - rr, y);
    pb.cubic_to(x + w - rr + k, y, x + w, y + rr - k, x + w, y + rr);
    pb.line_to(x + w, y + h - rr);
    pb.cubic_to(
        x + w,
        y + h - rr + k,
        x + w - rr + k,
        y + h,
        x + w - rr,
        y + h,
    );
    pb.line_to(x + rr, y + h);
    pb.cubic_to(x + rr - k, y + h, x, y + h - rr + k, x, y + h - rr);
    pb.line_to(x, y + rr);
    pb.cubic_to(x, y + rr - k, x + rr - k, y, x + rr, y);
    pb.close();
    pb.finish()
}

pub fn fill_rect(pixmap: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, color: Rgb) {
    let Some(r) = Rect::from_xywh(x, y, w, h) else {
        return;
    };
    let mut paint = Paint::default();
    paint.set_color(color.to_color());
    paint.anti_alias = false;
    pixmap.fill_rect(r, &paint, Transform::identity(), None);
}

pub fn fill_rect_alpha(pixmap: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, color: Rgb, alpha: u8) {
    let Some(r) = Rect::from_xywh(x, y, w, h) else {
        return;
    };
    let mut paint = Paint::default();
    paint.set_color(color.to_alpha(alpha));
    paint.anti_alias = false;
    pixmap.fill_rect(r, &paint, Transform::identity(), None);
}

pub fn fill_rounded_rect(pixmap: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, color: Rgb) {
    fill_rounded_rect_alpha(pixmap, x, y, w, h, r, color, 255);
}

#[allow(clippy::too_many_arguments)]
pub fn fill_rounded_rect_alpha(
    pixmap: &mut Pixmap,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
    color: Rgb,
    alpha: u8,
) {
    if alpha == 0 {
        return;
    }
    let Some(path) = rounded_rect_path(x, y, w, h, r) else {
        return;
    };
    let mut paint = Paint::default();
    paint.set_color(color.to_alpha(alpha));
    paint.anti_alias = true;
    pixmap.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
}

#[allow(clippy::too_many_arguments)]
pub fn stroke_rounded_rect_alpha(
    pixmap: &mut Pixmap,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
    stroke_w: f32,
    color: Rgb,
    alpha: u8,
) {
    if alpha == 0 {
        return;
    }
    let half = stroke_w * 0.5;
    let Some(path) = rounded_rect_path(x + half, y + half, w - stroke_w, h - stroke_w, r) else {
        return;
    };
    let mut paint = Paint::default();
    paint.set_color(color.to_alpha(alpha));
    paint.anti_alias = true;
    let stroke = Stroke {
        width: stroke_w,
        ..Stroke::default()
    };
    pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
}

pub fn draw_top_specular(pixmap: &mut Pixmap, x: f32, y: f32, w: f32, r: f32, alpha: u8) {
    if alpha == 0 || w <= r * 2.0 + 2.0 {
        return;
    }
    let inset = (r * 0.65).max(4.0);
    stroke_line_alpha(
        pixmap,
        x + inset,
        y + 0.9,
        x + w - inset,
        y + 0.9,
        1.0,
        Rgb(0xFF, 0xFF, 0xFF),
        alpha,
    );
}

pub fn draw_soft_shadow(pixmap: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, max_alpha: u8) {
    if max_alpha == 0 {
        return;
    }
    let layers = [
        (10.0f32, 9.0f32, (max_alpha as f32 * 0.25) as u8),
        (5.0f32, 5.0f32, (max_alpha as f32 * 0.42) as u8),
        (2.0f32, 2.0f32, (max_alpha as f32 * 0.58) as u8),
    ];
    for (pad, dy, a) in layers {
        fill_rounded_rect_alpha(
            pixmap,
            x - pad,
            y - pad * 0.5 + dy,
            w + pad * 2.0,
            h + pad * 1.4,
            r + pad * 0.7,
            Rgb(0x00, 0x00, 0x00),
            a,
        );
    }
}

pub fn stroke_line(pixmap: &mut Pixmap, x0: f32, y0: f32, x1: f32, y1: f32, w: f32, color: Rgb) {
    stroke_line_alpha(pixmap, x0, y0, x1, y1, w, color, 255);
}

#[allow(clippy::too_many_arguments)]
pub fn stroke_line_alpha(
    pixmap: &mut Pixmap,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    w: f32,
    color: Rgb,
    alpha: u8,
) {
    if alpha == 0 {
        return;
    }
    let mut pb = PathBuilder::new();
    pb.move_to(x0, y0);
    pb.line_to(x1, y1);
    let Some(path) = pb.finish() else {
        return;
    };
    let mut paint = Paint::default();
    paint.set_color(color.to_alpha(alpha));
    paint.anti_alias = true;
    let stroke = Stroke {
        width: w,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    };
    pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
}

fn stroke_path(pixmap: &mut Pixmap, path: &Path, w: f32, color: Rgb) {
    let mut paint = Paint::default();
    paint.set_color(color.to_color());
    paint.anti_alias = true;
    let stroke = Stroke {
        width: w,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    };
    pixmap.stroke_path(path, &paint, &stroke, Transform::identity(), None);
}

pub fn fill_circle(pixmap: &mut Pixmap, cx: f32, cy: f32, radius: f32, color: Rgb) {
    fill_circle_alpha(pixmap, cx, cy, radius, color, 255);
}

pub fn fill_circle_alpha(pixmap: &mut Pixmap, cx: f32, cy: f32, radius: f32, color: Rgb, alpha: u8) {
    if alpha == 0 || radius <= 0.0 {
        return;
    }
    let Some(path) = PathBuilder::from_circle(cx, cy, radius) else {
        return;
    };
    let mut paint = Paint::default();
    paint.set_color(color.to_alpha(alpha));
    paint.anti_alias = true;
    pixmap.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
}

/// Bilinear alpha-blended blit of an embedded RGBA icon onto `pixmap`.
#[allow(clippy::too_many_arguments)]
pub fn draw_rgba_icon(
    pixmap: &mut Pixmap,
    dst_x: f32,
    dst_y: f32,
    dst_w: f32,
    dst_h: f32,
    rgba: &[u8],
    src_w: u32,
    src_h: u32,
) {
    if src_w == 0 || src_h == 0 || rgba.len() < (src_w * src_h * 4) as usize {
        return;
    }
    let x0 = dst_x.round() as i32;
    let y0 = dst_y.round() as i32;
    let dw = dst_w.round().max(1.0) as i32;
    let dh = dst_h.round().max(1.0) as i32;
    let pw = pixmap.width() as i32;
    let ph = pixmap.height() as i32;
    let data = pixmap.data_mut();

    let sample = |sx: i32, sy: i32| -> [f32; 4] {
        let cx = sx.clamp(0, src_w as i32 - 1) as usize;
        let cy = sy.clamp(0, src_h as i32 - 1) as usize;
        let off = (cy * src_w as usize + cx) * 4;
        [
            rgba[off] as f32,
            rgba[off + 1] as f32,
            rgba[off + 2] as f32,
            rgba[off + 3] as f32,
        ]
    };

    for iy in 0..dh {
        let dy = y0 + iy;
        if dy < 0 || dy >= ph {
            continue;
        }
        let fy = ((iy as f32 + 0.5) * src_h as f32 / dh as f32) - 0.5;
        let sy0 = fy.floor() as i32;
        let ty = (fy - sy0 as f32).clamp(0.0, 1.0);

        for ix in 0..dw {
            let dx = x0 + ix;
            if dx < 0 || dx >= pw {
                continue;
            }
            let fx = ((ix as f32 + 0.5) * src_w as f32 / dw as f32) - 0.5;
            let sx0 = fx.floor() as i32;
            let tx = (fx - sx0 as f32).clamp(0.0, 1.0);

            let p00 = sample(sx0, sy0);
            let p10 = sample(sx0 + 1, sy0);
            let p01 = sample(sx0, sy0 + 1);
            let p11 = sample(sx0 + 1, sy0 + 1);

            let mut out = [0.0f32; 4];
            for c in 0..4 {
                let top = p00[c] * (1.0 - tx) + p10[c] * tx;
                let bot = p01[c] * (1.0 - tx) + p11[c] * tx;
                out[c] = top * (1.0 - ty) + bot * ty;
            }
            let a = (out[3].round() as u32).min(255);
            if a == 0 {
                continue;
            }
            let inv = 255 - a;
            let idx = (dy * pw + dx) as usize * 4;
            data[idx] = ((out[0] as u32 * a + data[idx] as u32 * inv + 127) / 255) as u8;
            data[idx + 1] = ((out[1] as u32 * a + data[idx + 1] as u32 * inv + 127) / 255) as u8;
            data[idx + 2] = ((out[2] as u32 * a + data[idx + 2] as u32 * inv + 127) / 255) as u8;
            data[idx + 3] = 255;
        }
    }
}

// ------------------------------------------------------------------
// Clean Round-Cap Vector Icon Primitives (size in physical px)
// ------------------------------------------------------------------

pub fn draw_icon_sun(pixmap: &mut Pixmap, cx: f32, cy: f32, s: f32, color: Rgb) {
    let sw = (s * 0.115).max(1.2);
    let r = s * 0.21;
    if let Some(p) = PathBuilder::from_circle(cx, cy, r) {
        stroke_path(pixmap, &p, sw, color);
    }
    let r0 = s * 0.33;
    let r1 = s * 0.45;
    for k in 0..8 {
        let ang = k as f32 * std::f32::consts::FRAC_PI_4;
        let (sa, ca) = ang.sin_cos();
        stroke_line(
            pixmap,
            cx + ca * r0,
            cy + sa * r0,
            cx + ca * r1,
            cy + sa * r1,
            sw,
            color,
        );
    }
}

pub fn draw_icon_moon(pixmap: &mut Pixmap, cx: f32, cy: f32, s: f32, color: Rgb) {
    let sw = (s * 0.12).max(1.2);
    let r = s * 0.34;
    let mut pb = PathBuilder::new();
    // Smooth crescent arc
    pb.move_to(cx + r * 0.12, cy - r * 0.98);
    pb.cubic_to(
        cx - r * 0.85,
        cy - r * 0.92,
        cx - r * 1.15,
        cy + r * 0.20,
        cx - r * 0.35,
        cy + r * 0.82,
    );
    pb.cubic_to(
        cx + r * 0.28,
        cy + r * 1.18,
        cx + r * 0.96,
        cy + r * 0.65,
        cx + r * 0.95,
        cy + r * 0.15,
    );
    pb.cubic_to(
        cx + r * 0.42,
        cy + r * 0.38,
        cx - r * 0.22,
        cy + r * 0.02,
        cx - r * 0.14,
        cy - r * 0.56,
    );
    pb.cubic_to(
        cx - r * 0.08,
        cy - r * 0.78,
        cx + r * 0.02,
        cy - r * 0.92,
        cx + r * 0.12,
        cy - r * 0.98,
    );
    pb.close();
    if let Some(p) = pb.finish() {
        stroke_path(pixmap, &p, sw, color);
    }
}

pub fn draw_icon_search(pixmap: &mut Pixmap, cx: f32, cy: f32, s: f32, color: Rgb) {
    let sw = (s * 0.12).max(1.25);
    let r = s * 0.28;
    let ox = cx - s * 0.06;
    let oy = cy - s * 0.06;
    if let Some(p) = PathBuilder::from_circle(ox, oy, r) {
        stroke_path(pixmap, &p, sw, color);
    }
    stroke_line(
        pixmap,
        ox + r * 0.72,
        oy + r * 0.72,
        cx + s * 0.36,
        cy + s * 0.36,
        sw,
        color,
    );
}

pub fn draw_icon_plus(pixmap: &mut Pixmap, cx: f32, cy: f32, s: f32, color: Rgb) {
    let sw = (s * 0.135).max(1.3);
    let h = s * 0.32;
    stroke_line(pixmap, cx - h, cy, cx + h, cy, sw, color);
    stroke_line(pixmap, cx, cy - h, cx, cy + h, sw, color);
}

pub fn draw_icon_close(pixmap: &mut Pixmap, cx: f32, cy: f32, s: f32, color: Rgb) {
    let sw = (s * 0.13).max(1.25);
    let h = s * 0.27;
    stroke_line(pixmap, cx - h, cy - h, cx + h, cy + h, sw, color);
    stroke_line(pixmap, cx + h, cy - h, cx - h, cy + h, sw, color);
}

pub fn draw_icon_chevron_up(pixmap: &mut Pixmap, cx: f32, cy: f32, s: f32, color: Rgb) {
    let sw = (s * 0.13).max(1.25);
    let dx = s * 0.27;
    let dy = s * 0.14;
    let mut pb = PathBuilder::new();
    pb.move_to(cx - dx, cy + dy);
    pb.line_to(cx, cy - dy);
    pb.line_to(cx + dx, cy + dy);
    if let Some(p) = pb.finish() {
        stroke_path(pixmap, &p, sw, color);
    }
}

pub fn draw_icon_chevron_down(pixmap: &mut Pixmap, cx: f32, cy: f32, s: f32, color: Rgb) {
    let sw = (s * 0.13).max(1.25);
    let dx = s * 0.27;
    let dy = s * 0.14;
    let mut pb = PathBuilder::new();
    pb.move_to(cx - dx, cy - dy);
    pb.line_to(cx, cy + dy);
    pb.line_to(cx + dx, cy - dy);
    if let Some(p) = pb.finish() {
        stroke_path(pixmap, &p, sw, color);
    }
}

pub fn draw_icon_sliders(pixmap: &mut Pixmap, cx: f32, cy: f32, s: f32, color: Rgb) {
    let sw = (s * 0.115).max(1.2);
    let x0 = cx - s * 0.36;
    let x1 = cx + s * 0.36;
    let y_top = cy - s * 0.22;
    let y_bot = cy + s * 0.22;
    stroke_line(pixmap, x0, y_top, x1, y_top, sw, color);
    stroke_line(pixmap, x0, y_bot, x1, y_bot, sw, color);
    fill_circle(pixmap, cx - s * 0.14, y_top, s * 0.125, color);
    fill_circle(pixmap, cx + s * 0.14, y_bot, s * 0.125, color);
}

pub fn draw_icon_folder(pixmap: &mut Pixmap, cx: f32, cy: f32, s: f32, color: Rgb) {
    let sw = (s * 0.115).max(1.2);
    let x0 = cx - s * 0.38;
    let x1 = cx + s * 0.38;
    let y0 = cy - s * 0.28;
    let y1 = cy + s * 0.28;
    let mut pb = PathBuilder::new();
    pb.move_to(x0, y0 + s * 0.08);
    pb.line_to(x0 + s * 0.28, y0 + s * 0.08);
    pb.line_to(x0 + s * 0.38, y0 + s * 0.19);
    pb.line_to(x1, y0 + s * 0.19);
    pb.line_to(x1, y1);
    pb.line_to(x0, y1);
    pb.close();
    if let Some(p) = pb.finish() {
        stroke_path(pixmap, &p, sw, color);
    }
}

pub fn draw_icon_check(pixmap: &mut Pixmap, cx: f32, cy: f32, s: f32, color: Rgb) {
    let sw = (s * 0.16).max(1.5);
    let mut pb = PathBuilder::new();
    pb.move_to(cx - s * 0.28, cy + s * 0.02);
    pb.line_to(cx - s * 0.06, cy + s * 0.24);
    pb.line_to(cx + s * 0.30, cy - s * 0.20);
    if let Some(p) = pb.finish() {
        stroke_path(pixmap, &p, sw, color);
    }
}

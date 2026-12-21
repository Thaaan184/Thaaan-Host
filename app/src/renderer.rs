//! Pure-Rust HiDPI 2D renderer using `tiny-skia` + `ab_glyph` with cached glyph coverage masks.

use ab_glyph::{Font, FontArc, GlyphId, ScaleFont};
use std::collections::HashMap;
use tiny_skia::{
    Color, FillRule, LineCap, Paint, Path, PathBuilder, Pixmap, Rect, Stroke, Transform,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FontFace {
    Regular,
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
    font_bold: Option<FontArc>,
    font_mono: Option<FontArc>,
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

impl Renderer {
    pub fn new() -> Self {
        #[cfg(windows)]
        let (reg_paths, bold_paths, mono_paths) = (
            &[r"C:\Windows\Fonts\segoeui.ttf", r"C:\Windows\Fonts\arial.ttf"][..],
            &[r"C:\Windows\Fonts\segoeuib.ttf", r"C:\Windows\Fonts\arialbd.ttf"][..],
            &[
                r"C:\Windows\Fonts\CascadiaMono.ttf",
                r"C:\Windows\Fonts\consola.ttf",
                r"C:\Windows\Fonts\cour.ttf",
            ][..],
        );

        #[cfg(not(windows))]
        let (reg_paths, bold_paths, mono_paths) = (
            &[
                "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
                "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
                "/usr/share/fonts/TTF/DejaVuSans.ttf",
                "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
            ][..],
            &[
                "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
                "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf",
                "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
                "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
            ][..],
            &[
                "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
                "/usr/share/fonts/truetype/noto/NotoSansMono-Regular.ttf",
                "/usr/share/fonts/TTF/DejaVuSansMono.ttf",
                "/usr/share/fonts/truetype/liberation/LiberationMono-Regular.ttf",
            ][..],
        );

        let font_reg = load_first_font(reg_paths);
        let font_bold = load_first_font(bold_paths).or_else(|| font_reg.clone());
        let font_mono = load_first_font(mono_paths).or_else(|| font_reg.clone());

        Self {
            font_reg,
            font_bold,
            font_mono,
            glyph_cache: HashMap::with_capacity(256),
        }
    }

    pub fn release_glyph_cache(&mut self) {
        self.glyph_cache.clear();
        self.glyph_cache.shrink_to_fit();
    }

    fn font(&self, face: FontFace) -> Option<&FontArc> {
        match face {
            FontFace::Regular => self.font_reg.as_ref(),
            FontFace::Bold => self.font_bold.as_ref().or(self.font_reg.as_ref()),
            FontFace::Mono => self.font_mono.as_ref().or(self.font_reg.as_ref()),
        }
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

    pub fn measure_text(&mut self, face: FontFace, size_px: f32, text: &str) -> f32 {
        let Some(font) = self.font(face) else {
            return 0.0;
        };
        let real_px = ((size_px.max(6.0) * 2.0).round() * 0.5).max(6.0);
        let scaled = font.as_scaled(real_px);
        let mut w = 0.0f32;
        for ch in text.chars() {
            w += scaled.h_advance(font.glyph_id(ch));
        }
        w
    }

    pub fn draw_text(
        &mut self,
        pixmap: &mut Pixmap,
        face: FontFace,
        size_px: f32,
        x: f32,
        baseline_y: f32,
        text: &str,
        color: Rgb,
        max_width: Option<f32>,
    ) {
        if text.is_empty() {
            return;
        }
        let clipped_text = if let Some(max_w) = max_width {
            if self.measure_text(face, size_px, text) <= max_w {
                text.to_string()
            } else {
                let ell = "...";
                let ell_w = self.measure_text(face, size_px, ell);
                if ell_w >= max_w {
                    return;
                }
                let mut acc = String::new();
                for ch in text.chars() {
                    let mut cand = acc.clone();
                    cand.push(ch);
                    if self.measure_text(face, size_px, &cand) + ell_w > max_w {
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

        let pw = pixmap.width() as i32;
        let ph = pixmap.height() as i32;
        let mut cursor_x = x;

        for ch in clipped_text.chars() {
            let Some(g) = self.get_or_rasterize(face, size_px, ch) else {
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
                    let a = g.coverage[g_off + rx as usize] as u32;
                    if a == 0 {
                        continue;
                    }
                    let inv = 255 - a;
                    let idx = (row_off + dx as usize) * 4;
                    data[idx] = ((cr * a + data[idx] as u32 * inv + 127) / 255) as u8;
                    data[idx + 1] = ((cg * a + data[idx + 1] as u32 * inv + 127) / 255) as u8;
                    data[idx + 2] = ((cb * a + data[idx + 2] as u32 * inv + 127) / 255) as u8;
                    data[idx + 3] = 255;
                }
            }
            cursor_x += g.advance;
        }
    }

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
        max_width: Option<f32>,
    ) {
        let baseline = rect_y + rect_h * 0.5 + size_px * 0.34;
        self.draw_text(pixmap, face, size_px, x, baseline, text, color, max_width);
    }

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
    ) {
        let tw = self.measure_text(face, size_px, text);
        let x = (rect_x + (rect_w - tw) * 0.5).max(rect_x + 2.0);
        let baseline = rect_y + rect_h * 0.5 + size_px * 0.34;
        self.draw_text(
            pixmap,
            face,
            size_px,
            x,
            baseline,
            text,
            color,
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
    let Some(path) = rounded_rect_path(x, y, w, h, r) else {
        return;
    };
    let mut paint = Paint::default();
    paint.set_color(color.to_color());
    paint.anti_alias = true;
    pixmap.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
}

pub fn stroke_rounded_rect(
    pixmap: &mut Pixmap,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
    stroke_w: f32,
    color: Rgb,
) {
    let half = stroke_w * 0.5;
    let Some(path) = rounded_rect_path(x + half, y + half, w - stroke_w, h - stroke_w, r) else {
        return;
    };
    let mut paint = Paint::default();
    paint.set_color(color.to_color());
    paint.anti_alias = true;
    let stroke = Stroke {
        width: stroke_w,
        ..Stroke::default()
    };
    pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
}

pub fn stroke_line(pixmap: &mut Pixmap, x0: f32, y0: f32, x1: f32, y1: f32, w: f32, color: Rgb) {
    let mut pb = PathBuilder::new();
    pb.move_to(x0, y0);
    pb.line_to(x1, y1);
    let Some(path) = pb.finish() else {
        return;
    };
    let mut paint = Paint::default();
    paint.set_color(color.to_color());
    paint.anti_alias = true;
    let stroke = Stroke {
        width: w,
        line_cap: LineCap::Square,
        ..Stroke::default()
    };
    pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
}

pub fn fill_circle(pixmap: &mut Pixmap, cx: f32, cy: f32, radius: f32, color: Rgb) {
    let Some(path) = PathBuilder::from_circle(cx, cy, radius) else {
        return;
    };
    let mut paint = Paint::default();
    paint.set_color(color.to_color());
    paint.anti_alias = true;
    pixmap.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
}
